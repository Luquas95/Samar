package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FindReplaceTest {
    @Test
    fun findsIgnoringCaseByDefault() {
        assertEquals(listOf(MatchRun(0, 3), MatchRun(8, 11)), findMatches("Ano ne, ano", "ano"))
    }

    @Test
    fun caseSensitive() {
        assertEquals(listOf(MatchRun(8, 11)), findMatches("Ano ne, ano", "ano", FindOptions(caseSensitive = true)))
    }

    @Test
    fun wholeWordSkipsParts() {
        assertEquals(listOf(MatchRun(7, 10)), findMatches("kočka, koč", "koč", FindOptions(wholeWord = true)))
        assertEquals(listOf(MatchRun(5, 8)), findMatches("abcd abc", "abc", FindOptions(wholeWord = true)))
    }

    @Test
    fun matchesDoNotOverlap() {
        assertEquals(listOf(MatchRun(0, 2), MatchRun(2, 4)), findMatches("aaaaa", "aa"))
    }

    @Test
    fun emptyQueryAndLimit() {
        assertTrue(findMatches("abc", "").isEmpty())
        assertEquals(2, findMatches("a a a a", "a", limit = 2).size)
    }

    @Test
    fun nextAndPreviousWrapAround() {
        val matches = listOf(MatchRun(2, 3), MatchRun(6, 7))
        assertEquals(0, nextMatchIndex(matches, 0))
        assertEquals(1, nextMatchIndex(matches, 3))
        assertEquals(0, nextMatchIndex(matches, 9))
        assertEquals(0, previousMatchIndex(matches, 6))
        assertEquals(1, previousMatchIndex(matches, 2))
        assertEquals(-1, nextMatchIndex(emptyList(), 0))
        assertEquals(-1, previousMatchIndex(emptyList(), 0))
    }

    @Test
    fun replaceOne() {
        assertEquals(TextChange(2, 3, "xyz", 5), replaceMatch(MatchRun(2, 3), "xyz"))
    }

    @Test
    fun replaceAllIsOneChange() {
        val text = "a-b-a-c"
        val change = replaceAllMatches(text, findMatches(text, "a"), "XY")
        assertEquals("XY-b-XY-c", requireNotNull(change).applyTo(text))
        assertEquals(TextChange(0, 5, "XY-b-XY", 7), change)
        assertNull(replaceAllMatches(text, emptyList(), "q"))
    }
}
