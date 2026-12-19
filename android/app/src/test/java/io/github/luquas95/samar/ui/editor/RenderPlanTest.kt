package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.HighlightResult
import io.github.luquas95.samar.core.LineInfo
import io.github.luquas95.samar.core.RenderBlock
import io.github.luquas95.samar.core.StyledSpan
import io.github.luquas95.samar.core.TaskBox
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RenderPlanTest {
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

    // --- Plán ---

    @Test
    fun planShiftsStylesToCurrentText() {
        val base = snapshot("hello world", styles = listOf(StyleRun(6, 11, StyleKind.LINK, bold = false, italic = false)))
        val plan = buildRenderPlan("XYhello world", base, 0, 0)
        assertEquals(listOf(StyleRun(8, 13, StyleKind.LINK, bold = false, italic = false)), plan.styles)
        assertEquals(13, plan.textLength)
        assertEquals(StyleKind.LINK, plan.linkAt(10)?.kind)
        assertNull(plan.linkAt(13))
    }

    @Test
    fun planWithoutSnapshotHasNoStyles() {
        val plan = buildRenderPlan("abc", null, 0, 0)
        assertTrue(plan.styles.isEmpty())
        assertTrue(plan.slots.isEmpty())
    }

    @Test
    fun blockPreviewHiddenWhileCursorInside() {
        val text = "```mermaid\ngraph TD\n```\nx"
        val base = snapshot(text, blocks = listOf(BlockRun(0, 23, "mermaid", "graph TD")))
        val outside = buildRenderPlan(text, base, 25, 25, defaultHeightPx = 40)
        assertEquals(1, outside.slots.size)
        assertEquals(23, outside.slots[0].anchor)
        assertEquals(listOf(PreviewItem.Diagram("graph TD")), outside.slots[0].items)
        assertEquals(40, outside.slots[0].heightPx)
        val inside = buildRenderPlan(text, base, 15, 15)
        assertTrue(inside.slots.isEmpty())
    }

    @Test
    fun measuredHeightIsUsed() {
        val text = "```mermaid\ngraph TD\n```\nx"
        val base = snapshot(text, blocks = listOf(BlockRun(0, 23, "mermaid", "graph TD")))
        val key = buildRenderPlan(text, base, 25, 25).slots[0].key
        assertEquals(300, buildRenderPlan(text, base, 25, 25, heights = mapOf(key to 300)).slots[0].heightPx)
    }

    @Test
    fun inlineMathOnSameLineShareSlot() {
        val text = "a \$x\$ b \$y\$\nnext"
        val base = snapshot(text, math = listOf(MathRun(2, 5, "x"), MathRun(8, 11, "y")))
        val plan = buildRenderPlan(text, base, 15, 15)
        assertEquals(1, plan.slots.size)
        assertEquals(11, plan.slots[0].anchor)
        assertEquals(listOf(PreviewItem.Formula("x", false), PreviewItem.Formula("y", false)), plan.slots[0].items)
        assertTrue(buildRenderPlan(text, base, 3, 3).slots.isEmpty())
    }

    @Test
    fun selectionOnlyChangeReusesRunLists() {
        // Pohyb kurzoru nepřepočítává úseky: plán s místy pro náhledy nese stejné seznamy.
        val text = "hello world"
        val base = buildTextPlan(text, snapshot(text, styles = listOf(StyleRun(6, 11, StyleKind.LINK, bold = false, italic = false))))
        val a = withPreviewSlots(base, 0, 0)
        val b = withPreviewSlots(base, 5, 5)
        assertTrue(a.styles === b.styles)
        assertEquals(a, b)
    }

    @Test
    fun largeNoteIsPlain() {
        assertTrue(shouldDecorate(1_000, 10))
        assertFalse(shouldDecorate(PLAIN_TEXT_CHARS + 1, 0))
        assertFalse(shouldDecorate(1_000, PLAIN_STYLE_RUNS + 1))
        val text = "x".repeat(PLAIN_TEXT_CHARS + 1)
        val styles = listOf(StyleRun(0, 1, StyleKind.LINK, bold = false, italic = false))
        val math = listOf(MathRun(2, 5, "x"))
        val plan = buildRenderPlan(text, snapshot(text, styles = styles, math = math), 0, 0)
        assertFalse(plan.decorate)
        // Úseky zůstanou pro klepnutí, náhledy ne.
        assertEquals(styles, plan.styles)
        assertTrue(plan.slots.isEmpty())
        // Výstup pole nese jen délku a výskyty hledání.
        val output = plan.forOutput()
        assertTrue(output.styles.isEmpty())
        assertEquals(plan.textLength, output.textLength)
    }

    @Test
    fun plainOutputIgnoresNewHighlight() {
        val text = "x".repeat(PLAIN_TEXT_CHARS + 1)
        val before = buildRenderPlan(text, null, 0, 0).forOutput()
        val after = buildRenderPlan(text, snapshot(text, styles = listOf(StyleRun(0, 1, StyleKind.LINK, bold = false, italic = false))), 0, 0).forOutput()
        assertEquals(before, after)
    }

    @Test
    fun unresolvedLinksShiftWithText() {
        val base = HighlightSnapshot.from("a [[x]]", HighlightResult(), unresolved = listOf(MatchRun(2, 7)))
        assertEquals(listOf(MatchRun(2, 7)), base.unresolved)
        assertEquals(listOf(MatchRun(4, 9)), buildRenderPlan("XYa [[x]]", base, 0, 0).unresolved)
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

    // --- Vložená místa ---

    @Test
    fun previewOffsetsRoundTrip() {
        // "abc\nd" → "abc" + "\n​" + "\nd"
        val offsets = PreviewOffsets(intArrayOf(3))
        assertEquals(5, offsets.toTransformedStart(3))
        assertEquals(3, offsets.toTransformedEnd(3))
        assertEquals(6, offsets.toTransformedStart(4))
        assertEquals(2, offsets.toTransformedStart(2))
        assertEquals(3, offsets.toOriginal(3))
        assertEquals(3, offsets.toOriginal(4))
        assertEquals(3, offsets.toOriginal(5))
        assertEquals(4, offsets.toOriginal(6))
        assertEquals(4, offsets.placeholderOffset(0))
    }

    @Test
    fun previewOffsetsWithTwoAnchors() {
        val offsets = PreviewOffsets(intArrayOf(3, 7))
        assertEquals(10, offsets.placeholderOffset(1))
        assertEquals(7 + 4, offsets.toTransformedStart(7))
        assertEquals(7 + 2, offsets.toTransformedEnd(7))
        assertEquals(8, offsets.toOriginal(12))
        assertEquals(7, offsets.toOriginal(10))
    }
}
