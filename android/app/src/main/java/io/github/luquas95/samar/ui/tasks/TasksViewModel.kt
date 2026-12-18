package io.github.luquas95.samar.ui.tasks

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.core.TaskStatus
import java.time.LocalDate
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Úkol jednoznačně v rámci vaultu (soubor a řádek). */
data class TaskKey(val path: String, val line: Int)

val Task.key: TaskKey get() = TaskKey(path, line)

/** Stav obrazovky Úkoly. */
data class TasksUiState(
    /** `false` = není otevřený vault. */
    val hasVault: Boolean = true,
    val preset: TaskPreset = TaskPreset.TODAY,
    val grouping: TaskGrouping = TaskGrouping.FILENAME,
    /** Hledaný text (filtr podle popisu, `#tag` podle tagu). */
    val search: String = "",
    /** Rozepsaný vlastní dotaz (v poli). */
    val customDraft: String = "",
    /** Spuštěný vlastní dotaz. */
    val customQuery: String = "",
    val loading: Boolean = false,
    /** Poslední výsledek; zůstává vidět i během obnovování. */
    val result: TaskQueryResult? = null,
    /** Stavy úkolů z nastavení vaultu (jména pro přístupnost). */
    val statuses: List<TaskStatus> = emptyList(),
    /** Chyba dotazu jako celku (jádro, index). */
    val error: UiMessage? = null,
    /** Úkoly, jejichž přepnutí právě běží. */
    val toggling: Set<TaskKey> = emptySet(),
    /** Krátké hlášení (chyba přepnutí), obrazovka ho ukáže a potvrdí [TasksViewModel.messageShown]. */
    val message: UiMessage? = null,
    /** Dnešek pro zvýraznění termínů (obnovuje se s každým dotazem). */
    val today: LocalDate = LocalDate.now(),
) {
    /** Dotaz, který se posílá jádru. */
    val query: String get() = TaskQueries.build(preset, grouping, search, customQuery)

    /** Vlastní dotaz v poli se liší od spuštěného. */
    val customDirty: Boolean get() = customDraft.trim() != customQuery.trim()
}

/** Jednorázové události pro navigaci. */
sealed interface TasksEvent {
    data class OpenNote(val path: String, val line: Int?) : TasksEvent
}

/**
 * ViewModel obrazovky Úkoly: přednastavené pohledy a vlastní dotaz nad celým vaultem,
 * seskupení, hledání, zaškrtávání v souboru. Vault bere z [backends] (při výměně vaultu se
 * vše načte znovu). Volby se ukládají do [prefs], rozepsané hodnoty do [savedState]
 * (přežijí otočení i ukončení procesu).
 */
class TasksViewModel(
    private val savedState: SavedStateHandle,
    backends: Flow<TasksBackend?>,
    private val prefs: TaskPrefs,
    private val today: () -> LocalDate = LocalDate::now,
) : ViewModel() {
    private val state =
        MutableStateFlow(
            TasksUiState(
                preset = prefs.preset,
                grouping = prefs.grouping,
                search = savedState[KEY_SEARCH] ?: "",
                customDraft = savedState[KEY_DRAFT] ?: prefs.customQuery,
                customQuery = prefs.customQuery,
                today = today(),
            ),
        )
    val uiState: StateFlow<TasksUiState> = state.asStateFlow()

    private val eventChannel = Channel<TasksEvent>(Channel.BUFFERED)
    val events: Flow<TasksEvent> = eventChannel.receiveAsFlow()

    private var backend: TasksBackend? = null
    private var queryJob: Job? = null

    init {
        viewModelScope.launch {
            backends.distinctUntilChanged().collectLatest { next ->
                backend = next
                queryJob?.cancel()
                if (next == null) {
                    state.update { it.copy(hasVault = false, loading = false, result = null, error = null) }
                } else {
                    state.update { it.copy(hasVault = true, statuses = emptyList()) }
                    loadStatuses(next)
                    runQuery(debounce = false)
                }
            }
        }
    }

    private suspend fun loadStatuses(backend: TasksBackend) {
        // Bez stavů se úkol ukáže podle `statusKind`, chyba tady obrazovku neblokuje.
        val statuses = runCatching { backend.info().taskStatuses }.getOrDefault(emptyList())
        state.update { it.copy(statuses = statuses) }
    }

    fun selectPreset(preset: TaskPreset) {
        if (preset == state.value.preset) return
        prefs.preset = preset
        state.update { it.copy(preset = preset, result = null) }
        runQuery(debounce = false)
    }

    fun selectGrouping(grouping: TaskGrouping) {
        if (grouping == state.value.grouping) return
        prefs.grouping = grouping
        state.update { it.copy(grouping = grouping) }
        runQuery(debounce = false)
    }

    fun setSearch(text: String) {
        savedState[KEY_SEARCH] = text
        state.update { it.copy(search = text) }
        runQuery(debounce = true)
    }

    fun setCustomDraft(text: String) {
        savedState[KEY_DRAFT] = text
        state.update { it.copy(customDraft = text) }
    }

    /** Spustí rozepsaný vlastní dotaz (a uloží ho). */
    fun applyCustomQuery() {
        val query = state.value.customDraft.trim()
        prefs.customQuery = query
        state.update { it.copy(customQuery = query) }
        runQuery(debounce = false)
    }

    /** Načte výsledek znovu (tlačítko Obnovit). */
    fun refresh() {
        runQuery(debounce = false)
    }

    private var resumed = false

    /** Návrat na obrazovku (z editoru): obnovit; první obnovení po otevření přeskočí. */
    fun onResume() {
        if (resumed) refresh() else resumed = true
    }

    private fun runQuery(debounce: Boolean) {
        val current = backend ?: return
        queryJob?.cancel()
        queryJob =
            viewModelScope.launch {
                if (debounce) delay(SEARCH_DEBOUNCE_MS)
                val day = today()
                state.update { it.copy(today = day) }
                val query = state.value.query
                if (query.isBlank()) {
                    state.update { it.copy(loading = false, result = TaskQueryResult(), error = null) }
                    return@launch
                }
                state.update { it.copy(loading = true) }
                try {
                    val result = current.runTaskQuery(query, null, day)
                    state.update { it.copy(loading = false, result = result, error = null) }
                } catch (error: SamarException) {
                    state.update { it.copy(loading = false, result = null, error = error.toUiMessage()) }
                }
            }
    }

    /** Přepne úkol v souboru (další stav podle nastavení vaultu) a obnoví výsledek. */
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
            // I po chybě `changed` se výsledek obnoví, aby ukazoval aktuální stav souboru.
            runQuery(debounce = false)
        }
    }

    /** Klepnutí na úkol: otevřít poznámku na jeho řádku. */
    fun open(task: Task) {
        eventChannel.trySend(TasksEvent.OpenNote(task.path, task.line))
    }

    fun messageShown() {
        state.update { it.copy(message = null) }
    }

    companion object {
        const val SEARCH_DEBOUNCE_MS = 300L
        private const val KEY_SEARCH = "tasks_search"
        private const val KEY_DRAFT = "tasks_custom_draft"

        /** Továrna se službami aplikace (vault z [SamarApplication.vaultManager]). */
        fun factory(app: SamarApplication): ViewModelProvider.Factory =
            viewModelFactory {
                initializer {
                    TasksViewModel(
                        savedState = createSavedStateHandle(),
                        backends = app.vaultManager.current.map { it?.let(::RepositoryTasksBackend) },
                        prefs = SharedTaskPrefs(app),
                    )
                }
            }
    }
}
