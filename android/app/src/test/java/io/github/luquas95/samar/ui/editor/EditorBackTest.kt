package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.text.TextRange
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Zpět v editoru (E1): poznámka otevřená z odkazu, Zpět vrátí na zdrojovou poznámku s kurzorem
 * v odkazu. Dřív se tím ukázala lišta návrhů a první Zpět ji jen zavřel, takže zdrojová poznámka
 * vypadala, jako by byla v historii dvakrát.
 */
class EditorBackTest {
    private fun back(completionShown: Boolean, reading: Boolean = false, findOpen: Boolean = false, outlineOpen: Boolean = false) =
        editorBackAction(reading = reading, findOpen = findOpen, completionShown = completionShown, outlineOpen = outlineOpen)

    @Test
    fun returningWithCursorInLinkLeavesOnFirstBack() {
        // Po návratu Zpět (nebo po rychlém přepínání s obnovenou pozicí) pole nemá fokus.
        val cursorInLink = TextRange(15)
        val shown = completionAllowed(loaded = true, fieldFocused = false, selection = cursorInLink)
        assertFalse(shown)
        assertEquals(EditorBackAction.LEAVE, back(completionShown = shown))
    }

    @Test
    fun completionWhileTypingIsClosedFirst() {
        val shown = completionAllowed(loaded = true, fieldFocused = true, selection = TextRange(15))
        assertTrue(shown)
        assertEquals(EditorBackAction.DISMISS_COMPLETION, back(completionShown = shown))
        // Po zavření návrhů další Zpět editor opustí.
        assertEquals(EditorBackAction.LEAVE, back(completionShown = false))
    }

    @Test
    fun completionNeedsLoadedNoteAndCollapsedCursor() {
        assertFalse(completionAllowed(loaded = false, fieldFocused = true, selection = TextRange(15)))
        assertFalse(completionAllowed(loaded = true, fieldFocused = true, selection = TextRange(12, 15)))
    }

    @Test
    fun findAndReadingAreClosedBeforeLeaving() {
        assertEquals(EditorBackAction.CLOSE_FIND, back(completionShown = false, findOpen = true))
        assertEquals(EditorBackAction.DISMISS_COMPLETION, back(completionShown = true, findOpen = true))
        assertEquals(EditorBackAction.LEAVE_READING, back(completionShown = false, reading = true))
        assertEquals(EditorBackAction.CLOSE_FIND, back(completionShown = false, reading = true, findOpen = true))
        // Osnova ve čtení má vlastní spodní panel, ten Zpět obslouží sám.
        assertEquals(EditorBackAction.NONE, back(completionShown = false, reading = true, outlineOpen = true))
    }
}
