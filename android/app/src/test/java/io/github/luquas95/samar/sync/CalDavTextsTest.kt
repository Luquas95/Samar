package io.github.luquas95.samar.sync

import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.CalDavConflict
import io.github.luquas95.samar.core.CalDavEarlier
import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.ErrorCode
import java.io.File
import java.time.LocalDateTime
import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Texty aplikace bez zařízení: čte `res/values/` a formátuje jako `Resources.getString`.
 * Jméno textu se k číslu z `R.string` dohledá odrazem.
 */
internal object XmlStrings : Strings {
    private val names: Map<Int, String> = R.string::class.java.fields.associate { it.getInt(null) to it.name }

    private val texts: Map<String, String> by lazy {
        val app =
            generateSequence(File(System.getProperty("user.dir")).absoluteFile) { it.parentFile }
                .map { dir -> if (File(dir, "src/main/res").isDirectory) dir else File(dir, "app") }
                .first { File(it, "src/main/res/values").isDirectory }
        val pattern = Regex("""<string name="([^"]+)"[^>]*>(.*?)</string>""", RegexOption.DOT_MATCHES_ALL)
        File(app, "src/main/res/values").listFiles { file -> file.name.endsWith(".xml") }.orEmpty().flatMap { file ->
            pattern.findAll(file.readText()).map { it.groupValues[1] to unescape(it.groupValues[2]) }.toList()
        }.toMap()
    }

    private fun unescape(text: String): String =
        text.replace("\\'", "'").replace("\\\"", "\"").replace("\\n", "\n").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")

    override fun get(id: Int, vararg args: Any): String {
        val text = texts.getValue(names.getValue(id))
        return if (args.isEmpty()) text else String.format(text, *args)
    }
}

class CalDavTextsTest {
    private val s = XmlStrings

    private fun held(name: String, local: Boolean) = CalDavHeld(href = "/cal/$name.ics", summary = name, local = local)

    @Test
    fun tasksAreDeclinedByCount() {
        assertEquals("1 úkol", tasksText(s, 1))
        assertEquals("2 úkoly", tasksText(s, 2))
        assertEquals("4 úkoly", tasksText(s, 4))
        assertEquals("5 úkolů", tasksText(s, 5))
        assertEquals("0 úkolů", tasksText(s, 0))
        assertEquals("22 úkolů", tasksText(s, 22))
    }

    @Test
    fun conflictsAreDeclinedByCount() {
        assertEquals("1 konflikt", conflictsText(s, 1))
        assertEquals("2 konflikty", conflictsText(s, 2))
        assertEquals("5 konfliktů", conflictsText(s, 5))
    }

    @Test
    fun waitingDeletesUseSingularVerbExceptTwoToFour() {
        assertEquals("1 smazání čeká na potvrzení", waitingText(s, 1, cancels = false))
        assertEquals("2 smazání čekají na potvrzení", waitingText(s, 2, cancels = false))
        assertEquals("4 smazání čekají na potvrzení", waitingText(s, 4, cancels = false))
        assertEquals("5 smazání čeká na potvrzení", waitingText(s, 5, cancels = false))
        assertEquals("12 smazání čeká na potvrzení", waitingText(s, 12, cancels = false))
    }

    @Test
    fun waitingSaysCancelsOnlyWhenEveryItemIsLocal() {
        assertEquals("3 zrušení čekají na potvrzení", waitingText(s, listOf(held("a", true), held("b", true), held("c", true))))
        assertEquals("2 smazání čekají na potvrzení", waitingText(s, listOf(held("a", true), held("b", false))))
        assertEquals("1 smazání čeká na potvrzení", waitingText(s, listOf(held("a", false))))
        assertEquals("6 zrušení čeká na potvrzení", waitingText(s, 6, cancels = true))
        assertFalse(onlyCancels(emptyList()))
    }

    @Test
    fun planListsOnlyNonZeroCountsInDesktopOrder() {
        val plan =
            CalDavReport(
                dryRun = true,
                firstRun = true,
                uploaded = 3,
                addedLocal = 2,
                changedLocal = 1,
                changedRemote = 5,
                cancelledLocal = 1,
                deletedRemote = 4,
            )
        assertEquals(
            listOf(
                "Nahraje se do kalendáře: 3 úkoly.",
                "Přibude v poznámkách: 2 úkoly.",
                "Změní se v poznámkách: 1 úkol.",
                "Změní se v kalendáři: 5 úkolů.",
                "Označí se v poznámkách jako zrušené: 1 úkol.",
                "Smaže se v kalendáři: 4 úkoly.",
            ),
            planLines(s, plan),
        )
        assertEquals(listOf("Nahraje se do kalendáře: 1 úkol."), planLines(s, CalDavReport(dryRun = true, firstRun = true, uploaded = 1)))
    }

    @Test
    fun emptyPlanSaysNothingChanges() {
        assertEquals(listOf("Poznámky i kalendář jsou stejné, nic se nezmění."), planLines(s, CalDavReport(dryRun = true, firstRun = true)))
    }

    @Test
    fun planAlsoNamesConflictsWaitingDeletesAndErrors() {
        val plan =
            CalDavReport(
                dryRun = true,
                firstRun = true,
                conflicts = listOf(CalDavConflict("Nákup", "termín", "2027-01-05", "2027-01-06", noteWon = true)),
                heldDeletes = listOf(held("Zavolat", false)),
                errors = listOf("Položku se nepodařilo přečíst."),
            )
        assertEquals(
            listOf(
                "Na obou stranách se liší: 1 údaj. Platí novější změna.",
                "Nákup: ponechán termín „2027-01-05“ z poznámky, z kalendáře zahozen „2027-01-06“.",
                "Na potvrzení čeká smazání: 1 úkol.",
                "Smaže se v kalendáři: Zavolat",
                "Položku se nepodařilo přečíst.",
            ),
            planLines(s, plan),
        )
    }

    @Test
    fun deleteDialogIsTitledByWhatItChanges() {
        val notes = listOf(held("a", true), held("b", true))
        val calendar = listOf(held("a", false))
        val both = listOf(held("a", true), held("b", false))
        assertEquals("Potvrdit zrušení úkolů", deleteTitle(s, notes))
        assertEquals("Potvrdit smazání úkolů v kalendáři", deleteTitle(s, calendar))
        assertEquals("Potvrdit zrušení a smazání úkolů", deleteTitle(s, both))
        assertEquals("Označit jako zrušené", deleteConfirmLabel(s, notes))
        assertEquals("Smazat v kalendáři", deleteConfirmLabel(s, calendar))
        assertEquals("Potvrdit a synchronizovat", deleteConfirmLabel(s, both))
        assertEquals("Teď ne", s.get(R.string.caldav_deletes_later))
    }

    @Test
    fun deleteDialogNamesTasksByGroup() {
        val lines = deleteLines(s, listOf(held("Nákup", true), held("Zavolat", false), held(" ", false)))
        assertEquals("Synchronizace by najednou smazala nebo zrušila 3 úkoly.", lines.first())
        assertEquals("Smaže se v kalendáři: Zavolat, (bez názvu)", lines[1])
        assertEquals("Označí se jako zrušené v poznámkách: Nákup", lines[2])
        assertEquals(5, lines.size)
        assertTrue(lines.last().startsWith("Když to odložíš, nic se nezmění"))

        val cancels = deleteLines(s, listOf(held("Nákup", true)))
        assertEquals("Synchronizace by najednou označila jako zrušené 1 úkol. Z poznámek nic nezmizí.", cancels.first())
        assertEquals("Označí se jako zrušené v poznámkách: Nákup", cancels[1])
    }

    @Test
    fun deleteDialogNamesAtMostFiveTasks() {
        val seven = (1..7).map { held("úkol $it", false) }
        val lines = deleteLines(s, seven)
        assertEquals("Synchronizace by najednou smazala v kalendáři 7 úkolů.", lines.first())
        assertEquals("Smaže se v kalendáři: úkol 1, úkol 2, úkol 3, úkol 4, úkol 5 a další 2", lines[1])
        val five = deleteLines(s, seven.take(5))
        assertEquals("Smaže se v kalendáři: úkol 1, úkol 2, úkol 3, úkol 4, úkol 5", five[1])
        // Potvrzuje se přesně ukázaný seznam.
        assertEquals((1..7).map { "/cal/úkol $it.ics" }, hrefsOf(seven))
    }

    @Test
    fun conflictSentenceSaysWhichSideWon() {
        assertEquals(
            "Nákup: ponechán termín „2027-01-05“ z poznámky, z kalendáře zahozen „2027-01-06“.",
            conflictLine(s, CalDavConflict("Nákup", "termín", "2027-01-05", "2027-01-06", noteWon = true)),
        )
        assertEquals(
            "Nákup: ponechán název „Velký nákup“ z kalendáře, z poznámky zahozen „Nákup“.",
            conflictLine(s, CalDavConflict("Nákup", "název", "Velký nákup", "Nákup", noteWon = false)),
        )
    }

    @Test
    fun conflictParticipleAgreesWithTheField() {
        assertEquals(
            "Nákup: ponechána priorita „vysoká“ z poznámky, z kalendáře zahozena (prázdné).",
            conflictLine(s, CalDavConflict("Nákup", "priorita", "vysoká", " ", noteWon = true)),
        )
        for (field in listOf("plánované datum", "datum dokončení", "opakování")) {
            assertEquals(
                "(bez názvu): ponecháno $field (prázdné) z kalendáře, z poznámky zahozeno „x“.",
                conflictLine(s, CalDavConflict("", field, "", "x", noteWon = false)),
            )
        }
    }

    @Test
    fun conflictsAreNamedAtMostFive() {
        val conflicts = (1..7).map { CalDavConflict("Úkol $it", "termín", "a", "b", noteWon = true) }
        val lines = conflictLines(s, conflicts)
        assertEquals(6, lines.size)
        assertEquals("a další 2", lines.last())
        assertEquals(5, conflictLines(s, conflicts.take(5)).size)
    }

    private val root = "/storage/emulated/0/projekty"
    private val at = LocalDateTime.of(2026, 12, 7, 8, 5, 0)

    private fun record(report: CalDavReport) = CalDavRecord(root, at, SyncTrigger.MANUAL, report = report)

    @Test
    fun statusBeforeAnyRunComesFromTheStateFile() {
        val millis = LocalDateTime.of(2026, 12, 7, 8, 5, 0).toInstant(ZoneOffset.UTC).toEpochMilli()
        val plain = statusOf(s, connected = true, running = false, last = null, earlier = CalDavEarlier(millis), zone = ZoneOffset.UTC)
        assertEquals("Poslední synchronizace 7. 12. v 08:05", plain.headline)
        assertNull(plain.asks)
        val deletes = statusOf(s, true, false, null, CalDavEarlier(millis, held = 3, cancels = false), ZoneOffset.UTC)
        assertEquals("3 smazání čekají na potvrzení", deletes.asks)
        val cancels = statusOf(s, true, false, null, CalDavEarlier(millis, held = 1, cancels = true), ZoneOffset.UTC)
        assertEquals("1 zrušení čeká na potvrzení", cancels.asks)
        assertEquals("Úkoly se ještě nesynchronizovaly.", statusOf(s, true, false, null, null).headline)
        assertEquals("Kalendář není připojený.", statusOf(s, false, false, null, null).headline)
        assertEquals("Synchronizace úkolů probíhá…", statusOf(s, true, true, null, CalDavEarlier(millis, held = 3)).headline)
    }

    @Test
    fun statusAfterRunShowsSummaryConflictsAndWaitingDeletes() {
        val report =
            CalDavReport(
                uploaded = 2,
                cancelledLocal = 1,
                conflicts =
                    listOf(
                        CalDavConflict("Nákup", "termín", "2027-01-05", "2027-01-06", noteWon = true),
                        CalDavConflict("Zavolat", "priorita", "nízká", "vysoká", noteWon = false),
                    ),
                heldDeletes = listOf(held("a", true), held("b", true)),
            )
        val status = statusOf(s, true, false, record(report), CalDavEarlier(atMillis = 1, held = 9))
        assertEquals("Poslední synchronizace 7. 12. v 08:05", status.headline)
        assertEquals(listOf("Nahráno do kalendáře: 2", "Zrušeno v poznámkách: 1"), status.summary)
        assertEquals("2 konflikty", status.conflicts)
        assertEquals(
            listOf(
                "Nákup: ponechán termín „2027-01-05“ z poznámky, z kalendáře zahozen „2027-01-06“.",
                "Zavolat: ponechána priorita „nízká“ z kalendáře, z poznámky zahozena „vysoká“.",
            ),
            status.conflictLines,
        )
        // Platí poslední běh, ne starší stav ze souboru.
        assertEquals("2 zrušení čekají na potvrzení", status.asks)
        assertFalse(status.bad)
    }

    @Test
    fun statusOfUnchangedFailedAndPlannedRuns() {
        val same = statusOf(s, true, false, record(CalDavReport()), null)
        assertEquals(listOf("Beze změn."), same.summary)
        assertNull(same.asks)
        assertNull(same.conflicts)

        val errors = statusOf(s, true, false, record(CalDavReport(errors = listOf("Položku se nepodařilo nahrát."))), null)
        assertTrue(errors.bad)
        assertEquals(listOf("Položku se nepodařilo nahrát."), errors.errors)
        assertTrue(errors.summary.isEmpty())

        val failed =
            statusOf(
                s,
                true,
                false,
                CalDavRecord(root, at, SyncTrigger.PERIODIC, error = "Server neodpovídá.", errorCode = ErrorCode.SYNC),
                null,
            )
        assertEquals("Synchronizace úkolů 7. 12. v 08:05 se nepovedla.", failed.headline)
        assertEquals(listOf("Server neodpovídá."), failed.errors)
        assertTrue(failed.bad)

        val plan = statusOf(s, true, false, record(CalDavReport(dryRun = true, firstRun = true, uploaded = 4)), null)
        assertEquals("První synchronizace čeká na potvrzení", plan.asks)
        assertTrue(plan.summary.isEmpty())
    }
}
