package io.github.luquas95.samar.ui.editor

import kotlin.math.max
import kotlin.math.min

// Úpravy textu Markdownu pro lištu nad klávesnicí, Enter a doplňování. Čisté funkce nad
// řetězcem a výběrem (pozice UTF-16): vrací [TextChange], nebo `null`, když se nic nemění.
// Chování odpovídá desktopu (`crates/samar-editor/src/editor/smart.rs`).

// --- Řádky ---------------------------------------------------------------------------------------

/** Začátek řádku, na kterém leží [offset]. */
fun lineStartAt(text: CharSequence, offset: Int): Int {
    val at = offset.coerceIn(0, text.length)
    if (at == 0) return 0
    return text.lastIndexOf('\n', at - 1) + 1
}

/** Konec obsahu řádku (pozice `\n`, nebo konec textu), na kterém leží [offset]. */
fun lineEndAt(text: CharSequence, offset: Int): Int {
    val at = offset.coerceIn(0, text.length)
    val index = text.indexOf('\n', at)
    return if (index < 0) text.length else index
}

/** Číslo řádku (od 0), na kterém leží [offset]. */
fun lineIndexAt(text: CharSequence, offset: Int): Int {
    val end = offset.coerceIn(0, text.length)
    var count = 0
    for (i in 0 until end) {
        if (text[i] == '\n') count++
    }
    return count
}

/** Pozice začátku řádku [line] (od 0); za posledním řádkem konec textu. */
fun lineStartOfIndex(text: CharSequence, line: Int): Int {
    if (line <= 0) return 0
    var count = 0
    for (i in text.indices) {
        if (text[i] == '\n') {
            count++
            if (count == line) return i + 1
        }
    }
    return text.length
}

/**
 * Pozice kurzoru po otevření poznámky: [cursor] (UTF-16), pokud v [text] leží. Když nesedí
 * (text se mezitím změnil a je kratší, záporná hodnota), začátek řádku [line], a bez něj konec textu.
 */
fun cursorOrFallback(text: CharSequence, cursor: Int, line: Int?): Int =
    when {
        cursor in 0..text.length -> cursor
        line != null -> lineStartOfIndex(text, line)
        else -> text.length
    }

// --- Prefix seznamu ------------------------------------------------------------------------------

/**
 * Prefix řádku seznamu nebo citace: [chars] znaků prefixu (odsazení, `> `, odrážka, číslo,
 * zaškrtávátko), [next] = prefix dalšího řádku (číslo o jedna vyšší, prázdné zaškrtávátko),
 * [indent] = znaky odsazení na začátku, [marked] = řádek má odrážku, číslo nebo citaci.
 */
data class ListPrefix(val chars: Int, val next: String, val indent: Int, val marked: Boolean)

/** Rozpozná prefix řádku (jako `parse_prefix` na desktopu). */
fun parseListPrefix(line: String): ListPrefix {
    var i = 0
    val next = StringBuilder()
    while (i < line.length && (line[i] == ' ' || line[i] == '\t')) {
        next.append(line[i])
        i++
    }
    val indent = i
    var marked = false

    // Citace, i vnořené: `> > `.
    while (i < line.length && line[i] == '>') {
        marked = true
        i++
        next.append("> ")
        if (i < line.length && line[i] == ' ') i++
    }
    // Odsazení uvnitř citace.
    while (marked && i < line.length && (line[i] == ' ' || line[i] == '\t')) {
        next.append(line[i])
        i++
    }

    val bullet = i + 1 < line.length && line[i] in "-*+" && line[i + 1] == ' '
    if (bullet) {
        marked = true
        next.append(line[i]).append(' ')
        i += 2
    } else {
        var digits = 0
        while (i + digits < line.length && line[i + digits] in '0'..'9') digits++
        val delimiterAt = i + digits
        if (digits in 1..9 &&
            delimiterAt + 1 < line.length &&
            (line[delimiterAt] == '.' || line[delimiterAt] == ')') &&
            line[delimiterAt + 1] == ' '
        ) {
            val value = line.substring(i, i + digits).toLong()
            marked = true
            next.append(value + 1).append(line[delimiterAt]).append(' ')
            i += digits + 2
        }
    }
    // Zaškrtávátko s libovolným stavem (`[ ]`, `[x]`, `[/]`…); další řádek dostane prázdné.
    if (marked && i + 4 <= line.length && line[i] == '[' && line[i + 1] != ']' && line[i + 2] == ']' &&
        line[i + 3] == ' '
    ) {
        next.append("[ ] ")
        i += 4
    }
    return ListPrefix(chars = i, next = next.toString(), indent = indent, marked = marked)
}

/** Kolik znaků odsazení se při zmenšení odebere: jeden tabulátor, nebo nejvýše [spaces] mezer. */
fun outdentChars(line: String, spaces: Int): Int =
    when (line.firstOrNull()) {
        '\t' -> 1
        ' ' -> line.take(max(spaces, 1)).takeWhile { it == ' ' }.length
        else -> 0
    }

/**
 * Enter: [text] už obsahuje nový `\n` těsně před [cursor]. Pokračuje odrážku, číslování,
 * zaškrtávátko, citaci nebo odsazení předchozího řádku. Na prázdné položce seznam ukončí
 * (odsazenou položku jen o úroveň vrátí). [indentSpaces] = šířka odsazení (0 = tabulátor).
 */
fun continueListAfterNewline(text: String, cursor: Int, indentSpaces: Int = 0): TextChange? {
    if (cursor <= 0 || cursor > text.length || text[cursor - 1] != '\n') return null
    val newline = cursor - 1
    val prevStart = lineStartAt(text, newline)
    val prevLine = text.substring(prevStart, newline)
    val prefix = parseListPrefix(prevLine)
    val restEmpty = lineEndAt(text, cursor) == cursor

    if (prefix.marked && prefix.chars == prevLine.length && restEmpty) {
        // Prázdná položka: Enter ji ukončí.
        return if (prefix.indent > 0) {
            val removed = outdentChars(prevLine, max(indentSpaces, 4))
            // Číslovaná položka naváže na číslování úrovně, na kterou se vrací.
            val outdented = renumberedLine(text, prevStart, prevLine.substring(removed), emptyMap())
            TextChange(prevStart, cursor, outdented, prevStart + outdented.length)
        } else {
            TextChange(prevStart, cursor, "", prevStart)
        }
    }
    if (prefix.next.isEmpty() || prevLine.length < prefix.chars) return null
    return TextChange(cursor, cursor, prefix.next, cursor + prefix.next.length)
}

// --- Úpravy po řádcích ---------------------------------------------------------------------------

/** Úprava jednoho řádku: prvních [remove] znaků nahradit [insert]. */
private data class LineEdit(val remove: Int, val insert: String)

/** Rozsah řádků výběru: od začátku prvního do konce posledního (výběr končící na začátku řádku ho nebere). */
private fun lineBlock(text: String, selStart: Int, selEnd: Int): Pair<Int, Int> {
    val s = min(selStart, selEnd).coerceIn(0, text.length)
    val e = max(selStart, selEnd).coerceIn(0, text.length)
    val first = lineStartAt(text, s)
    val lastAnchor = if (e > s && text[e - 1] == '\n') e - 1 else e
    return first to lineEndAt(text, max(lastAnchor, s))
}

private fun selectedLines(text: String, selStart: Int, selEnd: Int): List<String> {
    val (first, last) = lineBlock(text, selStart, selEnd)
    return text.substring(first, last).split('\n')
}

/**
 * Upraví začátky řádků výběru funkcí [edit] (`null` = řádek beze změny) a posune výběr: pozice
 * za upraveným prefixem se posunou o rozdíl délek, pozice uvnitř odebraného prefixu skončí za
 * vloženým textem.
 */
private fun editLines(
    text: String,
    selStart: Int,
    selEnd: Int,
    block: Pair<Int, Int> = lineBlock(text, selStart, selEnd),
    edit: (String) -> LineEdit?,
): TextChange? {
    val (first, last) = block
    val lines = text.substring(first, last).split('\n')
    val starts = IntArray(lines.size)
    val removes = IntArray(lines.size)
    val inserts = IntArray(lines.size)
    val out = StringBuilder()
    var changed = false
    var position = first
    lines.forEachIndexed { index, line ->
        starts[index] = position
        val lineEdit = edit(line)?.takeIf { it.remove in 0..line.length }
        if (lineEdit != null && line.substring(0, lineEdit.remove) != lineEdit.insert) {
            changed = true
            removes[index] = lineEdit.remove
            inserts[index] = lineEdit.insert.length
            out.append(lineEdit.insert).append(line, lineEdit.remove, line.length)
        } else {
            out.append(line)
        }
        if (index < lines.lastIndex) out.append('\n')
        position += line.length + 1
    }
    if (!changed) return null

    fun map(offset: Int): Int {
        var shift = 0
        for (index in lines.indices) {
            val lineStart = starts[index]
            val lineEnd = lineStart + lines[index].length
            if (offset <= lineEnd || index == lines.lastIndex) {
                val column = (offset - lineStart).coerceAtLeast(0)
                val newColumn = if (column >= removes[index]) column - removes[index] + inserts[index] else inserts[index]
                return lineStart + shift + newColumn
            }
            shift += inserts[index] - removes[index]
        }
        return offset
    }

    val s = selStart.coerceIn(0, text.length)
    val e = selEnd.coerceIn(0, text.length)
    return TextChange(first, last, out.toString(), map(s), map(e))
}

/** Značka seznamu na začátku řádku: odsazení, konec značky (včetně zaškrtávátka) a její druh. */
private data class LineMarker(
    val indent: String,
    val markerEnd: Int,
    val bullet: Boolean,
    val number: Boolean,
    val task: Boolean,
)

private val LIST_MARKER = Regex("^([ \\t]*)(?:([-*+])|(\\d{1,9})([.)])) (?:\\[([^\\]])\\] )?")
private val HEADING_MARKER = Regex("^(#{1,6})(?:[ \\t]+|$)")

private fun lineMarker(line: String): LineMarker {
    val match = LIST_MARKER.find(line)
    if (match == null) {
        val indent = line.takeWhile { it == ' ' || it == '\t' }
        return LineMarker(indent, indent.length, bullet = false, number = false, task = false)
    }
    return LineMarker(
        indent = match.groupValues[1],
        markerEnd = match.range.last + 1,
        bullet = match.groups[2] != null,
        number = match.groups[3] != null,
        task = match.groups[5] != null,
    )
}

/** Řádky, na které se úprava seznamu vztahuje: u víceřádkového výběru jen neprázdné. */
private fun relevant(lines: List<String>): List<String> =
    if (lines.size > 1) lines.filter { it.isNotBlank() }.ifEmpty { lines } else lines

private fun skipBlank(multi: Boolean, line: String): Boolean = multi && line.isBlank()

/** Odrážka `- `: přidá ji (místo čísla nebo úkolu), nebo ji u všech řádků odebere. */
fun toggleBulletList(text: String, selStart: Int, selEnd: Int): TextChange? {
    val lines = selectedLines(text, selStart, selEnd)
    val multi = lines.size > 1
    val remove = relevant(lines).all { lineMarker(it).let { m -> m.bullet && !m.task } }
    return editLines(text, selStart, selEnd) { line ->
        if (skipBlank(multi, line)) return@editLines null
        val marker = lineMarker(line)
        if (remove) LineEdit(marker.markerEnd, marker.indent) else LineEdit(marker.markerEnd, marker.indent + "- ")
    }
}

/** Číslovaný seznam `1. `, `2. `…: přidá ho, nebo ho u všech řádků odebere. */
fun toggleNumberedList(text: String, selStart: Int, selEnd: Int): TextChange? {
    val lines = selectedLines(text, selStart, selEnd)
    val multi = lines.size > 1
    val remove = relevant(lines).all { lineMarker(it).number }
    var number = 0
    return editLines(text, selStart, selEnd) { line ->
        if (skipBlank(multi, line)) return@editLines null
        val marker = lineMarker(line)
        if (remove) {
            LineEdit(marker.markerEnd, marker.indent)
        } else {
            number++
            LineEdit(marker.markerEnd, "${marker.indent}$number. ")
        }
    }
}

/** Úkol `- [ ] `: z řádku udělá úkol, nebo (jsou-li všechny úkoly) zaškrtávátko odebere. */
fun toggleTaskList(text: String, selStart: Int, selEnd: Int): TextChange? {
    val lines = selectedLines(text, selStart, selEnd)
    val multi = lines.size > 1
    val remove = relevant(lines).all { lineMarker(it).task }
    return editLines(text, selStart, selEnd) { line ->
        if (skipBlank(multi, line)) return@editLines null
        val marker = lineMarker(line)
        if (remove) LineEdit(marker.markerEnd, marker.indent + "- ") else LineEdit(marker.markerEnd, marker.indent + "- [ ] ")
    }
}

/** Úroveň nadpisu řádku (0 = není nadpis). */
fun headingLevel(line: String): Int = HEADING_MARKER.find(line)?.groupValues?.get(1)?.length ?: 0

/** Nadpis dokola: žádný → `#` → `##` … `######` → žádný. Všechny řádky výběru dostanou stejnou úroveň. */
fun cycleHeading(text: String, selStart: Int, selEnd: Int): TextChange? {
    val lines = selectedLines(text, selStart, selEnd)
    val multi = lines.size > 1
    val next = (headingLevel(relevant(lines).first()) + 1) % 7
    return editLines(text, selStart, selEnd) { line ->
        if (skipBlank(multi, line)) return@editLines null
        val current = HEADING_MARKER.find(line)?.range?.let { it.last + 1 } ?: 0
        LineEdit(current, if (next == 0) "" else "#".repeat(next) + " ")
    }
}

/** Odsadí řádky výběru o [unit] (tabulátor nebo mezery); číslované položky se přečíslují. */
fun indentLines(text: String, selStart: Int, selEnd: Int, unit: String): TextChange? {
    val multi = selectedLines(text, selStart, selEnd).size > 1
    val change =
        editLines(text, selStart, selEnd) { line ->
            if (skipBlank(multi, line)) null else LineEdit(0, unit)
        } ?: return null
    return renumbered(text, change)
}

/**
 * Zmenší odsazení řádků výběru o jeden tabulátor nebo nejvýše [spaces] mezer; číslované
 * položky se přečíslují podle úrovně, na kterou se vrátí.
 */
fun outdentLines(text: String, selStart: Int, selEnd: Int, spaces: Int): TextChange? {
    val change =
        editLines(text, selStart, selEnd) { line ->
            val removed = outdentChars(line, spaces)
            if (removed == 0) null else LineEdit(removed, "")
        } ?: return null
    return renumbered(text, change)
}

// --- Číslování seznamu ---------------------------------------------------------------------------

private val NUMBERED_ITEM = Regex("^([ \\t]*)(\\d{1,9})([.)]) ")

/** Šířka odsazení ve sloupcích (tabulátor = 4). */
private fun indentWidth(line: String): Int {
    var width = 0
    for (c in line) {
        when (c) {
            ' ' -> width++
            '\t' -> width += 4
            else -> return width
        }
    }
    return width
}

/**
 * Číslo položky číslovaného seznamu s odsazením [width], která začíná na [lineStart] v [text]:
 * o jedna vyšší než předchozí položka stejné úrovně, jinak 1 (první položka vnořeného seznamu).
 * Hlubší řádky (vnořené položky, pokračování textu) se přeskočí; prázdný řádek, rodičovská
 * položka nebo jiný text stejné úrovně seznam ukončí. [updated] = už přečíslované řádky podle
 * začátku (mají přednost před [text]).
 */
private fun expectedNumber(text: String, lineStart: Int, width: Int, updated: Map<Int, String>): Long {
    var end = lineStart - 1
    while (end >= 0) {
        val start = if (end == 0) 0 else text.lastIndexOf('\n', end - 1) + 1
        val line = updated[start] ?: text.substring(start, end)
        if (line.isBlank()) return 1
        val w = indentWidth(line)
        if (w < width) return 1
        if (w == width) {
            val number = NUMBERED_ITEM.find(line) ?: return 1
            return (number.groupValues[2].toLongOrNull() ?: 0L) + 1
        }
        end = start - 1
    }
    return 1
}

/**
 * Řádek [line] (začíná na [lineStart] v [text]) s číslem podle předchozích položek stejné
 * úrovně ([expectedNumber]). Řádek, který není číslovanou položkou, zůstane, jak je.
 */
private fun renumberedLine(text: String, lineStart: Int, line: String, updated: Map<Int, String>): String {
    val match = NUMBERED_ITEM.find(line) ?: return line
    val number = expectedNumber(text, lineStart, indentWidth(line), updated)
    if (match.groupValues[2] == number.toString()) return line
    return match.groupValues[1] + number + match.groupValues[3] + " " + line.substring(match.range.last + 1)
}

/**
 * Po odsazení nebo předsazení ([change] nad [text]) přečísluje číslované položky upravených
 * řádků podle nové úrovně: vnořená položka začne od 1, vrácená naváže na číslování úrovně.
 */
private fun renumbered(text: String, change: TextChange): TextChange {
    val after = change.applyTo(text)
    val blockEnd = change.start + change.text.length
    val updated = HashMap<Int, String>()
    var position = change.start
    val renumber =
        editLines(after, change.selectionStart, change.selectionEnd, block = change.start to blockEnd) { line ->
            val lineStart = position
            position += line.length + 1
            val fixed = renumberedLine(after, lineStart, line, updated)
            updated[lineStart] = fixed
            if (fixed == line) {
                null
            } else {
                val oldMarker = NUMBERED_ITEM.find(line)?.range?.last?.plus(1) ?: 0
                val newMarker = NUMBERED_ITEM.find(fixed)?.range?.last?.plus(1) ?: 0
                LineEdit(oldMarker, fixed.substring(0, newMarker))
            }
        } ?: return change
    return TextChange(change.start, change.end, renumber.text, renumber.selectionStart, renumber.selectionEnd)
}

/** Jednotka odsazení: [spaces] mezer, 0 = tabulátor (`[editor] indent`). */
fun indentUnit(spaces: Int): String = if (spaces <= 0) "\t" else " ".repeat(spaces.coerceAtMost(8))

// --- Obalení výběru ------------------------------------------------------------------------------

private fun isWordChar(c: Char): Boolean = c.isLetterOrDigit() || c == '_'

private fun runBefore(text: String, end: Int, c: Char): Int {
    var i = end
    while (i > 0 && text[i - 1] == c) i--
    return end - i
}

private fun runAfter(text: String, start: Int, c: Char): Int {
    var i = start
    while (i < text.length && text[i] == c) i++
    return i - start
}

/** Je úsek [start]..[end] obalený značkou [marker] (u `*` a `_` jen lichý počet, ne tučné)? */
private fun wrappedBy(text: String, start: Int, end: Int, marker: String): Boolean {
    val m = marker.length
    if (start < m || end + m > text.length) return false
    if (!text.startsWith(marker, start - m) || !text.startsWith(marker, end)) return false
    val c = marker[0]
    if (m == 1 && (c == '*' || c == '_')) {
        return runBefore(text, start, c) % 2 == 1 && runAfter(text, end, c) % 2 == 1
    }
    return true
}

/** Začíná a končí [selected] značkou [marker] (bez záměny kurzívy a tučného)? */
private fun selectionWrapped(selected: String, marker: String): Boolean {
    val m = marker.length
    if (selected.length < 2 * m || !selected.startsWith(marker) || !selected.endsWith(marker)) return false
    val c = marker[0]
    if (m == 1 && (c == '*' || c == '_')) {
        return runAfter(selected, 0, c) % 2 == 1 && runBefore(selected, selected.length, c) % 2 == 1
    }
    return true
}

/**
 * Obalí výběr značkou [marker] (`**`, `*`, `~~`, `==`, `` ` ``, `$`), nebo ji odebere. Bez výběru
 * obalí slovo pod kurzorem; mimo slovo vloží prázdnou dvojici s kurzorem uprostřed.
 */
fun toggleWrap(text: String, selStart: Int, selEnd: Int, marker: String): TextChange {
    val s = min(selStart, selEnd).coerceIn(0, text.length)
    val e = max(selStart, selEnd).coerceIn(0, text.length)
    val m = marker.length
    if (s == e) {
        if (wrappedBy(text, s, s, marker)) return TextChange(s - m, s + m, "", s - m)
        var wordStart = s
        while (wordStart > 0 && isWordChar(text[wordStart - 1])) wordStart--
        var wordEnd = s
        while (wordEnd < text.length && isWordChar(text[wordEnd])) wordEnd++
        if (wordStart < wordEnd) {
            val word = text.substring(wordStart, wordEnd)
            if (wrappedBy(text, wordStart, wordEnd, marker)) return TextChange(wordStart - m, wordEnd + m, word, s - m)
            return TextChange(wordStart, wordEnd, marker + word + marker, s + m)
        }
        return TextChange(s, s, marker + marker, s + m)
    }
    val selected = text.substring(s, e)
    if (wrappedBy(text, s, e, marker)) return TextChange(s - m, e + m, selected, s - m, e - m)
    if (selectionWrapped(selected, marker)) {
        val inner = selected.substring(m, selected.length - m)
        return TextChange(s, e, inner, s, s + inner.length)
    }
    return TextChange(s, e, marker + selected + marker, s + m, e + m)
}

/** Kód: víceřádkový výběr do bloku ```` ``` ````, jinak řádkový kód `` ` ``. */
fun toggleCode(text: String, selStart: Int, selEnd: Int): TextChange {
    val s = min(selStart, selEnd).coerceIn(0, text.length)
    val e = max(selStart, selEnd).coerceIn(0, text.length)
    if (!text.substring(s, e).contains('\n')) return toggleWrap(text, s, e, "`")
    val (first, last) = lineBlock(text, s, e)
    val block = text.substring(first, last)
    val fenced = "```\n$block\n```"
    return TextChange(first, last, fenced, first + 4, first + 4 + block.length)
}

/** Slovo pod kurzorem [at] (i těsně před ním nebo za ním) jako `start..end`, nebo `null`. */
private fun wordAt(text: String, at: Int): Pair<Int, Int>? {
    var start = at
    while (start > 0 && isWordChar(text[start - 1])) start--
    var end = at
    while (end < text.length && isWordChar(text[end])) end++
    return if (start < end) start to end else null
}

/**
 * Odkaz `[[…]]`: obalí výběr, bez výběru slovo pod kurzorem (jako Tučně; kurzor skončí před
 * `]]`, takže se nabídne doplnění), mimo slovo vloží prázdný s kurzorem uvnitř.
 */
fun insertWikilink(text: String, selStart: Int, selEnd: Int): TextChange {
    val s = min(selStart, selEnd).coerceIn(0, text.length)
    val e = max(selStart, selEnd).coerceIn(0, text.length)
    if (s == e) {
        val word = wordAt(text, s) ?: return TextChange(s, s, "[[]]", s + 2)
        val (wordStart, wordEnd) = word
        val replacement = "[[" + text.substring(wordStart, wordEnd) + "]]"
        return TextChange(wordStart, wordEnd, replacement, wordEnd + 2)
    }
    val replacement = "[[" + text.substring(s, e) + "]]"
    return TextChange(s, e, replacement, s + replacement.length)
}

/**
 * Tag: výběr se stane tagem (mezery → `-`), bez výběru slovo pod kurzorem (`#` se vloží na jeho
 * začátek, slovo se nerozdělí); mimo slovo vloží `#` (s mezerou před, je-li potřeba).
 */
fun insertTag(text: String, selStart: Int, selEnd: Int): TextChange {
    val s = min(selStart, selEnd).coerceIn(0, text.length)
    val e = max(selStart, selEnd).coerceIn(0, text.length)
    if (s == e) {
        val word = wordAt(text, s)
        if (word != null) {
            val (wordStart, wordEnd) = word
            val space = if (wordStart > 0 && !text[wordStart - 1].isWhitespace() && text[wordStart - 1] != '#') " " else ""
            if (wordStart > 0 && text[wordStart - 1] == '#') return TextChange(s, s, "", s)
            return TextChange(wordStart, wordStart, "$space#", wordEnd + space.length + 1)
        }
    }
    val space = if (s > 0 && !text[s - 1].isWhitespace()) " " else ""
    val tag = text.substring(s, e).trim().replace(Regex("\\s+"), "-")
    val replacement = "$space#$tag"
    return TextChange(s, e, replacement, s + replacement.length)
}

/**
 * Tabulka 2 × 1 s nadpisy „[header] 1“, „[header] 2“. Na prázdném řádku ho nahradí, jinak se vloží
 * za řádek. Od textu před i za ní ji oddělí prázdný řádek (jako desktop): jinak by se připojila
 * k položce seznamu nad ní a text pod ní by se stal jejím řádkem. Vybere se první nadpis, aby šel
 * rovnou přepsat.
 */
fun insertTable(text: String, selStart: Int, header: String): TextChange {
    val at = selStart.coerceIn(0, text.length)
    val lineStart = lineStartAt(text, at)
    val lineEnd = lineEndAt(text, at)
    val firstCell = "$header 1"
    val rows = "| $firstCell | $header 2 |\n| --- | --- |\n|  |  |"
    val nextLineBlank = lineEnd >= text.length || text.substring(lineEnd + 1, lineEndAt(text, lineEnd + 1)).isBlank()
    val after = if (nextLineBlank) "" else "\n"
    return if (text.substring(lineStart, lineEnd).isBlank()) {
        val previousFilled = lineStart > 0 && text.substring(lineStartAt(text, lineStart - 1), lineStart - 1).isNotBlank()
        val before = if (previousFilled) "\n" else ""
        val cell = lineStart + before.length + 2
        TextChange(lineStart, lineEnd, before + rows + after, cell, cell + firstCell.length)
    } else {
        val before = "\n\n"
        val cell = lineEnd + before.length + 2
        TextChange(lineEnd, lineEnd, before + rows + after, cell, cell + firstCell.length)
    }
}

// --- Lišta ---------------------------------------------------------------------------------------

/** Tlačítka lišty nad klávesnicí. */
enum class EditorTool {
    UNDO,
    REDO,
    BOLD,
    ITALIC,
    STRIKE,
    HIGHLIGHT,
    HEADING,
    BULLET,
    NUMBERED,
    TASK,
    WIKILINK,
    TAG,
    CODE,
    MATH,
    TABLE,
    INDENT,
    OUTDENT,
}

/**
 * Úprava, kterou nástroj [tool] udělá s textem a výběrem. UNDO a REDO řeší historie pole
 * (vrací `null`). [indentSpaces] = `[editor] indent`, [tableHeader] = popisek sloupce tabulky.
 */
fun applyTool(
    tool: EditorTool,
    text: String,
    selStart: Int,
    selEnd: Int,
    indentSpaces: Int,
    tableHeader: String,
): TextChange? =
    when (tool) {
        EditorTool.UNDO, EditorTool.REDO -> null
        EditorTool.BOLD -> toggleWrap(text, selStart, selEnd, "**")
        EditorTool.ITALIC -> toggleWrap(text, selStart, selEnd, "*")
        EditorTool.STRIKE -> toggleWrap(text, selStart, selEnd, "~~")
        EditorTool.HIGHLIGHT -> toggleWrap(text, selStart, selEnd, "==")
        EditorTool.MATH -> toggleWrap(text, selStart, selEnd, "$")
        EditorTool.CODE -> toggleCode(text, selStart, selEnd)
        EditorTool.HEADING -> cycleHeading(text, selStart, selEnd)
        EditorTool.BULLET -> toggleBulletList(text, selStart, selEnd)
        EditorTool.NUMBERED -> toggleNumberedList(text, selStart, selEnd)
        EditorTool.TASK -> toggleTaskList(text, selStart, selEnd)
        EditorTool.WIKILINK -> insertWikilink(text, selStart, selEnd)
        EditorTool.TAG -> insertTag(text, selStart, selEnd)
        EditorTool.TABLE -> insertTable(text, min(selStart, selEnd), tableHeader)
        EditorTool.INDENT -> indentLines(text, selStart, selEnd, indentUnit(indentSpaces))
        EditorTool.OUTDENT -> outdentLines(text, selStart, selEnd, if (indentSpaces <= 0) 4 else indentSpaces)
    }

// --- Doplňování ----------------------------------------------------------------------------------

/** Jak návrh doplňování uzavřít: odkaz `]]`, nebo tag mezerou. */
enum class CompletionClosing {
    LINK,
    TAG,
}

/**
 * Vloží návrh [value] místo [replaceStart]..[replaceEnd] (z `completionAt`). Odkaz dostane `]]`
 * (je-li už za dotazem, kurzor ho přeskočí), tag mezeru. Kurzor skončí za vloženým textem.
 */
fun completionChange(
    text: String,
    replaceStart: Int,
    replaceEnd: Int,
    value: String,
    closing: CompletionClosing,
): TextChange {
    val s = replaceStart.coerceIn(0, text.length)
    val e = replaceEnd.coerceIn(s, text.length)
    return when (closing) {
        CompletionClosing.LINK ->
            if (text.startsWith("]]", e)) {
                TextChange(s, e, value, s + value.length + 2)
            } else {
                TextChange(s, e, "$value]]", s + value.length + 2)
            }
        CompletionClosing.TAG ->
            if (e < text.length && text[e].isWhitespace()) {
                TextChange(s, e, value, s + value.length + 1)
            } else {
                TextChange(s, e, "$value ", s + value.length + 1)
            }
    }
}
