package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkdownEditsTest {
    private fun TextChange?.result(text: String): String = requireNotNull(this).applyTo(text)

    // --- Řádky ---

    @Test
    fun lineHelpers() {
        val text = "ab\ncd\n\nef"
        assertEquals(0, lineStartAt(text, 1))
        assertEquals(3, lineStartAt(text, 3))
        assertEquals(3, lineStartAt(text, 5))
        assertEquals(5, lineEndAt(text, 3))
        assertEquals(9, lineEndAt(text, 8))
        assertEquals(2, lineIndexAt(text, 6))
        assertEquals(7, lineStartOfIndex(text, 3))
        assertEquals(text.length, lineStartOfIndex(text, 10))
    }

    @Test
    fun cursorFallsBackToLineThenEnd() {
        val text = "# Den\n## Poznámky\n- \n"
        val cursor = text.indexOf("- ") + 2
        assertEquals(cursor, cursorOrFallback(text, cursor, line = 2))
        assertEquals(text.length, cursorOrFallback(text, text.length, line = null))
        // Text je kratší než pozice: začátek řádku, bez řádku konec textu.
        assertEquals(6, cursorOrFallback("# Den\nx", 40, line = 1))
        assertEquals(7, cursorOrFallback("# Den\nx", 40, line = 9))
        assertEquals(7, cursorOrFallback("# Den\nx", 40, line = null))
        assertEquals(0, cursorOrFallback("", 3, line = null))
        assertEquals(0, cursorOrFallback("abc", -1, line = 0))
    }

    // --- Prefix seznamu ---

    @Test
    fun parsesBullet() {
        assertEquals(ListPrefix(chars = 2, next = "- ", indent = 0, marked = true), parseListPrefix("- foo"))
    }

    @Test
    fun parsesNumberedWithIndent() {
        assertEquals(ListPrefix(chars = 5, next = "  4. ", indent = 2, marked = true), parseListPrefix("  3. foo"))
    }

    @Test
    fun parsesTaskAsEmptyCheckbox() {
        val prefix = parseListPrefix("- [x] hotovo")
        assertEquals(6, prefix.chars)
        assertEquals("- [ ] ", prefix.next)
    }

    @Test
    fun parsesQuote() {
        assertEquals(ListPrefix(chars = 2, next = "> ", indent = 0, marked = true), parseListPrefix("> citace"))
    }

    @Test
    fun plainTextHasNoPrefix() {
        val prefix = parseListPrefix("text")
        assertEquals(0, prefix.chars)
        assertEquals("", prefix.next)
        assertFalse(prefix.marked)
    }

    @Test
    fun ruleIsNotBullet() {
        assertFalse(parseListPrefix("---").marked)
    }

    // --- Enter ---

    @Test
    fun enterContinuesBullet() {
        val change = continueListAfterNewline("- a\n", 4)
        assertEquals(TextChange(4, 4, "- ", 6), change)
        assertEquals("- a\n- ", change.result("- a\n"))
    }

    @Test
    fun enterIncrementsNumber() {
        assertEquals(TextChange(5, 5, "2. ", 8), continueListAfterNewline("1. a\n", 5))
    }

    @Test
    fun enterContinuesTaskWithEmptyBox() {
        assertEquals("- [x] a\n- [ ] ", continueListAfterNewline("- [x] a\n", 8).result("- [x] a\n"))
    }

    @Test
    fun enterOnEmptyItemEndsList() {
        val text = "- a\n- \n"
        val change = continueListAfterNewline(text, 7)
        assertEquals(TextChange(4, 7, "", 4), change)
        assertEquals("- a\n", change.result(text))
    }

    @Test
    fun enterOnEmptyIndentedItemOutdents() {
        val text = "- a\n  - \n"
        val change = continueListAfterNewline(text, 9)
        assertEquals(TextChange(4, 9, "- ", 6), change)
        assertEquals("- a\n- ", change.result(text))
    }

    @Test
    fun enterKeepsIndentation() {
        assertEquals(TextChange(6, 6, "  ", 8), continueListAfterNewline("  abc\n", 6))
    }

    @Test
    fun enterInPlainTextDoesNothing() {
        assertNull(continueListAfterNewline("abc\n", 4))
        assertNull(continueListAfterNewline("abc", 2))
    }

    @Test
    fun enterInMiddleOfItemContinues() {
        val text = "- foo\nbar"
        assertEquals("- foo\n- bar", continueListAfterNewline(text, 6).result(text))
    }

    // --- Obalení ---

    @Test
    fun boldWrapsWordUnderCursor() {
        assertEquals(TextChange(0, 3, "**abc**", 3), toggleWrap("abc def", 1, 1, "**"))
    }

    @Test
    fun boldUnwrapsWordUnderCursor() {
        val text = "**abc** def"
        val change = toggleWrap(text, 3, 3, "**")
        assertEquals(TextChange(0, 7, "abc", 1), change)
        assertEquals("abc def", change.applyTo(text))
    }

    @Test
    fun boldInsertsEmptyPair() {
        assertEquals(TextChange(2, 2, "****", 4), toggleWrap("a ", 2, 2, "**"))
    }

    @Test
    fun boldRemovesEmptyPair() {
        assertEquals(TextChange(0, 4, "", 0), toggleWrap("****", 2, 2, "**"))
    }

    @Test
    fun italicWrapsSelection() {
        assertEquals(TextChange(4, 7, "*def*", 5, 8), toggleWrap("abc def", 4, 7, "*"))
    }

    @Test
    fun italicDoesNotUnwrapBold() {
        val text = "**abc**"
        assertEquals("***abc***", toggleWrap(text, 2, 5, "*").applyTo(text))
    }

    @Test
    fun unwrapsSelectionIncludingMarkers() {
        assertEquals(TextChange(0, 7, "abc", 0, 3), toggleWrap("==abc== x", 0, 7, "=="))
    }

    @Test
    fun codeWrapsLinesInFence() {
        val change = toggleCode("a\nb", 0, 3)
        assertEquals(TextChange(0, 3, "```\na\nb\n```", 4, 7), change)
    }

    @Test
    fun codeInlineForSingleLine() {
        assertEquals(TextChange(0, 3, "`abc`", 1, 4), toggleCode("abc", 0, 3))
    }

    @Test
    fun wikilinkInsertsEmptyLink() {
        assertEquals(TextChange(2, 2, "[[]]", 4), insertWikilink("a ", 2, 2))
        assertEquals(TextChange(0, 3, "[[abc]]", 7), insertWikilink("abc", 0, 3))
    }

    @Test
    fun wikilinkInsideWordWrapsTheWord() {
        // „aa mi|d05 zz“: slovo se nerozdělí, obalí se celé (jako Tučně), kurzor před `]]`.
        val text = "aa mid05 zz"
        val change = insertWikilink(text, 5, 5)
        assertEquals(TextChange(3, 8, "[[mid05]]", 10), change)
        assertEquals("aa [[mid05]] zz", change.result(text))
    }

    @Test
    fun tagAddsSpaceAndJoinsWords() {
        assertEquals(TextChange(2, 2, "#", 3), insertTag("a ", 2, 2))
        assertEquals(TextChange(2, 10, "#big-idea", 11), insertTag("a big idea", 2, 10))
    }

    @Test
    fun tagInsideWordTagsTheWord() {
        // „aa mi|d06 zz“ → „aa #mid06 zz“ (dřív „aa mi #d06 zz“), kurzor za slovem.
        val text = "aa mid06 zz"
        val change = insertTag(text, 5, 5)
        assertEquals(TextChange(3, 3, "#", 9), change)
        assertEquals("aa #mid06 zz", change.result(text))
        // Na konci slova taky (shodně s výběrem slova).
        assertEquals("#abc", insertTag("abc", 3, 3).result("abc"))
        // Slovo, které už tagem je, se nezdvojí.
        assertEquals("#abc", insertTag("#abc", 2, 2).result("#abc"))
    }

    @Test
    fun indentRestartsNumberingOfNestedList() {
        val text = "1. n1\n2. n2\n3. n3"
        val change = indentLines(text, text.length, text.length, "\t")
        assertEquals("1. n1\n2. n2\n\t1. n3", change.result(text))
        // Kurzor zůstane na konci řádku (číslo se zkrátilo stejně dlouhým).
        assertEquals(text.length + 1, change?.selectionStart)
    }

    @Test
    fun indentContinuesNumberingOfExistingNestedList() {
        val text = "1. a\n\t1. b\n2. c"
        assertEquals("1. a\n\t1. b\n\t2. c", indentLines(text, text.length, text.length, "\t").result(text))
    }

    @Test
    fun outdentContinuesNumberingOfParentLevel() {
        val text = "1. n1\n2. n2\n\t1. n3\n\t2. n4"
        assertEquals("1. n1\n2. n2\n\t1. n3\n3. n4", outdentLines(text, text.length, text.length, 4).result(text))
    }

    @Test
    fun indentOfSeveralItemsNumbersThemInOrder() {
        val text = "1. a\n2. b\n3. c"
        assertEquals("1. a\n\t1. b\n\t2. c", indentLines(text, 5, text.length, "\t").result(text))
    }

    @Test
    fun enterOnEmptyNestedNumberedItemContinuesParentNumbering() {
        // „\t2. “ prázdná vnořená položka + Enter → o úroveň výš jako 3. (ne 2.).
        val text = "1. n1\n2. n2\n\t1. n3\n\t2. \n"
        val change = continueListAfterNewline(text, text.length)
        assertEquals("1. n1\n2. n2\n\t1. n3\n3. ", change.result(text))
    }

    // --- Řádky výběru ---

    @Test
    fun bulletListOnSelectedLines() {
        val change = toggleBulletList("a\nb", 0, 3)
        assertEquals(TextChange(0, 3, "- a\n- b", 2, 7), change)
    }

    @Test
    fun bulletListRemovedWhenAllBullets() {
        assertEquals("a\nb", toggleBulletList("- a\n- b", 0, 7).result("- a\n- b"))
    }

    @Test
    fun bulletListSkipsBlankLinesInSelection() {
        assertEquals("- a\n\n- b", toggleBulletList("a\n\nb", 0, 4).result("a\n\nb"))
    }

    @Test
    fun numberedListCountsLines() {
        assertEquals("1. a\n2. b", toggleNumberedList("a\nb", 0, 3).result("a\nb"))
        assertEquals("a\nb", toggleNumberedList("1. a\n2. b", 0, 9).result("1. a\n2. b"))
    }

    @Test
    fun taskToggleOnBullet() {
        val change = toggleTaskList("- a", 3, 3)
        assertEquals(TextChange(0, 3, "- [ ] a", 7), change)
        assertEquals("- a", toggleTaskList("- [ ] a", 0, 0).result("- [ ] a"))
    }

    @Test
    fun selectionEndingAtLineStartExcludesThatLine() {
        assertEquals("- a\nb", toggleBulletList("a\nb", 0, 2).result("a\nb"))
    }

    @Test
    fun headingCycles() {
        assertEquals(TextChange(0, 6, "# Nadpis", 2), cycleHeading("Nadpis", 0, 0))
        assertEquals("### x", cycleHeading("## x", 0, 0).result("## x"))
        assertEquals("x", cycleHeading("###### x", 0, 0).result("###### x"))
        assertEquals(2, headingLevel("## x"))
        assertEquals(0, headingLevel("#tag"))
    }

    @Test
    fun indentAndOutdent() {
        assertEquals(TextChange(0, 3, "\ta\n\tb", 1, 5), indentLines("a\nb", 0, 3, "\t"))
        assertEquals(TextChange(0, 5, "a", 1), outdentLines("    a", 5, 5, 4))
        assertEquals("a", outdentLines("\ta", 0, 0, 4).result("\ta"))
        assertNull(outdentLines("a", 0, 0, 4))
        assertEquals("\t", indentUnit(0))
        assertEquals("  ", indentUnit(2))
    }

    @Test
    fun tableOnEmptyLineSelectsFirstHeader() {
        val rows = "| Sloupec 1 | Sloupec 2 |\n| --- | --- |\n|  |  |"
        assertEquals(TextChange(0, 0, rows, 2, 11), insertTable("", 0, "Sloupec"))
    }

    @Test
    fun tableAfterTextHasBlankLineBefore() {
        val change = insertTable("abc", 3, "Sloupec")
        assertTrue(change.text.startsWith("\n\n| Sloupec 1 |"))
        assertEquals(7, change.selectionStart)
        assertEquals(16, change.selectionEnd)
    }

    @Test
    fun tableOnEmptyLineRightAfterListItemIsSeparated() {
        val text = "- [ ] úkol\n\ndál"
        val change = insertTable(text, text.indexOf("\n") + 1, "S")
        assertEquals("- [ ] úkol\n\n| S 1 | S 2 |\n| --- | --- |\n|  |  |\n\ndál", change.applyTo(text))
        assertEquals("S 1", change.applyTo(text).substring(change.selectionStart, change.selectionEnd))
    }

    @Test
    fun tableOnEmptyLineAfterBlankLineAddsNothingBefore() {
        val text = "úkol\n\n"
        val change = insertTable(text, text.length, "S")
        assertEquals("úkol\n\n| S 1 | S 2 |\n| --- | --- |\n|  |  |", change.applyTo(text))
    }

    @Test
    fun tableBeforeTextKeepsItSeparate() {
        val text = "\nnext"
        val result = insertTable(text, 0, "S").applyTo(text)
        assertTrue(result.endsWith("|  |  |\n\nnext"))
    }

    @Test
    fun undoAndRedoAreNotTextEdits() {
        assertNull(applyTool(EditorTool.UNDO, "a", 0, 0, 0, "S"))
        assertNull(applyTool(EditorTool.REDO, "a", 0, 0, 0, "S"))
        assertEquals("**a**", applyTool(EditorTool.BOLD, "a", 0, 1, 0, "S").result("a"))
    }

    // --- Doplňování ---

    @Test
    fun completionClosesLink() {
        assertEquals(TextChange(2, 4, "Úvod]]", 8), completionChange("[[úv", 2, 4, "Úvod", CompletionClosing.LINK))
        assertEquals(TextChange(2, 4, "Úvod", 8), completionChange("[[úv]]", 2, 4, "Úvod", CompletionClosing.LINK))
    }

    @Test
    fun completionAddsSpaceAfterTag() {
        assertEquals(TextChange(1, 4, "projekt ", 9), completionChange("#pro", 1, 4, "projekt", CompletionClosing.TAG))
        assertEquals(TextChange(1, 4, "projekt", 9), completionChange("#pro x", 1, 4, "projekt", CompletionClosing.TAG))
    }

    @Test
    fun changeMapsOffsets() {
        val change = TextChange(2, 4, "abc", 5)
        assertEquals(1, change.mapOffset(1))
        assertEquals(5, change.mapOffset(3))
        assertEquals(7, change.mapOffset(6))
        assertTrue(change.fits(4))
        assertFalse(change.fits(3))
    }
}
