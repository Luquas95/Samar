package io.github.luquas95.samar.sync

import io.github.luquas95.samar.core.ModuleIds
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private class FakeModuleStore : SyncModuleStore {
    val off = mutableSetOf<String>()

    override fun isOn(root: String): Boolean = root !in off

    override fun set(root: String, on: Boolean) {
        if (on) off -= root else off += root
    }
}

private class FakeSchedule : SyncSchedule {
    val calls = mutableListOf<String>()

    override fun apply(config: SyncConfig, configured: Boolean) {
        calls += "apply ${config.intervalMinutes} $configured"
    }

    override fun cancelAll() {
        calls += "cancel"
    }
}

class SyncModuleTest {
    private val root = "/storage/emulated/0/projekty"
    private val config = SyncConfig(vaultRoot = root, url = "https://dav.example.ts.net/projekty/", intervalMinutes = 30)
    private val configStore = FakeConfigStore(config)
    private val store = FakeModuleStore()
    private val schedule = FakeSchedule()
    private val gate = SyncModuleGate(configStore, store, schedule, isConfigured = { true })
    private val on = setOf(ModuleIds.TASKS, ModuleIds.SYNC)
    private val off = setOf(ModuleIds.TASKS)

    @Test
    fun turningModuleOffCancelsAndOnReschedules() {
        gate.modulesLoaded(root, off)
        assertEquals(listOf("cancel"), schedule.calls)
        gate.modulesLoaded(root, on)
        assertEquals(listOf("cancel", "apply 30 true"), schedule.calls)
        // Připojení zůstává uložené.
        assertEquals(config, configStore.config)
    }

    @Test
    fun unchangedModuleDoesNotTouchSchedule() {
        gate.modulesLoaded(root, on)
        gate.modulesLoaded(root, off)
        gate.modulesLoaded(root, off)
        assertEquals(listOf("cancel"), schedule.calls)
    }

    @Test
    fun otherVaultDoesNotStopSync() =
        runTest {
            gate.modulesLoaded("/storage/emulated/0/jiny", off)
            assertTrue(schedule.calls.isEmpty())
            var ran = false
            gate.runIfOn { ran = true }
            assertTrue(ran)
        }

    @Test
    fun startAndSaveWithModuleOffOnlyCancel() {
        store.off += root
        gate.reschedule(config, configured = true)
        assertEquals(listOf("cancel"), schedule.calls)
    }

    @Test
    fun workerSkipsRunWhenModuleIsOff() =
        runTest {
            var runs = 0
            gate.runIfOn { runs++ }
            assertEquals(1, runs)
            gate.modulesLoaded(root, off)
            assertFalse(store.isOn(root))
            gate.runIfOn { runs++ }
            assertEquals(1, runs)
        }
}
