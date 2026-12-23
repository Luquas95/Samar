package io.github.luquas95.samar.ui.home

import io.github.luquas95.samar.core.CodeBlock
import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardOp
import io.github.luquas95.samar.core.DashboardWidget
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.GraphNode
import io.github.luquas95.samar.core.LocalGraph
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.ModuleToggleResult
import io.github.luquas95.samar.core.NoteExcerpt
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.RecentNote
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.core.ToggleStatus
import io.github.luquas95.samar.core.WidgetKindInfo
import io.github.luquas95.samar.ui.tasks.MainDispatcherRule
import java.time.LocalDate
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Falešné jádro plochy: úpravy zaznamená a vrátí připravenou plochu. */
private class FakeHomeBackend(var board: Dashboard) : HomeBackend {
    val edits = mutableListOf<Pair<DashboardOp, Boolean>>()
    val appended = mutableListOf<Pair<String, String>>()
    val enabled = mutableListOf<String>()
    var reads = 0

    /** Odpověď na úpravu; výchozí = stejná plocha. */
    var onEdit: (DashboardOp, Boolean) -> Dashboard = { _, _ -> board }

    override suspend fun dashboard(): Dashboard {
        reads++
        return board
    }

    override suspend fun edit(op: DashboardOp, save: Boolean): Dashboard {
        edits += op to save
        val next = onEdit(op, save)
        if (save) board = next
        return next
    }

    override suspend fun recentNotes(limit: Int): List<RecentNote> = listOf(RecentNote("Projekty/Úvod.md", "Úvod", "Projekty"))

    override suspend fun runTaskQuery(source: String, notePath: String?, today: LocalDate): TaskQueryResult = TaskQueryResult(total = 3)

    override suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate) = Unit

    override suspend fun periodicNote(period: Period, date: LocalDate): PeriodicNote = PeriodicNote("Deník/2026-12-21.md", exists = false)

    override suspend fun noteExcerpt(note: String, heading: String?): NoteExcerpt? =
        if (note == "Chybí.md") null else NoteExcerpt(note, "Úvod")

    override suspend fun noteBlock(note: String, index: Int): CodeBlock? {
        if (note == "Smazaná.md") throw SamarException(ErrorCode.NOT_FOUND, "Poznámka není")
        return CodeBlock(note, "mermaid", "graph TD; A-->B")
    }

    override suspend fun search(query: String, limit: Int): List<SearchHit> = listOf(SearchHit("a.md", "a", ""))

    override suspend fun appendToNote(path: String, text: String): String {
        appended += path to text
        return path
    }

    /** Dotazy na graf (střed, hloubka) a naposledy otevřená poznámka. */
    val graphs = mutableListOf<Pair<String, Int>>()
    var lastOpened: String? = "Smazaná.md"

    override suspend fun localGraph(center: String, depth: Int): LocalGraph {
        graphs += center to depth
        if (center == "Smazaná.md") return LocalGraph(center = center, title = "Smazaná", found = false)
        val path = center.ifEmpty { "Projekty/Úvod.md" }
        return LocalGraph(
            center = path,
            title = path.substringAfterLast('/').removeSuffix(".md"),
            found = true,
            depth = depth,
            nodes = listOf(GraphNode(path, "Úvod", center = true), GraphNode("a.md", "a", x = 1f, distance = 1)),
            edges = listOf(listOf(0, 1)),
            total = 2,
        )
    }

    override suspend fun lastOpenedNote(): String? = lastOpened

    override suspend fun modules(): List<ModuleInfo> = listOf(ModuleInfo("graph", "Graf", enabled = false))

    override suspend fun setModule(id: String, enabled: Boolean): ModuleToggleResult {
        this.enabled += id
        return ModuleToggleResult(ToggleStatus.DONE, listOf(id))
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class HomeViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val today = LocalDate.of(2026, 12, 21)

    private fun widget(index: Int, kind: String, y: Int, options: Map<String, String> = emptyMap(), enabled: Boolean = true) =
        DashboardWidget(
            index = index,
            kind = kind,
            known = kind != "z-budoucnosti",
            title = kind,
            module = if (kind == "graph") "graph" else null,
            enabled = enabled,
            x = 0,
            y = y,
            w = 6,
            h = 2,
            options = buildJsonObject { options.forEach { (key, value) -> put(key, value) } },
            notePath = options["note"]?.let { if (it.endsWith(".md")) it else "$it.md" },
            before = index,
        )

    private val board =
        Dashboard(
            name = "home",
            rows = 16,
            order = (0..7).toList(),
            widgets =
                listOf(
                    widget(0, "recent", 0),
                    widget(1, "tasks", 2),
                    widget(2, "quick-note", 4),
                    widget(3, "graph", 6, enabled = false),
                    widget(4, "z-budoucnosti", 8),
                    widget(5, "note", 10, mapOf("note" to "Chybí")),
                    widget(6, "block", 12, mapOf("note" to "Smazaná")),
                    widget(7, "graph", 14),
                ),
            kinds = listOf(WidgetKindInfo("tasks", "Úkoly"), WidgetKindInfo("daily-note", "Denní poznámka")),
            todayQuery = "not done",
        )

    private val backend = FakeHomeBackend(board)
    private val vault = MutableStateFlow<HomeBackend?>(backend)
    private val modules = MutableStateFlow<Set<String>?>(setOf("tasks"))
    private var modulesRefreshed = 0

    private fun viewModel() = HomeViewModel(vault, modules, onModulesChanged = { modulesRefreshed++ }, today = { today })

    @Test
    fun boardAndWidgetDataLoadForEveryKind() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.uiState.value
            assertFalse(state.loading)
            assertEquals(board, state.board)
            assertEquals(3, state.tasksToday)
            val content = state.content
            assertTrue(content[0] is WidgetContent.Recent)
            assertEquals(3, (content[1] as WidgetContent.Tasks).result.total)
            assertEquals(WidgetContent.Quick("Deník/2026-12-21.md"), content[2])
            assertEquals(WidgetContent.ModuleOff("graph", "Graf"), content[3])
            assertEquals(WidgetContent.Unknown, content[4])
            assertEquals(WidgetContent.Note("Chybí.md", null), content[5])
            assertTrue((content[6] as WidgetContent.Block).missingNote)
            // Graf bez výběru: naposledy otevřená poznámka je smazaná, takže naposledy upravená (jádro).
            val graph = (content[7] as WidgetContent.Graph).graph
            assertEquals("Projekty/Úvod.md", graph.center)
            assertEquals(listOf("Smazaná.md" to 1, "" to 1), backend.graphs)
            // Graf vypnutého modulu se nepočítá (dlaždice nabídne zapnutí).
            assertEquals(2, backend.graphs.size)
        }

    @Test
    fun graphUsesTheChosenNoteOrTheLastOpenedOne() =
        runTest(main.dispatcher) {
            backend.lastOpened = "Deník/Včera.md"
            backend.board =
                board.copy(
                    order = listOf(0, 1),
                    widgets = listOf(widget(0, "graph", 0, mapOf("note" to "Projekty/Web")).copy(options = buildJsonObject { put("note", "Projekty/Web"); put("depth", 7) }), widget(1, "graph", 2)),
                )
            val vm = viewModel()
            advanceUntilIdle()
            assertEquals(listOf("Projekty/Web.md" to 3, "Deník/Včera.md" to 1), backend.graphs)
            val content = vm.uiState.value.content
            assertEquals("Projekty/Web.md", (content[0] as WidgetContent.Graph).graph.center)
            assertEquals("Deník/Včera.md", (content[1] as WidgetContent.Graph).graph.center)
        }

    @Test
    fun withoutVaultTheBoardIsEmpty() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vault.value = null
            advanceUntilIdle()
            assertFalse(vm.uiState.value.hasVault)
            assertNull(vm.uiState.value.board)
        }

    @Test
    fun editModeOpensAndClosesWithItsPanels() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.setEditing(true)
            vm.openCatalog()
            vm.setCatalogQuery("úkol")
            assertTrue(vm.uiState.value.editing)
            assertTrue(vm.uiState.value.catalogOpen)
            vm.setEditing(false)
            val state = vm.uiState.value
            assertFalse(state.editing)
            assertFalse(state.catalogOpen)
            assertEquals("", state.catalogQuery)
            assertTrue(backend.edits.isEmpty())
        }

    @Test
    fun addingANoteWidgetOpensItsSettings() =
        runTest(main.dispatcher) {
            val added = board.copy(widgets = board.widgets + widget(8, "note", 16).copy(before = null), added = 8)
            backend.onEdit = { _, _ -> added }
            val vm = viewModel()
            advanceUntilIdle()
            vm.setEditing(true)
            vm.openCatalog()
            vm.add("note")
            advanceUntilIdle()
            assertEquals(listOf(DashboardOp.Add("note") to true), backend.edits)
            assertEquals(8, vm.uiState.value.settingsFor)
            assertFalse(vm.uiState.value.catalogOpen)
        }

    @Test
    fun fullBoardRefusesToAddWithoutCallingTheCore() =
        runTest(main.dispatcher) {
            backend.board = board.copy(full = true)
            val vm = viewModel()
            advanceUntilIdle()
            vm.add("tasks")
            advanceUntilIdle()
            assertTrue(backend.edits.isEmpty())
            assertEquals(HomeNotice.Full(200), vm.uiState.value.notice)
        }

    @Test
    fun upAndDownReorderAndCarryTheTileState() =
        runTest(main.dispatcher) {
            // Jádro po uložení vrátí plochu v pořadí čtení: rychlý zápis je teď druhý.
            backend.onEdit = { _, _ ->
                board.copy(
                    widgets =
                        listOf(
                            board.widgets[0].copy(before = 0),
                            board.widgets[2].copy(index = 1, y = 2, before = 2),
                            board.widgets[1].copy(index = 2, y = 4, before = 1),
                        ) + board.widgets.drop(3),
                )
            }
            val vm = viewModel()
            advanceUntilIdle()
            vm.setDraft(2, "mléko")
            val readsBefore = backend.reads
            vm.moveBy(board.widgets[2], -1)
            advanceUntilIdle()
            assertEquals(listOf(DashboardOp.Reorder(2, "quick-note", 1) to true), backend.edits)
            val state = vm.uiState.value
            assertEquals(mapOf(1 to "mléko"), state.drafts)
            assertEquals(WidgetContent.Quick("Deník/2026-12-21.md"), state.content[1])
            assertTrue(state.content[2] is WidgetContent.Tasks)
            assertEquals(readsBefore, backend.reads)
            // Na kraji se nic neposílá.
            vm.moveBy(state.board!!.widgets[0], -1)
            advanceUntilIdle()
            assertEquals(1, backend.edits.size)
        }

    @Test
    fun draggingPreviewsWithoutSavingAndSavesOnRelease() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.setEditing(true)
            val tasks = board.widgets[1]
            vm.dragStart(tasks, Grab.MOVE)
            vm.dragTo(1, 0)
            advanceUntilIdle()
            vm.dragTo(1, 0)
            vm.dragTo(2, 1)
            advanceUntilIdle()
            assertTrue(backend.edits.all { !it.second })
            assertEquals(DashboardOp.Place(1, "tasks", 2, 3, 6, 2), backend.edits.last().first)
            assertTrue(vm.uiState.value.preview != null)
            vm.dragEnd()
            advanceUntilIdle()
            assertEquals(DashboardOp.Place(1, "tasks", 2, 3, 6, 2) to true, backend.edits.last())
            assertNull(vm.uiState.value.drag)
            assertNull(vm.uiState.value.preview)
        }

    @Test
    fun releasingWithoutMovingSavesNothing() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.dragStart(board.widgets[0], Grab.RESIZE)
            vm.dragTo(0, 0)
            vm.dragEnd()
            advanceUntilIdle()
            assertTrue(backend.edits.isEmpty())
            assertNull(vm.uiState.value.preview)
        }

    @Test
    fun changedFileIsReadAgain() =
        runTest(main.dispatcher) {
            backend.onEdit = { _, _ -> throw SamarException(ErrorCode.CHANGED, "Plocha se mezitím změnila") }
            val vm = viewModel()
            advanceUntilIdle()
            val reads = backend.reads
            vm.remove(board.widgets[0])
            advanceUntilIdle()
            assertEquals(reads + 1, backend.reads)
            assertTrue(vm.uiState.value.notice is HomeNotice.Error)
        }

    @Test
    fun optionsAreSavedOnlyWhenTheyChange() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val note = board.widgets[5]
            vm.setOption(note, "note", "Chybí")
            vm.setOption(note, "heading", "")
            advanceUntilIdle()
            assertTrue(backend.edits.isEmpty())
            vm.setOption(note, "heading", "Cíle")
            advanceUntilIdle()
            assertEquals(listOf(DashboardOp.Set(5, "note", "heading", "Cíle") to true), backend.edits)
        }

    @Test
    fun quickNoteIsAppendedToTheDailyNote() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val quick = board.widgets[2]
            vm.saveQuick(quick)
            advanceUntilIdle()
            assertTrue(backend.appended.isEmpty())
            vm.setDraft(2, "Zavolat")
            vm.saveQuick(quick)
            advanceUntilIdle()
            assertEquals(listOf("Deník/2026-12-21.md" to "Zavolat"), backend.appended)
            assertNull(vm.uiState.value.drafts[2])
            assertEquals(HomeNotice.Written("Deník/2026-12-21.md"), vm.uiState.value.notice)
        }

    @Test
    fun enablingAModuleRefreshesModulesAndTheBoard() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val reads = backend.reads
            vm.enableModule("graph")
            advanceUntilIdle()
            assertEquals(listOf("graph"), backend.enabled)
            assertEquals(1, modulesRefreshed)
            assertTrue(backend.reads > reads)
        }

    @Test
    fun resumeReadsTheBoardAgainExceptTheFirstTime() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val reads = backend.reads
            vm.onResume()
            advanceUntilIdle()
            assertEquals(reads, backend.reads)
            vm.onResume()
            advanceUntilIdle()
            assertEquals(reads + 1, backend.reads)
        }
}
