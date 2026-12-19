package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NoteTextTest {
    @Test
    fun wordsIgnoreMarkdownMarkers() {
        assertEquals(3, countWords("# Nadpis\n- [ ] úkol **tučně**"))
        assertEquals(0, countWords("  \n --- \n"))
    }

    @Test
    fun frontmatterIsNotCounted() {
        val text = "---\ntags: [a, b]\n---\nDvě slova"
        assertEquals("Dvě slova", withoutFrontmatter(text))
        assertEquals(text.removePrefix("---\n"), withoutFrontmatter(text.removePrefix("---\n")))
        assertEquals(2, noteStats(text, 0, emptyList()).words)
    }

    @Test
    fun linesAndStats() {
        assertEquals(0, countLines(""))
        assertEquals(1, countLines("a\n"))
        assertEquals(2, countLines("a\nb"))
        val stats = noteStats("a b\nc", headings = 1, tasks = listOf(TaskRun(0, 1, true), TaskRun(2, 3, false)))
        assertEquals(3, stats.words)
        assertEquals(4, stats.characters)
        assertEquals(3, stats.charactersNoSpaces)
        assertEquals(2, stats.lines)
        assertEquals(1, stats.tasksDone)
        assertEquals(2, stats.tasksTotal)
        assertEquals(1, stats.readingMinutes)
        assertEquals(0, noteStats("", 0, emptyList()).readingMinutes)
    }

    @Test
    fun headingsOutsideCode() {
        val text = "# Úvod\n```\n# ne\n```\n## Závěr ##\n#tag"
        assertEquals(listOf("Úvod", "Závěr"), headingsIn(text))
        assertEquals(4, findHeadingLine(text, "závěr"))
        assertNull(findHeadingLine(text, "ne"))
    }

    @Test
    fun blockIds() {
        val text = "věta ^abc-1\n```\nkód ^ne\n```\ndalší ^x"
        assertEquals(listOf("abc-1", "x"), blockIdsIn(text))
        assertEquals(4, findBlockLine(text, "x"))
    }

    @Test
    fun embedsOnlyImages() {
        val text = "![[obr.png]] ![[poznámka]] ![popis](img/a.JPG) ![w](https://example.com/b.png) ![[c.webp|200]]"
        val targets = embedCandidates(text).map { it.target }
        assertEquals(listOf("obr.png", "img/a.JPG", "c.webp"), targets)
        assertTrue(isImagePath("x.jpeg"))
        assertFalse(isImagePath("x.pdf"))
    }

    @Test
    fun newNoteNextToCurrent() {
        assertEquals("projekty/Nová.md", newNotePath("Nová", "projekty/Stará.md"))
        assertEquals("jinde/Nová.md", newNotePath("/jinde/Nová", "projekty/Stará.md"))
        assertEquals("Nová.md", newNotePath("Nová.md", "Stará.md"))
    }

    @Test
    fun conflictCopyAndTitle() {
        assertEquals("projekty/A (konflikt 2026-01-02 03-04).md", conflictCopyPath("projekty/A.md", "2026-01-02 03-04"))
        assertEquals("A (konflikt s).md", conflictCopyPath("A.md", "s"))
        assertEquals("A", noteTitle("projekty/A.md"))
    }

    @Test
    fun newNoteFromLinkGoesToNewNotesFolder() {
        assertEquals("Projekty/Nová.md", newNotePathIn("Nová", "Projekty"))
        assertEquals("Nová.md", newNotePathIn("Nová", ""))
        // Cíl se složkou zůstane, kde je.
        assertEquals("jinde/Nová.md", newNotePathIn("jinde/Nová", "Projekty"))
    }

    @Test
    fun findsWikilinksButNotEmbeds() {
        val text = "a [[Cíl|alias]] b ![[obr.png]] [[Jiný#Nadpis]]"
        assertEquals(
            listOf(LinkCandidate(2, 15, "Cíl|alias"), LinkCandidate(31, 46, "Jiný#Nadpis")),
            wikilinkCandidates(text),
        )
    }
}
