package io.github.luquas95.samar.ui.editor

import kotlin.math.ceil

// Čisté funkce nad textem poznámky: statistiky pro panel informací, nadpisy a bloky pro
// doplňování `[[poznámka#…`, řádek cíle odkazu, vložené obrázky a cesty nových poznámek.

/** Statistiky poznámky (panel informací). */
data class NoteStats(
    val words: Int,
    val characters: Int,
    val charactersNoSpaces: Int,
    val lines: Int,
    val headings: Int,
    val tasksDone: Int,
    val tasksTotal: Int,
    val readingMinutes: Int,
)

/** Rychlost čtení pro odhad doby čtení (slov za minutu). */
private const val WORDS_PER_MINUTE = 200.0

/** Text bez úvodního frontmatteru `---` … `---`. */
fun withoutFrontmatter(text: String): String {
    if (!text.startsWith("---\n")) return text
    val close = Regex("^(---|\\.\\.\\.)\\s*$", RegexOption.MULTILINE).find(text, 4) ?: return text
    val after = close.range.last + 1
    return if (after < text.length) text.substring(after + 1) else ""
}

/** Slova: úseky mezi bílými znaky, které obsahují písmeno nebo číslici (značky Markdownu se nepočítají). */
fun countWords(text: String): Int {
    var count = 0
    var inToken = false
    var hasWordChar = false
    for (c in text) {
        if (c.isWhitespace()) {
            if (inToken && hasWordChar) count++
            inToken = false
            hasWordChar = false
        } else {
            inToken = true
            if (c.isLetterOrDigit()) hasWordChar = true
        }
    }
    if (inToken && hasWordChar) count++
    return count
}

/** Počet řádků (koncový `\n` nový řádek nezakládá). */
fun countLines(text: String): Int {
    if (text.isEmpty()) return 0
    val newlines = text.count { it == '\n' }
    return if (text.endsWith('\n')) newlines else newlines + 1
}

/** Statistiky [text]; nadpisy a úkoly bere ze zvýraznění (přesnější než vlastní rozbor). */
fun noteStats(text: String, headings: Int, tasks: List<TaskRun>): NoteStats {
    val words = countWords(withoutFrontmatter(text))
    return NoteStats(
        words = words,
        characters = text.count { it != '\n' },
        charactersNoSpaces = text.count { !it.isWhitespace() },
        lines = countLines(text),
        headings = headings,
        tasksDone = tasks.count { it.checked },
        tasksTotal = tasks.size,
        readingMinutes = if (words == 0) 0 else ceil(words / WORDS_PER_MINUTE).toInt(),
    )
}

private val HEADING_LINE = Regex("^#{1,6}[ \\t]+(.*?)[ \\t]*#*[ \\t]*$")
private val BLOCK_ID = Regex("(?:^|\\s)\\^([A-Za-z0-9-]+)\\s*$")

private fun isFence(line: String): Boolean {
    val trimmed = line.trimStart()
    return trimmed.startsWith("```") || trimmed.startsWith("~~~")
}

/** Řádky mimo bloky kódu s jejich čísly (od 0). */
private fun proseLines(text: String): Sequence<IndexedValue<String>> =
    sequence {
        var inFence = false
        text.split('\n').forEachIndexed { index, line ->
            if (isFence(line)) {
                inFence = !inFence
            } else if (!inFence) {
                yield(IndexedValue(index, line))
            }
        }
    }

/** Text nadpisu bez `#` a koncových `#`. */
fun headingText(line: String): String? = HEADING_LINE.find(line)?.groupValues?.get(1)?.trim()

/** Nadpisy poznámky v pořadí (pro doplňování `[[poznámka#`). */
fun headingsIn(text: String): List<String> = proseLines(text).mapNotNull { headingText(it.value) }.filter { it.isNotEmpty() }.toList()

/** Identifikátory bloků `^id` (pro doplňování `[[poznámka#^`). */
fun blockIdsIn(text: String): List<String> = proseLines(text).mapNotNull { BLOCK_ID.find(it.value)?.groupValues?.get(1) }.toList()

/** Řádek nadpisu [heading] (bez ohledu na velikost písmen), nebo `null`. */
fun findHeadingLine(text: String, heading: String): Int? {
    val wanted = heading.trim()
    return proseLines(text).firstOrNull { headingText(it.value)?.equals(wanted, ignoreCase = true) == true }?.index
}

/** Řádek s blokem `^[blockId]`, nebo `null`. */
fun findBlockLine(text: String, blockId: String): Int? =
    proseLines(text).firstOrNull { BLOCK_ID.find(it.value)?.groupValues?.get(1) == blockId }?.index

/** Kandidát na vložený obrázek: [target] je cíl odkazu, jak je v textu. */
data class EmbedCandidate(val start: Int, val end: Int, val target: String)

private val IMAGE_EXTENSIONS = setOf("png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "heif")
private val WIKI_EMBED = Regex("!\\[\\[([^\\]|#\\n]+)(?:[#|][^\\]\\n]*)?]]")
private val MARKDOWN_EMBED = Regex("!\\[[^\\]\\n]*]\\(([^)\\s]+)(?:\\s+\"[^\"]*\")?\\)")

/** Má cesta příponu obrázku, který umí Android dekódovat? */
fun isImagePath(path: String): Boolean = path.substringAfterLast('.', "").lowercase() in IMAGE_EXTENSIONS

/** Vložené obrázky `![[obr.png]]` a `![popis](obr.png)` (ne webové adresy). */
fun embedCandidates(text: String): List<EmbedCandidate> {
    val result = ArrayList<EmbedCandidate>()
    for (match in WIKI_EMBED.findAll(text)) {
        val target = match.groupValues[1].trim()
        if (isImagePath(target)) result += EmbedCandidate(match.range.first, match.range.last + 1, target)
    }
    for (match in MARKDOWN_EMBED.findAll(text)) {
        val target = match.groupValues[1].trim()
        if (!target.contains("://") && isImagePath(target)) {
            result += EmbedCandidate(match.range.first, match.range.last + 1, target)
        }
    }
    return result.sortedBy { it.start }
}

/**
 * Cesta nové poznámky pro neexistující cíl odkazu [target]: bez úvodního `/`, s příponou `.md`.
 * Cíl bez složky vznikne vedle poznámky [fromPath], ze které se odkazuje.
 */
fun newNotePath(target: String, fromPath: String): String = newNotePathIn(target, fromPath.substringBeforeLast('/', ""))

/**
 * Cesta nové poznámky pro neexistující cíl odkazu [target]: cíl se složkou vznikne tam, cíl bez
 * složky ve složce [folder] (umístění nových poznámek, `newNoteFolder`; `""` = kořen).
 */
fun newNotePathIn(target: String, folder: String): String {
    val clean = target.trim().trimStart('/').replace('\\', '/')
    val withExtension = if (clean.endsWith(".md", ignoreCase = true)) clean else "$clean.md"
    if (withExtension.contains('/')) return withExtension
    val parent = folder.trim('/')
    return if (parent.isEmpty()) withExtension else "$parent/$withExtension"
}

/** Odkaz `[[…]]` v textu (ne vložení `![[…]]`); [target] je obsah závorek. */
data class LinkCandidate(val start: Int, val end: Int, val target: String)

private val WIKI_LINK = Regex("(?<!!)\\[\\[([^\\]\\n]+)]]")

/** Všechny odkazy `[[…]]` (bez vložení), vzestupně. */
fun wikilinkCandidates(text: String): List<LinkCandidate> =
    WIKI_LINK.findAll(text).map { LinkCandidate(it.range.first, it.range.last + 1, it.groupValues[1]) }.toList()

/**
 * Cesta kopie poznámky [path] při konfliktu, který už nejde vyřešit dialogem (editor se zavřel):
 * `Složka/Název (konflikt 2026-12-17 08-30).md`. [stamp] = `CoreDates.syncStamp()`.
 */
fun conflictCopyPath(path: String, stamp: String): String {
    val folder = path.substringBeforeLast('/', "")
    val name = path.substringAfterLast('/')
    val base = name.removeSuffix(".md")
    val copy = "$base (konflikt $stamp).md"
    return if (folder.isEmpty()) copy else "$folder/$copy"
}

/** Název poznámky pro titulek: jméno souboru bez `.md`. */
fun noteTitle(path: String): String = path.substringAfterLast('/').removeSuffix(".md")
