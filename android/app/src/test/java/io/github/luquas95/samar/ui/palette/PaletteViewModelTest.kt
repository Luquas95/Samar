package io.github.luquas95.samar.ui.palette

import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.tasks.MainDispatcherRule
import java.time.LocalDateTime
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

private class FakePaletteBackend : PaletteBackend {
    var daily = PeriodicNote("denik/2026-12-18.md", exists = false, template = "denni")
    var createdTemplate: String? = null
    var folderExists = false
    var renderError: ErrorCode? = null
    var cursor: Int? = null
    val calls = mutableListOf<String>()
    val saved = mutableMapOf<String, String>()

    override suspend fun dailyNote(now: LocalDateTime): PeriodicNote {
        calls += "daily:${now.toLocalDate()}"
        return daily
    }

    override suspend fun createFolder(path: String) {
        calls += "folder:$path"
        if (folderExists) throw SamarException(ErrorCode.ALREADY_EXISTS, "existuje")
    }

    override suspend fun createNote(path: String): CreatedNote {
        calls += "create:$path"
        return CreatedNote(path, createdTemplate)
    }

    override suspend fun renderTemplate(template: String, notePath: String, now: LocalDateTime): RenderedTemplate {
        calls += "render:$template"
        renderError?.let { throw SamarException(it, "šablona selhala") }
        return RenderedTemplate("# $notePath\n", cursor = cursor)
    }

    override suspend fun saveNote(path: String, text: String) {
        calls += "save:$path"
        saved[path] = text
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class PaletteViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val backend = FakePaletteBackend()
    private val modules = MutableStateFlow<Set<String>?>(null)
    private val now = LocalDateTime.of(2026, 12, 18, 9, 0)

    private fun viewModel(hasNote: Boolean = true, vault: PaletteBackend? = backend) =
        PaletteViewModel({ vault }, modules, hasNote, clock = { now })

    @Test
    fun prikazyPodleModuluANoty() =
        runTest(main.dispatcher) {
            val vm = viewModel(hasNote = false)
            advanceUntilIdle()
            assertTrue(vm.state.value.commands.none { it.needsNote })
            modules.value = setOf(ModuleIds.TAGS)
            advanceUntilIdle()
            assertFalse(PaletteCommand.CALENDAR in vm.state.value.commands)
            assertTrue(PaletteCommand.TAGS in vm.state.value.commands)
        }

    @Test
    fun existujiciDenniPoznamkuJenOtevre() =
        runTest(main.dispatcher) {
            backend.daily = PeriodicNote("denik/2026-12-18.md", exists = true)
            val vm = viewModel()
            vm.openDaily()
            advanceUntilIdle()
            assertEquals(PaletteEvent.OpenNote("denik/2026-12-18.md"), vm.events.first())
            assertEquals(listOf("daily:2026-12-18"), backend.calls)
        }

    @Test
    fun chybejiciDenniPoznamkuZalozeSeSablonou() =
        runTest(main.dispatcher) {
            backend.folderExists = true
            val vm = viewModel()
            vm.openDaily()
            advanceUntilIdle()
            assertEquals(PaletteEvent.OpenNote("denik/2026-12-18.md", created = true), vm.events.first())
            assertEquals(
                listOf("daily:2026-12-18", "folder:denik", "create:denik/2026-12-18.md", "render:denni", "save:denik/2026-12-18.md"),
                backend.calls,
            )
            assertEquals("# denik/2026-12-18.md\n", backend.saved["denik/2026-12-18.md"])
            assertFalse(vm.state.value.busy)
        }

    @Test
    fun kurzorSablonySePredaEditoru() =
        runTest(main.dispatcher) {
            backend.cursor = 2
            val vm = viewModel()
            vm.openDaily()
            advanceUntilIdle()
            assertEquals(PaletteEvent.OpenNote("denik/2026-12-18.md", created = true, cursor = 2), vm.events.first())
        }

    @Test
    fun chybaSablonyPoznamkuNezrusi() =
        runTest(main.dispatcher) {
            backend.renderError = ErrorCode.TEMPLATE
            val vm = viewModel()
            vm.openDaily()
            advanceUntilIdle()
            assertEquals(PaletteEvent.OpenNote("denik/2026-12-18.md", "šablona selhala", created = true), vm.events.first())
        }

    @Test
    fun bezVaultuOhlasiChybu() =
        runTest(main.dispatcher) {
            val vm = viewModel(vault = null)
            vm.openDaily()
            assertEquals(PaletteEvent.NoVault, vm.events.first())
        }

    @Test
    fun dotazSeUlozi() =
        runTest(main.dispatcher) {
            val vm = viewModel()
            vm.setQuery("ukol")
            assertEquals("ukol", vm.state.value.query)
        }
}
