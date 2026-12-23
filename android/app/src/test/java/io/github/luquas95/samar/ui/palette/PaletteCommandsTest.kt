package io.github.luquas95.samar.ui.palette

import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.navigation.SearchTab
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PaletteCommandsTest {
    /** Popisky jako v `strings_palette.xml` (jen pro hledání). */
    private val labels =
        mapOf(
            PaletteCommand.TASKS to "Úkoly",
            PaletteCommand.TAGS to "Tagy",
            PaletteCommand.TRASH to "Koš",
            PaletteCommand.DAILY to "Dnešní denní poznámka",
            PaletteCommand.HISTORY to "Historie verzí",
            PaletteCommand.SETTINGS to "Nastavení",
        )

    private fun label(command: PaletteCommand) = labels[command] ?: command.name

    @Test
    fun wireJeJedinecnyAZpetDohledatelny() {
        val wires = PaletteCommand.entries.map { it.wire }
        assertEquals(wires.size, wires.toSet().size)
        PaletteCommand.entries.forEach { assertEquals(it, PaletteCommand.fromWire(it.wire)) }
        assertNull(PaletteCommand.fromWire("nic"))
        assertNull(PaletteCommand.fromWire(null))
    }

    @Test
    fun bezPoznamkyChybiPrikazyPoznamky() {
        val commands = PaletteCommands.available(null, hasNote = false)
        assertTrue(commands.none { it.needsNote })
        assertTrue(PaletteCommand.TRASH in commands)
        assertTrue(PaletteCommands.available(null, hasNote = true).containsAll(PaletteCommand.entries))
    }

    @Test
    fun vypnutyModulPrikazSkryje() {
        val enabled = setOf(ModuleIds.TAGS)
        val commands = PaletteCommands.available(enabled, hasNote = true)
        assertTrue(PaletteCommand.TAGS in commands)
        assertFalse(PaletteCommand.HISTORY in commands)
        assertFalse(PaletteCommand.DAILY in commands)
        assertFalse(PaletteCommand.EXPORT_PDF in commands)
        // Jádro (bez modulu) zůstává vždy.
        assertTrue(PaletteCommand.SETTINGS in commands)
        assertTrue(PaletteCommand.MODULES in commands)
        assertTrue(PaletteCommand.TRASH in commands)
    }

    @Test
    fun hledaniBezDiakritiky() {
        val all = PaletteCommands.available(null, hasNote = true)
        assertEquals(PaletteCommand.TASKS, PaletteCommands.filter(all, "ukol", ::label).first())
        assertEquals(PaletteCommand.TRASH, PaletteCommands.filter(all, "KOŠ", ::label).first())
        assertTrue(PaletteCommand.HISTORY in PaletteCommands.filter(all, "verzí", ::label))
    }

    @Test
    fun vsechnaSlovaMusiSedet() {
        val all = PaletteCommands.available(null, hasNote = true)
        assertEquals(listOf(PaletteCommand.DAILY), PaletteCommands.filter(all, "denni pozn", ::label))
        assertTrue(PaletteCommands.filter(all, "denni xyz", ::label).isEmpty())
    }

    @Test
    fun hledaniPodleKlicovychSlov() {
        val all = PaletteCommands.available(null, hasNote = true)
        assertTrue(PaletteCommand.TAGS in PaletteCommands.filter(all, "stitky", ::label))
    }

    @Test
    fun shodaNaZacatkuPopiskuJdePrvni() {
        val all = listOf(PaletteCommand.SETTINGS, PaletteCommand.TAGS)
        // „ta“ je uvnitř „Nastavení“ i na začátku „Tagy“.
        assertEquals(listOf(PaletteCommand.TAGS, PaletteCommand.SETTINGS), PaletteCommands.filter(all, "ta", ::label))
    }

    @Test
    fun prazdnyDotazVratiVse() {
        val all = PaletteCommands.available(null, hasNote = false)
        assertEquals(all, PaletteCommands.filter(all, "  ", ::label))
    }

    @Test
    fun foldOdstraniDiakritiku() {
        assertEquals("prilis zlutoucky kun", PaletteCommands.fold("Příliš žluťoučký kůň"))
    }

    @Test
    fun cileNavigace() {
        assertEquals(Route.Trash, destinationOf(PaletteCommand.TRASH, null))
        assertEquals(Route.History("projekty/a.md"), destinationOf(PaletteCommand.HISTORY, "projekty/a.md"))
        assertNull(destinationOf(PaletteCommand.HISTORY, null))
        assertEquals(Route.InsertTemplate("a.md"), destinationOf(PaletteCommand.TEMPLATE, "a.md"))
        assertNull(destinationOf(PaletteCommand.OUTLINE, "a.md"))
        // Tagy jsou záložka obrazovky Hledání (HLE-2), Hledání otevře záložku Text.
        assertEquals(Route.Search(tab = SearchTab.TAGS), destinationOf(PaletteCommand.TAGS, null))
        assertEquals(Route.Search(), destinationOf(PaletteCommand.SEARCH, null))
        assertEquals(Route.Search(query = null, tab = SearchTab.TEXT, tag = null), Route.Search())
        // Každý příkaz s navigací má cíl (s poznámkou).
        PaletteCommand.entries
            .filter { it.target == PaletteTarget.NAVIGATE }
            .forEach { assertTrue(it.name, destinationOf(it, "a.md") != null) }
    }
}
