package io.github.luquas95.samar.ui.tasks

import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TaskQueriesTest {
    @Test
    fun presetDostaneSeskupeni() {
        val query = TaskQueries.build(TaskPreset.ALL_OPEN, TaskGrouping.FOLDER, search = "", customQuery = "")
        assertEquals("not done\nsort by due\ngroup by folder", query)
    }

    @Test
    fun bezSeskupeniNeniPokynGroupBy() {
        val query = TaskQueries.build(TaskPreset.NO_DATE, TaskGrouping.NONE, search = "", customQuery = "")
        assertEquals("not done\nno due date\nno scheduled date\nno start date", query)
    }

    @Test
    fun stavJeGroupByStatusType() {
        val query = TaskQueries.build(TaskPreset.ALL_OPEN, TaskGrouping.STATUS, search = "", customQuery = "")
        assertEquals("not done\nsort by due\ngroup by status.type", query)
    }

    @Test
    fun hledaniPridaFiltrPodlePopisuNeboTagu() {
        assertEquals("description includes mléko", TaskQueries.searchFilter("  mléko "))
        assertEquals("tag includes práce", TaskQueries.searchFilter("#práce"))
        assertNull(TaskQueries.searchFilter("   "))
        assertNull(TaskQueries.searchFilter("#"))
    }

    @Test
    fun hledaniNemuzeRozbitDotaz() {
        // Nový řádek by byl další pokyn, závorky a operátory by změnily logiku filtru.
        assertEquals("description includes a b", TaskQueries.searchFilter("a\nb"))
        assertEquals("description includes x y", TaskQueries.searchFilter("(x) OR (y)"))
        assertNull(TaskQueries.searchFilter("( AND )"))
    }

    @Test
    fun vlastniDotazSVlastnimSeskupenimSeNeprepisuje() {
        val custom = "not done\n\nGroup by priority\n"
        val query = TaskQueries.build(TaskPreset.CUSTOM, TaskGrouping.FILENAME, search = "", customQuery = custom)
        assertEquals("not done\nGroup by priority", query)
    }

    @Test
    fun vlastniDotazBezSeskupeniDostaneZvolene() {
        val query = TaskQueries.build(TaskPreset.CUSTOM, TaskGrouping.DUE, search = "koupit", customQuery = "done")
        assertEquals("done\ndescription includes koupit\ngroup by due", query)
    }

    @Test
    fun prazdnyVlastniDotazJePrazdny() {
        assertEquals("", TaskQueries.build(TaskPreset.CUSTOM, TaskGrouping.NONE, search = "", customQuery = " \n "))
    }

    @Test
    fun rozsahKalendare() {
        val query = TaskQueries.range(LocalDate.of(2026, 11, 30), LocalDate.of(2027, 1, 3))
        assertEquals("happens on 2026-11-30 2027-01-03", query)
    }

    @Test
    fun volbySeCtouZUlozeneHodnoty() {
        assertEquals(TaskPreset.UPCOMING, TaskPreset.fromWire("upcoming"))
        assertEquals(TaskPreset.TODAY, TaskPreset.fromWire("neznámý"))
        assertEquals(TaskGrouping.PRIORITY, TaskGrouping.fromWire("priority"))
        assertEquals(TaskGrouping.FILENAME, TaskGrouping.fromWire(null))
    }
}
