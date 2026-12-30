package io.github.luquas95.samar.ui.tasks

import androidx.lifecycle.SavedStateHandle
import io.github.luquas95.samar.core.CalendarMonth
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.QuestionType
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.TaskGroup
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.core.TemplateQuestion
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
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
class CalendarViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val today = LocalDate.of(2026, 12, 17)
    private val backend = FakeTasksBackend()
    private val vault = MutableStateFlow<TasksBackend?>(backend)

    private fun viewModel(savedState: SavedStateHandle = SavedStateHandle()) =
        CalendarViewModel(savedState, vault, today = { today }, now = { LocalDateTime.of(2026, 12, 17, 8, 30) })

    @Test
    fun nactiZnackyAUkolyMesice() =
        runTest(main.dispatcher) {
            backend.month = { CalendarMonth(days = listOf("2026-12-17"), weeks = listOf("2026-12-14"), month = true) }
            backend.queryResult = {
                TaskQueryResult(groups = listOf(TaskGroup(tasks = listOf(task(due = "2026-12-17", title = "Zavolat")))))
            }
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.uiState.value
            assertEquals(YearMonth.of(2026, 12), state.month)
            assertTrue(state.selectedHasNote)
            assertTrue(state.marks.month)
            assertEquals(setOf(LocalDate.of(2026, 12, 14)), state.marks.weeks)
            assertEquals(DayTasks(1, 0), state.tasksByDay[today])
            assertEquals(listOf("Zavolat"), state.selectedTasks.map { it.title })
            assertEquals("happens on 2026-11-30 2027-01-03", backend.queries.single())
        }

    @Test
    fun nedokoncenaFunkceNeblokujeMrizku() =
        runTest(main.dispatcher) {
            backend.notImplemented = true
            val vm = viewModel()
            advanceUntilIdle()
            val state = vm.uiState.value
            assertEquals(ErrorCode.NOT_IMPLEMENTED, state.marksError?.code)
            assertTrue(state.marksError!!.isNotImplemented)
            assertNotNull(state.tasks)
            assertEquals(5, state.weeks.size)
            assertFalse(state.loading)
        }

    @Test
    fun posunMesiceAVyberDneSeUlozi() =
        runTest(main.dispatcher) {
            val saved = SavedStateHandle()
            val vm = viewModel(saved)
            advanceUntilIdle()
            vm.nextMonth()
            advanceUntilIdle()
            assertEquals(YearMonth.of(2027, 1), vm.uiState.value.month)
            vm.select(LocalDate.of(2027, 2, 3))
            advanceUntilIdle()
            assertEquals(YearMonth.of(2027, 2), vm.uiState.value.month)
            val restored = viewModel(saved)
            assertEquals(LocalDate.of(2027, 2, 3), restored.uiState.value.selected)
            assertEquals(YearMonth.of(2027, 2), restored.uiState.value.month)
            restored.goToToday()
            assertEquals(today, restored.uiState.value.selected)
            assertEquals(YearMonth.of(2026, 12), restored.uiState.value.month)
        }

    @Test
    fun existujiciPoznamkaSeOtevre() =
        runTest(main.dispatcher) {
            backend.periodic = { _, _ -> PeriodicNote("Deník/2026-12-17.md", exists = true) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-17.md", null), vm.events.first())
            assertTrue(backend.created.isEmpty())
        }

    @Test
    fun novaPoznamkaBezSablonySeZalozi() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            assertEquals(listOf("Deník/2026-12-17.md"), backend.created)
            assertTrue(backend.saved.isEmpty())
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-17.md", null, created = true), vm.events.first())
        }

    @Test
    fun sablonaBezOtazekSeVyplniAKurzorUrciRadek() =
        runTest(main.dispatcher) {
            backend.periodic = { period, date ->
                assertEquals(Period.WEEK, period)
                assertEquals(today, date)
                PeriodicNote("Týdny/2026-W51.md", exists = false, template = "Týden")
            }
            backend.render = { _, _ -> RenderedTemplate("# Týden\n\n- \n", cursor = 10) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.openThisWeek()
            advanceUntilIdle()
            assertEquals(listOf("Týdny/2026-W51.md"), backend.created)
            assertEquals("# Týden\n\n- \n", backend.saved["Týdny/2026-W51.md"])
            assertEquals(CalendarEvent.OpenNote("Týdny/2026-W51.md", 2, created = true, cursor = 10), vm.events.first())
        }

    @Test
    fun kurzorSablonyDojdeDoEditoruPresne() =
        runTest(main.dispatcher) {
            val text = "# čtvrtek 17. prosince 2026\n## Poznámky\n- \n"
            val cursor = text.indexOf("- ") + 2
            backend.periodic = { _, _ -> PeriodicNote("Deník/2026-12-17.md", exists = false, template = "Den") }
            backend.render = { _, _ -> RenderedTemplate(text, cursor = cursor) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-17.md", 2, created = true, cursor = cursor), vm.events.first())
        }

    @Test
    fun kurzorZaKoncemTextuSeOrizne() =
        runTest(main.dispatcher) {
            backend.periodic = { _, _ -> PeriodicNote("Deník/2026-12-17.md", exists = false, template = "Den") }
            backend.render = { _, _ -> RenderedTemplate("a\nb", cursor = 99) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-17.md", 1, created = true, cursor = 3), vm.events.first())
        }

    @Test
    fun sablonaJinehoDneDostaneJehoDatumAAktualniCas() =
        runTest(main.dispatcher) {
            backend.periodic = { _, date -> PeriodicNote("Deník/$date.md", exists = false, template = "Den") }
            val vm = viewModel()
            advanceUntilIdle()
            vm.select(LocalDate.of(2026, 12, 16))
            advanceUntilIdle()
            vm.openSelectedDay()
            advanceUntilIdle()
            assertEquals(listOf("Deník/2026-12-16.md"), backend.created)
            assertEquals(listOf(LocalDateTime.of(2026, 12, 16, 8, 30)), backend.renderedAt)
        }

    @Test
    fun sablonaTydneAMesiceDostaneZacatekObdobi() =
        runTest(main.dispatcher) {
            backend.periodic = { period, date -> PeriodicNote("$period/$date.md", exists = false, template = "Období") }
            val vm = viewModel()
            advanceUntilIdle()
            // Čtvrtek 17. 12. 2026: týden začíná v pondělí 14. 12., měsíc 1. 12.
            vm.openThisWeek()
            advanceUntilIdle()
            vm.openThisMonth()
            advanceUntilIdle()
            // Jiný měsíc než dnešní, den uprostřed týdne.
            vm.openPeriod(Period.MONTH, LocalDate.of(2027, 2, 20))
            advanceUntilIdle()
            vm.openPeriod(Period.WEEK, LocalDate.of(2027, 1, 3))
            advanceUntilIdle()
            assertEquals(
                listOf(
                    LocalDateTime.of(2026, 12, 14, 8, 30),
                    LocalDateTime.of(2026, 12, 1, 8, 30),
                    LocalDateTime.of(2027, 2, 1, 8, 30),
                    LocalDateTime.of(2026, 12, 28, 8, 30),
                ),
                backend.renderedAt,
            )
        }

    @Test
    fun sablonaZeSlozkyDostaneDatumPoznamky() =
        runTest(main.dispatcher) {
            backend.createdTemplate = "Den"
            val vm = viewModel()
            advanceUntilIdle()
            vm.openPeriod(Period.DAY, LocalDate.of(2026, 12, 16))
            advanceUntilIdle()
            assertEquals(listOf(LocalDateTime.of(2026, 12, 16, 8, 30)), backend.renderedAt)
        }

    @Test
    fun otazkySablonyNeztratiDatumPoznamky() =
        runTest(main.dispatcher) {
            backend.periodic = { _, date -> PeriodicNote("Deník/$date.md", exists = false, template = "Den") }
            backend.questions = mapOf("Den" to listOf(TemplateQuestion(QuestionType.PROMPT, "nálada", "Nálada")))
            backend.render = { _, _ -> RenderedTemplate("# Den\n- \n", cursor = 8) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.openPeriod(Period.DAY, LocalDate.of(2026, 12, 16))
            advanceUntilIdle()
            assertEquals(LocalDate.of(2026, 12, 16), vm.uiState.value.pending?.start)
            assertTrue(backend.renderedAt.isEmpty())
            vm.answer("nálada", "dobrá")
            vm.confirmPending()
            advanceUntilIdle()
            assertEquals(listOf(LocalDateTime.of(2026, 12, 16, 8, 30)), backend.renderedAt)
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-16.md", 1, created = true, cursor = 8), vm.events.first())
        }

    @Test
    fun otazkySablonyPredZalozenim() =
        runTest(main.dispatcher) {
            backend.periodic = { _, _ -> PeriodicNote("Deník/2026-12-17.md", exists = false, template = "Den") }
            backend.questions =
                mapOf(
                    "Den" to
                        listOf(
                            TemplateQuestion(QuestionType.PROMPT, "nálada", "Nálada"),
                            TemplateQuestion(QuestionType.SELECT, "počasí", "Počasí", listOf("slunce", "déšť")),
                        ),
                )
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            val pending = vm.uiState.value.pending
            assertNotNull(pending)
            assertTrue(backend.created.isEmpty())
            assertEquals(mapOf("nálada" to "", "počasí" to "slunce"), pending!!.form.answers)

            vm.answer("nálada", "dobrá")
            vm.answer("počasí", "déšť")
            vm.confirmPending()
            advanceUntilIdle()
            assertNull(vm.uiState.value.pending)
            assertEquals(listOf("Deník/2026-12-17.md"), backend.created)
            assertEquals("Den" to mapOf("nálada" to "dobrá", "počasí" to "déšť"), backend.rendered.single())
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-17.md", null, created = true), vm.events.first())
        }

    @Test
    fun zruseniOtazekNicNezalozi() =
        runTest(main.dispatcher) {
            backend.periodic = { _, _ -> PeriodicNote("Deník/2026-12-17.md", exists = false, template = "Den") }
            backend.questions = mapOf("Den" to listOf(TemplateQuestion(QuestionType.PROMPT, "a", "A")))
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            vm.cancelPending()
            advanceUntilIdle()
            assertNull(vm.uiState.value.pending)
            assertTrue(backend.created.isEmpty())
        }

    @Test
    fun sablonaZeSlozkyPoZalozeni() =
        runTest(main.dispatcher) {
            backend.createdTemplate = "Den"
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            assertEquals(listOf("Deník/2026-12-17.md"), backend.created)
            assertEquals("# Den\n", backend.saved["Deník/2026-12-17.md"])
        }

    @Test
    fun chybySablonyChtejiPotvrzeni() =
        runTest(main.dispatcher) {
            backend.periodic = { _, _ -> PeriodicNote("Deník/2026-12-17.md", exists = false, template = "Den") }
            backend.render = { _, _ -> RenderedTemplate("text\n- \n", cursor = 7, errors = listOf("chyba výrazu")) }
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            val filled = vm.uiState.value.filled
            assertNotNull(filled)
            assertEquals(listOf("chyba výrazu"), filled!!.warnings.errors)
            vm.acknowledgeFilled()
            assertEquals(CalendarEvent.OpenNote("Deník/2026-12-17.md", 1, created = true, cursor = 7), vm.events.first())
        }

    @Test
    fun nedokoncenaPeriodickaPoznamkaHlasiChybu() =
        runTest(main.dispatcher) {
            backend.notImplemented = true
            val vm = viewModel()
            advanceUntilIdle()
            vm.openToday()
            advanceUntilIdle()
            val failure = vm.uiState.value.failure
            assertEquals(ErrorCode.NOT_IMPLEMENTED, failure?.message?.code)
            assertNull(failure?.fallbackPath)
            assertFalse(vm.uiState.value.busy)
            vm.dismissFailure(openFallback = false)
            assertNull(vm.uiState.value.failure)
        }
}
