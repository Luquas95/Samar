package io.github.luquas95.samar.sync

import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.CalDavRequest
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SyncReport
import java.time.LocalDateTime
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Náhrady úložišť pro testy úkolů v kalendáři (bez Androidu). */
internal class FakeCalDavConfigStore : CalDavConfigStore {
    val configs = mutableMapOf<String, CalDavConfig>()

    override fun load(root: String): CalDavConfig? = configs[root]

    override fun save(root: String, config: CalDavConfig) {
        configs[root] = config
    }

    override fun remove(root: String) {
        configs.remove(root)
    }

    override fun roots(): List<String> = configs.keys.sorted()
}

internal class FakeCalDavSecrets : CalDavSecrets {
    val values = mutableMapOf<String, String>()

    override fun read(root: String): String? = values[root]

    override fun write(root: String, value: String?) {
        if (value.isNullOrEmpty()) values.remove(root) else values[root] = value
    }

    override fun has(root: String): Boolean = root in values
}

@OptIn(ExperimentalCoroutinesApi::class)
class CalDavRunnerTest {
    private val root = "/storage/emulated/0/projekty"
    private val config = CalDavConfig(url = "https://git.example.ts.net/dav/ukoly/", user = "user@user.abc", intervalMinutes = 30)
    private val now = LocalDateTime.of(2026, 12, 17, 8, 30, 0)
    private val configStore = FakeCalDavConfigStore().apply { configs[root] = config }
    private val secrets = FakeCalDavSecrets().apply { values[root] = "heslo" }
    private val indexed = mutableListOf<String>()
    private val rescheduled = mutableListOf<String>()
    private val requests = mutableListOf<CalDavRequest>()
    private var moduleOn = true

    private fun runner(lock: Mutex = Mutex(), call: suspend (String, CalDavRequest) -> CalDavReport) =
        CalDavRunner(
            configStore = configStore,
            secrets = secrets,
            call = { vault, request ->
                requests += request
                call(vault, request)
            },
            afterSync = { indexed += it },
            lock = lock,
            moduleOn = { moduleOn },
            onConfigChanged = { rescheduled += it },
            clock = { now },
        )

    /** Jádro: první běh je plán, dokud nepřijde potvrzení. */
    private fun firstRunCore(): suspend (String, CalDavRequest) -> CalDavReport =
        { _, request ->
            if (request.firstApproved) CalDavReport(firstRun = true, uploaded = 2) else CalDavReport(dryRun = true, firstRun = true, uploaded = 2)
        }

    @Test
    fun manualFirstRunIsPlanUntilApproved() =
        runTest {
            val sync = runner(call = firstRunCore())
            val plan = sync.run(root, SyncTrigger.MANUAL)
            assertTrue(plan?.planWaiting ?: false)
            assertFalse(configStore.configs.getValue(root).firstApproved)
            assertTrue(rescheduled.isEmpty())

            val first = sync.run(root, SyncTrigger.MANUAL, approveFirst = true)
            assertFalse(first?.planWaiting ?: true)
            assertEquals(listOf(false, true), requests.map { it.firstApproved })
            // Potvrzení se uloží a běh na pozadí se naplánuje.
            assertTrue(configStore.configs.getValue(root).firstApproved)
            assertEquals(listOf(root), rescheduled)
            assertEquals(first, sync.last.value[root])
        }

    @Test
    fun backgroundDoesNotRunWhileFirstSyncIsUnapproved() =
        runTest {
            val sync = runner(call = firstRunCore())
            assertNull(sync.run(root, SyncTrigger.PERIODIC))
            assertTrue(requests.isEmpty())
            assertTrue(sync.last.value.isEmpty())
        }

    @Test
    fun backgroundNeverApprovesPlanOrDeletes() =
        runTest {
            configStore.configs[root] = config.copy(firstApproved = true)
            val sync = runner { _, _ -> CalDavReport(uploaded = 1) }
            // I kdyby volající potvrzení předal, běh na pozadí je nepošle.
            val record = sync.run(root, SyncTrigger.PERIODIC, approveFirst = true, confirmedDeletes = listOf("/cal/a.ics"))
            assertEquals(SyncTrigger.PERIODIC, record?.trigger)
            assertFalse(requests.single().firstApproved)
            assertTrue(requests.single().confirmedDeletes.isEmpty())
            assertEquals("2026-12-17T08:30:00", requests.single().now)
        }

    @Test
    fun backgroundPlanOfLostStateStopsBackground() =
        runTest {
            // Stavový soubor zmizel nebo je na adrese jiný kalendář: jádro vrátí jen plán.
            configStore.configs[root] = config.copy(firstApproved = true)
            val sync = runner(call = firstRunCore())
            assertTrue(sync.run(root, SyncTrigger.PERIODIC)?.planWaiting ?: false)
            assertFalse(configStore.configs.getValue(root).firstApproved)
            assertEquals(listOf(root), rescheduled)
            assertNull(sync.run(root, SyncTrigger.PERIODIC))
            assertEquals(1, requests.size)
        }

    @Test
    fun backgroundSkipsWhenModuleIsOffOrSettingsIncomplete() =
        runTest {
            configStore.configs[root] = config.copy(firstApproved = true)
            val sync = runner { _, _ -> CalDavReport() }
            moduleOn = false
            assertNull(sync.run(root, SyncTrigger.PERIODIC))
            moduleOn = true
            secrets.values.clear()
            assertNull(sync.run(root, SyncTrigger.PERIODIC))
            secrets.values[root] = "heslo"
            configStore.configs[root] = config.copy(firstApproved = true, intervalMinutes = 0)
            assertNull(sync.run(root, SyncTrigger.PERIODIC))
            configStore.configs.clear()
            assertNull(sync.run(root, SyncTrigger.PERIODIC))
            assertTrue(requests.isEmpty())
        }

    @Test
    fun confirmedDeletesAreSentOnlyByManualRun() =
        runTest {
            val held = listOf(CalDavHeld("/cal/a.ics", "Nákup", local = false))
            val sync = runner { _, request -> if (request.confirmedDeletes.isEmpty()) CalDavReport(heldDeletes = held) else CalDavReport(deletedRemote = 1) }
            assertEquals(held, sync.run(root, SyncTrigger.MANUAL)?.report?.heldDeletes)
            val done = sync.run(root, SyncTrigger.MANUAL, confirmedDeletes = hrefsOf(held))
            assertEquals(listOf("/cal/a.ics"), requests.last().confirmedDeletes)
            assertEquals(1, done?.report?.deletedRemote)
        }

    @Test
    fun changedNotesReindexTheVault() =
        runTest {
            val reports =
                listOf(
                    CalDavReport(uploaded = 3, changedRemote = 1, deletedRemote = 1),
                    CalDavReport(addedLocal = 1),
                    CalDavReport(changedLocal = 1),
                    CalDavReport(cancelledLocal = 1),
                    CalDavReport(dryRun = true, firstRun = true, addedLocal = 5),
                ).iterator()
            val sync = runner { _, _ -> reports.next() }
            sync.run(root, SyncTrigger.MANUAL)
            assertTrue("jen změny v kalendáři index nemění", indexed.isEmpty())
            repeat(3) { sync.run(root, SyncTrigger.MANUAL) }
            assertEquals(listOf(root, root, root), indexed)
            sync.run(root, SyncTrigger.MANUAL)
            assertEquals("plán poznámky nemění", 3, indexed.size)
        }

    @Test
    fun failureIsRecordedAndKeepsApproval() =
        runTest {
            configStore.configs[root] = config.copy(firstApproved = true)
            val sync = runner { _, _ -> throw SamarException(ErrorCode.SYNC, "Server neodpovídá.") }
            val record = sync.run(root, SyncTrigger.MANUAL)
            assertNull(record?.report)
            assertEquals("Server neodpovídá.", record?.error)
            assertEquals(ErrorCode.SYNC, record?.errorCode)
            assertTrue(configStore.configs.getValue(root).firstApproved)
            assertNull(sync.running.value)
        }

    @Test
    fun incompleteConnectionIsRecordedWithoutCallingCore() =
        runTest {
            secrets.values.clear()
            val sync = runner { _, _ -> CalDavReport() }
            val record = sync.run(root, SyncTrigger.MANUAL)
            assertEquals(listOf(CalDavProblem.NO_PASSWORD), record?.problems)
            assertTrue(requests.isEmpty())
        }

    @Test
    fun approvalIsNotSavedToAnotherCalendar() =
        runTest {
            // Uživatel během běhu připojil jiný kalendář: potvrzení patří tomu původnímu.
            val other = config.copy(url = "https://git.example.ts.net/dav/jiny/")
            val sync =
                runner { _, _ ->
                    configStore.configs[root] = other
                    CalDavReport(firstRun = true, uploaded = 1)
                }
            sync.run(root, SyncTrigger.MANUAL, approveFirst = true)
            assertEquals(other, configStore.configs[root])
            assertTrue(rescheduled.isEmpty())
        }

    @Test
    fun secondTaskRunWhileRunningIsSkipped() =
        runTest(UnconfinedTestDispatcher()) {
            val gate = CompletableDeferred<CalDavReport>()
            val sync = runner { _, _ -> gate.await() }
            val first = async { sync.run(root, SyncTrigger.MANUAL) }
            assertEquals(root, sync.running.value)
            assertNull(sync.run(root, SyncTrigger.MANUAL))
            gate.complete(CalDavReport())
            assertEquals(CalDavReport(), first.await()?.report)
            assertNull(sync.running.value)
        }

    @Test
    fun taskRunWaitsForFileSyncAndNeverOverlapsIt() =
        runTest(UnconfinedTestDispatcher()) {
            val lock = Mutex()
            val events = mutableListOf<String>()
            val filesGate = CompletableDeferred<Unit>()
            val files =
                SyncRunner(
                    configStore =
                        FakeConfigStore(SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/projekty/", user = "user@user.abc")),
                    secrets = FakeSecrets().apply { values[SecretKind.PASSWORD] = "heslo" },
                    storage = FakeStateStorage(),
                    call = { _, _ ->
                        events += "soubory začaly"
                        filesGate.await()
                        events += "soubory skončily"
                        SyncReport()
                    },
                    afterSync = {},
                    clock = { now },
                    lock = lock,
                )
            val tasks =
                runner(lock) { _, _ ->
                    events += "úkoly"
                    CalDavReport()
                }
            val fileRun = async { files.run(SyncTrigger.MANUAL) }
            val taskRun = async { tasks.run(root, SyncTrigger.MANUAL) }
            // Běh úkolů čeká na zámek; jádro ještě nevolal.
            assertEquals(listOf("soubory začaly"), events)
            assertEquals(root, tasks.running.value)
            filesGate.complete(Unit)
            assertEquals(RecordKind.DONE, fileRun.await()?.kind)
            assertEquals(CalDavReport(), taskRun.await()?.report)
            assertEquals(listOf("soubory začaly", "soubory skončily", "úkoly"), events)
        }

    @Test
    fun fileSyncWaitsForTaskRun() =
        runTest(UnconfinedTestDispatcher()) {
            val lock = Mutex()
            val events = mutableListOf<String>()
            val tasksGate = CompletableDeferred<Unit>()
            val tasks =
                runner(lock) { _, _ ->
                    events += "úkoly začaly"
                    tasksGate.await()
                    events += "úkoly skončily"
                    CalDavReport()
                }
            val files =
                SyncRunner(
                    configStore =
                        FakeConfigStore(SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/projekty/", user = "user@user.abc")),
                    secrets = FakeSecrets().apply { values[SecretKind.PASSWORD] = "heslo" },
                    storage = FakeStateStorage(),
                    call = { _, _ ->
                        events += "soubory"
                        SyncReport()
                    },
                    afterSync = {},
                    clock = { now },
                    lock = lock,
                )
            val taskRun = async { tasks.run(root, SyncTrigger.MANUAL) }
            val fileRun = async { files.run(SyncTrigger.PERIODIC) }
            assertEquals(listOf("úkoly začaly"), events)
            tasksGate.complete(Unit)
            taskRun.await()
            // Běh souborů se kvůli úkolům nepřeskočí, jen počká.
            assertEquals(RecordKind.DONE, fileRun.await()?.kind)
            assertEquals(listOf("úkoly začaly", "úkoly skončily", "soubory"), events)
        }

    @Test
    fun forgetDropsLastRun() =
        runTest {
            val sync = runner { _, _ -> CalDavReport() }
            sync.run(root, SyncTrigger.MANUAL)
            assertTrue(root in sync.last.value)
            sync.forget(root)
            assertTrue(sync.last.value.isEmpty())
        }
}
