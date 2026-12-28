package io.github.luquas95.samar.sync

import androidx.work.NetworkType
import androidx.work.WorkInfo
import io.github.luquas95.samar.core.CoreJson
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SyncAction
import io.github.luquas95.samar.core.SyncPlanItem
import io.github.luquas95.samar.core.SyncReport
import java.time.LocalDateTime
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SyncLogicTest {
    private val complete =
        SyncConfig(
            vaultRoot = "/storage/emulated/0/projekty",
            url = "https://dav.example.ts.net/projekty/",
            user = "user@user.abc",
        )

    @Test
    fun completeConfigHasNoProblems() {
        assertEquals(emptyList<SyncProblem>(), validate(complete, passwordLength = 6, passphraseLength = 0))
    }

    @Test
    fun missingFieldsAreReported() {
        val problems = validate(SyncConfig(), passwordLength = 0, passphraseLength = 0)
        assertEquals(
            listOf(SyncProblem.NO_VAULT, SyncProblem.NO_URL, SyncProblem.NO_USER, SyncProblem.NO_PASSWORD),
            problems,
        )
    }

    @Test
    fun httpNeedsPermission() {
        val http = complete.copy(url = "http://dav.example.ts.net/projekty")
        assertEquals(listOf(SyncProblem.HTTP_NOT_ALLOWED), validate(http, 6, 0))
        assertEquals(emptyList<SyncProblem>(), validate(http.copy(allowHttp = true), 6, 0))
    }

    @Test
    fun badSchemeAndBareSchemeAreRejected() {
        assertEquals(listOf(SyncProblem.BAD_URL), validate(complete.copy(url = "ftp://dav.example.ts.net"), 6, 0))
        assertEquals(listOf(SyncProblem.BAD_URL), validate(complete.copy(url = "https://"), 6, 0))
        assertEquals(emptyList<SyncProblem>(), validate(complete.copy(url = "HTTPS://dav.example.ts.net"), 6, 0))
    }

    @Test
    fun encryptionNeedsLongEnoughPassphrase() {
        val encrypted = complete.copy(encrypt = true)
        assertEquals(listOf(SyncProblem.NO_PASSPHRASE), validate(encrypted, 6, 0))
        assertEquals(listOf(SyncProblem.SHORT_PASSPHRASE), validate(encrypted, 6, MIN_PASSPHRASE_LENGTH - 1))
        assertEquals(emptyList<SyncProblem>(), validate(encrypted, 6, MIN_PASSPHRASE_LENGTH))
    }

    @Test
    fun periodicIntervalRespectsWorkManagerMinimum() {
        assertNull(periodicMinutes(0))
        assertNull(periodicMinutes(-5))
        assertEquals(15L, periodicMinutes(5))
        assertEquals(60L, periodicMinutes(60))
        assertEquals(1440L, periodicMinutes(5000))
    }

    @Test
    fun urlIsNormalizedLikeRemoteId() {
        assertEquals("https://dav.example.ts.net/projekty", normalizeUrl("  https://dav.example.ts.net/projekty//  "))
    }

    @Test
    fun requestCarriesDecisionsAndStamp() {
        val state =
            SyncState(approvedUrl = "https://dav.example.ts.net/projekty", confirmedDeletes = listOf("a.md"))
        val request =
            buildRequest(
                config = complete.copy(encrypt = true),
                password = "heslo",
                passphrase = "tajne-heslo",
                state = state,
                now = LocalDateTime.of(2026, 12, 17, 8, 30, 15),
            )
        assertTrue(request.firstApproved)
        assertEquals(listOf("a.md"), request.confirmedDeletes)
        assertEquals("tajne-heslo", request.passphrase)
        assertEquals("2026-12-17 08-30", request.now)
        assertFalse(request.dryRun)
        assertTrue(request.settings)
    }

    @Test
    fun settingsTransferFollowsTheSwitch() {
        val request = buildRequest(complete.copy(settings = false), "heslo", null, SyncState(), LocalDateTime.now())
        assertFalse(request.settings)
    }

    @Test
    fun approvalForAnotherServerDoesNotCount() {
        val request =
            buildRequest(complete, "heslo", null, SyncState(approvedUrl = "https://jiny.example.ts.net"), LocalDateTime.now())
        assertFalse(request.firstApproved)
        assertNull(request.passphrase)
    }

    @Test
    fun passphraseIsDroppedWithoutEncryption() {
        val request = buildRequest(complete, "heslo", "tajne-heslo", SyncState(), LocalDateTime.now())
        assertNull(request.passphrase)
    }

    @Test
    fun recordKindFollowsReport() {
        assertEquals(RecordKind.PLAN, kindOf(SyncReport(dryRun = true, heldDeletes = listOf("a.md"))))
        assertEquals(RecordKind.HELD_DELETES, kindOf(SyncReport(heldDeletes = listOf("a.md"))))
        assertEquals(RecordKind.DONE, kindOf(SyncReport(uploaded = 1)))
    }

    @Test
    fun stateAfterSuccessForgetsDecisions() {
        val previous =
            SyncState(approvedUrl = "u", confirmedDeletes = listOf("a.md"), declinedDeletes = listOf("b.md"))
        val done = SyncRecord(finishedAt = "2026-12-17T08:30:00", kind = RecordKind.DONE)
        assertEquals(SyncState(last = done), stateAfter(previous, done))
        val failed = done.copy(kind = RecordKind.FAILED, error = "síť", errorCode = ErrorCode.SYNC)
        assertEquals(previous.copy(last = failed), stateAfter(previous, failed))
    }

    @Test
    fun pendingDeletesRespectDecline() {
        val held =
            SyncRecord(
                finishedAt = "2026-12-17T08:30:00",
                kind = RecordKind.HELD_DELETES,
                report = SyncReport(heldDeletes = listOf("a.md", "b.md")),
            )
        assertEquals(listOf("a.md", "b.md"), SyncState(last = held).pendingDeletes)
        assertEquals(emptyList<String>(), SyncState(last = held, declinedDeletes = listOf("b.md", "a.md")).pendingDeletes)
        assertEquals(listOf("a.md", "b.md"), SyncState(last = held, declinedDeletes = listOf("a.md")).pendingDeletes)
    }

    @Test
    fun planIsGroupedInDisplayOrder() {
        val report =
            SyncReport(
                dryRun = true,
                plan =
                    listOf(
                        SyncPlanItem(SyncAction.DOWNLOAD, "b.md"),
                        SyncPlanItem(SyncAction.UPLOAD, "z.md"),
                        SyncPlanItem(SyncAction.UPLOAD, "a.md"),
                        SyncPlanItem(SyncAction.COMPARE, "c.md"),
                        SyncPlanItem(SyncAction.DELETE_LOCAL, "d.md"),
                    ),
            )
        assertEquals(
            listOf(
                PlanGroup.UPLOAD to listOf("a.md", "z.md"),
                PlanGroup.DOWNLOAD to listOf("b.md"),
                PlanGroup.MERGE to listOf("c.md"),
                PlanGroup.DELETE_LOCAL to listOf("d.md"),
            ),
            planGroups(report),
        )
    }

    @Test
    fun summaryListsOnlyNonZeroCounts() {
        val report = SyncReport(uploaded = 2, deletedLocal = 1, deletedRemote = 2, conflicts = listOf("x.md"))
        assertEquals(
            listOf(SummaryPart.UPLOADED to 2, SummaryPart.DELETED to 3, SummaryPart.CONFLICTS to 1),
            summaryOf(report),
        )
        assertEquals(emptyList<Pair<SummaryPart, Int>>(), summaryOf(SyncReport()))
    }

    @Test
    fun onlyLocalChangesNeedIndexSync() {
        assertFalse(changedLocalFiles(SyncReport(uploaded = 3)))
        assertTrue(changedLocalFiles(SyncReport(downloaded = 1)))
        assertFalse(changedLocalFiles(SyncReport(dryRun = true, downloaded = 1)))
    }

    @Test
    fun stateSurvivesJson() {
        val state =
            SyncState(
                last =
                    SyncRecord(
                        finishedAt = "2026-12-17T08:30:00",
                        kind = RecordKind.NOT_CONFIGURED,
                        trigger = SyncTrigger.PERIODIC,
                        problems = listOf(SyncProblem.NO_PASSWORD),
                    ),
                approvedUrl = "https://dav.example.ts.net/projekty",
            )
        val json = CoreJson.encodeToString(SyncState.serializer(), state)
        assertEquals(state, CoreJson.decodeFromString(SyncState.serializer(), json))
        assertEquals(complete, CoreJson.decodeFromString(SyncConfig.serializer(), CoreJson.encodeToString(SyncConfig.serializer(), complete)))
    }

    @Test
    fun secretCodecRoundTripsAndRejectsGarbage() {
        val iv = byteArrayOf(1, 2, 3, 4)
        val text = byteArrayOf(9, 8, 7)
        val decoded = SecretCodec.decode(SecretCodec.encode(iv, text))
        assertArrayEquals(iv, decoded?.first)
        assertArrayEquals(text, decoded?.second)
        assertNull(SecretCodec.decode("heslo"))
        assertNull(SecretCodec.decode("v2:AQ==:AQ=="))
        assertNull(SecretCodec.decode("v1:!!:AQ=="))
        assertNull(SecretCodec.decode("v1::"))
    }

    @Test
    fun networkConstraintFollowsWifiOnly() {
        assertEquals(NetworkType.UNMETERED, SyncScheduler.networkType(wifiOnly = true, manual = false))
        assertEquals(NetworkType.CONNECTED, SyncScheduler.networkType(wifiOnly = true, manual = true))
        assertEquals(NetworkType.CONNECTED, SyncScheduler.networkType(wifiOnly = false, manual = false))
    }

    @Test
    fun manualWorkStateFromWorkInfo() {
        assertEquals(ManualWorkState.IDLE, SyncScheduler.manualStateOf(emptyList()))
        assertEquals(ManualWorkState.IDLE, SyncScheduler.manualStateOf(listOf(WorkInfo.State.SUCCEEDED)))
        assertEquals(ManualWorkState.WAITING, SyncScheduler.manualStateOf(listOf(WorkInfo.State.ENQUEUED)))
        assertEquals(
            ManualWorkState.RUNNING,
            SyncScheduler.manualStateOf(listOf(WorkInfo.State.ENQUEUED, WorkInfo.State.RUNNING)),
        )
    }
}
