package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorTapTest {
    @Test
    fun taskBoxHitHasHorizontalSlop() {
        // Zaškrtávátko `[ ]` od x = 40 do 70, rezerva 33 px do stran.
        assertTrue(hitsTaskBox(10f, 40f, 70f, 33f))
        assertTrue(hitsTaskBox(100f, 40f, 70f, 33f))
        assertFalse(hitsTaskBox(5f, 40f, 70f, 33f))
        assertFalse(hitsTaskBox(104f, 40f, 70f, 33f))
        // Zprava doleva (RTL) stejně.
        assertTrue(hitsTaskBox(55f, 70f, 40f, 0f))
    }

    @Test
    fun linkTapWithoutTypingAlwaysOpens() {
        // Pole bez fokusu nebo se zavřenou klávesnicí: otevře se, i když v odkazu kurzor je
        // (návrat Zpět, pozice obnovená po rychlém přepínání).
        assertTrue(opensLink(10, 20, cursor = 2, editing = false))
        assertTrue(opensLink(10, 20, cursor = 15, editing = false))
        assertTrue(opensLink(10, 20, cursor = 10, editing = false))
    }

    @Test
    fun linkTapWhileTypingOpensOnlyWithCursorOutside() {
        assertTrue(opensLink(10, 20, cursor = 2, editing = true))
        assertTrue(opensLink(10, 20, cursor = 21, editing = true))
        assertFalse(opensLink(10, 20, cursor = 15, editing = true))
        assertFalse(opensLink(10, 20, cursor = 20, editing = true))
    }

    @Test
    fun newNoteGetsKeyboardEvenWithTemplateText() {
        assertTrue(focusesOnOpen(length = 0, startWriting = false))
        assertTrue(focusesOnOpen(length = 120, startWriting = true))
        assertFalse(focusesOnOpen(length = 120, startWriting = false))
    }

    @Test
    fun tagOpensOnlyWithCursorOutside() {
        assertTrue(opensTag(10, 14, cursor = 0))
        assertFalse(opensTag(10, 14, cursor = 12))
    }
}
