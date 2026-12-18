package io.github.luquas95.samar.ui.maintenance

import io.github.luquas95.samar.core.DiffKind
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.NoteVersion
import io.github.luquas95.samar.ui.tasks.MainDispatcherRule
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class HistoryViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val backend =
        FakeMaintenanceBackend().apply {
            versions["2026-12-17T09:00:00"] = "# Nadpis\nstarý řádek\n"
            versions["2026-12-16T09:00:00"] = "# Nadpis\n"
            current = "# Nadpis\nnový řádek\n"
        }
    private val vault = MutableStateFlow<MaintenanceBackend?>(backend)

    private fun viewModel() = HistoryViewModel(vault, "projekty/a.md")

    @Test
    fun nacteSeznamVerzi() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            assertEquals(MaintenancePhase.READY, vm.state.value.phase)
            assertEquals(listOf("2026-12-17T09:00:00", "2026-12-16T09:00:00"), vm.state.value.versions.map { it.time })
            assertTrue("versions:projekty/a.md" in backend.calls)
        }

    @Test
    fun vyberVerzeNacteTextPoRadcich() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.select(vm.state.value.versions.first())
            assertNull(vm.state.value.detail?.lines)
            advanceUntilIdle()
            assertEquals(listOf("# Nadpis", "starý řádek"), vm.state.value.detail?.lines)
            vm.closeDetail()
            assertNull(vm.state.value.detail)
        }

    @Test
    fun rozdilProtiAktualnimu() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.select(vm.state.value.versions.first())
            advanceUntilIdle()
            vm.toggleDiff()
            advanceUntilIdle()
            val diff = checkNotNull(vm.state.value.detail?.diff)
            assertTrue(diff.any { it.kind == DiffKind.REMOVED && it.text == "starý řádek" })
            assertTrue(diff.any { it.kind == DiffKind.ADDED && it.text == "nový řádek" })
            // Druhé zapnutí rozdíl nepočítá znovu.
            vm.toggleDiff()
            vm.toggleDiff()
            advanceUntilIdle()
            assertEquals(1, backend.calls.count { it == "diff" })
        }

    @Test
    fun obnovaAzPoPotvrzeniPosleText() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.select(NoteVersion("2026-12-16T09:00:00"))
            advanceUntilIdle()
            vm.askRestore()
            assertTrue(vm.state.value.confirmRestore)
            vm.restore()
            assertFalse(vm.state.value.confirmRestore)
            assertEquals("# Nadpis\n", vm.restores.first().text)
        }

    @Test
    fun obnovaBezNactenehoTextuNejde() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.select(NoteVersion("neexistuje"))
            advanceUntilIdle()
            assertEquals("chybí", vm.state.value.detail?.error)
            vm.askRestore()
            assertFalse(vm.state.value.confirmRestore)
        }

    @Test
    fun chybaNacteniSeznamu() =
        runTest(main.dispatcher) {
            backend.failWith = ErrorCode.IO
            val vm = viewModel()
            advanceUntilIdle()
            assertEquals(MaintenancePhase.FAILED, vm.state.value.phase)
        }

    @Test
    fun zavreniVaultuVratiCekani() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vault.value = null
            advanceUntilIdle()
            assertEquals(MaintenancePhase.WAITING_VAULT, vm.state.value.phase)
            assertTrue(vm.state.value.versions.isEmpty())
        }

    @Test
    fun rozdeleniNaRadky() {
        assertEquals(emptyList<String>(), HistoryViewModel.splitLines(""))
        assertEquals(listOf("a", "b"), HistoryViewModel.splitLines("a\nb\n"))
        assertEquals(listOf("a", "", "b"), HistoryViewModel.splitLines("a\n\nb"))
    }
}
