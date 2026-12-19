package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.HighlightResult
import io.github.luquas95.samar.core.LineInfo
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.NoteContent
import io.github.luquas95.samar.core.Property
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.ui.common.LastNote
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorCommandsTest {
    @Test
    fun rezimCteniZFrontmatteru() {
        assertTrue(isReadingMode(Property("samar-mode", text = "reading")))
        assertTrue(isReadingMode(Property("samar-mode", text = " Reading ")))
        assertTrue(isReadingMode(Property("samar-mode", list = listOf("reading"))))
        assertFalse(isReadingMode(Property("samar-mode", text = "live-preview")))
        assertFalse(isReadingMode(Property("samar-mode", text = "")))
    }

    // --- Paleta ---

    @Test
    fun paletteWireValuesMapToCommands() {
        assertEquals(EditorCommand.OUTLINE, EditorCommand.of("outline"))
        assertEquals(EditorCommand.EXPORT_PDF, EditorCommand.of("export-pdf"))
        assertEquals(EditorCommand.SHARE_TEXT, EditorCommand.of("share-text"))
        assertEquals(EditorCommand.ATTACHMENT, EditorCommand.of("attachment"))
        assertEquals(EditorCommand.ATTACHMENT, EditorCommand.of("insert-attachment"))
        assertEquals(EditorCommand.READING, EditorCommand.of("toggle-reading"))
        assertEquals(EditorCommand.INFO, EditorCommand.of("note-info"))
        assertNull(EditorCommand.of("neznamy"))
        assertNull(EditorCommand.of(null))
        // Každá hodnota je jedinečná.
        assertEquals(EditorCommand.entries.size, EditorCommand.entries.map { it.wire }.toSet().size)
    }

    // --- Obnova verze ---

    @Test
    fun restoreReplacesOnlyTheChangedPart() {
        val change = restoreChange("a\nb\nc", "a\nX\nc")
        requireNotNull(change)
        assertEquals("a\nX\nc", change.applyTo("a\nb\nc"))
        assertEquals(2, change.start)
        assertEquals(3, change.end)
        assertNull(restoreChange("stejné", "stejné"))
        assertEquals("", requireNotNull(restoreChange("abc", "")).applyTo("abc"))
    }

    // --- Vložení přílohy ---

    @Test
    fun embedGoesOnItsOwnLine() {
        val embed = "![[obr.png]]"
        val empty = embedInsertion("", 0, 0, embed)
        assertEquals(embed, empty.applyTo(""))
        assertEquals(embed.length, empty.selectionStart)

        val middle = embedInsertion("abcd", 2, 2, embed)
        assertEquals("ab\n$embed\ncd", middle.applyTo("abcd"))
        assertEquals(3 + embed.length, middle.selectionStart)

        val lineStart = embedInsertion("ab\ncd", 3, 3, embed)
        assertEquals("ab\n$embed\ncd", lineStart.applyTo("ab\ncd"))

        val replace = embedInsertion("ab\nsel\ncd", 3, 6, embed)
        assertEquals("ab\n$embed\ncd", replace.applyTo("ab\nsel\ncd"))
    }

    // --- Poslední poznámka ---

    @Test
    fun lastNoteRestoresOnlyTheSameNoteAndClamps() {
        assertNull(lastNotePosition(null, "a.md", 10))
        assertNull(lastNotePosition(LastNote("b.md", 3), "a.md", 10))
        assertEquals(RestoredPosition(3, 5, 1), lastNotePosition(LastNote("a.md", 5, 3, 1), "a.md", 10))
        assertEquals(RestoredPosition(4, 4, 4), lastNotePosition(LastNote("a.md", 50, 99, 70), "a.md", 4))
        assertEquals(RestoredPosition(2, 2, null), lastNotePosition(LastNote("a.md", 2), "a.md", 4))
    }

    // --- Export ---

    @Test
    fun exportFileNameIsSafe() {
        assertEquals("Poznámka.pdf", exportFileName("slozka/Poznámka.md", "pdf"))
        assertEquals("a_b.html", exportFileName("a:b.md", "html"))
        assertEquals("poznamka.html", exportFileName(".md", "html"))
    }

    // --- Moduly ---

    @Test
    fun featuresFollowModules() {
        assertTrue(EditorFeatures.of(null).tasks)
        assertTrue(EditorFeatures.of(null).hiddenTools.isEmpty())
        val off = EditorFeatures.of(setOf(ModuleIds.HISTORY))
        assertFalse(off.tasks)
        assertFalse(off.export)
        assertTrue(off.history)
        assertEquals(setOf(EditorTool.TASK, EditorTool.TABLE, EditorTool.MATH, EditorTool.HIGHLIGHT), off.hiddenTools)
        assertFalse(off.allows(EditorCommand.EXPORT_PDF))
        assertFalse(off.allows(EditorCommand.OUTLINE))
        assertTrue(off.allows(EditorCommand.HISTORY))
        assertTrue(off.allows(EditorCommand.SHARE_TEXT))
    }

    // --- Callouty ---

    @Test
    fun calloutsSpanHeaderAndBody() {
        val text = "úvod\n> [!warning] Pozor\n> tělo\n> další\nkonec"
        val result =
            HighlightResult(
                lines =
                    listOf(
                        LineInfo(line = 1, block = "callout-header", callout = "WARNING"),
                        LineInfo(line = 2, block = "callout-body"),
                        LineInfo(line = 3, block = "callout-body"),
                        LineInfo(line = 4),
                    ),
            )
        val snapshot = HighlightSnapshot.from(text, result)
        assertEquals(1, snapshot.callouts.size)
        val callout = snapshot.callouts.single()
        assertEquals("warning", callout.kind)
        assertEquals(text.indexOf("> [!"), callout.start)
        assertEquals(text.indexOf("\n> tělo"), callout.headerEnd)
        assertEquals(text.indexOf("\nkonec"), callout.end)
    }

    @Test
    fun calloutToneMatchesDesktop() {
        assertEquals(CalloutTone.WARNING, calloutTone("caution"))
        assertEquals(CalloutTone.ERROR, calloutTone("Bug"))
        assertEquals(CalloutTone.MUTED, calloutTone("quote"))
        assertEquals(CalloutTone.ACCENT, calloutTone("note"))
        assertEquals(CalloutTone.ACCENT, calloutTone("cokoli"))
    }

    @Test
    fun calloutShiftsWithEditsBefore() {
        val text = "a\n> [!note] T\n> b"
        val snapshot = HighlightSnapshot.from(text, HighlightResult(lines = listOf(LineInfo(1, block = "callout-header", callout = "note"), LineInfo(2, block = "callout-body"))))
        val plan = buildRenderPlan("XY$text", snapshot, 0, 0, emptyMap(), 48)
        val callout = plan.callouts.single()
        assertEquals(snapshot.callouts.single().start + 2, callout.start)
        assertEquals(snapshot.callouts.single().end + 2, callout.end)
    }

    @Test
    fun nestedCalloutHeaderGetsOwnIconRun() {
        val text = "> [!note] Venku\n> > [!question] Uvnitř\n> > text"
        val lines =
            listOf(
                LineInfo(0, block = "callout-header", callout = "note"),
                LineInfo(1, block = "callout-body"),
                LineInfo(2, block = "callout-body"),
            )
        val snapshot = HighlightSnapshot.from(text, HighlightResult(lines = lines))
        val outer = snapshot.callouts.single { !it.nested }
        assertEquals(0, outer.start)
        assertEquals(text.length, outer.end)
        val nested = snapshot.callouts.single { it.nested }
        assertEquals("question", nested.kind)
        assertEquals(text.indexOf("> > [!question]"), nested.start)
        assertEquals(text.indexOf("\n> > text"), nested.end)
        assertEquals(nested.end, nested.headerEnd)
    }

    // --- Moduly vzorců a diagramů v plánu ---

    @Test
    fun disabledModulesDropPreviews() {
        val text = "\$\$\nx\n\$\$\n"
        val block = BlockRun(0, text.length - 1, "math", "x")
        val snapshot =
            HighlightSnapshot(
                text = text, styles = emptyList(), fills = emptyList(), tints = emptyList(), tags = emptyList(),
                math = emptyList(), headings = emptyList(), tasks = emptyList(), blocks = listOf(block), embeds = emptyList(),
            )
        // Kurzor mimo blok, aby se náhled ukázal.
        val on = buildRenderPlan(text, snapshot, text.length, text.length, emptyMap(), 48)
        val off = buildRenderPlan(text, snapshot, text.length, text.length, emptyMap(), 48, formulas = false)
        assertTrue(on.slots.isNotEmpty())
        assertTrue(off.slots.isEmpty())
    }

    // --- Ořez řádkových vzorců ---

    @Test
    fun ratioBudgetResetsWhenWantedHeightGrows() {
        val ratios = SlotRatios()
        // Výška řádku neodpovídá: upřesňuje se nejvýš MAX_RATIO_ADJUSTMENTS krát.
        repeat(10) { i -> ratios.adjust("k", if (i % 2 == 0) 120f else 90f, 100f) }
        assertEquals(MAX_RATIO_ADJUSTMENTS, ratios.adjustmentsOf("k"))
        // Načetl se druhý vzorec: chtěná výška je vyšší, rozpočet začíná znovu.
        ratios.adjust("k", 220f, 200f)
        assertEquals(1, ratios.adjustmentsOf("k"))
    }

    @Test
    fun inlineFormulasShareOneRow() {
        val a = PreviewItem.Formula("a", display = false)
        val b = PreviewItem.Formula("b", display = false)
        val d = PreviewItem.Formula("d", display = true)
        assertEquals(listOf(listOf(a, b), listOf(d)), previewGroups(listOf(a, b, d)))
        assertEquals(listOf(listOf(d), listOf(a)), previewGroups(listOf(d, a)))
    }

    // --- Historie po uložení ---

    @Test
    fun savedHookGetsPreviousText() =
        runTest {
            val files = MemoryFiles().apply { notes["a.md"] = "x" }
            val controller = SaveController(files, "a.md")
            val calls = ArrayList<Pair<String?, String>>()
            controller.onSaved = { previous, text -> calls += previous to text }
            controller.load()
            controller.save("x")
            controller.save("y")
            controller.save("z", overwrite = true)
            assertEquals(listOf<Pair<String?, String>>("x" to "y", null to "z"), calls)
        }

    @Test
    fun missingFileErrorsAreRecognized() {
        assertTrue(isMissingFile(SamarException(ErrorCode.NOT_FOUND, "Poznámka „a.md“ neexistuje.")))
        assertTrue(isMissingFile(SamarException(ErrorCode.IO, "/vault/a.md: No such file or directory")))
        assertFalse(isMissingFile(SamarException(ErrorCode.IO, "Disk je plný.")))
        assertFalse(isMissingFile(SamarException(ErrorCode.INVALID_FILE, "Soubor není UTF-8.")))
    }
}

private class MemoryFiles : NoteFiles {
    val notes = HashMap<String, String>()

    override suspend fun readNote(path: String): NoteContent =
        NoteContent(path, notes[path] ?: throw SamarException(ErrorCode.NOT_FOUND, "nenalezeno"), bom = false, crlf = false)

    override suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult {
        notes[path] = text
        return SaveResult(saved = true)
    }

    override suspend fun checkExternal(path: String): ExternalState = ExternalState.UNCHANGED

    override suspend fun createNote(path: String): CreatedNote {
        notes[path] = ""
        return CreatedNote(path)
    }
}
