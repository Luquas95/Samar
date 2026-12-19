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

/**
 * Rozdíl po další úpravě: [delta] (starý text → dosavadní text, `null` = beze změny) a pak úprava
 * dosavadního textu od [start], kde se [removed] znaků nahradilo [inserted] znaky. Výsledek je
 * jedna náhrada starý text → nový text, která pokrývá obě úpravy (sjednocení změněných úseků).
 */
fun TextDelta?.then(start: Int, removed: Int, inserted: Int): TextDelta {
    val editEnd = start + removed
    if (this == null) return TextDelta(start, editEnd, start + inserted)
    // V souřadnicích dosavadního textu: změněný úsek [this.start, this.newEnd) a úprava [start, editEnd).
    val from = minOf(this.start, start)
    val to = maxOf(newEnd, editEnd)
    // Konec ve starém textu: za změněným úsekem se pozice liší o posun dosavadní změny.
    val oldTo = to - shift
    return TextDelta(from, oldTo, to + inserted - removed)
}

/** Pozice v novém textu → nejbližší pozice ve starém, která neleží za ní (začátek dotazu). */
fun TextDelta.toOldStart(offset: Int): Int =
    when {
        offset <= start -> offset
        offset >= newEnd -> offset - shift
        else -> start
    }

/** Pozice v novém textu → nejbližší pozice ve starém, která neleží před ní (konec dotazu). */
fun TextDelta.toOldEnd(offset: Int): Int =
    when {
        offset <= start -> offset
        offset >= newEnd -> offset - shift
        else -> oldEnd
    }
