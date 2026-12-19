package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.ui.theme.AmoledPalette
import org.junit.Assert.assertEquals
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
        assertEquals(styles.taskQuestion, styles.task('!', checked = false))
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
