package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.CalDavCheck
import io.github.luquas95.samar.core.CalDavCollection
import io.github.luquas95.samar.core.CalDavEarlier
import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavLogin
import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.sync.CalDavConfig
import io.github.luquas95.samar.sync.CalDavProblem
import io.github.luquas95.samar.sync.CalDavRecord
import io.github.luquas95.samar.sync.FakeCalDavConfigStore
import io.github.luquas95.samar.sync.FakeCalDavSecrets
import io.github.luquas95.samar.sync.SyncTrigger
import java.time.LocalDateTime
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private data class Run(val root: String, val approveFirst: Boolean, val confirmedDeletes: List<String>)

private class FakeCalDavControl(private val configs: FakeCalDavConfigStore, private val secrets: FakeCalDavSecrets) : CalDavControl {
    override val running = MutableStateFlow<String?>(null)
    override val last = MutableStateFlow<Map<String, CalDavRecord>>(emptyMap())
    val runs = mutableListOf<Run>()
    val logins = mutableListOf<CalDavLogin>()
    val rescheduled = mutableListOf<String>()

    /** Odpověď dalšího běhu; `null` = jiný běh už probíhá. */
    var answer: (Run) -> CalDavReport? = { CalDavReport() }
    var found: List<CalDavCollection> = emptyList()
    var checkResult: CalDavCheck = CalDavCheck(ok = true, kind = "ok", message = "Připojení funguje.")
    var earlierResult: CalDavEarlier? = null
    var failure: SamarException? = null

    override suspend fun run(root: String, approveFirst: Boolean, confirmedDeletes: List<String>): CalDavRecord? {
        val run = Run(root, approveFirst, confirmedDeletes)
        runs += run
        val report = answer(run) ?: return null
        val record = CalDavRecord(root, LocalDateTime.of(2026, 12, 17, 8, 30, 0), SyncTrigger.MANUAL, report = report)
        last.value = last.value + (root to record)
        return record
    }

    override suspend fun check(login: CalDavLogin): CalDavCheck {
        logins += login
        failure?.let { throw it }
        return checkResult
    }

    override suspend fun discover(login: CalDavLogin): List<CalDavCollection> {
        logins += login
        failure?.let { throw it }
        return found
    }

    override suspend fun earlier(root: String): CalDavEarlier? = earlierResult

    override fun reschedule(root: String) {
        rescheduled += root
    }

    override fun disconnect(root: String) {
        configs.remove(root)
        secrets.write(root, null)
        last.value = last.value - root
        rescheduled += root
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class CalDavViewModelTest {
    private val root = "/storage/emulated/0/projekty"
    private val url = "https://git.example.ts.net/dav/ukoly/"
    private val connected = CalDavConfig(url = url, user = "user@user.abc", intervalMinutes = 30)
    private val configStore = FakeCalDavConfigStore()
    private val secrets = FakeCalDavSecrets()
    private val control = FakeCalDavControl(configStore, secrets)
    private val vaults = MutableStateFlow<String?>(root)

    private fun model() = CalDavViewModel(configStore, secrets, control, vaults)

    private fun connect(config: CalDavConfig = connected) {
        configStore.configs[root] = config
        secrets.values[root] = "heslo"
    }

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun saveStoresConnectionPerVaultAndPasswordSeparately() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = " $url ", user = "user@user.abc", intervalMinutes = 30) }
            model.onPasswordDraft("heslo")
            assertTrue(model.save())
            assertEquals(connected, configStore.configs[root])
            assertEquals("heslo", secrets.values[root])
            val state = model.state.value
            assertEquals(CalDavNotice.Saved, state.notice)
            assertEquals("", state.passwordDraft)
            assertTrue(state.hasPassword)
            assertFalse(state.dirty)
            assertEquals(listOf(root), control.rescheduled)
            // Uložení samo první synchronizaci nepotvrzuje.
            assertFalse(configStore.configs.getValue(root).firstApproved)
        }

    @Test
    fun saveRejectsIncompleteForm() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "http://git.example.ts.net/dav/") }
            assertFalse(model.save())
            assertEquals(
                listOf(CalDavProblem.HTTP_NOT_ALLOWED, CalDavProblem.NO_USER, CalDavProblem.NO_PASSWORD),
                model.state.value.formProblems,
            )
            assertTrue(configStore.configs.isEmpty())
        }

    @Test
    fun withoutVaultNothingIsSaved() =
        runTest {
            vaults.value = null
            val model = model()
            model.onForm { it.copy(url = url, user = "User") }
            model.onPasswordDraft("heslo")
            assertFalse(model.save())
            assertEquals(listOf(CalDavProblem.NO_VAULT), model.state.value.formProblems)
            assertTrue(secrets.values.isEmpty())
        }

    @Test
    fun otherVaultHasItsOwnConnection() =
        runTest {
            connect()
            val model = model()
            assertTrue(model.state.value.connected)
            vaults.value = "/storage/emulated/0/jiny"
            assertFalse(model.state.value.connected)
            assertEquals(CalDavForm(), model.state.value.form)
            assertFalse(model.state.value.hasPassword)
            vaults.value = root
            assertEquals(url, model.state.value.form.url)
        }

    @Test
    fun changingCalendarDropsApprovalAndMovingServerAsksPasswordAgain() =
        runTest {
            connect(connected.copy(firstApproved = true))
            val model = model()
            // Jiný kalendář na stejném serveru: heslo platí, potvrzení první synchronizace ne.
            model.onForm { it.copy(url = "https://git.example.ts.net/dav/jiny/") }
            assertTrue(model.save())
            assertFalse(configStore.configs.getValue(root).firstApproved)
            // Jiný server: uložené heslo se tam nepošle.
            model.onForm { it.copy(url = "https://dav.example.ts.net/dav/ukoly/") }
            assertFalse(model.save())
            assertEquals(listOf(CalDavProblem.PASSWORD_AGAIN), model.state.value.formProblems)
            model.check()
            assertTrue(control.logins.isEmpty())
            model.onPasswordDraft("nové heslo")
            assertTrue(model.save())
            assertEquals("nové heslo", secrets.values[root])
        }

    @Test
    fun changingOnlyIntervalKeepsApproval() =
        runTest {
            connect(connected.copy(firstApproved = true))
            val model = model()
            model.onForm { it.copy(intervalMinutes = 60) }
            assertTrue(model.save())
            assertEquals(connected.copy(firstApproved = true, intervalMinutes = 60), configStore.configs[root])
        }

    @Test
    fun findFillsAddressFromThePickedCalendar() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "https://git.example.ts.net", user = "User") }
            model.onPasswordDraft("heslo")
            control.found = listOf(CalDavCollection(url, "Úkoly"), CalDavCollection("https://git.example.ts.net/dav/prace/", "Práce"))
            model.find()
            assertEquals(CalDavLogin("https://git.example.ts.net", "User", "heslo", allowHttp = false), control.logins.single())
            assertEquals(2, model.state.value.calendars?.size)
            model.pickCalendar(control.found[0])
            assertNull(model.state.value.calendars)
            assertEquals(url, model.state.value.form.url)
            // Výběr nic neukládá.
            assertTrue(configStore.configs.isEmpty())
        }

    @Test
    fun findWithoutCalendarsAndWithErrorSaysSo() =
        runTest {
            connect()
            val model = model()
            model.find()
            assertEquals(CalDavNotice.NoneFound, model.state.value.notice)
            assertEquals("heslo", control.logins.single().password)
            control.failure = SamarException(ErrorCode.SYNC, "Server neodpovídá.")
            model.find()
            assertEquals(CalDavNotice.Text("Server neodpovídá.", bad = true), model.state.value.notice)
            assertNull(model.state.value.busy)
        }

    @Test
    fun checkShowsTheSentenceOfTheCore() =
        runTest {
            connect()
            val model = model()
            model.check()
            assertEquals(CalDavNotice.Text("Připojení funguje.", bad = false), model.state.value.notice)
            control.checkResult = CalDavCheck(ok = false, kind = "bad-login", message = "Server odmítl uživatele nebo heslo.")
            model.check()
            assertEquals(CalDavNotice.Text("Server odmítl uživatele nebo heslo.", bad = true), model.state.value.notice)
            // Ověření nic neukládá ani nespouští.
            assertTrue(control.runs.isEmpty())
        }

    @Test
    fun firstManualRunShowsPlanAndApprovalRunsForReal() =
        runTest {
            connect()
            control.answer = { run ->
                if (run.approveFirst) {
                    configStore.configs[root] = connected.copy(firstApproved = true)
                    CalDavReport(firstRun = true, uploaded = 2)
                } else {
                    CalDavReport(dryRun = true, firstRun = true, uploaded = 2)
                }
            }
            val model = model()
            model.syncNow()
            assertEquals(2, model.state.value.plan?.uploaded)
            assertNull(model.state.value.deletes)
            model.approvePlan()
            assertNull(model.state.value.plan)
            assertEquals(listOf(Run(root, false, emptyList()), Run(root, true, emptyList())), control.runs)
            assertTrue(model.state.value.saved?.firstApproved ?: false)
        }

    @Test
    fun cancellingPlanChangesNothing() =
        runTest {
            connect()
            control.answer = { CalDavReport(dryRun = true, firstRun = true, uploaded = 2) }
            val model = model()
            model.syncNow()
            model.dismissPlan()
            assertNull(model.state.value.plan)
            assertEquals(1, control.runs.size)
            // Plán čeká dál a klepnutí na stav ho ukáže bez dalšího běhu.
            model.openQuestion()
            assertEquals(2, model.state.value.plan?.uploaded)
            assertEquals(1, control.runs.size)
        }

    @Test
    fun manualRunAsksAboutHeldDeletesAndConfirmSendsExactlyThoseShown() =
        runTest {
            connect(connected.copy(firstApproved = true))
            val held = listOf(CalDavHeld("/cal/a.ics", "Nákup", local = false), CalDavHeld("/cal/b.ics", "Zavolat", local = true))
            control.answer = { run -> if (run.confirmedDeletes.isEmpty()) CalDavReport(heldDeletes = held) else CalDavReport(deletedRemote = 1, cancelledLocal = 1) }
            val model = model()
            model.syncNow()
            assertEquals(held, model.state.value.deletes)
            model.confirmDeletes()
            assertNull(model.state.value.deletes)
            assertEquals(Run(root, false, listOf("/cal/a.ics", "/cal/b.ics")), control.runs.last())
        }

    @Test
    fun notNowKeepsDeletesWaiting() =
        runTest {
            connect(connected.copy(firstApproved = true))
            val held = listOf(CalDavHeld("/cal/a.ics", "Nákup", local = false))
            control.answer = { CalDavReport(heldDeletes = held) }
            val model = model()
            model.syncNow()
            model.dismissDeletes()
            assertNull(model.state.value.deletes)
            assertEquals(1, control.runs.size)
            assertEquals(held, model.state.value.last?.report?.heldDeletes)
            // Klepnutí na stav otevře dotaz znovu, bez dalšího běhu.
            model.openQuestion()
            assertEquals(held, model.state.value.deletes)
            assertEquals(1, control.runs.size)
        }

    @Test
    fun backgroundRunNeverOpensDialog() =
        runTest {
            connect(connected.copy(firstApproved = true))
            val model = model()
            val held = listOf(CalDavHeld("/cal/a.ics", "Nákup", local = false))
            control.last.value =
                mapOf(root to CalDavRecord(root, LocalDateTime.of(2026, 12, 17, 8, 30, 0), SyncTrigger.PERIODIC, report = CalDavReport(heldDeletes = held)))
            assertEquals(held, model.state.value.last?.report?.heldDeletes)
            assertNull(model.state.value.deletes)
            assertNull(model.state.value.plan)
        }

    @Test
    fun afterAppStartEarlierStateIsShownAndTapRunsManualSyncThatAsks() =
        runTest {
            connect(connected.copy(firstApproved = true))
            control.earlierResult = CalDavEarlier(atMillis = 1_797_496_200_000, held = 2, cancels = true)
            val held = listOf(CalDavHeld("/cal/a.ics", "Nákup", local = true), CalDavHeld("/cal/b.ics", "Zavolat", local = true))
            control.answer = { CalDavReport(heldDeletes = held) }
            val model = model()
            assertEquals(control.earlierResult, model.state.value.earlier)
            assertNull(model.state.value.last)
            assertNull(model.state.value.deletes)
            model.openQuestion()
            assertEquals(listOf(Run(root, false, emptyList())), control.runs)
            assertEquals(held, model.state.value.deletes)
        }

    @Test
    fun syncNowSavesDirtyFormFirstAndRefusesIncompleteOne() =
        runTest {
            val model = model()
            model.syncNow()
            assertTrue(control.runs.isEmpty())
            assertTrue(CalDavProblem.NO_URL in model.state.value.formProblems)
            model.onForm { it.copy(url = url, user = "user@user.abc") }
            model.onPasswordDraft("heslo")
            model.syncNow()
            assertEquals(1, control.runs.size)
            assertEquals(url, configStore.configs.getValue(root).url)
        }

    @Test
    fun runningTaskSyncIsReported() =
        runTest {
            connect()
            control.answer = { null }
            val model = model()
            model.syncNow()
            assertEquals(CalDavNotice.AlreadyRunning, model.state.value.notice)
            control.running.value = root
            assertTrue(model.state.value.running)
            model.syncNow()
            assertEquals(1, control.runs.size)
            control.running.value = "/storage/emulated/0/jiny"
            assertFalse(model.state.value.running)
        }

    @Test
    fun disconnectRemovesConnectionAndPasswordOfThisVaultOnly() =
        runTest {
            connect()
            val other = "/storage/emulated/0/jiny"
            configStore.configs[other] = connected
            secrets.values[other] = "jiné heslo"
            val model = model()
            model.askDisconnect()
            assertTrue(model.state.value.confirmDisconnect)
            model.disconnect()
            val state = model.state.value
            assertFalse(state.connected)
            assertFalse(state.confirmDisconnect)
            assertEquals(CalDavForm(), state.form)
            assertEquals(CalDavNotice.Disconnected, state.notice)
            assertEquals(setOf(other), configStore.configs.keys)
            assertEquals(mapOf(other to "jiné heslo"), secrets.values)
        }
}
