package io.github.luquas95.samar.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Tvary JSON voleb z jádra (`editorOptions`, `homepage`, `newNoteFolder`, interní dokument FFI). */
class SettingsJsonTest {
    @Test
    fun editorOptionsDecodeFromCore() {
        val options = decode<EditorOptions>("""{"indent":2,"wrap":false,"autosaveDelayMs":2500}""")
        assertEquals(EditorOptions(indent = 2, wrap = false, autosaveDelayMs = 2500), options)
    }

    @Test
    fun missingFieldsUseDesktopDefaults() {
        assertEquals(EditorOptions(indent = 0, wrap = true, autosaveDelayMs = 1000), decode<EditorOptions>("{}"))
    }

    @Test
    fun homepageAndNewNoteFolderAreJsonStrings() {
        assertNull(decode<String?>("null"))
        assertEquals("Domov.md", decode<String?>("\"Domov.md\""))
        assertEquals("", decode<String>("\"\""))
        assertEquals("Projekty/Web", decode<String>("\"Projekty/Web\""))
    }
}
