package io.github.luquas95.samar.ui.common

import android.content.res.Configuration
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class HintTest {
    @Test
    fun shortcutNeedsPhysicalKeyboard() {
        fun shown(keyboard: Int, hidden: Int) = usableShortcut("Ctrl+B", keyboard, hidden)
        assertEquals("Ctrl+B", shown(Configuration.KEYBOARD_QWERTY, Configuration.HARDKEYBOARDHIDDEN_NO))
        assertNull(shown(Configuration.KEYBOARD_NOKEYS, Configuration.HARDKEYBOARDHIDDEN_YES))
        assertNull(shown(Configuration.KEYBOARD_NOKEYS, Configuration.HARDKEYBOARDHIDDEN_NO))
        assertNull(shown(Configuration.KEYBOARD_QWERTY, Configuration.HARDKEYBOARDHIDDEN_YES))
        assertNull(usableShortcut(null, Configuration.KEYBOARD_QWERTY, Configuration.HARDKEYBOARDHIDDEN_NO))
    }
}
