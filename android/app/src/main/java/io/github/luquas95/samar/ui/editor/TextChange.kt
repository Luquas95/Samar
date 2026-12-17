package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.TextEdit

/**
 * Úprava textu editoru: nahradit [start]..[end] (v textu před úpravou) řetězcem [text] a pak
 * nastavit výběr [selectionStart]..[selectionEnd] (v textu po úpravě). Stejný tvar jako
 * [TextEdit] z jádra, ale bez serializace, aby ho šlo vytvářet v čistých funkcích.
 */
data class TextChange(
    val start: Int,
    val end: Int,
    val text: String,
    val selectionStart: Int,
    val selectionEnd: Int = selectionStart,
) {
    /** Použije úpravu na [source] (pro testy a pro výpočty bez stavu pole). */
    fun applyTo(source: String): String = source.substring(0, start) + text + source.substring(end)

    /** Je úprava v mezích textu délky [length]? */
    fun fits(length: Int): Boolean = start in 0..end && end <= length
}

/** Úprava z jádra ([TextEdit]) jako [TextChange]. */
fun TextEdit.toChange(): TextChange = TextChange(start, end, text, selectionStart, selectionEnd)

/** Posune pozici [offset] v textu před úpravou na pozici v textu po úpravě. */
fun TextChange.mapOffset(offset: Int): Int =
    when {
        offset <= start -> offset
        offset >= end -> offset + text.length - (end - start)
        else -> start + text.length
    }
