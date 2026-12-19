package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Nabídka ⋮ editoru po skupinách (audit ED-2, ED-6) a pořadí lišty formátování (ED-3). */
class EditorMenuTest {
    @Test
    fun allFeaturesGiveFiveGroupsInOrder() {
        val groups = editorMenuGroups(EditorFeatures(), reading = false)
        assertEquals(
            listOf(
                listOf(EditorMenuEntry.PALETTE),
                listOf(EditorMenuEntry.TEMPLATE, EditorMenuEntry.ATTACHMENT),
                listOf(EditorMenuEntry.INFO, EditorMenuEntry.LINKS, EditorMenuEntry.HISTORY, EditorMenuEntry.PROPERTIES),
                listOf(EditorMenuEntry.SHARE_TEXT, EditorMenuEntry.EXPORT_HTML, EditorMenuEntry.EXPORT_PDF),
                listOf(EditorMenuEntry.SAVE, EditorMenuEntry.RELOAD),
            ),
            groups,
        )
    }

    @Test
    fun readingDropsInsertGroupAndProperties() {
        val groups = editorMenuGroups(EditorFeatures(), reading = true)
        val entries = groups.flatten()
        assertFalse(EditorMenuEntry.TEMPLATE in entries)
        assertFalse(EditorMenuEntry.ATTACHMENT in entries)
        assertFalse(EditorMenuEntry.PROPERTIES in entries)
        assertTrue(groups.none { it.isEmpty() })
        assertEquals(4, groups.size)
    }

    @Test
    fun disabledModulesAreHidden() {
        val features = EditorFeatures(history = false, export = false, templates = false, properties = false)
        val entries = editorMenuGroups(features, reading = false).flatten()
        assertFalse(EditorMenuEntry.HISTORY in entries)
        assertFalse(EditorMenuEntry.EXPORT_HTML in entries)
        assertFalse(EditorMenuEntry.EXPORT_PDF in entries)
        assertFalse(EditorMenuEntry.TEMPLATE in entries)
        assertTrue(EditorMenuEntry.INFO in entries)
    }

    @Test
    fun toolbarHasEveryToolOnceAndMostUsedFirst() {
        assertEquals(EditorTool.entries.toSet(), TOOLBAR_ORDER.toSet())
        assertEquals(EditorTool.entries.size, TOOLBAR_ORDER.size)
        assertEquals(
            listOf(EditorTool.UNDO, EditorTool.REDO, EditorTool.BOLD, EditorTool.ITALIC),
            TOOLBAR_ORDER.take(4),
        )
    }
}
