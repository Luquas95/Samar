package io.github.luquas95.samar.ui.tasks

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.core.TaskStatus
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth
import java.time.format.DateTimeParseException
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Nová periodická poznámka čeká na odpovědi na otázky šablony. */
data class PendingNote(
    val period: Period,
    /** Začátek období poznámky (den, pondělí týdne, první den měsíce): datum pro šablonu. */
    val start: LocalDate,
    val path: String,
    val form: TemplateForm,
    /** Poznámka už je založená (šablonu určila až pravidla složky z `createNote`). */
    val created: Boolean,
)

/** Chyba při otevírání nebo zakládání; [fallbackPath] = poznámka už existuje, jde otevřít prázdná. */
data class OpenFailure(val message: UiMessage, val fallbackPath: String?)

/** Šablona se vyplnila s chybami výrazů; po potvrzení se poznámka otevře ([cursor] = místo `{{cursor}}`). */
data class FilledWithWarnings(
    val path: String,
    val line: Int?,
    val warnings: TemplateWarnings,
    val cursor: Int? = null,
)

/** Stav obrazovky Kalendář. */
data class CalendarUiState(
    val hasVault: Boolean = true,
    val today: LocalDate,
    val month: YearMonth,
    val selected: LocalDate,
    /** Značky periodických poznámek (dny, týdny, měsíc). */
    val marks: CalendarMarks = CalendarMarks(),
    /** Značky nejdou načíst (např. `not_implemented`); mřížka se ukáže i tak. */
    val marksError: UiMessage? = null,
    /** Úkoly s datem v rozsahu mřížky. */
    val tasks: TaskQueryResult? = null,
    val tasksByDay: Map<LocalDate, DayTasks> = emptyMap(),
    val tasksError: UiMessage? = null,
    val loading: Boolean = false,
    /** Otevírá se nebo zakládá poznámka. */
    val busy: Boolean = false,
    val pending: PendingNote? = null,
    val failure: OpenFailure? = null,
    val filled: FilledWithWarnings? = null,
    val statuses: List<TaskStatus> = emptyList(),
    val toggling: Set<TaskKey> = emptySet(),
    val message: UiMessage? = null,
) {
    val weeks: List<CalendarWeek> get() = CalendarMath.grid(month)

    /** Úkoly vybraného dne. */
    val selectedTasks: List<Task> get() = tasks?.let { CalendarMath.tasksOn(it, selected) } ?: emptyList()

    val selectedHasNote: Boolean get() = selected in marks.days
}

sealed interface CalendarEvent {
    /**
     * [created] = poznámka se právě založila, editor má rovnou dostat klávesnici. [cursor] =
     * přesná pozice kurzoru v textu (UTF-16, značka `{{cursor}}` šablony); [line] je pak její
     * řádek pro případ, že pozice v otevřeném textu nesedí.
     */
    data class OpenNote(
        val path: String,
        val line: Int?,
        val created: Boolean = false,
        val cursor: Int? = null,
    ) : CalendarEvent
}

/**
 * ViewModel kalendáře: měsíc se značkami denních, týdenních a měsíční poznámky
 * (`periodicMonth`) a úkolů s datem, otevření nebo založení periodické poznámky se šablonou
 * (otázky šablony, `renderTemplate`, `saveNote`).
 */
class CalendarViewModel(
    private val savedState: SavedStateHandle,
    backends: Flow<TasksBackend?>,
    private val today: () -> LocalDate = LocalDate::now,
    private val now: () -> LocalDateTime = LocalDateTime::now,
) : ViewModel() {
    private val state: MutableStateFlow<CalendarUiState>

    init {
        val day = today()
        val selected = savedState.get<String>(KEY_SELECTED)?.let(CoreDates::parseDate) ?: day
        val month = savedState.get<String>(KEY_MONTH)?.let { parseMonth(it) } ?: YearMonth.from(selected)
        state = MutableStateFlow(CalendarUiState(today = day, month = month, selected = selected))
    }

    val uiState: StateFlow<CalendarUiState> = state.asStateFlow()

    private val eventChannel = Channel<CalendarEvent>(Channel.BUFFERED)
    val events: Flow<CalendarEvent> = eventChannel.receiveAsFlow()

    private var backend: TasksBackend? = null
    private var loadJob: Job? = null

    init {
        viewModelScope.launch {
            backends.collectLatest { next ->
                backend = next
                loadJob?.cancel()
                if (next == null) {
                    state.update { it.copy(hasVault = false, loading = false, tasks = null, tasksByDay = emptyMap()) }
                } else {
                    state.update { it.copy(hasVault = true) }
                    val statuses = runCatching { next.info().taskStatuses }.getOrDefault(emptyList())
                    state.update { it.copy(statuses = statuses) }
                    load()
                }
            }
        }
    }

    // --- Pohyb v kalendáři ---------------------------------------------------------------------

    fun showMonth(month: YearMonth) {
        if (month == state.value.month) return
        savedState[KEY_MONTH] = CoreDates.month(month)
        state.update { it.copy(month = month, marks = CalendarMarks(), tasks = null, tasksByDay = emptyMap()) }
        load()
    }

    fun previousMonth() = showMonth(state.value.month.minusMonths(1))

    fun nextMonth() = showMonth(state.value.month.plusMonths(1))

    /** Vybere den (ukáže jeho úkoly); den mimo měsíc přepne měsíc. */
    fun select(date: LocalDate) {
        savedState[KEY_SELECTED] = CoreDates.date(date)
        state.update { it.copy(selected = date) }
        showMonth(YearMonth.from(date))
    }

    /** Návrat na dnešek (a obnovení dnešního data po půlnoci). */
    fun goToToday() {
        val day = today()
        state.update { it.copy(today = day) }
        select(day)
    }

    /** Obnoví značky a úkoly (tlačítko Obnovit). */
    fun refresh() {
        state.update { it.copy(today = today()) }
        load()
    }

    private var resumed = false

    /** Návrat na obrazovku (z editoru): obnovit; první obnovení po otevření přeskočí. */
    fun onResume() {
        if (resumed) refresh() else resumed = true
    }

    private fun load() {
        val current = backend ?: return
        val month = state.value.month
        loadJob?.cancel()
        loadJob =
            viewModelScope.launch {
                state.update { it.copy(loading = true) }
                val (from, to) = CalendarMath.gridRange(month)
                coroutineScope {
                    val marks = async { runCatching { current.periodicMonth(month) } }
                    val tasks = async { runCatching { current.runTaskQuery(TaskQueries.range(from, to), null, today()) } }
                    val marksResult = marks.await()
                    val tasksResult = tasks.await()
                    state.update { old ->
                        old.copy(
                            loading = false,
                            marks = marksResult.getOrNull()?.let(CalendarMath::marks) ?: CalendarMarks(),
                            marksError = marksResult.messageOrNull(),
                            tasks = tasksResult.getOrNull(),
                            tasksByDay = tasksResult.getOrNull()?.let { CalendarMath.tasksByDay(it, from, to) } ?: emptyMap(),
                            tasksError = tasksResult.messageOrNull(),
                        )
                    }
                }
            }
    }

    // --- Periodické poznámky ------------------------------------------------------------------

    fun openToday() = openPeriod(Period.DAY, today())

    fun openThisWeek() = openPeriod(Period.WEEK, today())

    fun openThisMonth() = openPeriod(Period.MONTH, today())

    fun openSelectedDay() = openPeriod(Period.DAY, state.value.selected)

    fun openWeek(monday: LocalDate) = openPeriod(Period.WEEK, monday)

    fun openShownMonth() = openPeriod(Period.MONTH, state.value.month.atDay(1))

    /**
     * Otevře poznámku období [period] s datem [date]. Neexistující založí: když šablonu zná už
     * `periodicNote`, nejdřív se zeptá na otázky (zrušení nic nezaloží), jinak poznámku založí
     * a šablonu vezme z pravidel složky (`createNote`).
     */
    fun openPeriod(period: Period, date: LocalDate) {
        val current = backend ?: return
        if (state.value.busy) return
        state.update { it.copy(busy = true, failure = null) }
        val start = CalendarMath.periodStart(period, date)
        viewModelScope.launch {
            var createdPath: String? = null
            try {
                val note = current.periodicNote(period, date)
                if (note.exists) {
                    open(note.path, null)
                    return@launch
                }
                val known = note.template
                val created: Boolean
                val template: String
                if (known != null) {
                    created = false
                    template = known
                } else {
                    val result = createOrNull(current, note.path)
                    if (result == null) {
                        open(note.path, null)
                        return@launch
                    }
                    createdPath = note.path
                    val fromFolder = result.template
                    if (fromFolder == null) {
                        open(note.path, null, created = true)
                        reloadMarks()
                        return@launch
                    }
                    created = true
                    template = fromFolder
                }
                val questions = current.templateQuestions(template)
                if (questions.isEmpty()) {
                    fill(current, note.path, template, emptyMap(), created, start)
                } else {
                    val pending = PendingNote(period, start, note.path, TemplateForm.of(template, questions), created)
                    state.update { it.copy(pending = pending) }
                }
            } catch (error: SamarException) {
                state.update { it.copy(failure = OpenFailure(error.toUiMessage(), createdPath)) }
            } finally {
                state.update { it.copy(busy = false) }
            }
        }
    }

    fun answer(key: String, value: String) {
        state.update { old -> old.copy(pending = old.pending?.let { it.copy(form = it.form.withAnswer(key, value)) }) }
    }

    /** Odpovědi jsou hotové: založit (pokud ještě není) a vyplnit poznámku. */
    fun confirmPending() {
        val current = backend ?: return
        val pending = state.value.pending ?: return
        state.update { it.copy(pending = null, busy = true) }
        viewModelScope.launch {
            try {
                fill(current, pending.path, pending.form.template, pending.form.answers, pending.created, pending.start)
            } catch (error: SamarException) {
                val fallback = pending.path.takeIf { pending.created }
                state.update { it.copy(failure = OpenFailure(error.toUiMessage(), fallback)) }
            } finally {
                state.update { it.copy(busy = false) }
            }
        }
    }

    /** Zrušení otázek: založená poznámka (bez šablony) se otevře prázdná, jinak se nic nestane. */
    fun cancelPending() {
        val pending = state.value.pending ?: return
        state.update { it.copy(pending = null) }
        if (pending.created) {
            open(pending.path, null, created = true)
            reloadMarks()
        }
    }

    /** Založí poznámku; `null` = mezitím vznikla (otevře se existující). */
    private suspend fun createOrNull(current: TasksBackend, path: String): CreatedNote? =
        try {
            current.createNote(path)
        } catch (error: SamarException) {
            if (error.code == ErrorCode.ALREADY_EXISTS) null else throw error
        }

    private suspend fun fill(
        current: TasksBackend,
        path: String,
        template: String,
        answers: Map<String, String>,
        created: Boolean,
        start: LocalDate,
    ) {
        if (!created && createOrNull(current, path) == null) {
            open(path, null)
            return
        }
        // Od této chvíle poznámka existuje (prázdná): chyba nabídne otevřít ji bez šablony.
        try {
            // Šablona dostane datum poznámky (začátek období) a aktuální čas, stejně jako na
            // počítači: `{{date}}` v poznámce pro včerejšek je včerejšek, ne dnešek.
            val rendered = current.renderTemplate(template, path, answers, start.atTime(now().toLocalTime()))
            val saved = current.saveNote(path, rendered.text)
            val cursor = rendered.cursor?.coerceIn(0, rendered.text.length)
            val line = cursor?.let { CalendarMath.lineOf(rendered.text, it) }
            if (saved.saved && rendered.errors.isNotEmpty()) {
                state.update {
                    it.copy(filled = FilledWithWarnings(path, line, TemplateWarnings(template, rendered.errors), cursor))
                }
            } else if (saved.saved) {
                open(path, line, created = true, cursor = cursor)
            } else {
                // Neuloženo = poznámku mezitím změnil jiný program; editor ukáže její obsah.
                open(path, null)
            }
        } catch (error: SamarException) {
            state.update { it.copy(failure = OpenFailure(error.toUiMessage(), path)) }
        } finally {
            reloadMarks()
        }
    }

    /** Potvrzení chyb šablony: otevřít vyplněnou poznámku. */
    fun acknowledgeFilled() {
        val filled = state.value.filled ?: return
        state.update { it.copy(filled = null) }
        open(filled.path, filled.line, created = true, cursor = filled.cursor)
    }

    /** Zavření chyby; s [openFallback] se otevře už založená (prázdná) poznámka. */
    fun dismissFailure(openFallback: Boolean) {
        val failure = state.value.failure ?: return
        state.update { it.copy(failure = null) }
        if (openFallback) failure.fallbackPath?.let { open(it, null, created = true) }
    }

    private fun open(path: String, line: Int?, created: Boolean = false, cursor: Int? = null) {
        eventChannel.trySend(CalendarEvent.OpenNote(path, line, created, cursor))
    }

    private fun reloadMarks() {
        val current = backend ?: return
        val month = state.value.month
        viewModelScope.launch {
            val marks = runCatching { current.periodicMonth(month) }
            if (state.value.month != month) return@launch
            state.update {
                it.copy(
                    marks = marks.getOrNull()?.let(CalendarMath::marks) ?: it.marks,
                    marksError = marks.messageOrNull(),
                )
            }
        }
    }

    // --- Úkoly vybraného dne ------------------------------------------------------------------

    fun toggle(task: Task) {
        val current = backend ?: return
        val key = task.key
        if (key in state.value.toggling) return
        state.update { it.copy(toggling = it.toggling + key) }
        viewModelScope.launch {
            try {
                current.toggleTaskInFile(task.path, task.line, task.text, today())
            } catch (error: SamarException) {
                state.update { it.copy(message = error.toUiMessage()) }
            } finally {
                state.update { it.copy(toggling = it.toggling - key) }
            }
            load()
        }
    }

    fun openTask(task: Task) = open(task.path, task.line)

    fun messageShown() {
        state.update { it.copy(message = null) }
    }

    companion object {
        private const val KEY_MONTH = "calendar_month"
        private const val KEY_SELECTED = "calendar_selected"

        private fun parseMonth(text: String): YearMonth? =
            try {
                YearMonth.parse(text)
            } catch (error: DateTimeParseException) {
                null
            }

        private fun <T> Result<T>.messageOrNull(): UiMessage? =
            when (val error = exceptionOrNull()) {
                null -> null
                is SamarException -> error.toUiMessage()
                else -> throw error
            }

        fun factory(app: SamarApplication): ViewModelProvider.Factory =
            viewModelFactory {
                initializer {
                    CalendarViewModel(
                        savedState = createSavedStateHandle(),
                        backends = app.vaultManager.current.map { it?.let(::RepositoryTasksBackend) },
                    )
                }
            }
    }
}
