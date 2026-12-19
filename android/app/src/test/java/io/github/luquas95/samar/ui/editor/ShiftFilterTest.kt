package io.github.luquas95.samar.ui.editor

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ShiftFilterTest {
    @Test
    fun spanAfterInsertionIsPureShift() {
        // Vložen 1 znak na pozici 10 (nový konec úpravy 11): rozpětí 20..30 → 21..31.
        assertTrue(isPureShift(editEnd = 11, delta = 1, ostart = 20, oend = 30, nstart = 21, nend = 31))
        // Rozpětí začínající hned za vloženým znakem.
        assertTrue(isPureShift(editEnd = 11, delta = 1, ostart = 10, oend = 15, nstart = 11, nend = 16))
    }

    @Test
    fun spanAfterDeletionIsPureShift() {
        // Smazány 3 znaky 10..13: rozpětí 20..30 → 17..27.
        assertTrue(isPureShift(editEnd = 10, delta = -3, ostart = 20, oend = 30, nstart = 17, nend = 27))
    }

    @Test
    fun spanAroundOrBeforeEditIsNotShift() {
        // Úprava uvnitř rozpětí: konec se posunul, začátek ne.
        assertFalse(isPureShift(editEnd = 11, delta = 1, ostart = 5, oend = 30, nstart = 5, nend = 31))
        // Rozpětí přesunuté jinam (ne o délku úpravy).
        assertFalse(isPureShift(editEnd = 11, delta = 1, ostart = 20, oend = 30, nstart = 40, nend = 50))
        // Náhrada beze změny délky není posun.
        assertFalse(isPureShift(editEnd = 11, delta = 0, ostart = 20, oend = 30, nstart = 20, nend = 30))
        // Rozpětí před úpravou.
        assertFalse(isPureShift(editEnd = 11, delta = 1, ostart = 0, oend = 5, nstart = 1, nend = 6))
    }
}
