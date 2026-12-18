package io.github.luquas95.samar.ui.tasks

import androidx.lifecycle.SavedStateHandle
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.TaskGroup
import io.github.luquas95.samar.core.TaskQueryResult
import java.time.LocalDate
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class TasksViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val today = LocalDate.of(2026, 12, 17)
    private val backend = FakeTasksBackend()
    private val vault = MutableStateFlow<TasksBackend?>(backend)
    private val prefs = FakeTaskPrefs()

    private fun viewModel(savedState: SavedStateHandle = SavedStateHandle()) =
        TasksViewModel(savedState, vault, prefs, today = { today })

    @Test
    fun poOtevreniSpustiPohledDnes() =
        runTest(main.dispatcher) {
            backend.queryResult = { TaskQueryResult(groups = listOf(TaskGroup(tasks = listOf(task()))), total = 1) }
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.uiState.value
            assertEquals(1, backend.queries.size)
            assertEquals(TaskQueries.build(TaskPreset.TODAY, TaskGrouping.FILENAME, "", ""), backend.queries.single())
            assertEquals(1, state.result?.total)
            assertFalse(state.loading)
            assertNull(state.error)
        }

    @Test
    fun zmenaPohleduASeskupeniSeUlozi() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.selectPreset(TaskPreset.NO_DATE)
            vm.selectGrouping(TaskGrouping.PRIORITY)
            advanceUntilIdle()
            assertEquals(TaskPreset.NO_DATE, prefs.preset)
            assertEquals(TaskGrouping.PRIORITY, prefs.grouping)
            assertEquals(TaskQueries.build(TaskPreset.NO_DATE, TaskGrouping.PRIORITY, "", ""), backend.queries.last())
        }

    @Test
    fun hledaniCekaNaPauzuVPsani() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val before = backend.queries.size
            vm.setSearch("m")
            vm.setSearch("ml")
            vm.setSearch("mléko")
            advanceTimeBy(TasksViewModel.SEARCH_DEBOUNCE_MS / 2)
            assertEquals(before, backend.queries.size)
            advanceUntilIdle()
            assertEquals(before + 1, backend.queries.size)
            assertTrue(backend.queries.last().contains("description includes mléko"))
        }

    @Test
    fun hledaniPrezijeObnoveniStavu() =
        runTest(main.dispatcher) {
            val saved = SavedStateHandle()
            viewModel(saved).setSearch("#práce")
            val restored = viewModel(saved)
            assertEquals("#práce", restored.uiState.value.search)
        }

    @Test
    fun vlastniDotazSeSpustiAzTlacitkem() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            vm.selectPreset(TaskPreset.CUSTOM)
            advanceUntilIdle()
            val before = backend.queries.size
            vm.setCustomDraft("done\nsort by done")
            advanceUntilIdle()
            assertEquals(before, backend.queries.size)
            assertTrue(vm.uiState.value.customDirty)
            vm.applyCustomQuery()
            advanceUntilIdle()
            assertEquals("done\nsort by done\ngroup by filename", backend.queries.last())
            assertEquals("done\nsort by done", prefs.customQuery)
            assertFalse(vm.uiState.value.customDirty)
        }

    @Test
    fun chybaDotazuSeUkaze() =
        runTest(main.dispatcher) {
            backend.queryResult = { throw SamarException(ErrorCode.INDEX, "Index je poškozený.") }
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.uiState.value
            assertEquals(UiMessage("Index je poškozený.", ErrorCode.INDEX), state.error)
            assertNull(state.result)
            assertFalse(state.loading)
        }

    @Test
    fun zaskrtnutiPrepneUkolVSouboruAObnovi() =
        runTest(main.dispatcher) {
            val target = task(path = "Projekty/A.md", line = 7, title = "Zavolat")
            val vm = viewModel()
            advanceUntilIdle()
            val before = backend.queries.size
            vm.toggle(target)
            assertTrue(target.key in vm.uiState.value.toggling)
            advanceUntilIdle()
            assertEquals(listOf(Triple("Projekty/A.md", 7, "- [ ] Zavolat")), backend.toggles)
            assertEquals(before + 1, backend.queries.size)
            assertTrue(vm.uiState.value.toggling.isEmpty())
        }

    @Test
    fun zmenenySouborHlasiChybuAObnovi() =
        runTest(main.dispatcher) {
            backend.toggleError = SamarException(ErrorCode.CHANGED, "Řádek se změnil.")
            val vm = viewModel()
            advanceUntilIdle()
            val before = backend.queries.size
            vm.toggle(task())
            advanceUntilIdle()
            assertEquals(ErrorCode.CHANGED, vm.uiState.value.message?.code)
            assertEquals(before + 1, backend.queries.size)
            vm.messageShown()
            assertNull(vm.uiState.value.message)
        }

    @Test
    fun klepnutiNaUkolOtevrePoznamkuNaRadku() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            vm.open(task(path = "denik.md", line = 4))
            assertEquals(TasksEvent.OpenNote("denik.md", 4), vm.events.first())
        }

    @Test
    fun bezVaultuSeNicNespousti() =
        runTest(main.dispatcher) {
            vault.value = null
            val vm = viewModel()
            advanceUntilIdle()
            assertFalse(vm.uiState.value.hasVault)
            assertTrue(backend.queries.isEmpty())
            vault.value = backend
            advanceUntilIdle()
            assertTrue(vm.uiState.value.hasVault)
            assertNotNull(vm.uiState.value.result)
        }

    @Test
    fun prvniNavratNaObrazovkuNeobnovuje() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            val before = backend.queries.size
            vm.onResume()
            advanceUntilIdle()
            assertEquals(before, backend.queries.size)
            vm.onResume()
            advanceUntilIdle()
            assertEquals(before + 1, backend.queries.size)
        }
}
