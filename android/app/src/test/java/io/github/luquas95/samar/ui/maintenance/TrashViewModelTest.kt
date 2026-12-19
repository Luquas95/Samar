package io.github.luquas95.samar.ui.maintenance

import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.OrphanHistory
import io.github.luquas95.samar.core.TrashItem
import io.github.luquas95.samar.ui.tasks.MainDispatcherRule
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class TrashViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val backend =
        FakeMaintenanceBackend().apply {
            trash += TrashItem("projekty/a.md", "2026-12-17T08:30:00Z")
            trash += TrashItem("stare", null, isDir = true)
            orphans += OrphanHistory("projekty/b.md", 3, "2026-12-16T10:00:00")
        }
    private val vault = MutableStateFlow<MaintenanceBackend?>(backend)
    private val modules = MutableStateFlow<Set<String>?>(null)

    private fun viewModel() = TrashViewModel(vault, modules)

    @Test
    fun bezVaultuCeka() =
        runTest(main.dispatcher) {
            vault.value = null
            val vm = viewModel()
            advanceUntilIdle()
            assertEquals(MaintenancePhase.WAITING_VAULT, vm.state.value.phase)
            assertTrue(backend.calls.isEmpty())
        }

    @Test
    fun nactePolozkyKoseIHistorie() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.state.value
            assertEquals(MaintenancePhase.READY, state.phase)
            assertEquals(2, state.trash.size)
            assertEquals(1, state.shownOrphans.size)
            assertFalse(state.isEmpty)
        }

    @Test
    fun vypnutyModulHistorieSkryjeHistoriiSmazanych() =
        runTest(main.dispatcher) {
            modules.value = setOf(ModuleIds.TASKS)
            val vm = viewModel()
            advanceUntilIdle()
            assertFalse(vm.state.value.historyOn)
            assertTrue(vm.state.value.shownOrphans.isEmpty())
            assertEquals(2, vm.state.value.trash.size)
            modules.value = setOf(ModuleIds.HISTORY)
            advanceUntilIdle()
            assertEquals(1, vm.state.value.shownOrphans.size)
        }

    @Test
    fun obnovaPodJinymNazvemOhlasiPuvodniCestu() =
        runTest(main.dispatcher) {
            backend.restoredAs["projekty/a.md"] = "projekty/a 1.md"
            val vm = viewModel()
            advanceUntilIdle()
            vm.restore(TrashItem("projekty/a.md"))
            advanceUntilIdle()
            assertEquals(TrashMessage.Restored("projekty/a 1.md", renamedFrom = "projekty/a.md"), vm.state.value.message)
        }

    @Test
    fun zpravaSeVezmeJenJednou() =
        runTest(main.dispatcher) {
            backend.restoredAs["projekty/a.md"] = "projekty/a 1.md"
            val vm = viewModel()
            advanceUntilIdle()
            vm.restore(TrashItem("projekty/a.md"))
            advanceUntilIdle()
            // Obrazovka zprávu převezme a ukáže ve vlastní korutině; stav se vyprázdní.
            assertEquals(TrashMessage.Restored("projekty/a 1.md", renamedFrom = "projekty/a.md"), vm.takeMessage())
            assertNull(vm.state.value.message)
            assertNull(vm.takeMessage())
        }

    @Test
    fun obnovaOhlasiCestuANacteZnovu() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.restore(TrashItem("projekty/a.md"))
            advanceUntilIdle()
            assertEquals(TrashMessage.Restored("projekty/a.md"), vm.state.value.message)
            assertEquals(1, vm.state.value.trash.size)
            assertFalse(vm.state.value.busy)
            vm.messageShown()
            assertNull(vm.state.value.message)
        }

    @Test
    fun trvaleSmazaniAzPoPotvrzeni() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.askPurge(TrashItem("projekty/a.md"))
            assertEquals(TrashConfirm.PurgeItem("projekty/a.md"), vm.state.value.confirm)
            assertFalse(backend.calls.any { it.startsWith("purge") })
            vm.confirm()
            advanceUntilIdle()
            assertTrue("purge:projekty/a.md" in backend.calls)
            assertNull(vm.state.value.confirm)
        }

    @Test
    fun zruseniPotvrzeniNicNesmaze() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.askEmpty()
            vm.dismissConfirm()
            vm.confirm()
            advanceUntilIdle()
            assertFalse(backend.calls.any { it.startsWith("purge") })
        }

    @Test
    fun vysypaniSmazeVseAZapomenutiHistorie() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.askForget(OrphanHistory("projekty/b.md", 3, "2026-12-16T10:00:00"))
            vm.confirm()
            advanceUntilIdle()
            assertTrue("forget:projekty/b.md" in backend.calls)
            vm.askEmpty()
            vm.confirm()
            advanceUntilIdle()
            assertTrue("purge:*" in backend.calls)
            assertTrue(vm.state.value.isEmpty)
        }

    @Test
    fun chybaAkceSeOhlasi() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            backend.failWith = ErrorCode.PERMISSION_DENIED
            vm.restoreOrphan(OrphanHistory("projekty/b.md", 3, "x"))
            advanceUntilIdle()
            assertEquals(TrashMessage.Failed("selhalo"), vm.state.value.message)
            assertFalse(vm.state.value.busy)
        }

    @Test
    fun chybaNacteniUkazeChybu() =
        runTest(main.dispatcher) {
            backend.failWith = ErrorCode.IO
            val vm = viewModel()
            advanceUntilIdle()
            assertEquals(MaintenancePhase.FAILED, vm.state.value.phase)
            assertEquals("selhalo", vm.state.value.loadError)
            backend.failWith = null
            vm.reload()
            advanceUntilIdle()
            assertEquals(MaintenancePhase.READY, vm.state.value.phase)
        }
}
