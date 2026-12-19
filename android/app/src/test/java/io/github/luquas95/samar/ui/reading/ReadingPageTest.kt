package io.github.luquas95.samar.ui.reading

import androidx.compose.ui.graphics.Color
import io.github.luquas95.samar.ui.theme.AmoledPalette
import io.github.luquas95.samar.ui.theme.LightPalette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReadingPageTest {
    @Test
    fun odkazyZJadra() {
        assertEquals(ReadingAction.WikiLink("Moje poznámka#Nadpis"), parseReadingUrl("samar-wiki:Moje%20pozn%C3%A1mka%23Nadpis"))
        assertEquals(ReadingAction.MarkdownLink("projekty/a b.md"), parseReadingUrl("samar-md:projekty/a%20b.md"))
        assertEquals(ReadingAction.Tag("projekt/samar"), parseReadingUrl("samar-tag:%23projekt%2Fsamar"))
        assertEquals(ReadingAction.Tag("todo"), parseReadingUrl("samar-tag:todo"))
    }

    @Test
    fun ukolPodleRadku() {
        assertEquals(ReadingAction.ToggleTask(12), parseReadingUrl("samar-task:12"))
        assertNull(parseReadingUrl("samar-task:-1"))
        assertNull(parseReadingUrl("samar-task:x"))
    }

    @Test
    fun vnejsiOdkazyJenBezpecnaSchemata() {
        assertEquals(ReadingAction.External("https://example.com/a?b=1"), parseReadingUrl("https://example.com/a?b=1"))
        assertEquals(ReadingAction.External("mailto:user@user.abc"), parseReadingUrl("mailto:user@user.abc"))
        assertNull(parseReadingUrl("javascript:alert(1)"))
        assertNull(parseReadingUrl("file:///etc/passwd"))
        assertNull(parseReadingUrl("intent://x#Intent;end"))
        assertNull(parseReadingUrl("samar-wiki:"))
        assertNull(parseReadingUrl("samar-tag:%23"))
    }

    @Test
    fun dekodovaniProcent() {
        assertEquals("a+b", percentDecode("a+b"))
        assertEquals("100% jistě", percentDecode("100% jist%C4%9B"))
        assertEquals("%G1", percentDecode("%G1"))
        assertEquals("konec%", percentDecode("konec%"))
        assertEquals("😀 ž", percentDecode("😀%20%C5%BE"))
    }

    @Test
    fun barvyJakoCss() {
        assertEquals("#00aa00", ReadingColors.css(Color(0xFF00AA00)))
        assertEquals("rgba(255,0,0,0.502)", ReadingColors.css(Color(0x80FF0000)))
        val dark = ReadingColors.from(AmoledPalette)
        assertEquals("#000000", dark.bg)
        assertTrue(dark.dark)
        assertFalse(ReadingColors.from(LightPalette).dark)
    }

    @Test
    fun strankaObsahujeFragmentStylACsp() {
        val page = readingDocument("<p>Ahoj</p>", ReadingColors.from(AmoledPalette), restoreScrollY = 240, nonce = "abc")
        assertTrue(page.startsWith("<!DOCTYPE html>"))
        assertTrue("<main id=\"samar\"><p>Ahoj</p></main>" in page)
        assertTrue("script-src 'nonce-abc'" in page)
        assertTrue("default-src 'none'" in page)
        assertTrue("<script nonce=\"abc\">" in page)
        assertTrue("var y=240;" in page)
        assertTrue("--bg:#000000" in page)
        assertTrue("content=\"dark\"" in page)
        assertTrue("samar-task:" in page)
        // Šablona nesmí obsahovat nevyplněné proměnné Kotlinu.
        assertFalse("\${" in page)
    }

    @Test
    fun pismoAplikaceSbalitelneCalloutyAHotoveUkoly() {
        val page = readingDocument("", ReadingColors.from(AmoledPalette), restoreScrollY = 0, nonce = "n")
        assertTrue("font-src data: file:;" in page)
        assertTrue("src:url('file:///android_res/font/liberation_sans_regular.ttf')" in page)
        assertTrue("src:url('file:///android_res/font/liberation_sans_bold.ttf');font-weight:bold;font-style:normal" in page)
        assertTrue("font:16px/1.6 'Liberation Sans',sans-serif" in page)
        assertTrue(".callout.is-collapsed>:not(.callout-title){display:none}" in page)
        assertTrue("classList.toggle('is-collapsed')" in page)
        assertTrue(".task-done{text-decoration:line-through}" in page)
    }

    @Test
    fun stavCalloutuZAdresy() {
        assertEquals("Pozn%C3%A1mka%010" to true, parseCalloutUrl("samar-callout:1:Pozn%C3%A1mka%010"))
        assertEquals("Tip%010" to false, parseCalloutUrl("samar-callout:0:Tip%010"))
        assertNull(parseCalloutUrl("samar-callout:2:Tip"))
        assertNull(parseCalloutUrl("samar-callout:1:"))
        // Klíč se vkládá do skriptu: uvozovky a značky neprojdou.
        assertNull(parseCalloutUrl("samar-callout:1:a'b"))
        assertNull(parseCalloutUrl("samar-callout:1:<script>"))
        assertNull(parseCalloutUrl("samar-task:3"))
        assertNull(parseReadingUrl("samar-callout:1:Tip"))
    }

    @Test
    fun stavyCalloutuPrezijiPrekresleni() {
        assertEquals("{}", calloutStatesScript(emptyMap()))
        assertEquals("{'A%010':1,'B%011':0}", calloutStatesScript(linkedMapOf("A%010" to true, "B%011" to false, "x'y" to true)))
        val page =
            readingDocument("", ReadingColors.from(AmoledPalette), restoreScrollY = 0, nonce = "n", callouts = mapOf("A%010" to false))
        assertTrue("var states={'A%010':0}" in page)
        assertTrue("samar-callout:" in page)
        assertFalse("\${" in page)
    }

    @Test
    fun zaskrtavatkaVlastniPodobouNeEmoji() {
        val page = readingDocument("", ReadingColors.from(AmoledPalette), restoreScrollY = 0, nonce = "n")
        assertTrue("appearance:none" in page)
        assertTrue("input.task[data-task]::after{content:attr(data-task)" in page)
        assertFalse("accent-color" in page)
    }

    @Test
    fun zapornyPosunSeOrizne() {
        val page = readingDocument("", ReadingColors.from(LightPalette), restoreScrollY = -5, nonce = "n")
        assertTrue("var y=0;" in page)
        assertTrue("content=\"light\"" in page)
    }

    @Test
    fun nonceJeNahodna() {
        val a = newNonce()
        assertTrue(a.length >= 20)
        assertTrue(a.all { it.isLetterOrDigit() || it == '-' || it == '_' })
        assertNotEquals(a, newNonce())
    }

    @Test
    fun citaceATabulkyCitelne() {
        // CT-1: citace barvou textu s pruhem muted, rámečky tabulek a kódu muted (ne tmavý border).
        val page = readingDocument("", ReadingColors.from(AmoledPalette), restoreScrollY = 0, nonce = "n")
        assertTrue(page.contains("blockquote{margin:1em 0;padding:0 0 0 12px;border-left:3px solid var(--muted);color:var(--fg)}"))
        assertTrue(page.contains("th,td{border:1px solid var(--muted)"))
        assertTrue(page.contains("pre{border:1px solid var(--muted)"))
    }
}
