package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LargeNoteTest {
    /** Velký text: [lines] řádků výplně, pak [middle], pak dalších [lines] řádků výplně. */
    private fun big(middle: String, lines: Int = 500): Pair<String, Int> {
        val filler = (1..lines).joinToString("") { "Řádek $it s nějakým textem\n" }
        return (filler + middle + "\n" + filler) to filler.length
    }

    // --- Volba režimu ---

    @Test
    fun choosesLargeEditorAboveThreshold() {
        assertFalse(usesLargeEditor(0))
        assertFalse(usesLargeEditor(LARGE_NOTE_CHARS))
        assertTrue(usesLargeEditor(LARGE_NOTE_CHARS + 1))
        assertTrue(CURSOR_BLINK_MAX_CHARS <= LARGE_NOTE_CHARS)
    }

    // --- Výřez ---

    @Test
    fun windowCoversWholeLinesAroundSelection() {
        val text = "a\nb\nc\nd\ne\nf"
        // Výběr na řádku „d“ (pozice 6), jeden řádek před a jeden za.
        val window = editWindow(text, 6, 6, linesBefore = 1, linesAfter = 1)
        assertEquals("c\nd\ne", text.substring(window.start, window.end))
        // Na začátku a na konci textu výřez nepřeteče.
        assertEquals(TextWindow(0, 3), editWindow(text, 0, 0, linesBefore = 5, linesAfter = 1))
        assertEquals(TextWindow(8, text.length), editWindow(text, text.length, text.length, linesBefore = 1, linesAfter = 5))
    }

    @Test
    fun windowOfReversedSelection() {
        val text = "a\nb\nc\nd"
        assertEquals(editWindow(text, 2, 6, 0, 0), editWindow(text, 6, 2, 0, 0))
        assertEquals("b\nc\nd", text.substring(2, editWindow(text, 6, 2, 0, 0).end))
    }

    @Test
    fun shiftedChangeMovesAllPositions() {
        assertEquals(TextChange(15, 17, "x", 16, 18), TextChange(5, 7, "x", 6, 8).shifted(10))
    }

    // --- Nástroje lišty na výřezu = na celém textu ---

    private fun assertSameAsFull(tool: EditorTool, text: String, selStart: Int, selEnd: Int) {
        val full = applyTool(tool, text, selStart, selEnd, 2, "Sloupec")
        val window = applyToolInWindow(tool, text, selStart, selEnd, 2, "Sloupec")
        assertEquals("nástroj $tool", full?.applyTo(text), window?.applyTo(text))
        assertEquals("výběr po $tool", full?.selectionStart, window?.selectionStart)
        assertEquals("výběr po $tool", full?.selectionEnd, window?.selectionEnd)
    }

    @Test
    fun toolsInWindowMatchFullText() {
        val (text, at) = big("- [ ] úkol se **slovem** uprostřed")
        val word = at + 16
        for (tool in EditorTool.entries) {
            if (tool == EditorTool.UNDO || tool == EditorTool.REDO) continue
            assertSameAsFull(tool, text, word, word)
            assertSameAsFull(tool, text, at + 6, at + 10)
        }
    }

    @Test
    fun toolsInWindowOnMultipleLines() {
        val (text, at) = big("jedna\ndvě\ntři")
        for (tool in listOf(EditorTool.BULLET, EditorTool.NUMBERED, EditorTool.TASK, EditorTool.HEADING, EditorTool.INDENT, EditorTool.CODE)) {
            assertSameAsFull(tool, text, at + 1, at + 9)
        }
    }

    @Test
    fun renumberAfterIndentUsesPreviousLinesInWindow() {
        val (text, at) = big("1. první\n2. druhá\n3. třetí")
        val second = at + "1. první\n".length
        assertSameAsFull(EditorTool.INDENT, text, second, second)
        val change = requireNotNull(applyToolInWindow(EditorTool.INDENT, text, second, second, 2, ""))
        assertTrue(change.applyTo(text).contains("1. první\n  1. druhá\n"))
    }

    @Test
    fun toolsAtTextEdges() {
        val text = "první řádek\nposlední"
        assertSameAsFull(EditorTool.TABLE, text, text.length, text.length)
        assertSameAsFull(EditorTool.BOLD, text, 0, 0)
        assertSameAsFull(EditorTool.HEADING, text, text.length, text.length)
    }

    @Test
    fun undoRedoToolsHaveNoChange() {
        assertNull(applyToolInWindow(EditorTool.UNDO, "abc", 1, 1, 2, ""))
        assertNull(applyToolInWindow(EditorTool.REDO, "abc", 1, 1, 2, ""))
    }

    // --- Enter v seznamu ---

    @Test
    fun continuesListInWindow() {
        val (base, at) = big("- položka")
        val end = at + "- položka".length
        // Text už obsahuje nový řádek před kurzorem (po vložení Enteru).
        val text = base.substring(0, end) + "\n" + base.substring(end)
        val cursor = end + 1
        val expected = requireNotNull(continueListAfterNewline(text, cursor, 0))
        val change = requireNotNull(continueListInWindow(text, cursor, 0))
        assertEquals(expected.applyTo(text), change.applyTo(text))
        assertEquals(expected.selectionStart, change.selectionStart)
        assertTrue(change.applyTo(text).contains("- položka\n- \n"))
    }

    @Test
    fun noListContinuationWithoutNewline() {
        assertNull(continueListInWindow("- a", 3, 0))
        assertNull(continueListInWindow("", 0, 0))
    }

    // --- Úkoly pro informace ---

    @Test
    fun countsPlainTasks() {
        val text = "# Nadpis\n- [ ] a\n- [x] b\n  * [ ] c\n1. [X] d\n> - [ ] e\ntext - [ ] ne"
        val tasks = plainTaskRuns(text)
        assertEquals(5, tasks.size)
        assertEquals(2, tasks.count { it.checked })
        assertEquals(text.indexOf("- [ ] a"), tasks.first().start)
    }

    // --- Historie úprav ---

    private class Doc(var text: String) {
        val history = EditHistory()
        var now = 0L

        fun edit(start: Int, end: Int, inserted: String, delay: Long = 100) {
            now += delay
            history.record(start, text.substring(start, end), inserted, now)
            text = text.substring(0, start) + inserted + text.substring(end)
        }

        fun undo() {
            val e = requireNotNull(history.undo())
            text = text.substring(0, e.start) + e.removed + text.substring(e.start + e.inserted.length)
        }

        fun redo() {
            val e = requireNotNull(history.redo())
            text = text.substring(0, e.start) + e.inserted + text.substring(e.start + e.removed.length)
        }
    }

    @Test
    fun typingMergesIntoOneStep() {
        val doc = Doc("ahoj ")
        doc.edit(5, 5, "s")
        doc.edit(6, 6, "v")
        doc.edit(7, 7, "ě")
        doc.edit(8, 8, "t")
        assertEquals("ahoj svět", doc.text)
        doc.undo()
        assertEquals("ahoj ", doc.text)
        assertFalse(doc.history.canUndo)
        doc.redo()
        assertEquals("ahoj svět", doc.text)
    }

    @Test
    fun keyboardComposingReplacementMerges() {
        // Klávesnice přepisuje rozepsané slovo celé (náhrada úseku), ne po znacích.
        val doc = Doc("x ")
        doc.edit(2, 2, "s")
        doc.edit(2, 3, "sv")
        doc.edit(2, 4, "svě")
        doc.edit(2, 5, "svět")
        doc.undo()
        assertEquals("x ", doc.text)
    }

    @Test
    fun recomposingWholeWordKeepsTypingInOneStep() {
        // Klávesnice skládá celé slovo i se znaky před kurzorem: `pisS` → `pisS5` → `pisS5a`.
        val doc = Doc("nadpis s")
        doc.edit(6, 6, "S")
        doc.edit(3, 7, "pisS5")
        doc.edit(3, 8, "pisS5a")
        assertEquals("nadpisS5a s", doc.text)
        doc.undo()
        assertEquals("nadpis s", doc.text)
        assertFalse(doc.history.canUndo)
        doc.redo()
        assertEquals("nadpisS5a s", doc.text)
    }

    @Test
    fun backspaceInsideTypedTextMerges() {
        val doc = Doc("")
        doc.edit(0, 0, "abc")
        doc.edit(2, 3, "")
        assertEquals("ab", doc.text)
        doc.undo()
        assertEquals("", doc.text)
    }

    @Test
    fun newlinePauseAndOtherPlaceSplitSteps() {
        val doc = Doc("abc")
        doc.edit(3, 3, "d")
        doc.edit(4, 4, "\n")
        doc.edit(5, 5, "e")
        doc.edit(6, 6, "f", delay = 5_000)
        doc.edit(0, 0, "X")
        assertEquals("Xabcd\nef", doc.text)
        doc.undo()
        assertEquals("abcd\nef", doc.text)
        doc.undo()
        assertEquals("abcd\ne", doc.text)
        doc.undo()
        assertEquals("abcd\n", doc.text)
        doc.undo()
        assertEquals("abcd", doc.text)
        doc.undo()
        assertEquals("abc", doc.text)
        assertFalse(doc.history.canUndo)
        assertTrue(doc.history.canRedo)
    }

    @Test
    fun breakMergeAndNewEditClearRedo() {
        val doc = Doc("ab")
        doc.edit(2, 2, "c")
        doc.history.breakMerge()
        doc.edit(3, 3, "d")
        doc.undo()
        assertEquals("abc", doc.text)
        assertTrue(doc.history.canRedo)
        doc.edit(3, 3, "e")
        assertFalse(doc.history.canRedo)
        assertEquals("abce", doc.text)
    }

    @Test
    fun historyIsBounded() {
        val history = EditHistory(maxEntries = 3)
        var now = 0L
        repeat(10) { i ->
            now += 10_000
            history.record(i, "", "\n", now)
        }
        var steps = 0
        while (history.undo() != null) steps++
        assertEquals(3, steps)
    }

    @Test
    fun noOpEditIsIgnored() {
        val history = EditHistory()
        history.record(0, "a", "a", 0)
        assertFalse(history.canUndo)
    }
}
