package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.ModuleToggleResult
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.ToggleStatus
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

/** Registr modulů v paměti se závislostmi jako v jádru (vypnutí závislého vyžaduje potvrzení). */
internal class FakeModulesBackend : ModulesBackend {
    val modules =
        linkedMapOf(
            "tasks" to ModuleInfo("tasks", "Úkoly", "Stavy úkolů.", emptyList(), enabled = true),
            "task-views" to ModuleInfo("task-views", "Pohledy na úkoly", "", listOf("tasks"), enabled = true),
            "graph" to ModuleInfo("graph", "Graf", "", emptyList(), enabled = true),
        )
    var applied = 0
    var fail: SamarException? = null
    val calls = mutableListOf<Triple<String, Boolean, Boolean>>()

    override suspend fun modules(): List<ModuleInfo> {
        fail?.let { throw it }
        return modules.values.toList()
    }

    override suspend fun setModule(id: String, enabled: Boolean, force: Boolean): ModuleToggleResult {
        fail?.let { throw it }
        calls += Triple(id, enabled, force)
        val module = modules[id] ?: return ModuleToggleResult(ToggleStatus.UNKNOWN_MODULE)
        if (!enabled) {
            val dependents = modules.values.filter { it.enabled && id in it.depends }.map { it.id }
            if (dependents.isNotEmpty() && !force) return ModuleToggleResult(ToggleStatus.NEEDS_CONFIRMATION, dependents = dependents)
            dependents.forEach { modules[it] = modules.getValue(it).copy(enabled = false) }
            modules[id] = module.copy(enabled = false)
            return ModuleToggleResult(ToggleStatus.DONE, changed = listOf(id) + dependents)
        }
        val changed = (module.depends + id).filter { modules[it]?.enabled == false }
        changed.forEach { modules[it] = modules.getValue(it).copy(enabled = true) }
        return ModuleToggleResult(ToggleStatus.DONE, changed = changed, warnings = listOf("pozor"))
    }

    override suspend fun applied() {
        applied++
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class ModulesViewModelTest {
    private val backend = FakeModulesBackend()

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun viewModel() = ModulesViewModel(MutableStateFlow<ModulesBackend?>(backend))

    @Test
    fun loadsModulesAndSplitsDesktopOnly() =
        runTest {
            val state = viewModel().state.value
            assertFalse(state.loading)
            assertEquals(listOf("tasks", "task-views"), state.android.map { it.id })
            assertEquals(listOf("graph"), state.desktopOnly.map { it.id })
            assertEquals(3, state.enabledCount)
        }

    @Test
    fun withoutVaultThereIsNothingToLoad() =
        runTest {
            val state = ModulesViewModel(MutableStateFlow<ModulesBackend?>(null)).state.value
            assertFalse(state.hasVault)
            assertTrue(state.modules.isEmpty())
        }

    @Test
    fun switchingOffAModuleWithoutDependentsAppliesIt() =
        runTest {
            val model = viewModel()
            model.toggle("graph", false)
            assertFalse(model.state.value.modules.first { it.id == "graph" }.enabled)
            assertEquals(1, backend.applied)
            assertNull(model.state.value.saving)
        }

    @Test
    fun switchingOffADependencyAsksFirst() =
        runTest {
            val model = viewModel()
            model.toggle("tasks", false)
            val confirm = model.state.value.confirm
            assertEquals(ModuleConfirm("tasks", "Úkoly", listOf("Pohledy na úkoly")), confirm)
            assertTrue(model.state.value.modules.first { it.id == "tasks" }.enabled)
            assertEquals(0, backend.applied)
            model.confirmOff()
            assertNull(model.state.value.confirm)
            assertEquals(Triple("tasks", false, true), backend.calls.last())
            assertFalse(model.state.value.modules.first { it.id == "task-views" }.enabled)
            assertEquals(1, backend.applied)
        }

    @Test
    fun switchingOnShowsWarnings() =
        runTest {
            backend.modules["graph"] = backend.modules.getValue("graph").copy(enabled = false)
            val model = viewModel()
            model.toggle("graph", true)
            assertTrue(model.state.value.modules.first { it.id == "graph" }.enabled)
            assertEquals(listOf("pozor"), model.state.value.warnings)
        }

    @Test
    fun errorIsReportedOnce() =
        runTest {
            val model = viewModel()
            backend.fail = SamarException(ErrorCode.CONFIG, "Nejde zapsat.")
            model.toggle("graph", false)
            assertEquals(UiError("Nejde zapsat.", ErrorCode.CONFIG), model.state.value.error)
            model.errorShown()
            assertNull(model.state.value.error)
        }

    @Test
    fun loadErrorKeepsTheScreen() =
        runTest {
            backend.fail = SamarException(ErrorCode.IO, "Disk.")
            val state = viewModel().state.value
            assertEquals(UiError("Disk.", ErrorCode.IO), state.loadError)
        }
}
