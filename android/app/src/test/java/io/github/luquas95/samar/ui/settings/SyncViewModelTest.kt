package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.SyncReport
import io.github.luquas95.samar.sync.FakeConfigStore
import io.github.luquas95.samar.sync.FakeSecrets
import io.github.luquas95.samar.sync.FakeStateStorage
import io.github.luquas95.samar.sync.ManualWorkState
import io.github.luquas95.samar.sync.RecordKind
import io.github.luquas95.samar.sync.SecretKind
import io.github.luquas95.samar.sync.SyncConfig
import io.github.luquas95.samar.sync.SyncProblem
import io.github.luquas95.samar.sync.SyncRecord
import io.github.luquas95.samar.sync.SyncRunner
import io.github.luquas95.samar.sync.SyncState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private class FakeControl : SyncControl {
    override val manualState = MutableStateFlow(ManualWorkState.IDLE)
    var runs = 0
    var cancels = 0
    val scheduled = mutableListOf<Pair<SyncConfig, Boolean>>()

    override fun runNow() {
        runs++
    }

    override fun cancelManual() {
        cancels++
    }

    override fun reschedule(config: SyncConfig, configured: Boolean) {
        scheduled += config to configured
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class SyncViewModelTest {
    private val root = "/storage/emulated/0/projekty"
    private val configStore = FakeConfigStore()
    private val secrets = FakeSecrets()
    private val storage = FakeStateStorage()
    private val control = FakeControl()
    private val backend = FakeSettingsBackend()
    private val vaults = MutableStateFlow<SyncVault?>(SyncVault(root, backend))

    private fun model(): SyncViewModel {
        val runner = SyncRunner(configStore, secrets, storage, call = { _, _ -> SyncReport() }, afterSync = {})
        return SyncViewModel(configStore, secrets, runner, control, vaults)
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
    fun globalConfigFromDesktopKeysPrefillsForm() {
        val global =
            buildJsonObject {
                putJsonObject("sync") {
                    put("url", "https://dav.example.ts.net/projekty/")
                    put("user", "user@user.abc")
                    put("allow-http", true)
                    put("interval", 50)
                }
            }
        val form = formFromGlobal(global)
        assertEquals("https://dav.example.ts.net/projekty/", form?.url)
        assertEquals("user@user.abc", form?.user)
        assertEquals(true, form?.allowHttp)
        assertEquals(60, form?.intervalMinutes)
        assertNull(formFromGlobal(buildJsonObject { putJsonObject("sync") { put("user", "user@user.abc") } }))
    }

    @Test
    fun intervalSnapsToOffer() {
        assertEquals(0, nearestInterval(0))
        assertEquals(15, nearestInterval(1))
        assertEquals(1440, nearestInterval(10_000))
        assertEquals(120, nearestInterval(110))
    }

    @Test
    fun leavingWithoutEditsDoesNotAsk() =
        runTest {
            configStore.config = SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/projekty/", user = "user@user.abc")
            val model = model()
            assertFalse(model.state.value.unsavedEdits)
            assertTrue(model.requestLeave())
            assertFalse(model.state.value.confirmLeave)
        }

    @Test
    fun leavingWithEditsAsksAndStayKeepsThem() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "https://dav.example.ts.net/projekty/") }
            assertTrue(model.state.value.unsavedEdits)
            assertFalse(model.requestLeave())
            assertTrue(model.state.value.confirmLeave)
            model.stay()
            assertFalse(model.state.value.confirmLeave)
            assertEquals("https://dav.example.ts.net/projekty/", model.state.value.form.url)
            assertTrue(model.state.value.unsavedEdits)
        }

    @Test
    fun discardReturnsFormToSavedState() =
        runTest {
            configStore.config = SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/projekty/", user = "user@user.abc")
            val model = model()
            model.onForm { it.copy(user = "User", wifiOnly = false) }
            model.onPasswordDraft("heslo")
            assertFalse(model.requestLeave())
            model.discardEdits()
            val state = model.state.value
            assertFalse(state.confirmLeave)
            assertFalse(state.unsavedEdits)
            assertEquals("user@user.abc", state.form.user)
            assertEquals("", state.passwordDraft)
            assertTrue(secrets.values.isEmpty())
            assertTrue(model.requestLeave())
        }

    @Test
    fun typedPasswordAloneCountsAsUnsaved() =
        runTest {
            val model = model()
            model.onPassphraseDraft("tajné heslo")
            assertFalse(model.requestLeave())
            assertTrue(model.state.value.confirmLeave)
        }

    @Test
    fun savedFormLeavesWithoutAsking() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "https://dav.example.ts.net/projekty/", user = "user@user.abc") }
            model.onPasswordDraft("heslo")
            model.save()
            assertEquals(SaveOutcome.Saved, model.state.value.saveOutcome)
            assertFalse(model.state.value.unsavedEdits)
            assertTrue(model.requestLeave())
        }

    @Test
    fun prefillFromGlobalConfigIsNotAnEdit() =
        runTest {
            backend.globalConfig =
                buildJsonObject {
                    putJsonObject("sync") {
                        put("url", "https://dav.example.ts.net/projekty/")
                        put("user", "user@user.abc")
                    }
                }
            val model = model()
            assertEquals("https://dav.example.ts.net/projekty/", model.state.value.form.url)
            assertFalse(model.state.value.unsavedEdits)
            assertTrue(model.requestLeave())
        }

    @Test
    fun saveRejectsIncompleteForm() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "ftp://dav.example.ts.net") }
            model.save()
            assertEquals(
                listOf(SyncProblem.BAD_URL, SyncProblem.NO_USER, SyncProblem.NO_PASSWORD),
                model.state.value.formProblems,
            )
            assertEquals(SyncConfig(), configStore.config)
        }

    @Test
    fun saveStoresSecretsSeparatelyAndMirrorsToGlobal() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = " https://dav.example.ts.net/projekty/ ", user = "user@user.abc", intervalMinutes = 30) }
            model.onPasswordDraft("heslo")
            model.save()
            val state = model.state.value
            assertEquals(SaveOutcome.Saved, state.saveOutcome)
            assertEquals("https://dav.example.ts.net/projekty/", configStore.config.url)
            assertEquals(root, configStore.config.vaultRoot)
            assertEquals("heslo", secrets.values[SecretKind.PASSWORD])
            assertEquals("", state.passwordDraft)
            assertTrue(state.hasPassword)
            assertFalse(state.dirty)
            // Do config.toml jdou jen volby bez hesel.
            val keys = backend.writes.map { it.second }
            assertEquals(listOf("sync.url", "sync.user", "sync.allow-http", "sync.encrypt", "sync.interval", "sync.settings"), keys)
            assertTrue(backend.writes.all { it.first == ConfigScope.GLOBAL })
            assertTrue(backend.writes.none { it.third == JsonPrimitive("heslo") })
            assertEquals(configStore.config to true, control.scheduled.last())
        }

    @Test
    fun syncNowSavesDirtyFormFirst() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "https://dav.example.ts.net/projekty", user = "user@user.abc") }
            model.onPasswordDraft("heslo")
            model.syncNow()
            assertEquals(1, control.runs)
            assertEquals("https://dav.example.ts.net/projekty", configStore.config.url)
        }

    @Test
    fun syncNowWithoutSettingsShowsProblems() =
        runTest {
            val model = model()
            model.syncNow()
            assertEquals(0, control.runs)
            assertTrue(SyncProblem.NO_URL in model.state.value.formProblems)
        }

    @Test
    fun syncNowWithoutPasswordSaysSoAtTheButton() =
        runTest {
            configStore.config = SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/a", user = "user@user.abc")
            val model = model()
            model.syncNow()
            assertEquals(0, control.runs)
            val first = model.state.value.refusal
            assertEquals(SyncProblem.NO_PASSWORD, first?.problem)
            assertEquals(SyncField.PASSWORD, first?.let { fieldOf(it.problem) })
            // Další klepnutí skočí na pole znovu, psaní hlášku smaže.
            model.syncNow()
            assertTrue(model.state.value.refusal != first)
            model.onPasswordDraft("heslo")
            assertNull(model.state.value.refusal)
            model.syncNow()
            assertNull(model.state.value.refusal)
            assertEquals(1, control.runs)
        }

    @Test
    fun syncNowReportsProblemsOfDirtyForm() =
        runTest {
            val model = model()
            model.onForm { it.copy(url = "https://dav.example.ts.net/a") }
            model.syncNow()
            assertEquals(SyncProblem.NO_USER, model.state.value.refusal?.problem)
            assertEquals(0, control.runs)
        }

    @Test
    fun changingServerResetsApproval() =
        runTest {
            configStore.config = SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/a", user = "user@user.abc")
            secrets.values[SecretKind.PASSWORD] = "heslo"
            storage.state = SyncState(approvedUrl = "https://dav.example.ts.net/a")
            val model = model()
            model.onForm { it.copy(url = "https://dav.example.ts.net/b") }
            model.save()
            assertNull(storage.state.approvedUrl)
        }

    @Test
    fun approvingPlanRunsSync() =
        runTest {
            storage.state =
                SyncState(
                    last =
                        SyncRecord(
                            finishedAt = "2026-12-17T08:30:00",
                            kind = RecordKind.PLAN,
                            url = "https://dav.example.ts.net/projekty",
                            report = SyncReport(dryRun = true),
                        ),
                )
            val model = model()
            model.approvePlan()
            assertEquals("https://dav.example.ts.net/projekty", storage.state.approvedUrl)
            assertEquals(1, control.runs)
        }

    @Test
    fun heldDeletesCanBeConfirmedOrDeclined() =
        runTest {
            storage.state =
                SyncState(
                    last =
                        SyncRecord(
                            finishedAt = "2026-12-17T08:30:00",
                            kind = RecordKind.HELD_DELETES,
                            report = SyncReport(heldDeletes = listOf("a.md")),
                        ),
                )
            val model = model()
            model.confirmDeletes()
            assertEquals(listOf("a.md"), storage.state.confirmedDeletes)
            assertEquals(1, control.runs)
            model.declineDeletes()
            assertEquals(listOf("a.md"), storage.state.declinedDeletes)
            assertTrue(model.state.value.sync.pendingDeletes.isEmpty())
        }

    @Test
    fun forgettingPasswordUnschedules() =
        runTest {
            configStore.config =
                SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/a", user = "user@user.abc", intervalMinutes = 60)
            secrets.values[SecretKind.PASSWORD] = "heslo"
            val model = model()
            model.forgetSecret(SecretKind.PASSWORD)
            assertFalse(model.state.value.hasPassword)
            assertEquals(false, control.scheduled.last().second)
        }
}
