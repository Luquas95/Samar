package io.github.luquas95.samar.sync

import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SyncReport
import io.github.luquas95.samar.core.SyncRequest
import java.time.LocalDateTime
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Náhrady úložišť pro testy synchronizace (bez Androidu). */
internal class FakeConfigStore(var config: SyncConfig = SyncConfig()) : SyncConfigStore {
    override fun load(): SyncConfig = config

    override fun save(config: SyncConfig) {
        this.config = config
    }
}

internal class FakeSecrets : SyncSecrets {
    val values = mutableMapOf<SecretKind, String>()

    override fun read(kind: SecretKind): String? = values[kind]

    override fun write(kind: SecretKind, value: String?) {
        if (value.isNullOrEmpty()) values.remove(kind) else values[kind] = value
    }

    override fun has(kind: SecretKind): Boolean = kind in values
}

internal class FakeStateStorage(var state: SyncState = SyncState()) : SyncStateStorage {
    var writes = 0

    override fun read(): SyncState = state

    override fun write(state: SyncState) {
        this.state = state
        writes++
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class SyncRunnerTest {
    private val config =
        SyncConfig(
            vaultRoot = "/storage/emulated/0/projekty",
            url = "https://dav.example.ts.net/projekty/",
            user = "user@user.abc",
        )
    private val now = LocalDateTime.of(2026, 12, 17, 8, 30, 0)

    private fun runner(
        storage: FakeStateStorage = FakeStateStorage(),
        configStore: FakeConfigStore = FakeConfigStore(config),
        secrets: FakeSecrets = FakeSecrets().apply { values[SecretKind.PASSWORD] = "heslo" },
        indexed: MutableList<String> = mutableListOf(),
        call: suspend (String, SyncRequest) -> SyncReport,
    ) = SyncRunner(configStore, secrets, storage, call, afterSync = { indexed += it }, clock = { now })

    @Test
    fun incompleteConfigIsRecordedWithoutCallingCore() =
        runTest {
            var called = false
            val storage = FakeStateStorage()
            val record =
                runner(storage = storage, secrets = FakeSecrets()) { _, _ ->
                    called = true
                    SyncReport()
                }.run(SyncTrigger.MANUAL)
            assertFalse(called)
            assertEquals(RecordKind.NOT_CONFIGURED, record?.kind)
            assertEquals(listOf(SyncProblem.NO_PASSWORD), record?.problems)
            assertEquals(record, storage.state.last)
        }

    @Test
    fun successSyncsIndexWhenLocalFilesChanged() =
        runTest {
            val indexed = mutableListOf<String>()
            var request: SyncRequest? = null
            val record =
                runner(indexed = indexed) { root, sent ->
                    assertEquals(config.vaultRoot, root)
                    request = sent
                    SyncReport(downloaded = 2)
                }.run(SyncTrigger.PERIODIC)
            assertEquals(RecordKind.DONE, record?.kind)
            assertEquals(SyncTrigger.PERIODIC, record?.trigger)
            assertEquals("2026-12-17T08:30:00", record?.finishedAt)
            assertEquals("https://dav.example.ts.net/projekty", record?.url)
            assertEquals(listOf(config.vaultRoot), indexed)
            assertEquals("heslo", request?.password)
            assertFalse(request?.firstApproved ?: true)
        }

    @Test
    fun uploadOnlyDoesNotTouchIndex() =
        runTest {
            val indexed = mutableListOf<String>()
            runner(indexed = indexed) { _, _ -> SyncReport(uploaded = 1) }.run(SyncTrigger.MANUAL)
            assertTrue(indexed.isEmpty())
        }

    @Test
    fun firstRunPlanThenApprovalIsSent() =
        runTest {
            val storage = FakeStateStorage()
            val requests = mutableListOf<SyncRequest>()
            val sync =
                runner(storage = storage) { _, request ->
                    requests += request
                    if (request.firstApproved) SyncReport(uploaded = 1) else SyncReport(dryRun = true, firstRun = true)
                }
            assertEquals(RecordKind.PLAN, sync.run(SyncTrigger.PERIODIC)?.kind)
            assertTrue(storage.state.pendingPlan != null)
            sync.approvePlan(config.url)
            assertEquals(RecordKind.DONE, sync.run(SyncTrigger.MANUAL)?.kind)
            assertEquals(listOf(false, true), requests.map { it.firstApproved })
            // Po úspěšném běhu se potvrzení zapomene (další běh už není první).
            assertNull(storage.state.approvedUrl)
        }

    @Test
    fun failureKeepsConfirmedDeletes() =
        runTest {
            val storage = FakeStateStorage()
            val sync =
                runner(storage = storage) { _, _ -> throw SamarException(ErrorCode.SYNC, "Server neodpovídá.") }
            sync.confirmDeletes(listOf("a.md"))
            val record = sync.run(SyncTrigger.MANUAL)
            assertEquals(RecordKind.FAILED, record?.kind)
            assertEquals("Server neodpovídá.", record?.error)
            assertEquals(ErrorCode.SYNC, record?.errorCode)
            assertEquals(listOf("a.md"), storage.state.confirmedDeletes)
            assertFalse(sync.running.value)
        }

    @Test
    fun heldDeletesWaitForAnswer() =
        runTest {
            val storage = FakeStateStorage()
            val sync = runner(storage = storage) { _, _ -> SyncReport(heldDeletes = listOf("a.md", "b.md")) }
            assertEquals(RecordKind.HELD_DELETES, sync.run(SyncTrigger.PERIODIC)?.kind)
            assertEquals(listOf("a.md", "b.md"), storage.state.pendingDeletes)
            sync.declineDeletes(listOf("a.md", "b.md"))
            assertEquals(emptyList<String>(), sync.state.value.pendingDeletes)
        }

    @Test
    fun secondRunWhileRunningIsSkipped() =
        runTest(UnconfinedTestDispatcher()) {
            val gate = CompletableDeferred<SyncReport>()
            val sync = runner { _, _ -> gate.await() }
            val first = async { sync.run(SyncTrigger.MANUAL) }
            assertTrue(sync.running.value)
            assertNull(sync.run(SyncTrigger.PERIODIC))
            gate.complete(SyncReport())
            assertEquals(RecordKind.DONE, first.await()?.kind)
            assertFalse(sync.running.value)
        }

    @Test
    fun resetForgetsDecisions() =
        runTest {
            val storage = FakeStateStorage(SyncState(approvedUrl = "x", confirmedDeletes = listOf("a.md")))
            val sync = runner(storage = storage) { _, _ -> SyncReport() }
            sync.resetDecisions()
            assertEquals(SyncState(), storage.state)
        }
}
