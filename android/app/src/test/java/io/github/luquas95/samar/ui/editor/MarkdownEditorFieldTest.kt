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
    fun linkOpensAgainAfterReturningWithCursorInside() {
        val link = StyleRun(10, 20, StyleKind.LINK, bold = false, italic = false)
        // Kurzor mimo odkaz: otevře se.
        assertTrue(opensLink(link, TextRange(2), textLength = 50, openedStart = -1, openedLength = -1))
        // Kurzor v odkazu, který uživatel neotevřel: klepnutí jen edituje.
        assertFalse(opensLink(link, TextRange(15), textLength = 50, openedStart = -1, openedLength = -1))
        // Kurzor zůstal v odkazu po jeho otevření (návrat Zpět): otevře se znovu.
        assertTrue(opensLink(link, TextRange(15), textLength = 50, openedStart = 10, openedLength = 50))
        // Text se mezitím změnil (uživatel v odkazu psal): zase jen editace.
        assertFalse(opensLink(link, TextRange(15), textLength = 51, openedStart = 10, openedLength = 50))
        // Výběr uvnitř odkazu: editace.
        assertFalse(opensLink(link, TextRange(12, 15), textLength = 50, openedStart = 10, openedLength = 50))
    }
}
