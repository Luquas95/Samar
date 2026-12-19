package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LargeNoteTapTest {
    // --- Klepnutí na řádek velké poznámky ---

    @Test
    fun findsTaskBoxAtLineStart() {
        assertEquals(LineTap.Task(2, 5), taskBoxIn("- [ ] koupit mléko"))
        assertEquals(LineTap.Task(3, 6), taskBoxIn("1. [x] hotovo"))
        assertEquals(LineTap.Task(3, 6), taskBoxIn("\t+ [/] rozpracováno"))
        assertEquals(LineTap.Task(4, 7), taskBoxIn("> - [?] v citaci"))
        assertEquals(LineTap.Task(2, 5), taskBoxIn("* [!]"))
        assertNull(taskBoxIn("text - [ ] uprostřed"))
        assertNull(taskBoxIn("- [ ]bez mezery"))
        assertNull(taskBoxIn("- [] prázdné"))
    }

    @Test
    fun findsLinksUnderOffset() {
        val line = "viz [[Základy#Nadpis|alias]] a [web](https://example.com) a ![[obr.png]]"
        assertEquals(LineTap.Link(4, 28), lineTapTarget(line, 4))
        assertEquals(LineTap.Link(4, 28), lineTapTarget(line, 27))
        assertNull(lineTapTarget(line, 28))
        assertEquals(LineTap.Link(31, 57), lineTapTarget(line, 40))
        assertEquals(LineTap.Link(60, 72), lineTapTarget(line, 61))
        assertNull(lineTapTarget(line, 1))
    }

    @Test
    fun bareUrlWithoutTrailingPunctuation() {
        val line = "Adresa https://example.com/a?b=1. Konec"
        assertEquals(LineTap.Url(7, 32, "https://example.com/a?b=1"), lineTapTarget(line, 10))
        // Tečka za adresou k ní nepatří.
        assertNull(lineTapTarget(line, 32))
    }

    @Test
    fun tagsButNotHeadingsNumbersOrCode() {
        assertEquals(LineTap.Tag(5, 15, "projekt/a"), lineTapTarget("úkol #projekt/a dnes", 8))
        assertNull(lineTapTarget("# Nadpis", 0))
        assertNull(lineTapTarget("číslo #123", 8))
        assertNull(lineTapTarget("a#b", 2))
        assertNull(lineTapTarget("kód `#tag` a `[[x]]`", 6))
        assertNull(lineTapTarget("kód `#tag` a `[[x]]`", 15))
        assertNull(lineTapTarget("", 0))
        assertNull(lineTapTarget("abc", 10))
    }

    @Test
    fun linkWinsOverTagInsideUrl() {
        val line = "[[Poznámka#Nadpis]] https://x.cz/#kotva"
        assertTrue(lineTapTarget(line, 12) is LineTap.Link)
        assertTrue(lineTapTarget(line, 35) is LineTap.Url)
    }

    @Test
    fun lineCheckBeforeTaskToggle() {
        val text = "a\n- [ ] úkol\nb"
        assertTrue(text.hasLineAt(2, "- [ ] úkol"))
        assertFalse(text.hasLineAt(2, "- [ ] úk"))
        assertFalse(text.hasLineAt(3, " [ ] úkol"))
        assertFalse(text.hasLineAt(10, "- [ ] úkol"))
        assertTrue("".hasLineAt(0, ""))
    }

    // --- Vkládání po částech ---

    @Test
    fun chunksEndAtLineBreaks() {
        val text = "aaaa\nbbbb\ncccc\n"
        assertEquals(10, fillChunkEnd(text, 0, 12))
        assertEquals(5, fillChunkEnd(text, 0, 5))
        assertEquals(text.length, fillChunkEnd(text, 10, 100))
        assertEquals(text.length, fillChunkEnd(text, 0, Int.MAX_VALUE))
        assertEquals(text.length, fillChunkEnd(text, text.length, 10))
    }

    @Test
    fun longParagraphGoesInOnePiece() {
        val text = "x".repeat(50) + "\n" + "y".repeat(10)
        // Bez konce řádku v úseku sahá část až na konec odstavce (nesází se znovu po kouscích).
        assertEquals(51, fillChunkEnd(text, 0, 10))
        assertEquals(30, fillChunkEnd("z".repeat(30), 0, 10))
    }

    @Test
    fun chunkSizeFollowsMeasuredSpeed() {
        // 4 000 znaků za 8 ms: na polovinu rozpočtu (4 ms) 2 000 znaků.
        assertEquals(2_000, nextFillChunk(4_000, 4_000, 8_000_000L, 8_000_000L))
        // Hodně rychlé zařízení: strop, pomalé: spodní mez.
        assertEquals(FILL_MAX_CHUNK, nextFillChunk(4_000, 4_000, 1_000L))
        assertEquals(FILL_MIN_CHUNK, nextFillChunk(4_000, 10, 100_000_000L))
        // Bez měření se část zvětší.
        assertEquals(8_000, nextFillChunk(4_000, 0, 0L))
    }
}
