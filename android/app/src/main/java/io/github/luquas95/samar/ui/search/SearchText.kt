package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.TextEdit
import java.text.Normalizer

// Čistá logika textu pro balík C: zvýraznění, úryvky, dohledání řádku, úpravy textu.
// Pozice jsou indexy String (UTF-16), rozsahy IntRange jsou uzavřené (first..last).

/** Text s označenými úseky (nalezené znaky nebo slova). */
data class MarkedText(val text: String, val marks: List<IntRange>)

/**
 * Souvislé úseky z pozic znaků [positions] v [text] (rychlé přepínání). Pozice mimo text se
 * vynechají, sousední se spojí. Znak mimo BMP (dvojice náhradních znaků) se označí celý.
 */
fun rangesOf(text: String, positions: List<Int>): List<IntRange> {
    val units = sortedSetOf<Int>()
    for (position in positions) {
        if (position < 0 || position >= text.length) continue
        units += position
        if (Character.isHighSurrogate(text[position]) && position + 1 < text.length) {
            units += position + 1
        }
    }
    val ranges = mutableListOf<IntRange>()
    var start = -1
    var last = -1
    for (unit in units) {
        if (start >= 0 && unit == last + 1) {
            last = unit
            continue
        }
        if (start >= 0) ranges += start..last
        start = unit
        last = unit
    }
    if (start >= 0) ranges += start..last
    return ranges
}

/**
 * Rozloží úryvek fulltextu: úseky v `[hranatých závorkách]` jsou nalezená slova (stejně jako
 * `snippet_runs` na desktopu). Konce řádků se nahradí mezerou, pokud není [keepNewlines].
 * Neuzavřená `[` se bere jako obyčejný text.
 */
fun parseSnippet(snippet: String, keepNewlines: Boolean = false): MarkedText {
    val source = if (keepNewlines) snippet else snippet.replace('\n', ' ')
    val text = StringBuilder()
    val marks = mutableListOf<IntRange>()
    var index = 0
    while (index < source.length) {
        val open = source.indexOf('[', index)
        if (open < 0) {
            text.append(source, index, source.length)
            break
        }
        val close = source.indexOf(']', open + 1)
        if (close < 0) {
            text.append(source, index, source.length)
            break
        }
        text.append(source, index, open)
        val start = text.length
        text.append(source, open + 1, close)
        if (close > open + 1) marks += start until text.length
        index = close + 1
    }
    return MarkedText(text.toString(), marks)
}

/** Text pro porovnání bez diakritiky a velikosti písmen (jako fulltext v jádru). */
fun foldForMatch(text: String): String =
    Normalizer.normalize(text, Normalizer.Form.NFD).replace(COMBINING_MARKS, "").lowercase()

private val COMBINING_MARKS = Regex("\\p{M}+")

private const val MIN_FRAGMENT = 6

/**
 * Řádek (od 0) poznámky [noteText], ze kterého pochází úryvek [snippet], nebo `null`.
 * Nejdřív hledá souvislý kus úryvku kolem prvního nalezeného slova, pak řádek s nejvíce
 * nalezenými slovy (slova jsou předpony, porovnává se bez diakritiky).
 */
fun lineOfSnippet(noteText: String, snippet: String): Int? {
    val marked = parseSnippet(snippet, keepNewlines = true)
    val words =
        marked.marks
            .map { foldForMatch(marked.text.substring(it.first, it.last + 1)).trim() }
            .filter { it.isNotEmpty() }
            .distinct()
    if (words.isEmpty()) return null
    val lines = noteText.split('\n').map { foldForMatch(it.removeSuffix("\r")) }

    val firstMark = marked.marks.first()
    val pieceStart = marked.text.lastIndexOf('\n', firstMark.first).let { if (it < 0) 0 else it + 1 }
    val pieceEnd = marked.text.indexOf('\n', firstMark.last).let { if (it < 0) marked.text.length else it }
    val fragment = foldForMatch(marked.text.substring(pieceStart, pieceEnd)).trim(' ', '\t', '…').trim()
    if (fragment.length >= MIN_FRAGMENT) {
        val exact = lines.indexOfFirst { it.contains(fragment) }
        if (exact >= 0) return exact
    }

    var best = -1
    var bestCount = 0
    lines.forEachIndexed { index, line ->
        val count = words.count { line.contains(it) }
        if (count > bestCount) {
            best = index
            bestCount = count
        }
    }
    return if (best >= 0) best else null
}

/** Název poznámky z cesty: jméno souboru bez `.md`. */
fun titleOf(path: String): String {
    val name = path.substringAfterLast('/')
    return when {
        name.endsWith(".md", ignoreCase = true) -> name.dropLast(3)
        else -> name
    }
}

/** Složka poznámky (bez koncového `/`), prázdná u poznámky v kořeni. */
fun folderOf(path: String): String = path.substringBeforeLast('/', missingDelimiterValue = "")

/** Použije úpravu jádra na [text]; rozsah mimo text se ořízne. */
fun applyEdit(text: String, edit: TextEdit): String {
    val start = edit.start.coerceIn(0, text.length)
    val end = edit.end.coerceIn(start, text.length)
    return text.substring(0, start) + edit.text + text.substring(end)
}

/** Obsah frontmatteru YAML (bez ohraničení `---`), `null` = poznámka ho nemá. */
fun frontmatterOf(text: String): String? {
    val body = text.removePrefix("\uFEFF")
    val lines = body.split('\n')
    if (lines.isEmpty() || lines[0].trimEnd('\r') != "---") return null
    val end = (1 until lines.size).firstOrNull { lines[it].trimEnd('\r').let { line -> line == "---" || line == "..." } }
        ?: return null
    return lines.subList(1, end).joinToString("\n") { it.trimEnd('\r') }
}
