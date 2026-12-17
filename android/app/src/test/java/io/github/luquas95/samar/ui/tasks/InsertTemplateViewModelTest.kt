package io.github.luquas95.samar.ui.tasks

import androidx.lifecycle.SavedStateHandle
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.QuestionType
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.TemplateQuestion
import java.time.LocalDateTime
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class InsertTemplateViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val backend = FakeTasksBackend()
    private val vault = MutableStateFlow<TasksBackend?>(backend)

    private fun viewModel(savedState: SavedStateHandle = SavedStateHandle()) =
        InsertTemplateViewModel(savedState, "Projekty/A.md", vault, now = { LocalDateTime.of(2026, 12, 17, 9, 0) })

    @Test
    fun seznamSablonAFiltr() =
        runTest(main.dispatcher) {
            backend.templates = listOf("Den", "Projekt", "Schůzka")
            val vm = viewModel()
            advanceUntilIdle()
            assertEquals(listOf("Den", "Projekt", "Schůzka"), vm.uiState.value.visibleTemplates)
            vm.setFilter("PRO")
            assertEquals(listOf("Projekt"), vm.uiState.value.visibleTemplates)
        }

    @Test
    fun sablonaBezOtazekSeRovnouVlozi() =
        runTest(main.dispatcher) {
            backend.templates = listOf("Den")
            backend.render = { _, _ -> RenderedTemplate("# Den\n", cursor = 2) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.choose("Den")
            advanceUntilIdle()
            assertEquals(InsertTemplateEvent.Deliver("# Den\n", 2), vm.events.first())
        }

    @Test
    fun otazkyPredVyplnenim() =
        runTest(main.dispatcher) {
            backend.questions =
                mapOf("Projekt" to listOf(TemplateQuestion(QuestionType.SELECT, "stav", "Stav", listOf("nový", "běží"))))
            backend.render = { _, answers -> RenderedTemplate("Stav: ${answers["stav"]}\n") }
            val vm = viewModel()
            advanceUntilIdle()
            vm.choose("Projekt")
            advanceUntilIdle()
            assertNotNull(vm.uiState.value.form)
            vm.answer("stav", "běží")
            vm.confirmForm()
            advanceUntilIdle()
            assertNull(vm.uiState.value.form)
            assertEquals(InsertTemplateEvent.Deliver("Stav: běží\n", null), vm.events.first())
        }

    @Test
    fun kurzorMimoTextSeOrizne() =
        runTest(main.dispatcher) {
            backend.render = { _, _ -> RenderedTemplate("ab", cursor = 99) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.choose("X")
            advanceUntilIdle()
            assertEquals(InsertTemplateEvent.Deliver("ab", 2), vm.events.first())
        }

    @Test
    fun chybyVyrazuChtejiPotvrzeni() =
        runTest(main.dispatcher) {
            backend.render = { _, _ -> RenderedTemplate("x", errors = listOf("tp.foo neexistuje")) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.choose("X")
            advanceUntilIdle()
            assertEquals(listOf("tp.foo neexistuje"), vm.uiState.value.warnings?.errors)
            vm.resolveWarnings(insert = true)
            assertNull(vm.uiState.value.warnings)
            assertEquals(InsertTemplateEvent.Deliver("x", null), vm.events.first())
        }

    @Test
    fun nedokoncenaFunkceSeUkazeJakoChyba() =
        runTest(main.dispatcher) {
            backend.notImplemented = true
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.uiState.value
            assertEquals(ErrorCode.NOT_IMPLEMENTED, state.error?.code)
            assertNull(state.templates)
            assertTrue(state.visibleTemplates.isEmpty())
        }
}
