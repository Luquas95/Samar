package io.github.luquas95.samar.ui.editor

import kotlin.math.max
import kotlin.math.min

// Režim velké poznámky: čistá logika (volba režimu, úpravy lišty na výřezu textu, historie
// úprav). Pole samo je platformní `EditText` (`LargeNoteField.kt`), text drží `Editable`
// ([PlatformTextSource]).

/**
 * Od kolika znaků se poznámka otevře v režimu velké poznámky (platformní `EditText` místo pole
 * Compose). Compose při každém znaku sází celý text jedním `StaticLayout` a při každém
 * překreslení pole kreslí všechny řádky (`TextAndroidCanvas.getClipBounds` vrací neomezenou
 * výšku). Měřeno na telefonu (ladicí build, pole ve `verticalScroll`): odstavec 20 000 znaků
 * psaní p50 57 ms / p90 73 ms, 110 kB p90 350 ms, 551 kB ~3 s na znak; tedy ~3,5 ms na 1 000
 * znaků. Pro cíl do ~100 ms na znak odhadem 25 000 znaků. `EditText` (`DynamicLayout`) přesazuje
 * jen změněný odstavec a kreslí jen viditelné řádky. Režim se určí při otevření poznámky.
 */
const val LARGE_NOTE_CHARS = 25_000

/** Otevřít poznámku s [length] znaky v režimu velké poznámky? */
fun usesLargeEditor(length: Int): Boolean = length > LARGE_NOTE_CHARS

/**
 * Nad kolik znaků pole Compose nebliká kurzorem: bliknutí kreslí znovu celý text (všechny řádky,
 * viz [LARGE_NOTE_CHARS]); u odstavce 20 000 znaků stálo ~53 ms dvakrát za sekundu.
 */
const val CURSOR_BLINK_MAX_CHARS = 5_000

/** Výřez textu [start]..[end] (začátek řádku .. konec řádku), na kterém se počítá úprava. */
data class TextWindow(val start: Int, val end: Int)

/** Kolik řádků před výběrem výřez zahrne (přečíslování seznamu hledá předchozí položky). */
const val WINDOW_LINES_BEFORE = 200

/** Kolik řádků za výběrem výřez zahrne (tabulka se dívá na další řádek). */
const val WINDOW_LINES_AFTER = 3

/**
 * Výřez kolem výběru [selStart]..[selEnd]: od začátku řádku [linesBefore] řádků před výběrem do
 * konce řádku [linesAfter] řádků za ním. Úpravy lišty pracují s celými řádky výběru a jejich
 * okolím, takže na výřezu dají stejný výsledek jako na celém textu (kromě přečíslování seznamu
 * delšího než [linesBefore] řádků nad výběrem).
 */
fun editWindow(
    text: CharSequence,
    selStart: Int,
    selEnd: Int,
    linesBefore: Int = WINDOW_LINES_BEFORE,
    linesAfter: Int = WINDOW_LINES_AFTER,
): TextWindow {
    val s = min(selStart, selEnd).coerceIn(0, text.length)
    val e = max(selStart, selEnd).coerceIn(0, text.length)
    var start = lineStartAt(text, s)
    var remaining = linesBefore
    while (remaining > 0 && start > 0) {
        start = lineStartAt(text, start - 1)
        remaining--
    }
    var end = lineEndAt(text, e)
    remaining = linesAfter
    while (remaining > 0 && end < text.length) {
        end = lineEndAt(text, end + 1)
        remaining--
    }
    return TextWindow(start, end)
}

/** Úprava posunutá o [by] znaků (z výřezu zpět do celého textu). */
fun TextChange.shifted(by: Int): TextChange =
    TextChange(start + by, end + by, text, selectionStart + by, selectionEnd + by)

/**
 * Nástroj lišty [tool] nad velkým textem [text] bez kopie celého textu: vezme výřez kolem výběru
 * ([editWindow]), použije na něj [applyTool] a výsledek vrátí v pozicích celého textu.
 */
fun applyToolInWindow(
    tool: EditorTool,
    text: CharSequence,
    selStart: Int,
    selEnd: Int,
    indentSpaces: Int,
    tableHeader: String,
): TextChange? {
    val window = editWindow(text, selStart, selEnd)
    val part = text.subSequence(window.start, window.end).toString()
    val change = applyTool(tool, part, selStart - window.start, selEnd - window.start, indentSpaces, tableHeader) ?: return null
    return change.shifted(window.start)
}

/**
 * Enter v seznamu nad velkým textem: [continueListAfterNewline] na výřezu kolem kurzoru
 * (předchozí a aktuální řádek).
 */
fun continueListInWindow(text: CharSequence, cursor: Int, indentSpaces: Int): TextChange? {
    if (cursor <= 0 || cursor > text.length || text[cursor - 1] != '\n') return null
    val window = editWindow(text, cursor - 1, cursor, linesBefore = 1, linesAfter = 1)
    val part = text.subSequence(window.start, window.end).toString()
    return continueListAfterNewline(part, cursor - window.start, indentSpaces)?.shifted(window.start)
}

private val TASK_LINE = Regex("^[ \\t]*(?:>[ \\t]*)*(?:[-*+]|\\d{1,9}[.)])[ \\t]+\\[(.)\\]")

/**
 * Úkoly `- [ ]` / `- [x]` v [text] po řádcích (bez zvýraznění jádra, pro informace o velké
 * poznámce). Ploty kódu se nepřeskakují; jde jen o počet v panelu informací.
 */
fun plainTaskRuns(text: String): List<TaskRun> {
    val out = ArrayList<TaskRun>()
    var lineStart = 0
    while (lineStart <= text.length) {
        val newline = text.indexOf('\n', lineStart)
        val lineEnd = if (newline < 0) text.length else newline
        val match = TASK_LINE.find(text.subSequence(lineStart, lineEnd))
        if (match != null) {
            val mark = match.groupValues[1]
            out += TaskRun(lineStart + match.range.first, lineStart + match.range.last + 1, mark != " ")
        }
        if (newline < 0) break
        lineStart = newline + 1
    }
    return out
}

/**
 * Historie úprav velké poznámky (Zpět/Znovu lišty). Záznam je jen změněný úsek: začátek,
 * odebraný a vložený text, takže se celý text nikdy nekopíruje. Psaní a mazání v jednom slově
 * (i přepis rozepsaného slova klávesnicí) se slučuje do jednoho kroku, dokud nepřijde nový
 * řádek, pauza delší než [mergeMillis] nebo úprava jinde. Nejvýš [maxEntries] kroků.
 */
class EditHistory(private val maxEntries: Int = 500, private val mergeMillis: Long = 1_500) {
    /** Krok: úsek od [start] měl text [removed], po úpravě má [inserted]. */
    data class Entry(val start: Int, val removed: String, val inserted: String, val time: Long)

    private val undoStack = ArrayDeque<Entry>()
    private val redoStack = ArrayDeque<Entry>()
    private var mergeAllowed = true

    val canUndo: Boolean get() = undoStack.isNotEmpty()
    val canRedo: Boolean get() = redoStack.isNotEmpty()

    /** Další úprava začne nový krok (např. úprava z lišty, skok kurzoru). */
    fun breakMerge() {
        mergeAllowed = false
    }

    fun clear() {
        undoStack.clear()
        redoStack.clear()
        mergeAllowed = false
    }

    /** Zaznamená úpravu: od [start] se [removed] změnilo na [inserted] v čase [now] (ms). */
    fun record(start: Int, removed: String, inserted: String, now: Long) {
        if (removed == inserted) return
        // Klávesnice přepisuje rozepsané slovo i se znaky před kurzorem (oblast skládání začíná
        // na začátku slova): `pisS` → `pisS5`. Společný začátek a konec se odřízne, krok je pak
        // jen skutečná změna (vložené `5`) a sloučí se s předchozím psaním. Bez toho by takový
        // krok začínal před minulým a Zpět by vrátil jen část psaní (první znak by zůstal).
        val maxPrefix = minOf(removed.length, inserted.length)
        var prefix = 0
        while (prefix < maxPrefix && removed[prefix] == inserted[prefix]) prefix++
        var suffix = 0
        while (suffix < maxPrefix - prefix &&
            removed[removed.length - 1 - suffix] == inserted[inserted.length - 1 - suffix]
        ) {
            suffix++
        }
        recordTrimmed(
            start + prefix,
            removed.substring(prefix, removed.length - suffix),
            inserted.substring(prefix, inserted.length - suffix),
            now,
        )
    }

    private fun recordTrimmed(start: Int, removed: String, inserted: String, now: Long) {
        redoStack.clear()
        val last = undoStack.lastOrNull()
        if (last != null && mergeAllowed && canMerge(last, start, removed, inserted, now)) {
            val from = start - last.start
            val merged = last.inserted.substring(0, from) + inserted + last.inserted.substring(from + removed.length)
            undoStack[undoStack.lastIndex] = last.copy(inserted = merged, time = now)
        } else {
            undoStack.addLast(Entry(start, removed, inserted, now))
            while (undoStack.size > maxEntries) undoStack.removeFirst()
        }
        mergeAllowed = '\n' !in inserted && '\n' !in removed
    }

    private fun canMerge(last: Entry, start: Int, removed: String, inserted: String, now: Long): Boolean {
        if (now - last.time > mergeMillis) return false
        if ('\n' in inserted || '\n' in removed) return false
        // Úprava celá uvnitř textu vloženého minulým krokem (psaní na konec, přepis slova, Backspace).
        return start >= last.start && start + removed.length <= last.start + last.inserted.length
    }

    /** Krok ke vrácení (přesune ho do Znovu), nebo `null`. Volající nahradí `inserted` za `removed`. */
    fun undo(): Entry? {
        val entry = undoStack.removeLastOrNull() ?: return null
        redoStack.addLast(entry)
        mergeAllowed = false
        return entry
    }

    /** Krok k zopakování (přesune ho do Zpět), nebo `null`. Volající nahradí `removed` za `inserted`. */
    fun redo(): Entry? {
        val entry = redoStack.removeLastOrNull() ?: return null
        undoStack.addLast(entry)
        mergeAllowed = false
        return entry
    }
}

// --- Klepnutí v poli velké poznámky ---------------------------------------------------------------
// Pole velké poznámky nemá zvýraznění jádra ani rozpětí přes text: co je pod klepnutím, se zjistí
// až při klepnutí, a to jen z jednoho řádku (pozice v [lineTapTarget] jsou v řádku).

/** Co je pod klepnutím na řádku velké poznámky. */
sealed interface LineTap {
    /** Zaškrtávátko úkolu `[ ]` na začátku řádku ([start] = `[`, [end] = za `]`). */
    data class Task(val start: Int, val end: Int) : LineTap

    /** Odkaz `[[…]]`, `![[…]]`, `[text](cíl)` nebo `![](cíl)`; otevře ho jádro (`linkAt` na řádku). */
    data class Link(val start: Int, val end: Int) : LineTap

    /** Holá adresa `https://…` (jádro ji jako odkaz nevede); otevře se v prohlížeči. */
    data class Url(val start: Int, val end: Int, val url: String) : LineTap

    /** Tag `#název` ([name] bez `#`). */
    data class Tag(val start: Int, val end: Int, val name: String) : LineTap
}

private val TASK_BOX = Regex("^([ \\t]*(?:>[ \\t]*)*(?:[-*+]|\\d{1,9}[.)])[ \\t]+)\\[[^\\]\\t]\\](?=[ \\t]|$)")
private val LINE_LINKS =
    listOf(
        Regex("!?\\[\\[[^\\]\\n]+]]"),
        Regex("!?\\[[^\\]\\n]*]\\([^)\\s]+(?:\\s+\"[^\"]*\")?\\)"),
    )
private val BARE_URL = Regex("(?:https?|ftp)://[^\\s<>()\\[\\]\"']+")
private val LINE_TAG = Regex("(?<![\\p{L}\\p{N}_/#&])#([\\p{L}\\p{N}_/-]+)")
private val CODE_SPAN = Regex("(`+).+?\\1")

/** Zaškrtávátko úkolu na řádku [line] (`- [ ] …`, i v citaci a v číslovaném seznamu), nebo `null`. */
fun taskBoxIn(line: String): LineTap.Task? {
    val match = TASK_BOX.find(line) ?: return null
    val start = match.groupValues[1].length
    return LineTap.Task(start, start + 3)
}

/**
 * Odkaz, adresa nebo tag na řádku [line] pod znakem na pozici [offset] (index znaku v řádku, pod
 * kterým je prst). Uvnitř kódu `` `…` `` nic. Zaškrtávátko
 * se hledá zvlášť ([taskBoxIn]), protože se pozná podle obdélníku na obrazovce, ne podle pozice.
 */
fun lineTapTarget(line: String, offset: Int): LineTap? {
    if (offset < 0 || offset > line.length) return null
    fun hit(range: IntRange) = offset >= range.first && offset < range.last + 1
    if (CODE_SPAN.findAll(line).any { hit(it.range) }) return null
    for (pattern in LINE_LINKS) {
        pattern.findAll(line).firstOrNull { hit(it.range) }?.let { return LineTap.Link(it.range.first, it.range.last + 1) }
    }
    BARE_URL.findAll(line).firstOrNull { hit(it.range) }?.let { match ->
        // Interpunkce za adresou (konec věty) k ní nepatří.
        val url = match.value.trimEnd('.', ',', ';', ':', '!', '?')
        if (offset < match.range.first + url.length) return LineTap.Url(match.range.first, match.range.first + url.length, url)
        return null
    }
    LINE_TAG.findAll(line).firstOrNull { hit(it.range) }?.let { match ->
        val name = match.groupValues[1].trimEnd('/', '-')
        // Samá čísla (`#1`) tag nejsou (jako v Obsidianu).
        if (name.isEmpty() || name.all { it.isDigit() }) return null
        return LineTap.Tag(match.range.first, match.range.first + 1 + name.length, name)
    }
    return null
}

/** Je v textu od [start] celý řádek [line] (bez změny, končí koncem řádku nebo textu)? */
fun CharSequence.hasLineAt(start: Int, line: String): Boolean {
    val end = start + line.length
    if (start < 0 || end > length) return false
    if (start > 0 && this[start - 1] != '\n') return false
    if (end < length && this[end] != '\n') return false
    for (i in line.indices) if (this[start + i] != line[i]) return false
    return true
}

// --- Vkládání velké poznámky po částech ------------------------------------------------------------
// `EditText` vytvoří `DynamicLayout` a při změně přesází jen dotčený odstavec. Vložený text po
// částech (celé řádky na konec) tak stojí jen sazbu nových řádků a hlavní vlákno se mezi částmi
// uvolní (snímek, Zpět). `PrecomputedText` u editovatelného pole nepomůže: `TextView.setText` s
// `BufferType.EDITABLE` ho převede přes `Editable.Factory` na nový `Editable` a předměření zahodí
// (`DynamicLayout` ho nečte).

/** Kolik znaků se vloží v první části (než je známá rychlost sazby na zařízení). */
const val FILL_FIRST_CHUNK = 4_000

/** Nejmenší a největší část (pojistky odhadu z [nextFillChunk]). */
const val FILL_MIN_CHUNK = 1_000
const val FILL_MAX_CHUNK = 200_000

/** Kolik času snímku smí vkládání zabrat (ms); zbytek zůstane na vykreslení a vstup. */
const val FILL_BUDGET_MS = 8L

/**
 * Konec další části textu [text] od [from]: nejvýš [maxChars] znaků zakončených koncem řádku.
 * Když v tom úseku konec řádku není (dlouhý odstavec), část sahá až na konec odstavce: přidání
 * do rozepsaného odstavce by `DynamicLayout` donutilo sázet celý odstavec znovu s každou částí.
 */
fun fillChunkEnd(text: CharSequence, from: Int, maxChars: Int): Int {
    val length = text.length
    if (from >= length) return length
    if (maxChars >= length - from) return length
    val limit = from + maxChars.coerceAtLeast(1)
    var end = limit
    while (end > from && text[end - 1] != '\n') end--
    if (end > from) return end
    end = limit
    while (end < length && text[end - 1] != '\n') end++
    return end
}

/**
 * Velikost další části podle rychlosti poslední: [added] znaků trvalo [tookNanos]. Cíl je
 * polovina rozpočtu snímku ([budgetNanos]) na část, v mezích [FILL_MIN_CHUNK]..[FILL_MAX_CHUNK].
 */
fun nextFillChunk(current: Int, added: Int, tookNanos: Long, budgetNanos: Long = FILL_BUDGET_MS * 1_000_000): Int {
    if (added <= 0 || tookNanos <= 0) return (current * 2).coerceIn(FILL_MIN_CHUNK, FILL_MAX_CHUNK)
    val perChar = tookNanos.toDouble() / added
    val target = (budgetNanos / 2) / perChar
    return target.toInt().coerceIn(FILL_MIN_CHUNK, FILL_MAX_CHUNK)
}
