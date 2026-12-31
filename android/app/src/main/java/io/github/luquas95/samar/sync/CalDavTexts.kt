package io.github.luquas95.samar.sync

import androidx.annotation.StringRes
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.CalDavConflict
import io.github.luquas95.samar.core.CalDavEarlier
import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavReport
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/**
 * Texty z `res/values` (na obrazovce `Resources::getString`, v testech přímo soubor s texty).
 * Věty o úkolech v kalendáři se skládají tady, mimo Compose, aby šly testovat na JVM.
 */
fun interface Strings {
    fun get(@StringRes id: Int, vararg args: Any): String
}

/** Kolik názvů úkolů nebo konfliktů se vyjmenuje, zbytek jako „a další N“ (jako na počítači). */
const val CALDAV_SHOWN_NAMES = 5

/** Český tvar podle počtu: 1, 2–4, ostatní. */
enum class CzechForm { ONE, FEW, MANY }

fun czechForm(count: Int): CzechForm =
    when (count) {
        1 -> CzechForm.ONE
        in 2..4 -> CzechForm.FEW
        else -> CzechForm.MANY
    }

private fun Strings.counted(count: Int, @StringRes one: Int, @StringRes few: Int, @StringRes many: Int): String =
    when (czechForm(count)) {
        CzechForm.ONE -> get(one, count)
        CzechForm.FEW -> get(few, count)
        CzechForm.MANY -> get(many, count)
    }

/** „1 úkol“, „3 úkoly“, „5 úkolů“. */
fun tasksText(strings: Strings, count: Int): String =
    strings.counted(count, R.string.caldav_tasks_one, R.string.caldav_tasks_few, R.string.caldav_tasks_many)

/** „1 konflikt“, „2 konflikty“, „5 konfliktů“. */
fun conflictsText(strings: Strings, count: Int): String =
    strings.counted(count, R.string.caldav_conflicts_one, R.string.caldav_conflicts_few, R.string.caldav_conflicts_many)

private fun itemsText(strings: Strings, count: Int): String =
    strings.counted(count, R.string.caldav_items_one, R.string.caldav_items_few, R.string.caldav_items_many)

/** Čekající změny jen ruší úkoly v poznámkách a v kalendáři nic nemažou. */
fun onlyCancels(held: List<CalDavHeld>): Boolean = held.isNotEmpty() && held.all { it.local }

/**
 * „N smazání čeká na potvrzení“ (2–4 „čekají“); s [cancels] (úkoly se jen označí jako zrušené)
 * „N zrušení…“, stejně jako se jmenuje dotaz.
 */
fun waitingText(strings: Strings, count: Int, cancels: Boolean): String {
    val few = czechForm(count) == CzechForm.FEW
    return strings.get(
        when {
            cancels && few -> R.string.caldav_waiting_cancels_few
            cancels -> R.string.caldav_waiting_cancels
            few -> R.string.caldav_waiting_deletes_few
            else -> R.string.caldav_waiting_deletes
        },
        count,
    )
}

fun waitingText(strings: Strings, held: List<CalDavHeld>): String = waitingText(strings, held.size, onlyCancels(held))

private fun nameOf(strings: Strings, summary: String): String =
    summary.trim().ifEmpty { strings.get(R.string.caldav_no_name) }

/** Názvy oddělené čárkou, nejvýš [CALDAV_SHOWN_NAMES] a počet zbylých; bez názvů `null`. */
private fun named(strings: Strings, names: List<String>): String? {
    if (names.isEmpty()) return null
    val shown = names.take(CALDAV_SHOWN_NAMES).joinToString(", ")
    return if (names.size > CALDAV_SHOWN_NAMES) {
        strings.get(R.string.caldav_names_more, shown, names.size - CALDAV_SHOWN_NAMES)
    } else {
        shown
    }
}

/** Čekající mazání jmenovitě, zvlášť kalendář a zvlášť poznámky. */
fun namedDeletes(strings: Strings, held: List<CalDavHeld>): List<String> =
    listOf(
        false to R.string.caldav_deletes_group_calendar,
        true to R.string.caldav_deletes_group_notes,
    ).mapNotNull { (local, title) ->
        named(strings, held.filter { it.local == local }.map { nameOf(strings, it.summary) })?.let { strings.get(title, it) }
    }

/** Řádky dialogu s plánem první synchronizace (jen nenulové počty). */
fun planLines(strings: Strings, report: CalDavReport): List<String> {
    val lines =
        listOf(
            report.uploaded to R.string.caldav_plan_uploaded,
            report.addedLocal to R.string.caldav_plan_added_local,
            report.changedLocal to R.string.caldav_plan_changed_local,
            report.changedRemote to R.string.caldav_plan_changed_remote,
            report.cancelledLocal to R.string.caldav_plan_cancelled_local,
            report.deletedRemote to R.string.caldav_plan_deleted_remote,
        ).filter { it.first > 0 }.map { (count, what) -> strings.get(what, tasksText(strings, count)) }.toMutableList()
    if (report.conflicts.isNotEmpty()) {
        lines += strings.get(R.string.caldav_plan_conflicts, itemsText(strings, report.conflicts.size))
        lines += conflictLines(strings, report.conflicts)
    }
    if (report.heldDeletes.isNotEmpty()) {
        lines += strings.get(R.string.caldav_plan_held, tasksText(strings, report.heldDeletes.size))
        lines += namedDeletes(strings, report.heldDeletes)
    }
    if (lines.isEmpty()) lines += strings.get(R.string.caldav_plan_same)
    return lines + report.errors
}

/** Kde by čekající mazání něco změnilo; podle toho se jmenuje dotaz i jeho tlačítko. */
enum class DeleteSide {
    /** Úkoly se jen označí v poznámkách jako zrušené. */
    NOTES,

    /** Úkoly se smažou v kalendáři. */
    CALENDAR,
    BOTH,
}

fun deleteSide(held: List<CalDavHeld>): DeleteSide {
    val notes = held.any { it.local }
    val calendar = held.any { !it.local }
    return when {
        notes && calendar -> DeleteSide.BOTH
        notes -> DeleteSide.NOTES
        else -> DeleteSide.CALENDAR
    }
}

/** Nadpis dotazu na čekající mazání. */
fun deleteTitle(strings: Strings, held: List<CalDavHeld>): String =
    strings.get(
        when (deleteSide(held)) {
            DeleteSide.NOTES -> R.string.caldav_deletes_title_notes
            DeleteSide.CALENDAR -> R.string.caldav_deletes_title_calendar
            DeleteSide.BOTH -> R.string.caldav_deletes_title_both
        },
    )

/** Tlačítko, které čekající mazání potvrdí. */
fun deleteConfirmLabel(strings: Strings, held: List<CalDavHeld>): String =
    strings.get(
        when (deleteSide(held)) {
            DeleteSide.NOTES -> R.string.caldav_deletes_confirm_notes
            DeleteSide.CALENDAR -> R.string.caldav_deletes_confirm_calendar
            DeleteSide.BOTH -> R.string.caldav_deletes_confirm_both
        },
    )

/**
 * Řádky dialogu s mazáním, které čeká na potvrzení. O úkolech, které se v poznámkách jen označí
 * jako zrušené, se neříká, že zmizí.
 */
fun deleteLines(strings: Strings, held: List<CalDavHeld>): List<String> {
    val (first, last) =
        when (deleteSide(held)) {
            DeleteSide.NOTES -> R.string.caldav_deletes_first_notes to R.string.caldav_deletes_last_notes
            DeleteSide.CALENDAR -> R.string.caldav_deletes_first_calendar to R.string.caldav_deletes_last_calendar
            DeleteSide.BOTH -> R.string.caldav_deletes_first_both to R.string.caldav_deletes_last_both
        }
    return listOf(strings.get(first, tasksText(strings, held.size))) +
        namedDeletes(strings, held) +
        strings.get(last) +
        strings.get(R.string.caldav_deletes_stays)
}

/** Cesty položek, kterými se čekající mazání potvrzuje. */
fun hrefsOf(held: List<CalDavHeld>): List<String> = held.map { it.href }

/** Jeden konflikt: který úkol, čí hodnota zůstala a která se zahodila. */
fun conflictLine(strings: Strings, conflict: CalDavConflict): String {
    // Příčestí se shoduje s rodem údaje: „ponechán termín“, „ponechána priorita“.
    val sentence =
        when (conflict.field) {
            "priorita" -> R.string.caldav_conflict_feminine
            "plánované datum", "datum dokončení", "opakování" -> R.string.caldav_conflict_neuter
            else -> R.string.caldav_conflict_masculine
        }
    // V uvozovkách, aby hodnota nesplynula s větou kolem.
    val value = { text: String ->
        text.trim().let { if (it.isEmpty()) strings.get(R.string.caldav_value_empty) else strings.get(R.string.caldav_value_quoted, it) }
    }
    val note = strings.get(R.string.caldav_from_note)
    val calendar = strings.get(R.string.caldav_from_calendar)
    val (keptFrom, droppedFrom) = if (conflict.noteWon) note to calendar else calendar to note
    return strings.get(
        sentence,
        nameOf(strings, conflict.summary),
        conflict.field,
        value(conflict.kept),
        keptFrom,
        droppedFrom,
        value(conflict.dropped),
    )
}

/** Konflikty jmenovitě, nejvýš [CALDAV_SHOWN_NAMES] a počet zbylých. */
fun conflictLines(strings: Strings, conflicts: List<CalDavConflict>): List<String> {
    val lines = conflicts.take(CALDAV_SHOWN_NAMES).map { conflictLine(strings, it) }
    return if (conflicts.size > CALDAV_SHOWN_NAMES) {
        lines + strings.get(R.string.caldav_more, conflicts.size - CALDAV_SHOWN_NAMES)
    } else {
        lines
    }
}

private val STAMP: DateTimeFormatter = DateTimeFormatter.ofPattern("d. M. 'v' HH:mm")

/** Čas běhu „D. M. v HH:MM“. */
fun stampText(time: LocalDateTime): String = time.format(STAMP)

/** Čas posledního běhu ze stavového souboru v místním čase. */
fun earlierTime(earlier: CalDavEarlier, zone: ZoneId): LocalDateTime =
    LocalDateTime.ofInstant(Instant.ofEpochMilli(earlier.atMillis), zone)

/** Nenulové počty z výsledku běhu v pořadí zobrazení. */
fun summaryLines(strings: Strings, report: CalDavReport): List<String> =
    listOf(
        report.uploaded to R.string.caldav_summary_uploaded,
        report.changedRemote to R.string.caldav_summary_changed_remote,
        report.deletedRemote to R.string.caldav_summary_deleted_remote,
        report.addedLocal to R.string.caldav_summary_added_local,
        report.changedLocal to R.string.caldav_summary_changed_local,
        report.cancelledLocal to R.string.caldav_summary_cancelled_local,
    ).filter { it.first > 0 }.map { (count, what) -> strings.get(what, count) }

/** Stav synchronizace úkolů pro obrazovku. */
data class CalDavStatus(
    /** První řádek: průběh, čas posledního běhu nebo proč běh neproběhl. */
    val headline: String,
    /** Čeká dotaz (plán první synchronizace nebo mazání): text, na který jde klepnout. */
    val asks: String? = null,
    /** Počet konfliktů („2 konflikty“). */
    val conflicts: String? = null,
    /** Konflikty jmenovitě, pod stavem. */
    val conflictLines: List<String> = emptyList(),
    /** Souhrn běhu (počty), nebo „Beze změn.“. */
    val summary: List<String> = emptyList(),
    /** Chyby běhu. */
    val errors: List<String> = emptyList(),
    /** Běh selhal nebo má chyby. */
    val bad: Boolean = false,
)

/**
 * Stav z posledního běhu [last]; dokud v tomto spuštění aplikace žádný neproběhl, ze stavového
 * souboru [earlier] („Poslední synchronizace D. M. v HH:MM“ a čekající mazání).
 */
fun statusOf(
    strings: Strings,
    connected: Boolean,
    running: Boolean,
    last: CalDavRecord?,
    earlier: CalDavEarlier?,
    zone: ZoneId = ZoneId.systemDefault(),
): CalDavStatus {
    if (running) return CalDavStatus(headline = strings.get(R.string.caldav_status_running))
    if (!connected) return CalDavStatus(headline = strings.get(R.string.caldav_status_not_connected))
    if (last == null) {
        if (earlier == null) return CalDavStatus(headline = strings.get(R.string.caldav_status_never))
        return CalDavStatus(
            headline = strings.get(R.string.caldav_status_last, stampText(earlierTime(earlier, zone))),
            asks = if (earlier.held > 0) waitingText(strings, earlier.held, earlier.cancels) else null,
        )
    }
    val at = stampText(last.finishedAt)
    val report = last.report
    return when {
        last.problems.isNotEmpty() ->
            CalDavStatus(headline = strings.get(R.string.caldav_status_not_configured), bad = true)
        report == null ->
            CalDavStatus(
                headline = strings.get(R.string.caldav_status_failed, at),
                errors = listOfNotNull(last.error),
                bad = true,
            )
        last.planWaiting ->
            CalDavStatus(
                headline = strings.get(R.string.caldav_status_never),
                asks = strings.get(R.string.caldav_status_plan),
                errors = report.errors,
                bad = report.errors.isNotEmpty(),
            )
        else -> {
            val summary = summaryLines(strings, report)
            // „Beze změn“ vedle chyby nebo čekajícího mazání by mátlo.
            val unchanged = summary.isEmpty() && report.errors.isEmpty() && report.heldDeletes.isEmpty() && report.conflicts.isEmpty()
            CalDavStatus(
                headline = strings.get(R.string.caldav_status_last, at),
                asks = if (report.heldDeletes.isNotEmpty()) waitingText(strings, report.heldDeletes) else null,
                conflicts = if (report.conflicts.isNotEmpty()) conflictsText(strings, report.conflicts.size) else null,
                conflictLines = conflictLines(strings, report.conflicts),
                summary = if (unchanged) listOf(strings.get(R.string.caldav_status_unchanged)) else summary,
                errors = report.errors,
                bad = report.errors.isNotEmpty(),
            )
        }
    }
}
