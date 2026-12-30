package io.github.luquas95.samar.ui.tasks

import io.github.luquas95.samar.core.CalendarMonth
import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.StatusKind
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.core.TaskQueryResult
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.IsoFields
import java.time.temporal.TemporalAdjusters

/** Týden v mřížce kalendáře: pondělí, sedm dní a číslo týdne podle ISO 8601. */
data class CalendarWeek(val monday: LocalDate, val days: List<LocalDate>, val isoWeek: Int)

/** Úkoly jednoho dne v kalendáři: [open] nehotové, [closed] hotové nebo zrušené. */
data class DayTasks(val open: Int, val closed: Int) {
    val total: Int get() = open + closed
}

/** Značky kalendáře z jádra ([CalendarMonth]) převedené na data. */
data class CalendarMarks(
    val days: Set<LocalDate> = emptySet(),
    val weeks: Set<LocalDate> = emptySet(),
    val month: Boolean = false,
)

/**
 * Kalendářní výpočty (čistá logika). Týden začíná pondělím, stejně jako týdenní poznámky
 * v jádru (`Period::start`) a týdny v dotazech (`this week`).
 */
object CalendarMath {
    /** Pondělí týdne, do kterého [date] patří. */
    fun weekStart(date: LocalDate): LocalDate = date.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY))

    /** Číslo týdne podle ISO 8601 (1–53). */
    fun isoWeek(date: LocalDate): Int = date.get(IsoFields.WEEK_OF_WEEK_BASED_YEAR)

    /**
     * Mřížka měsíce: celé týdny od pondělí týdne s prvním dnem po neděli týdne s posledním
     * dnem (4 až 6 týdnů). Dny mimo měsíc v ní jsou, obrazovka je tlumí.
     */
    fun grid(month: YearMonth): List<CalendarWeek> {
        val first = weekStart(month.atDay(1))
        val last = month.atEndOfMonth()
        val weeks = mutableListOf<CalendarWeek>()
        var monday = first
        while (!monday.isAfter(last)) {
            val days = (0L until 7L).map { monday.plusDays(it) }
            weeks += CalendarWeek(monday, days, isoWeek(monday))
            monday = monday.plusWeeks(1)
        }
        return weeks
    }

    /** První a poslední den mřížky (rozsah pro dotaz úkolů). */
    fun gridRange(month: YearMonth): Pair<LocalDate, LocalDate> {
        val weeks = grid(month)
        return weeks.first().days.first() to weeks.last().days.last()
    }

    /** Značky z odpovědi jádra; neplatná data se vynechají. */
    fun marks(month: CalendarMonth): CalendarMarks =
        CalendarMarks(
            days = month.days.mapNotNull(CoreDates::parseDate).toSet(),
            weeks = month.weeks.mapNotNull(CoreDates::parseDate).map { weekStart(it) }.toSet(),
            month = month.month,
        )

    /** Data úkolu, která se v kalendáři ukazují (začátek, plán, termín), bez opakování. */
    fun datesOf(task: Task): Set<LocalDate> =
        listOfNotNull(task.start, task.scheduled, task.due).mapNotNull(CoreDates::parseDate).toSet()

    /** Je úkol hotový nebo zrušený (v kalendáři se počítá zvlášť)? */
    fun isClosed(task: Task): Boolean = task.statusKind == StatusKind.DONE || task.statusKind == StatusKind.CANCELLED

    /** Počty úkolů po dnech v rozsahu [from]..[to] (včetně). */
    fun tasksByDay(result: TaskQueryResult, from: LocalDate, to: LocalDate): Map<LocalDate, DayTasks> {
        val open = mutableMapOf<LocalDate, Int>()
        val closed = mutableMapOf<LocalDate, Int>()
        for (task in uniqueTasks(result)) {
            val target = if (isClosed(task)) closed else open
            for (date in datesOf(task)) {
                if (date.isBefore(from) || date.isAfter(to)) continue
                target[date] = (target[date] ?: 0) + 1
            }
        }
        return (open.keys + closed.keys).associateWith { DayTasks(open[it] ?: 0, closed[it] ?: 0) }
    }

    /** Úkoly, které mají některé datum v den [date], v pořadí výsledku dotazu. */
    fun tasksOn(result: TaskQueryResult, date: LocalDate): List<Task> =
        uniqueTasks(result).filter { date in datesOf(it) }

    /** Úkoly ze všech skupin bez opakování (úkol s více tagy může být ve více skupinách). */
    fun uniqueTasks(result: TaskQueryResult): List<Task> =
        result.groups.flatMap { it.tasks }.distinctBy { it.path to it.line }

    /**
     * První den období, do kterého patří [date]: den sám, pondělí týdne (ISO, jako jádro
     * `Period::start`), první den měsíce. Šablona periodické poznámky dostává toto datum.
     */
    fun periodStart(period: Period, date: LocalDate): LocalDate =
        when (period) {
            Period.DAY -> date
            Period.WEEK -> date.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY))
            Period.MONTH -> date.withDayOfMonth(1)
        }

    /** Řádek (od 0), na kterém leží pozice [cursor] (UTF-16) v [text]. */
    fun lineOf(text: String, cursor: Int): Int {
        val end = cursor.coerceIn(0, text.length)
        var line = 0
        for (index in 0 until end) {
            if (text[index] == '\n') line++
        }
        return line
    }
}
