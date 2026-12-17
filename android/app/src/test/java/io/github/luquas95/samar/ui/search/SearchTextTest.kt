package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.TextEdit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SearchTextTest {
    @Test
    fun rangesMergeNeighbouringPositions() {
        assertEquals(listOf(9..12), rangesOf("Projekty/Úvod.md", listOf(9, 10, 11, 12)))
        assertEquals(listOf(0..0, 2..3), rangesOf("abcd", listOf(3, 0, 2)))
    }

    @Test
    fun rangesIgnorePositionsOutsideText() {
        assertEquals(listOf(1..1), rangesOf("ab", listOf(-1, 1, 2, 40)))
        assertEquals(emptyList<IntRange>(), rangesOf("", listOf(0)))
    }

    @Test
    fun rangesCoverWholeSurrogatePair() {
        val text = "a😀b"
        assertEquals(listOf(1..2), rangesOf(text, listOf(1)))
    }

    @Test
    fun snippetMarksBracketedWords() {
        val marked = parseSnippet("… schůzka k [projektu] v pátek …")
        assertEquals("… schůzka k projektu v pátek …", marked.text)
        assertEquals(1, marked.marks.size)
        val mark = marked.marks.single()
        assertEquals("projektu", marked.text.substring(mark.first, mark.last + 1))
    }

    @Test
    fun snippetWithSeveralMarksAndNewlines() {
        val marked = parseSnippet("[a] x\n[bc]")
        assertEquals("a x bc", marked.text)
        assertEquals(listOf(0..0, 4..5), marked.marks)
    }

    @Test
    fun unclosedBracketStaysText() {
        val marked = parseSnippet("pole [x")
        assertEquals("pole [x", marked.text)
        assertEquals(emptyList<IntRange>(), marked.marks)
    }

    @Test
    fun foldingRemovesDiacriticsAndCase() {
        assertEquals("schuzka uvod", foldForMatch("Schůzka ÚVOD"))
    }

    @Test
    fun lineOfSnippetFindsFragment() {
        val text = "# Deník\n\nRáno káva.\nOdpoledne schůzka k projektu v pátek.\nVečer projekt."
        assertEquals(3, lineOfSnippet(text, "… schůzka k [projektu] v pátek …"))
    }

    @Test
    fun lineOfSnippetFallsBackToWords() {
        val text = "první\nnic\nTady je Projekt a plán"
        assertEquals(2, lineOfSnippet(text, "jiný kontext [projekt] … [plan]"))
    }

    @Test
    fun lineOfSnippetWithoutMatch() {
        assertNull(lineOfSnippet("text", "bez značek"))
        assertNull(lineOfSnippet("text", "[jinde]"))
    }

    @Test
    fun titleAndFolder() {
        assertEquals("Úvod", titleOf("Projekty/Úvod.md"))
        assertEquals("Projekty", folderOf("Projekty/Úvod.md"))
        assertEquals("denik", titleOf("denik.md"))
        assertEquals("", folderOf("denik.md"))
        assertEquals("obr.png", titleOf("a/obr.png"))
    }

    @Test
    fun applyEditReplacesRange() {
        assertEquals("---\nx: 1\n---\nText", applyEdit("Text", TextEdit(0, 0, "---\nx: 1\n---\n", 0, 0)))
        assertEquals("aXc", applyEdit("abc", TextEdit(1, 2, "X", 2, 2)))
        assertEquals("abX", applyEdit("abc", TextEdit(2, 99, "X", 3, 3)))
    }

    @Test
    fun frontmatterIsExtracted() {
        assertEquals("title: Úvod\ntags: [a]", frontmatterOf("---\ntitle: Úvod\ntags: [a]\n---\nText"))
        assertEquals("a: 1", frontmatterOf("---\r\na: 1\r\n---\r\n"))
        assertNull(frontmatterOf("Text\n---\n"))
        assertNull(frontmatterOf("---\nneuzavřené"))
    }
}
