package io.github.luquas95.samar.ui.editor

/**
 * Rozdíl dvou verzí textu jako jedna náhrada: úsek [start]..[oldEnd] starého textu se změnil na
 * [start]..[newEnd] nového. Slouží k posunu zvýraznění, než doběhne nové (bez blikání při psaní).
 */
data class TextDelta(val start: Int, val oldEnd: Int, val newEnd: Int) {
    val shift: Int get() = newEnd - oldEnd

    /** Začátek úseku: text vložený přesně na začátek do úseku nepatří. */
    fun mapStart(offset: Int): Int =
        when {
            offset < start -> offset
            offset >= oldEnd -> offset + shift
            else -> newEnd
        }

    /** Konec úseku: text vložený přesně na konec do úseku nepatří, uvnitř úseku ho prodlouží. */
    fun mapEnd(offset: Int): Int =
        when {
            offset <= start -> offset
            offset > oldEnd -> offset + shift
            else -> start
        }

    /** Posunutý úsek, nebo `null`, když zmizel. */
    fun mapRange(rangeStart: Int, rangeEnd: Int): Pair<Int, Int>? {
        val s = mapStart(rangeStart)
        val e = mapEnd(rangeEnd)
        return if (e > s) s to e else null
    }
}

/** Rozdíl [old] → [new] přes společný začátek a konec; `null`, když jsou texty stejné. */
fun diffTexts(old: String, new: String): TextDelta? {
    if (old == new) return null
    val shorter = minOf(old.length, new.length)
    var prefix = 0
    while (prefix < shorter && old[prefix] == new[prefix]) prefix++
    var suffix = 0
    while (suffix < shorter - prefix && old[old.length - 1 - suffix] == new[new.length - 1 - suffix]) suffix++
    return TextDelta(prefix, old.length - suffix, new.length - suffix)
}
