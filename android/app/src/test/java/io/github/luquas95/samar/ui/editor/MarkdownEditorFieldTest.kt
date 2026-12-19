package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.text.TextRange
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkdownEditorFieldTest {
    @Test
    fun taskTouchAreaStaysOnItsLine() {
        // Řádek vysoký 49 px (jako na telefonu), zaškrtávátko `[ ]` od x = 40 do 70.
        val box = Rect(40f, 100f, 70f, 149f)
        val area = taskTouchArea(box, horizontalSlop = 33f)
        // Do stran štědře…
        assertTrue(area.contains(Offset(10f, 120f)))
        assertTrue(area.contains(Offset(100f, 120f)))
        // …ale klepnutí na řádek nad úkolem ani pod ním úkol nepřepne.
        assertFalse(area.contains(Offset(55f, 90f)))
        assertFalse(area.contains(Offset(55f, 160f)))
    }

    @Test
    fun linkTapWithoutTypingAlwaysOpens() {
        val link = StyleRun(10, 20, StyleKind.LINK, bold = false, italic = false)
        // Pole bez fokusu nebo se zavřenou klávesnicí: otevře se, i když v odkazu kurzor je
        // (návrat Zpět, pozice obnovená po rychlém přepínání, výběr uvnitř).
        assertTrue(opensLink(link, TextRange(2), editing = false))
        assertTrue(opensLink(link, TextRange(15), editing = false))
        assertTrue(opensLink(link, TextRange(10), editing = false))
        assertTrue(opensLink(link, TextRange(12, 15), editing = false))
    }

    @Test
    fun linkTapWhileTypingOpensOnlyWithCursorOutside() {
        val link = StyleRun(10, 20, StyleKind.LINK, bold = false, italic = false)
        // Kurzor mimo odkaz: otevře se.
        assertTrue(opensLink(link, TextRange(2), editing = true))
        assertTrue(opensLink(link, TextRange(21), editing = true))
        // Kurzor nebo výběr v odkazu: klepnutí jen edituje.
        assertFalse(opensLink(link, TextRange(15), editing = true))
        assertFalse(opensLink(link, TextRange(20), editing = true))
        assertFalse(opensLink(link, TextRange(12, 15), editing = true))
    }
}
