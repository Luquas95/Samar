package io.github.luquas95.samar.ui.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.CodeBlock
import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardOp
import io.github.luquas95.samar.core.DashboardWidget
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.LocalGraph
import io.github.luquas95.samar.core.NoteExcerpt
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.RecentNote
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.ui.common.PrefsLastNoteStore
import io.github.luquas95.samar.ui.tasks.UiMessage
import io.github.luquas95.samar.ui.tasks.toUiMessage
import java.time.LocalDate
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Obsah dlaždice widgetu (data z jádra pro jeden widget plochy). */
sealed interface WidgetContent {
    data object Loading : WidgetContent

    /** Widget vypnutého modulu: obsah se nevykresluje, dlaždice nabídne „Zapnout modul“. */
    data class ModuleOff(val module: String, val name: String) : WidgetContent

    /** Druh z jiné verze Samaru: v souboru zůstane beze změny. */
    data object Unknown : WidgetContent

    /** Graf: okolí poznámky s rozmístěním z jádra (prázdné stavy podle [LocalGraph]). */
    data class Graph(val graph: LocalGraph) : WidgetContent

    data class Recent(val notes: List<RecentNote>, val count: Int) : WidgetContent

    data class Tasks(val result: TaskQueryResult) : WidgetContent

    /** Dnešní denní poznámka: cesta, zda existuje, úryvek. */
    data class Daily(val path: String, val exists: Boolean, val excerpt: NoteExcerpt?) : WidgetContent

    /** Poznámka nebo oddíl; [path] `null` = poznámka není vybraná, [excerpt] `null` = neexistuje. */
    data class Note(val path: String?, val excerpt: NoteExcerpt?) : WidgetContent

    /** Blok z poznámky; [tasks] = výsledek bloku `tasks`. */
    data class Block(
        val path: String?,
        val number: Int,
        val block: CodeBlock?,
        val tasks: TaskQueryResult? = null,
        val missingNote: Boolean = false,
    ) : WidgetContent

    /** Hledání: prázdný [query] = pole hledání, jinak výsledky uloženého dotazu. */
    data class Search(val query: String, val hits: List<SearchHit>) : WidgetContent

    /** Rychlý zápis; [target] `null` = nemá kam psát (vypnuté denní poznámky, bez poznámky). */
    data class Quick(val target: String?) : WidgetContent

    /** Kalendář (data dává sdílený ViewModel kalendáře). */
    data object Calendar : WidgetContent

    data class Failed(val message: UiMessage) : WidgetContent
}

/** Hlášení pro snackbar. */
sealed interface HomeNotice {
    data class Error(val message: UiMessage) : HomeNotice

    /** Poškozený soubor plochy je odložený jako [path]. */
    data class BackedUp(val path: String) : HomeNotice

    /** Rychlý zápis se uložil do [path]. */
    data class Written(val path: String) : HomeNotice

    /** Plocha je plná. */
    data class Full(val max: Int) : HomeNotice
}

/** Jednorázové události pro navigaci. */
sealed interface HomeEvent {
    data class OpenNote(val path: String, val line: Int? = null) : HomeEvent

    /** Hledání; [query] = rovnou hledat (`null` = prázdné pole). */
    data class OpenSearch(val query: String? = null) : HomeEvent

    data object OpenTasks : HomeEvent
}

/** Probíhající tažení dlaždice (náhled bez uložení). */
data class HomeDrag(val index: Int, val grab: Grab, val cells: Cells)

/** Stav plochy Domů. */
data class HomeUiState(
    val hasVault: Boolean = true,
    val loading: Boolean = true,
    /** Plocha ze souboru (nebo výchozí). */
    val board: Dashboard? = null,
    /** Náhled během tažení (ostatní dlaždice uhnou), `null` mimo tažení. */
    val preview: Dashboard? = null,
    val drag: HomeDrag? = null,
    val editing: Boolean = false,
    val content: Map<Int, WidgetContent> = emptyMap(),
    /** Souhrn pod datem: úkoly na dnešek (`null` = modul vypnutý) a poznámky upravené včera. */
    val tasksToday: Int? = null,
    val editedYesterday: Int = 0,
    /** Rozepsané rychlé zápisy podle pořadí widgetu. */
    val drafts: Map<Int, String> = emptyMap(),
    val catalogOpen: Boolean = false,
    val catalogQuery: String = "",
    /** Widget s otevřeným nastavením. */
    val settingsFor: Int? = null,
    val confirmReset: Boolean = false,
    val notice: HomeNotice? = null,
    /** Úprava se právě zapisuje. */
    val busy: Boolean = false,
    val today: LocalDate = LocalDate.now(),
) {
    /** Plocha, jak se má ukázat: během tažení náhled. */
    val shown: Dashboard? get() = preview ?: board
}

/**
 * ViewModel plochy Domů (ADR 0058): rozložení čte a mění jádro (`dashboardRead`,
 * `dashboardEdit`), tady je režim úprav, tažení, data widgetů a hlášení. Data se načítají při
 * otevření plochy, po návratu na ni ([onResume]) a po změně rozložení nebo modulů; jen pro widgety
 * zobrazené plochy.
 */
class HomeViewModel(
    backends: Flow<HomeBackend?>,
    modules: Flow<Set<String>?>,
    private val onModulesChanged: suspend () -> Unit = {},
    private val today: () -> LocalDate = LocalDate::now,
) : ViewModel() {
    private val state = MutableStateFlow(HomeUiState(today = today()))
    val uiState: StateFlow<HomeUiState> = state.asStateFlow()

    private val eventChannel = Channel<HomeEvent>(Channel.BUFFERED)
    val events: Flow<HomeEvent> = eventChannel.receiveAsFlow()

    private var backend: HomeBackend? = null
    private var loadJob: Job? = null
    private var previewJob: Job? = null
    private val edits = Mutex()
    private var resumed = false

    init {
        viewModelScope.launch {
            backends.distinctUntilChanged().combine(modules.distinctUntilChanged()) { next, _ -> next }
                .collectLatest { next ->
                    backend = next
                    if (next == null) {
                        loadJob?.cancel()
                        state.update { HomeUiState(hasVault = false, loading = false, today = today()) }
                    } else {
                        state.update { it.copy(hasVault = true) }
                        reload()
                    }
                }
        }
    }

    /** Návrat na plochu (z editoru, z jiné aplikace): soubor plochy a data znovu. */
    fun onResume() {
        if (resumed) reload() else resumed = true
    }

    /** Přečte plochu znovu (ruční úprava souboru, synchronizace) a načte data widgetů. */
    fun reload() {
        val current = backend ?: return
        if (state.value.drag != null) return
        loadJob?.cancel()
        loadJob =
            viewModelScope.launch {
                state.update { it.copy(loading = true, today = today()) }
                try {
                    val board = current.dashboard()
                    state.update { it.copy(board = board, loading = false) }
                    loadContent(current, board)
                } catch (error: SamarException) {
                    state.update { it.copy(loading = false, notice = HomeNotice.Error(error.toUiMessage())) }
                }
            }
    }

    // --- Data widgetů ----------------------------------------------------------------------

    private suspend fun loadContent(current: HomeBackend, board: Dashboard) {
        val day = today()
        val moduleNames =
            if (board.widgets.any { !it.enabled }) {
                attempt { current.modules().associate { it.id to it.name } } ?: emptyMap()
            } else {
                emptyMap()
            }
        val recent = attempt { current.recentNotes(HomeDates.recentLimit(board)) } ?: emptyList()
        val tasksOn = board.kinds.firstOrNull { it.id == WidgetKinds.TASKS }?.enabled ?: true
        val tasksToday =
            if (tasksOn && board.todayQuery.isNotEmpty()) {
                attempt { current.runTaskQuery(board.todayQuery, null, day).total }
            } else {
                null
            }
        val dailyOn = board.kinds.firstOrNull { it.id == WidgetKinds.DAILY_NOTE }?.enabled ?: true
        val daily =
            if (dailyOn) attempt { current.periodicNote(Period.DAY, day) } else null
        state.update {
            it.copy(
                tasksToday = tasksToday,
                editedYesterday = HomeDates.editedYesterday(recent, day),
                // Načtená data zůstanou vidět, dokud nepřijdou nová (žádné probliknutí).
                content = board.widgets.associate { widget -> widget.index to (it.content[widget.index] ?: WidgetContent.Loading) },
                today = day,
            )
        }
        for (widget in board.widgets) {
            val content = load(current, widget, recent, daily?.path, daily?.exists ?: false, moduleNames, day)
            state.update { it.copy(content = it.content + (widget.index to content)) }
        }
    }

    /** Výsledek volání jádra, nebo `null` při jeho chybě (zrušení korutiny projde dál). */
    private suspend fun <T> attempt(block: suspend () -> T): T? =
        try {
            block()
        } catch (error: SamarException) {
            null
        }

    private suspend fun load(
        current: HomeBackend,
        widget: DashboardWidget,
        recent: List<RecentNote>,
        dailyPath: String?,
        dailyExists: Boolean,
        moduleNames: Map<String, String>,
        day: LocalDate,
    ): WidgetContent {
        if (!widget.known) return WidgetContent.Unknown
        val module = widget.module
        if (module != null && !widget.enabled) return WidgetContent.ModuleOff(module, moduleNames[module] ?: module)
        return try {
            when (widget.kind) {
                WidgetKinds.RECENT -> WidgetContent.Recent(recent, (widget.int("count") ?: 8L).toInt().coerceIn(1, RECENT_MAX))
                WidgetKinds.TASKS -> WidgetContent.Tasks(current.runTaskQuery(widget.taskQuery.orEmpty(), null, day))
                WidgetKinds.DAILY_NOTE -> {
                    val path = dailyPath ?: return WidgetContent.Daily("", false, null)
                    val excerpt = if (dailyExists) current.noteExcerpt(path, null) else null
                    WidgetContent.Daily(path, dailyExists && excerpt != null, excerpt)
                }
                WidgetKinds.NOTE -> {
                    val path = widget.notePath ?: return WidgetContent.Note(null, null)
                    WidgetContent.Note(path, current.noteExcerpt(path, widget.text("heading").ifBlank { null }))
                }
                WidgetKinds.BLOCK -> loadBlock(current, widget, day)
                WidgetKinds.SEARCH -> {
                    val query = widget.text("query").trim()
                    WidgetContent.Search(query, if (query.isEmpty()) emptyList() else current.search(query, SEARCH_LIMIT))
                }
                WidgetKinds.QUICK_NOTE -> WidgetContent.Quick(quickTarget(widget, dailyPath))
                WidgetKinds.CALENDAR -> WidgetContent.Calendar
                WidgetKinds.GRAPH -> WidgetContent.Graph(loadGraph(current, widget))
                else -> WidgetContent.Unknown
            }
        } catch (error: SamarException) {
            WidgetContent.Failed(error.toUiMessage())
        }
    }

    private suspend fun loadBlock(current: HomeBackend, widget: DashboardWidget, day: LocalDate): WidgetContent {
        val number = (widget.int("index") ?: 1L).toInt().coerceAtLeast(1)
        val path = widget.notePath ?: return WidgetContent.Block(null, number, null)
        return try {
            val block = current.noteBlock(path, number)
            val tasks = if (block?.language == "tasks") current.runTaskQuery(block.source, path, day) else null
            WidgetContent.Block(path, number, block, tasks)
        } catch (error: SamarException) {
            if (error.code == ErrorCode.NOT_FOUND) WidgetContent.Block(path, number, null, missingNote = true) else throw error
        }
    }

    /**
     * Okolí poznámky pro widget Graf: střed = volba `note`, bez ní naposledy otevřená poznámka
     * (jako na počítači); když žádná není nebo už neexistuje, naposledy upravená (jádro).
     */
    private suspend fun loadGraph(current: HomeBackend, widget: DashboardWidget): LocalGraph {
        val depth = (widget.int("depth") ?: 1L).toInt().coerceIn(1, 3)
        widget.notePath?.let { return current.localGraph(it, depth) }
        val last = current.lastOpenedNote()
        if (last != null) {
            val graph = current.localGraph(last, depth)
            if (graph.found) return graph
        }
        return current.localGraph("", depth)
    }

    /** Kam píše rychlý zápis: zvolená poznámka, jinak dnešní denní (jako na počítači). */
    private fun quickTarget(widget: DashboardWidget, dailyPath: String?): String? {
        val note = widget.notePath
        if (widget.text("target") == "note" && note != null) return note
        return dailyPath
    }

    // --- Režim úprav -----------------------------------------------------------------------

    fun setEditing(on: Boolean) {
        state.update {
            it.copy(editing = on, drag = null, preview = null, catalogOpen = false, catalogQuery = "", settingsFor = null)
        }
    }

    fun openCatalog() = state.update { it.copy(catalogOpen = true, catalogQuery = "") }

    fun closeCatalog() = state.update { it.copy(catalogOpen = false) }

    fun setCatalogQuery(query: String) = state.update { it.copy(catalogQuery = query) }

    fun openSettings(index: Int) = state.update { it.copy(settingsFor = index) }

    fun closeSettings() = state.update { it.copy(settingsFor = null) }

    fun askReset() = state.update { it.copy(confirmReset = true) }

    fun cancelReset() = state.update { it.copy(confirmReset = false) }

    fun reset() {
        state.update { it.copy(confirmReset = false, settingsFor = null) }
        edit(DashboardOp.Reset)
    }

    fun add(kind: String) {
        val board = state.value.board ?: return
        if (board.full) {
            state.update { it.copy(notice = HomeNotice.Full(board.maxWidgets)) }
            return
        }
        state.update { it.copy(catalogOpen = false) }
        edit(DashboardOp.Add(kind)) { result ->
            val added = result.added
            if (added != null && kind in WidgetKinds.NEEDS_NOTE) state.update { it.copy(settingsFor = added) }
        }
    }

    fun remove(widget: DashboardWidget) {
        state.update { it.copy(settingsFor = null) }
        edit(DashboardOp.Remove(widget.index, widget.kind), reloadContent = false)
    }

    /** „Posunout výš“ (−1) a „Posunout níž“ (+1) v pořadí čtení. */
    fun moveBy(widget: DashboardWidget, delta: Int) {
        val board = state.value.board ?: return
        val target = HomeEdits.step(board, widget.index, delta) ?: return
        edit(DashboardOp.Reorder(widget.index, widget.kind, target), reloadContent = false)
    }

    /** Přesun tažením pod sebou (telefon) na pozici [position]. */
    fun reorderTo(widget: DashboardWidget, position: Int) {
        val board = state.value.board ?: return
        if (HomeEdits.position(board, widget.index) == position) return
        edit(DashboardOp.Reorder(widget.index, widget.kind, position), reloadContent = false)
    }

    /** Změna velikosti tlačítky (tablet). */
    fun resizeBy(widget: DashboardWidget, dw: Int, dh: Int) {
        edit(HomeEdits.place(widget, HomeEdits.resized(widget, dw, dh)), reloadContent = false)
    }

    /** Začátek tažení dlaždice v mřížce. */
    fun dragStart(widget: DashboardWidget, grab: Grab) {
        state.update {
            it.copy(drag = HomeDrag(widget.index, grab, Cells(widget.x, widget.y, widget.w, widget.h)), preview = it.board)
        }
    }

    /** Posun prstu o [dx], [dy] buněk od začátku tažení: náhled z jádra (bez uložení). */
    fun dragTo(dx: Int, dy: Int) {
        val current = backend ?: return
        val drag = state.value.drag ?: return
        val widget = state.value.board?.widgets?.getOrNull(drag.index) ?: return
        val cells = HomeEdits.dragged(widget, drag.grab, dx, dy)
        if (cells == drag.cells) return
        state.update { it.copy(drag = drag.copy(cells = cells)) }
        previewJob?.cancel()
        previewJob =
            viewModelScope.launch {
                try {
                    val preview = current.edit(HomeEdits.place(widget, cells), save = false)
                    if (state.value.drag?.index == drag.index) state.update { it.copy(preview = preview) }
                } catch (error: SamarException) {
                    // Náhled se jen nepřekreslí; chybu ohlásí až uložení po puštění.
                }
            }
    }

    /** Puštění prstu: uloží poslední polohu (když se změnila). */
    fun dragEnd() {
        val drag = state.value.drag ?: return
        val widget = state.value.board?.widgets?.getOrNull(drag.index)
        previewJob?.cancel()
        state.update { it.copy(drag = null) }
        if (widget == null || drag.cells == Cells(widget.x, widget.y, widget.w, widget.h)) {
            state.update { it.copy(preview = null) }
            return
        }
        edit(HomeEdits.place(widget, drag.cells), reloadContent = false)
    }

    fun dragCancel() {
        previewJob?.cancel()
        state.update { it.copy(drag = null, preview = null) }
    }

    /** Změna volby widgetu (prázdný text volbu odebere). */
    fun setOption(widget: DashboardWidget, key: String, value: String) {
        val currentValue = widget.int(key)?.toString() ?: widget.text(key)
        if (currentValue == value) return
        edit(DashboardOp.Set(widget.index, widget.kind, key, value))
    }

    /** Zapne modul widgetu (jako „Zapnout modul“ na počítači). */
    fun enableModule(id: String) {
        val current = backend ?: return
        viewModelScope.launch {
            try {
                current.setModule(id, true)
                onModulesChanged()
                reload()
            } catch (error: SamarException) {
                state.update { it.copy(notice = HomeNotice.Error(error.toUiMessage())) }
            }
        }
    }

    /**
     * Provede úpravu v jádru a uloží ji. Úpravy jdou po jedné; [reloadContent] = po úpravě
     * načíst data widgetů znovu (pořadí widgetů v souboru se změnilo nebo volba).
     */
    private fun edit(op: DashboardOp, reloadContent: Boolean = true, after: (Dashboard) -> Unit = {}) {
        val current = backend ?: return
        viewModelScope.launch {
            edits.withLock {
                state.update { it.copy(busy = true) }
                try {
                    val result = current.edit(op, save = true)
                    state.update {
                        it.copy(
                            board = result,
                            preview = null,
                            busy = false,
                            // Pořadí widgetů se po uložení mění: stav dlaždic jde za widgetem.
                            content = HomeEdits.carried(result, it.content),
                            drafts = HomeEdits.carried(result, it.drafts),
                            settingsFor = it.settingsFor?.let { old -> HomeEdits.moved(result, old) },
                            notice = result.backup?.let(HomeNotice::BackedUp) ?: it.notice,
                        )
                    }
                    after(result)
                    if (reloadContent) {
                        loadJob?.cancel()
                        loadJob = viewModelScope.launch { loadContent(current, result) }
                    }
                } catch (error: SamarException) {
                    state.update { it.copy(busy = false, preview = null, notice = HomeNotice.Error(error.toUiMessage())) }
                    // Soubor se mezitím změnil: ukázat, jak je teď.
                    if (error.code == ErrorCode.CHANGED) reload()
                }
            }
        }
    }

    // --- Akce widgetů ----------------------------------------------------------------------

    fun openNote(path: String, line: Int? = null) {
        viewModelScope.launch { eventChannel.send(HomeEvent.OpenNote(path, line)) }
    }

    fun openSearch(query: String? = null) {
        viewModelScope.launch { eventChannel.send(HomeEvent.OpenSearch(query)) }
    }

    fun openTasks() {
        viewModelScope.launch { eventChannel.send(HomeEvent.OpenTasks) }
    }

    fun toggleTask(task: Task) {
        val current = backend ?: return
        viewModelScope.launch {
            try {
                current.toggleTaskInFile(task.path, task.line, task.text, today())
            } catch (error: SamarException) {
                state.update { it.copy(notice = HomeNotice.Error(error.toUiMessage())) }
            }
            state.value.board?.let { board -> loadContent(current, board) }
        }
    }

    fun setDraft(index: Int, text: String) = state.update { it.copy(drafts = it.drafts + (index to text)) }

    /** Připíše rychlý zápis widgetu [widget] do jeho cílové poznámky. */
    fun saveQuick(widget: DashboardWidget) {
        val current = backend ?: return
        val text = state.value.drafts[widget.index].orEmpty()
        if (text.isBlank()) return
        val target = (state.value.content[widget.index] as? WidgetContent.Quick)?.target
        if (target == null) {
            state.update { it.copy(notice = HomeNotice.Error(UiMessage(QUICK_NO_TARGET, ErrorCode.INVALID_ARGUMENT))) }
            return
        }
        viewModelScope.launch {
            try {
                val path = current.appendToNote(target, text)
                state.update { it.copy(drafts = it.drafts - widget.index, notice = HomeNotice.Written(path)) }
                state.value.board?.let { board -> loadContent(current, board) }
            } catch (error: SamarException) {
                state.update { it.copy(notice = HomeNotice.Error(error.toUiMessage())) }
            }
        }
    }

    fun noticeShown() = state.update { it.copy(notice = null) }

    companion object {
        /** Nejvíc výsledků uloženého dotazu ve widgetu Hledání (jako na počítači). */
        const val SEARCH_LIMIT = 8

        /** Nejvíc nedávných poznámek ve widgetu (jako na počítači). */
        const val RECENT_MAX = 30

        /** Značka hlášení „rychlý zápis nemá kam psát“ (text dá obrazovka). */
        const val QUICK_NO_TARGET = "quick-no-target"

        fun factory(app: SamarApplication): ViewModelProvider.Factory =
            viewModelFactory {
                initializer {
                    val lastNotes = PrefsLastNoteStore(app)
                    HomeViewModel(
                        backends = app.vaultManager.current.map { it?.let { repository -> RepositoryHomeBackend(repository, lastNotes) } },
                        modules = app.vaultManager.modules,
                        onModulesChanged = { app.vaultManager.refreshModules() },
                    )
                }
            }
    }
}
