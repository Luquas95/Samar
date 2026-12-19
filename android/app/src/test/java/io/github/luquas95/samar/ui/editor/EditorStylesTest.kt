package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.graphics.Color
import io.github.luquas95.samar.ui.theme.AmoledPalette
import io.github.luquas95.samar.ui.theme.LightPalette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class EditorStylesTest {
    @Test
    fun customTaskStatesHaveOwnStyle() {
        val styles = MarkdownSpanStyles(AmoledPalette)
        assertEquals(styles.taskOpen, styles.task(' ', checked = false))
        assertEquals(styles.taskDone, styles.task('x', checked = true))
        assertEquals(styles.taskInProgress, styles.task('/', checked = false))
        assertEquals(styles.taskCancelled, styles.task('-', checked = false))
        assertEquals(styles.taskQuestion, styles.task('?', checked = false))
        assertEquals(styles.taskImportant, styles.task('!', checked = false))
    }

    @Test
    fun questionAndImportantDiffer() {
        for (palette in listOf(AmoledPalette, LightPalette)) {
            val styles = MarkdownSpanStyles(palette)
            assertNotEquals(styles.taskQuestion.color, styles.taskImportant.color)
            assertNotEquals(styles.taskQuestion.color, styles.taskInProgress.color)
            assertEquals(palette.error, styles.taskImportant.color)
        }
        // Na černé stejná žlutá jako ve čtení.
        assertEquals(Color(0xFFE5C07B), MarkdownSpanStyles(AmoledPalette).taskQuestion.color)
    }

    @Test
    fun calloutIconsByKind() {
        assertEquals(CalloutIcon.NOTE, calloutIcon("note"))
        assertEquals(CalloutIcon.NOTE, calloutIcon("neznamy"))
        assertEquals(CalloutIcon.WARNING, calloutIcon("Caution"))
        assertEquals(CalloutIcon.TIP, calloutIcon("important"))
        assertEquals(CalloutIcon.SUCCESS, calloutIcon("done"))
        assertEquals(CalloutIcon.ABSTRACT, calloutIcon("tldr"))
        assertEquals(CalloutIcon.DANGER, calloutIcon("error"))
    }
}
