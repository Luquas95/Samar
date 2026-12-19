package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.HighlightResult
import io.github.luquas95.samar.core.LineInfo
import io.github.luquas95.samar.core.RenderBlock
import io.github.luquas95.samar.core.StyledSpan
import io.github.luquas95.samar.core.TaskBox
import io.github.luquas95.samar.ui.theme.AmoledPalette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorDecorTest {
    private fun snapshot(text: String, styles: List<StyleRun> = emptyList(), blocks: List<BlockRun> = emptyList(), math: List<MathRun> = emptyList()) =
        HighlightSnapshot(
            text = text,
            styles = styles,
            fills = emptyList(),
            tints = emptyList(),
            tags = emptyList(),
            math = math,
            headings = emptyList(),
            tasks = emptyList(),
            blocks = blocks,
            embeds = emptyList(),
        )

    // --- Rozdíl textů ---

    @Test
    fun diffFindsInsertion() {
        assertNull(diffTexts("abc", "abc"))
        assertEquals(TextDelta(2, 2, 3), diffTexts("abc", "abXc"))
        assertEquals(TextDelta(2, 3, 2), diffTexts("aaa", "aa"))
    }

    @Test
    fun deltaShiftsRanges() {
        val insert = TextDelta(2, 2, 3)
        assertEquals(0 to 2, insert.mapRange(0, 2))
        assertEquals(3 to 6, insert.mapRange(2, 5))
        assertEquals(1 to 5, insert.mapRange(1, 4))
        val delete = TextDelta(1, 3, 1)
        assertNull(delete.mapRange(1, 3))
        assertEquals(0 to 2, delete.mapRange(0, 4))
    }

    @Test
    fun deltasCompose() {
        // „abc“ → „aXbc“ → „aXbYc“: jeden rozdíl od původního textu.
        val first = null.then(1, 0, 1)
        assertEquals(TextDelta(1, 1, 2), first)
        val both = first.then(3, 0, 1)
        assertEquals(TextDelta(1, 2, 4), both)
        assertEquals(0, both.toOldStart(0))
        assertEquals(3, both.toOldStart(5))
        assertEquals(1, both.toOldStart(2))
        assertEquals(2, both.toOldEnd(2))
        // Smazání za úpravou: konec se přepočítá na starý text.
        assertEquals(TextDelta(1, 3, 2), TextDelta(1, 1, 2).then(2, 2, 0))
    }

    // --- Převod zvýraznění ---

    @Test
    fun parsesColors() {
        assertEquals(0xA6FF5582L, parseRgba("#ff5582a6"))
        assertEquals(0xFF00AA00L, parseRgba("#00aa00"))
        assertNull(parseRgba("xyz"))
        assertNull(parseRgba("#12"))
        assertNull(parseRgba(null))
    }

    @Test
    fun snapshotConvertsLinesToRanges() {
        val text = "# Nadpis\n- [x] a\n```mermaid\ngraph TD\n```\nx"
        val result =
            HighlightResult(
                spans = listOf(StyledSpan(0, 2, "marker", bold = false, italic = false), StyledSpan(2, 99, "heading", bold = true, italic = false)),
                lines =
                    listOf(
                        LineInfo(line = 0, heading = 1),
                        LineInfo(line = 1, task = TaskBox(start = 11, end = 14, status = "x", checked = true)),
                    ),
                blocks = listOf(RenderBlock(kind = "mermaid", startLine = 2, endLine = 4, source = "graph TD")),
            )
        val snapshot = HighlightSnapshot.from(text, result)
        // Úsek mimo text se zahodí.
        assertEquals(listOf(StyleRun(0, 2, StyleKind.MARKER, bold = false, italic = false)), snapshot.styles)
        assertEquals(listOf(HeadingRun(0, 8, 1)), snapshot.headings)
        assertEquals(listOf(TaskRun(11, 14, checked = true)), snapshot.tasks)
        assertEquals(listOf(BlockRun(17, 40, "mermaid", "graph TD")), snapshot.blocks)
    }

    @Test
    fun unknownStyleIsPlainText() {
        assertEquals(StyleKind.UNKNOWN, StyleKind.of("future-style"))
        assertEquals(StyleKind.TOKEN_KEYWORD, StyleKind.of("token-keyword"))
    }

    // --- Úseky pro rozsah ---

    private val palette = DecoPalette.of(AmoledPalette)

    private fun decos(base: HighlightSnapshot, delta: TextDelta? = null, from: Int = 0, to: Int = 1_000) =
        collectDecos(decorDataOf(base), delta, from, to, palette, statusAt = { ' ' })

    @Test
    fun decosShiftWithEditsBefore() {
        val base = snapshot("hello world", styles = listOf(StyleRun(6, 11, StyleKind.LINK, bold = false, italic = false)))
        val out = decos(base, delta = TextDelta(0, 0, 2))
        assertEquals(1, out.size)
        assertEquals(8, out[0].start)
        assertEquals(13, out[0].end)
        assertEquals(palette.accent, out[0].style.fg)
        assertTrue(out[0].style.underline)
    }

    @Test
    fun decosOnlyForRequestedRange() {
        val styles = (0 until 100).map { StyleRun(it * 10, it * 10 + 5, StyleKind.CODE, bold = false, italic = false) }
        val base = snapshot("x".repeat(1_000), styles = styles)
        val out = decos(base, from = 200, to = 300)
        assertEquals((20 until 30).map { it * 10 }, out.map { it.start })
    }

    @Test
    fun overwrittenRunDisappears() {
        val base = snapshot("hello world", styles = listOf(StyleRun(6, 11, StyleKind.LINK, bold = false, italic = false)))
        // „world“ přepsáno celé: úsek zmizí do dalšího zvýraznění.
        assertTrue(decos(base, delta = TextDelta(6, 11, 7)).isEmpty())
    }

    @Test
    fun plainTextHasNoSpan() {
        val base = snapshot("abc", styles = listOf(StyleRun(0, 3, StyleKind.TEXT, bold = false, italic = false)))
        assertTrue(decos(base).isEmpty())
    }

    @Test
    fun matchesShiftWithOwnDelta() {
        val out =
            collectDecos(
                data = null,
                delta = null,
                from = 0,
                to = 100,
                palette = palette,
                statusAt = { ' ' },
                matches = listOf(MatchRun(2, 4), MatchRun(10, 12)),
                currentMatch = 1,
                matchDelta = TextDelta(0, 0, 1),
            )
        assertEquals(listOf(3 to 5, 11 to 13), out.map { it.start to it.end })
        assertEquals(palette.selection, out[0].style.bg)
        assertEquals(palette.accent, out[1].style.bg)
    }

    @Test
    fun unresolvedLinksShiftWithText() {
        val base = HighlightSnapshot.from("a [[x]]", HighlightResult(), unresolved = listOf(MatchRun(2, 7)))
        assertEquals(listOf(MatchRun(2, 7)), base.unresolved)
        val out = decos(base, delta = TextDelta(0, 0, 2))
        assertEquals(listOf(4 to 9), out.map { it.start to it.end })
        assertEquals(palette.muted, out.single().style.fg)
    }

    @Test
    fun runIndexFindsOverlappingRuns() {
        val runs = listOf(MatchRun(0, 100), MatchRun(5, 6), MatchRun(50, 60), MatchRun(200, 210)).map { PaintRun(it.start, it.end, 0, RunPaint.Tag) }
        val index = RunIndex(runs)
        assertEquals(listOf(0, 50), index.query(55, 58).map { it.start })
        assertEquals(listOf(200), index.query(205, 300).map { it.start })
        assertTrue(index.query(150, 190).isEmpty())
        assertEquals(4, index.size)
    }

    @Test
    fun metricSpansAreFewAndMerged() {
        val code = DecoStyle(DecoLayer.KIND, fg = 1, mono = true)
        val bold = DecoStyle(DecoLayer.KIND, fg = 2, bold = true)
        val heading = DecoStyle(DecoLayer.HEADING, fg = 3, bold = true, scale = 1.4f)
        val out =
            splitMetric(
                listOf(Deco(0, 5, code), Deco(5, 9, code), Deco(20, 25, bold), Deco(30, 40, heading)),
                listOf(LineDeco(8, 15, LineKind.Code)),
            )
        // Kód: barva zvlášť, písmo kódu jedním úsekem i s blokem kódu.
        assertTrue(Deco(0, 5, code.copy(mono = false)) in out)
        assertEquals(listOf(Deco(0, 15, DecoStyle(DecoLayer.KIND, mono = true))), out.filter { it.style.mono })
        // Tučné jen překreslí, nadpis zůstane celý.
        assertFalse(bold.metric)
        assertTrue(Deco(20, 25, bold) in out)
        assertTrue(Deco(30, 40, heading) in out)
        assertEquals(2, out.count { it.style.metric })
    }

    // --- Náhledy ---

    @Test
    fun blockPreviewHiddenWhileCursorInside() {
        val text = "```mermaid\ngraph TD\n```\nx"
        val data = decorDataOf(snapshot(text, blocks = listOf(BlockRun(0, 23, "mermaid", "graph TD"))))
        val outside = collectSlots(data, null, 0, text.length, 25, 25, diagrams = true, formulas = true)
        assertEquals(1, outside.size)
        assertEquals(23, outside[0].anchor)
        assertEquals(listOf(PreviewItem.Diagram("graph TD")), outside[0].items)
        assertTrue(collectSlots(data, null, 0, text.length, 15, 15, diagrams = true, formulas = true).isEmpty())
        assertTrue(collectSlots(data, null, 0, text.length, 25, 25, diagrams = false, formulas = true).isEmpty())
    }

    @Test
    fun editedBlockHasNoPreviewUntilNextHighlight() {
        val text = "```mermaid\ngraph TD\n```\nx"
        val data = decorDataOf(snapshot(text, blocks = listOf(BlockRun(0, 23, "mermaid", "graph TD"))))
        // Úprava uvnitř bloku: náhled zmizí; úprava za ním ho jen nechá.
        assertTrue(collectSlots(data, TextDelta(14, 14, 15), 0, 100, 99, 99, diagrams = true, formulas = true).isEmpty())
        assertEquals(1, collectSlots(data, TextDelta(25, 25, 26), 0, 100, 99, 99, diagrams = true, formulas = true).size)
    }

    @Test
    fun inlineMathOnSameLineShareSlot() {
        val text = "a \$x\$ b \$y\$\nnext"
        val data = decorDataOf(snapshot(text, math = listOf(MathRun(2, 5, "x"), MathRun(8, 11, "y"))))
        val slots = collectSlots(data, null, 0, text.length, 15, 15, diagrams = true, formulas = true)
        assertEquals(1, slots.size)
        assertEquals(11, slots[0].anchor)
        assertEquals(listOf(PreviewItem.Formula("x", false), PreviewItem.Formula("y", false)), slots[0].items)
        assertTrue(collectSlots(data, null, 0, text.length, 3, 3, diagrams = true, formulas = true).isEmpty())
    }

    @Test
    fun inlineFormulasShareRowBlocksStack() {
        val layout =
            layoutPreview(
                listOf(PreviewBox(30, 10, inline = true, centered = false), PreviewBox(30, 20, inline = true, centered = false), PreviewBox(50, 40, inline = false, centered = true)),
                maxWidth = 100, gapX = 5, gapY = 2, itemPad = 1, outerPad = 3,
            )
        assertEquals(PlacedBox(0, 4, 30, 10), layout.boxes[0])
        assertEquals(PlacedBox(35, 4, 30, 20), layout.boxes[1])
        // Blok pod řadou vzorců, na střed.
        assertEquals(PlacedBox(25, 26, 50, 40), layout.boxes[2])
        assertEquals(26 + 40 + 1 + 3, layout.height)
    }

    @Test
    fun widePreviewShrinksToWidth() {
        val layout = layoutPreview(listOf(PreviewBox(400, 200, inline = false, centered = false)), maxWidth = 100, gapX = 0, gapY = 0, itemPad = 0, outerPad = 0)
        assertEquals(PlacedBox(0, 0, 100, 50), layout.boxes.single())
        assertEquals(0, layoutPreview(emptyList(), 100, 0, 0, 0, 0).height)
    }

    // --- Rozdíl a rozsah ---

    @Test
    fun diffKeepsUnchangedSpans() {
        val diff = diffDecos(listOf(1, 2, 3, 9), listOf(2, 3, 4)) { it == 9 }
        assertEquals(listOf(1), diff.remove)
        assertEquals(listOf(4), diff.add)
        // Duplicitní aplikované rozpětí se odebere.
        assertEquals(listOf(2), diffDecos(listOf(2, 2), listOf(2)).remove)
    }

    @Test
    fun decorationRangeAddsReserve() {
        assertEquals(10..69, decorationLines(30, 49, 1_000))
        assertEquals(0..39, decorationLines(0, 19, 1_000))
        assertEquals(960..999, decorationLines(980, 999, 1_000))
        assertTrue(decorationLines(0, 0, 0).isEmpty())
        assertTrue(coversVisible(0, 100, 10, 90))
        assertFalse(coversVisible(20, 100, 10, 90))
    }

    @Test
    fun calloutsAndCodeBlocksBecomeLineDecos() {
        val text = "a\n> [!note] T\n> b\n```\nx\n```"
        val result =
            HighlightResult(
                lines =
                    listOf(
                        LineInfo(1, block = "callout-header", callout = "note"),
                        LineInfo(2, block = "callout-body"),
                        LineInfo(3, block = "fence-open"),
                        LineInfo(4, block = "code"),
                        LineInfo(5, block = "fence-close"),
                    ),
            )
        val data = decorDataOf(HighlightSnapshot.from(text, result))
        val lines = collectLineDecos(data, TextDelta(0, 0, 2), 0, 100)
        val callout = lines.single { it.kind is LineKind.Callout }
        assertEquals(text.indexOf("> [!") + 2, callout.start)
        val code = lines.single { it.kind == LineKind.Code }
        assertEquals(text.indexOf("```") + 2, code.start)
        assertEquals(text.length + 2, code.end)
        // Pozice v bloku kódu je kód (klepnutí tam nic neotevírá).
        assertTrue(data.inCode(text.indexOf("x\n```")))
        assertFalse(data.inCode(0))
    }

    @Test
    fun lightColorsBecomeReadable() {
        // Žlutá #f9e2af na bílé → ztmavená na polovinu; na černé zůstane.
        assertEquals(0xFF7C7157L, readableTextArgb(0xFFF9E2AFL, darkBackground = false))
        assertEquals(0xFFF9E2AFL, readableTextArgb(0xFFF9E2AFL, darkBackground = true))
        // Černá na černé zesvětlí, na bílé zůstane.
        assertEquals(0xFF7F7F7FL, readableTextArgb(0xFF000000L, darkBackground = true))
        assertEquals(0xFF000000L, readableTextArgb(0xFF000000L, darkBackground = false))
    }
}
