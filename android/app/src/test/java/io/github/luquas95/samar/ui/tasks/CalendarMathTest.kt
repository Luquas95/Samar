package io.github.luquas95.samar.ui.tasks

import io.github.luquas95.samar.core.CalendarMonth
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.StatusKind
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.core.TaskGroup
import io.github.luquas95.samar.core.TaskQueryResult
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

fun task(
    path: String = "denik.md",
    line: Int = 0,
    title: String = "Úkol",
    kind: StatusKind = StatusKind.TODO,
    due: String? = null,
    scheduled: String? = null,
    start: String? = null,
): Task =
    Task(
        path = path,
        line = line,
        status = if (kind == StatusKind.DONE) "x" else " ",
        statusKind = kind,
        title = title,
        text = "- [ ] $title",
        due = due,
        scheduled = scheduled,
        start = start,
    )

class CalendarMathTest {
    @Test
    fun prosinec2026MaPetTydnuOdPondeli() {
        // 1. 12. 2026 je úterý, 31. 12. čtvrtek.
        val weeks = CalendarMath.grid(YearMonth.of(2026, 12))
        assertEquals(5, weeks.size)
        assertEquals(LocalDate.of(2026, 11, 30), weeks.first().monday)
        assertEquals(LocalDate.of(2027, 1, 3), weeks.last().days.last())
        weeks.forEach { week ->
            assertEquals(7, week.days.size)
            assertEquals(DayOfWeek.MONDAY, week.days.first().dayOfWeek)
        }
    }

    @Test
    fun unor2027ZacinaPondelimAMaCtyriTydny() {
        val weeks = CalendarMath.grid(YearMonth.of(2027, 2))
        assertEquals(4, weeks.size)
        assertEquals(LocalDate.of(2027, 2, 1), weeks.first().monday)
        assertEquals(LocalDate.of(2027, 2, 28), weeks.last().days.last())
    }

    @Test
    fun mesicSestiTydnu() {
        // Srpen 2027: 1. je neděle, 31. úterý.
        val weeks = CalendarMath.grid(YearMonth.of(2027, 8))
        assertEquals(6, weeks.size)
        assertEquals(LocalDate.of(2027, 7, 26), weeks.first().monday)
    }

    @Test
    fun cisloTydneIso() {
        assertEquals(53, CalendarMath.isoWeek(LocalDate.of(2026, 12, 31)))
        assertEquals(53, CalendarMath.isoWeek(LocalDate.of(2027, 1, 3)))
        assertEquals(1, CalendarMath.isoWeek(LocalDate.of(2027, 1, 4)))
        assertEquals(53, CalendarMath.grid(YearMonth.of(2027, 1)).first().isoWeek)
    }

    @Test
    fun zacatekTydne() {
        assertEquals(LocalDate.of(2026, 12, 14), CalendarMath.weekStart(LocalDate.of(2026, 12, 17)))
        assertEquals(LocalDate.of(2026, 12, 14), CalendarMath.weekStart(LocalDate.of(2026, 12, 14)))
        assertEquals(LocalDate.of(2026, 12, 14), CalendarMath.weekStart(LocalDate.of(2026, 12, 20)))
    }

    @Test
    fun rozsahMrizky() {
        val (from, to) = CalendarMath.gridRange(YearMonth.of(2026, 12))
        assertEquals(LocalDate.of(2026, 11, 30), from)
        assertEquals(LocalDate.of(2027, 1, 3), to)
    }

    @Test
    fun znackyZJadraVynechajiNeplatnaData() {
        val marks =
            CalendarMath.marks(
                CalendarMonth(days = listOf("2026-12-01", "nesmysl"), weeks = listOf("2026-12-16"), month = true),
            )
        assertEquals(setOf(LocalDate.of(2026, 12, 1)), marks.days)
        // Týden se vždy vztahuje k pondělí.
        assertEquals(setOf(LocalDate.of(2026, 12, 14)), marks.weeks)
        assertTrue(marks.month)
    }

    @Test
    fun ukolyPoDnech() {
        val result =
            TaskQueryResult(
                groups =
                    listOf(
                        TaskGroup(
                            tasks =
                                listOf(
                                    task(line = 1, due = "2026-12-17"),
                                    task(line = 2, due = "2026-12-17", kind = StatusKind.DONE),
                                    task(line = 3, scheduled = "2026-12-16", due = "2026-12-18"),
                                    task(line = 4, start = "2026-12-17", due = "2026-12-17"),
                                    task(line = 5, due = "2027-02-01"),
                                ),
                        ),
                        // Stejný úkol ve druhé skupině se nepočítá dvakrát.
                        TaskGroup(tasks = listOf(task(line = 1, due = "2026-12-17"))),
                    ),
            )
        val byDay = CalendarMath.tasksByDay(result, LocalDate.of(2026, 11, 30), LocalDate.of(2027, 1, 3))
        assertEquals(DayTasks(open = 2, closed = 1), byDay[LocalDate.of(2026, 12, 17)])
        assertEquals(DayTasks(open = 1, closed = 0), byDay[LocalDate.of(2026, 12, 16)])
        assertEquals(DayTasks(open = 1, closed = 0), byDay[LocalDate.of(2026, 12, 18)])
        assertFalse(byDay.containsKey(LocalDate.of(2027, 2, 1)))
        assertEquals(3, CalendarMath.tasksOn(result, LocalDate.of(2026, 12, 17)).size)
    }

    @Test
    fun zrusenyUkolJeUzavreny() {
        assertTrue(CalendarMath.isClosed(task(kind = StatusKind.CANCELLED)))
        assertFalse(CalendarMath.isClosed(task(kind = StatusKind.IN_PROGRESS)))
    }

    @Test
    fun zacatekObdobi() {
        // Čtvrtek 17. 12. 2026.
        val day = LocalDate.of(2026, 12, 17)
        assertEquals(day, CalendarMath.periodStart(Period.DAY, day))
        assertEquals(LocalDate.of(2026, 12, 14), CalendarMath.periodStart(Period.WEEK, day))
        assertEquals(LocalDate.of(2026, 12, 1), CalendarMath.periodStart(Period.MONTH, day))
        // Pondělí zůstane, neděle patří k pondělí před ní (i přes hranici roku).
        assertEquals(LocalDate.of(2026, 12, 14), CalendarMath.periodStart(Period.WEEK, LocalDate.of(2026, 12, 14)))
        assertEquals(LocalDate.of(2026, 12, 28), CalendarMath.periodStart(Period.WEEK, LocalDate.of(2027, 1, 3)))
    }

    @Test
    fun radekKurzoru() {
        val text = "# Den\n\nÚkoly:\n- [ ] \n"
        assertEquals(0, CalendarMath.lineOf(text, 0))
        assertEquals(0, CalendarMath.lineOf(text, 5))
        assertEquals(1, CalendarMath.lineOf(text, 6))
        assertEquals(3, CalendarMath.lineOf(text, text.indexOf("- [ ]") + 6))
        assertEquals(4, CalendarMath.lineOf(text, 10_000))
        assertEquals(0, CalendarMath.lineOf(text, -3))
    }
}
