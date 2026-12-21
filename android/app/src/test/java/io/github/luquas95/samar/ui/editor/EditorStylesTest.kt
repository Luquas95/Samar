package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import io.github.luquas95.samar.ui.theme.AmoledPalette
import io.github.luquas95.samar.ui.theme.DefaultPalette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class EditorStylesTest {
    private fun task(palette: DecoPalette, status: Char, checked: Boolean = status == 'x') =
        styleOf(RunPaint.Task(checked), DecoLayer.TASK, palette, status)

    @Test
    fun customTaskStatesHaveOwnStyle() {
        val p = DecoPalette.of(AmoledPalette)
        assertEquals(p.accent, task(p, ' ')?.fg)
        assertEquals(p.muted, task(p, 'x')?.fg)
        assertEquals(p.warning, task(p, '/')?.fg)
        assertEquals(true, task(p, '-')?.strike)
        assertEquals(p.error, task(p, '!')?.fg)
    }

    @Test
    fun questionAndImportantDiffer() {
        for (palette in listOf(AmoledPalette, DefaultPalette)) {
            val p = DecoPalette.of(palette)
            assertNotEquals(task(p, '?')?.fg, task(p, '!')?.fg)
            assertNotEquals(task(p, '?')?.fg, task(p, '/')?.fg)
        }
        // Na černé stejná žlutá jako ve čtení.
        assertEquals(Color(0xFFE5C07B).toArgb(), task(DecoPalette.of(AmoledPalette), '?')?.fg)
    }

    @Test
    fun headingsScaleAndMarkersAreMuted() {
        val p = DecoPalette.of(AmoledPalette)
        val h1 = styleOf(RunPaint.Heading(1), DecoLayer.HEADING, p)
        assertEquals(1.6f, h1?.scale)
        assertEquals(true, h1?.metric)
        assertEquals(p.muted, styleOf(RunPaint.Kind(StyleKind.MARKER, bold = false, italic = false), DecoLayer.KIND, p)?.fg)
        // Barva jen překreslí: bez nové sazby.
        assertEquals(false, styleOf(RunPaint.Tag, DecoLayer.TAG, p)?.metric)
        assertEquals(true, styleOf(RunPaint.Kind(StyleKind.CODE, bold = false, italic = false), DecoLayer.KIND, p)?.mono)
    }

    @Test
    fun calloutIconsByKind() {
        assertEquals(CalloutIcon.NOTE, calloutIcon("note"))
        assertEquals(CalloutIcon.NOTE, calloutIcon("neznamy"))
        assertEquals(CalloutIcon.WARNING, calloutIcon("Caution"))
        assertEquals(CalloutIcon.TIP, calloutIcon("important"))
        assertEquals(CalloutIcon.SUCCESS, calloutIcon("done"))
        assertEquals(CalloutIcon.ABSTRACT, calloutIcon("tldr"))
        assertEquals(CalloutIcon.DANGER, calloutIcon("error"))
    }

    @Test
    fun highlightTextIsBlackOrWhiteByContrast() {
        val black = 0xFF000000.toInt()
        val white = 0xFFFFFFFF.toInt()
        // Jako desktop: tmavě červené podbarvení = bílé písmo, žluté = černé.
        assertEquals(white, textOnArgb(0xFF800000.toInt(), black))
        assertEquals(black, textOnArgb(0xFFFFFF00.toInt(), black))
        // Průhledné zelené a červené podbarvení Highlightru (`#BBFABBA6`, `#FF5582A6`) na černém pozadí.
        assertEquals(black, textOnArgb(0xA6BBFABB.toInt(), black))
        assertEquals(white, textOnArgb(0xA6FF5582.toInt(), black))
        // Stejné podbarvení na bílém pozadí je světlejší, písmo zůstane černé.
        assertEquals(black, textOnArgb(0xA6BBFABB.toInt(), white))
        for (palette in listOf(AmoledPalette, DefaultPalette)) {
            val p = DecoPalette.of(palette)
            val style = styleOf(RunPaint.Fill(null), DecoLayer.FILL, p)
            assertEquals(p.yellow, style?.bg)
            assertEquals(textOnArgb(p.yellow, p.bg), style?.fg)
        }
    }
}
