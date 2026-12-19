package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.HighlightResult

// Zvýraznění ze `highlight` jádra převedené na úseky v celém textu (UTF-16) a co se pod řádky
// ukáže jako náhled (diagramy, vzorce, obrázky). Čisté funkce, aby šly testovat; výběr pro
// viditelnou část je v `EditorDecor.kt`, rozpětí Androidu v `EditorSpans.kt`.

/** Styl úseku ze zvýrazňovače (`StyledSpan.style`). Neznámý styl = obyčejný text. */
enum class StyleKind(val wire: String) {
    TEXT("text"),
    MARKER("marker"),
    HEADING("heading"),
    QUOTE("quote"),
    CODE("code"),
    LINK("link"),
    TAG("tag"),
    HIGHLIGHT("highlight"),
    COMMENT("comment"),
    STRIKE("strike"),
    FRONTMATTER("frontmatter"),
    FOOTNOTE("footnote"),
    TASK_META("task-meta"),
    TOKEN_KEYWORD("token-keyword"),
    TOKEN_FUNCTION("token-function"),
    TOKEN_TYPE("token-type"),
    TOKEN_CONSTANT("token-constant"),
    TOKEN_NUMBER("token-number"),
    TOKEN_STRING("token-string"),
    TOKEN_COMMENT("token-comment"),
    TOKEN_OPERATOR("token-operator"),
    TOKEN_PROPERTY("token-property"),
    TOKEN_VARIABLE("token-variable"),
    UNKNOWN(""),
    ;

    companion object {
        private val byWire = entries.associateBy { it.wire }

        fun of(wire: String): StyleKind = byWire[wire] ?: UNKNOWN
    }
}

data class StyleRun(val start: Int, val end: Int, val kind: StyleKind, val bold: Boolean, val italic: Boolean)

/** Podbarvení nebo barva textu; [argb] = barva `0xAARRGGBB`, `null` = výchozí barva tématu. */
data class ColorRun(val start: Int, val end: Int, val argb: Long?)

data class TagRun(val start: Int, val end: Int, val name: String)

data class MathRun(val start: Int, val end: Int, val latex: String)

/** Řádek nadpisu (obsah řádku bez `\n`). */
data class HeadingRun(val start: Int, val end: Int, val level: Int)

/** Zaškrtávátko úkolu `[x]`. */
data class TaskRun(val start: Int, val end: Int, val checked: Boolean)

/** Blok k vykreslení ([kind] `mermaid` | `math`) od začátku prvního do konce posledního řádku. */
data class BlockRun(val start: Int, val end: Int, val kind: String, val source: String)

/** Vložený obrázek `![[obr.png]]`; [path] = cesta ve vaultu. */
data class EmbedRun(val start: Int, val end: Int, val path: String)

/**
 * Callout `> [!druh] Titulek`: od začátku řádku hlavičky do konce posledního řádku těla;
 * [headerEnd] = konec řádku hlavičky, [kind] = druh malými písmeny (`note`, `warning`…).
 * [nested] = hlavička vnořeného calloutu (`> > [!druh]`) v těle jiného: jen řádek hlavičky
 * (kreslí se ikona, pozadí a pruh má vnější callout).
 */
data class CalloutRun(val start: Int, val end: Int, val headerEnd: Int, val kind: String, val nested: Boolean = false)

/** Výskyt při hledání v poznámce. */
data class MatchRun(val start: Int, val end: Int)

/** `#RRGGBBAA` nebo `#RRGGBB` → `0xAARRGGBB`; neplatná hodnota `null`. */
fun parseRgba(value: String?): Long? {
    if (value == null || !value.startsWith('#')) return null
    val hex = value.substring(1)
    val number = hex.toLongOrNull(16) ?: return null
    return when (hex.length) {
        8 -> ((number and 0xFF) shl 24) or (number ushr 8)
        6 -> (0xFFL shl 24) or number
        else -> null
    }
}

/**
 * Barva textu [argb] (`0xAARRGGBB`) čitelná na pozadí tématu: světlá barva (žlutá `#f9e2af`) se
 * ve světlém tématu ztmaví na polovinu, tmavá v tmavém tématu zesvětlí. Ostatní zůstanou.
 */
fun readableTextArgb(argb: Long, darkBackground: Boolean): Long {
    val alpha = (argb ushr 24) and 0xFF
    val r = (argb ushr 16) and 0xFF
    val g = (argb ushr 8) and 0xFF
    val b = argb and 0xFF
    val luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
    fun pack(nr: Long, ng: Long, nb: Long): Long = (alpha shl 24) or (nr shl 16) or (ng shl 8) or nb
    return when {
        !darkBackground && luminance > LIGHT_TEXT_LUMINANCE -> pack(r / 2, g / 2, b / 2)
        darkBackground && luminance < DARK_TEXT_LUMINANCE -> pack(r + (255 - r) / 2, g + (255 - g) / 2, b + (255 - b) / 2)
        else -> argb
    }
}

/** Nad tímto jasem je barva textu na bílé skoro neviditelná. */
private const val LIGHT_TEXT_LUMINANCE = 0.6

/** Pod tímto jasem je barva textu na černé skoro neviditelná. */
private const val DARK_TEXT_LUMINANCE = 0.25

/** Začátky všech řádků textu. */
fun lineStarts(text: String): IntArray {
    var count = 1
    for (c in text) if (c == '\n') count++
    val starts = IntArray(count)
    var line = 1
    for (i in text.indices) {
        if (text[i] == '\n') starts[line++] = i + 1
    }
    return starts
}

/**
 * Výsledek zvýraznění převedený na úseky v textu [text], pro který se počítal. Řádkové údaje
 * (nadpisy, bloky) jsou taky jako úseky, aby šly posouvat s úpravami.
 */
class HighlightSnapshot(
    val text: String,
    val styles: List<StyleRun>,
    val fills: List<ColorRun>,
    val tints: List<ColorRun>,
    val tags: List<TagRun>,
    val math: List<MathRun>,
    val headings: List<HeadingRun>,
    val tasks: List<TaskRun>,
    val blocks: List<BlockRun>,
    val embeds: List<EmbedRun>,
    val callouts: List<CalloutRun> = emptyList(),
    /** Odkazy `[[…]]`, jejichž cíl ve vaultu neexistuje (kreslí se jinak než platné). */
    val unresolved: List<MatchRun> = emptyList(),
    /** Ohrazené bloky kódu od začátku řádku s otevírací ohradou do konce řádku se zavírací. */
    val codeBlocks: List<MatchRun> = emptyList(),
) {
    companion object {
        /** Převede [result] z `highlight([text])`; neplatné rozsahy zahodí. */
        fun from(
            text: String,
            result: HighlightResult,
            embeds: List<EmbedRun> = emptyList(),
            unresolved: List<MatchRun> = emptyList(),
        ): HighlightSnapshot {
            val length = text.length
            val starts = lineStarts(text)
            fun valid(start: Int, end: Int) = start in 0..end && end <= length && end > start
            fun lineStart(line: Int) = if (line in starts.indices) starts[line] else length
            fun lineEnd(line: Int): Int {
                if (line !in starts.indices) return length
                return if (line + 1 < starts.size) starts[line + 1] - 1 else length
            }
            val headings = ArrayList<HeadingRun>()
            val tasks = ArrayList<TaskRun>()
            for (info in result.lines) {
                val heading = info.heading
                if (heading != null && heading in 1..6 && info.line in starts.indices) {
                    val s = lineStart(info.line)
                    val e = lineEnd(info.line)
                    if (e > s) headings += HeadingRun(s, e, heading)
                }
                val task = info.task
                if (task != null && valid(task.start, task.end)) tasks += TaskRun(task.start, task.end, task.checked)
            }
            val callouts = calloutsOf(result, ::lineStart, ::lineEnd) + nestedCalloutsOf(text, result, ::lineStart, ::lineEnd)
            val codeBlocks = codeBlocksOf(result, ::lineStart, ::lineEnd)
            val blocks =
                result.blocks.mapNotNull { block ->
                    if (block.startLine !in starts.indices || block.endLine < block.startLine) return@mapNotNull null
                    val s = lineStart(block.startLine)
                    val e = lineEnd(block.endLine.coerceAtMost(starts.lastIndex))
                    if (e >= s) BlockRun(s, e, block.kind, block.source) else null
                }
            return HighlightSnapshot(
                text = text,
                styles =
                    result.spans
                        .filter { valid(it.start, it.end) }
                        .map { StyleRun(it.start, it.end, StyleKind.of(it.style), it.bold, it.italic) },
                fills = result.fills.filter { valid(it.start, it.end) }.map { ColorRun(it.start, it.end, parseRgba(it.color)) },
                tints =
                    result.tints
                        .filter { valid(it.start, it.end) }
                        .mapNotNull { span -> parseRgba(span.color)?.let { ColorRun(span.start, span.end, it) } },
                tags = result.tags.filter { valid(it.start, it.end) }.map { TagRun(it.start, it.end, it.name) },
                math = result.math.filter { valid(it.start, it.end) }.map { MathRun(it.start, it.end, it.latex) },
                headings = headings,
                tasks = tasks,
                blocks = blocks,
                embeds = embeds.filter { valid(it.start, it.end) },
                callouts = callouts,
                unresolved = unresolved.filter { valid(it.start, it.end) },
                codeBlocks = codeBlocks,
            )
        }
    }
}

/**
 * Callouty z řádkových údajů zvýraznění: řádek `callout-header` s druhem a po něm souvislé řádky
 * `callout-body`. [lineStart]/[lineEnd] převádějí číslo řádku na pozice v textu.
 */
fun calloutsOf(result: HighlightResult, lineStart: (Int) -> Int, lineEnd: (Int) -> Int): List<CalloutRun> {
    val lines = result.lines.sortedBy { it.line }
    val out = ArrayList<CalloutRun>()
    var index = 0
    while (index < lines.size) {
        val info = lines[index]
        if (info.block != "callout-header") {
            index++
            continue
        }
        val kind = (info.callout ?: "note").lowercase()
        var last = info.line
        var next = index + 1
        while (next < lines.size && lines[next].line == last + 1 && lines[next].block == "callout-body") {
            last = lines[next].line
            next++
        }
        val start = lineStart(info.line)
        val end = lineEnd(last)
        val headerEnd = lineEnd(info.line)
        if (end >= start && headerEnd >= start) out += CalloutRun(start, end, headerEnd, kind)
        index = next
    }
    return out
}

/** Řádky ohrazeného bloku kódu ve zvýraznění jádra. */
private val CODE_LINES = setOf("fence-open", "code", "fence-close")

/**
 * Ohrazené bloky kódu: souvislé řádky `fence-open`, `code`, `fence-close` (blok začíná řádkem
 * `fence-open`). [lineStart]/[lineEnd] převádějí číslo řádku na pozice v textu.
 */
fun codeBlocksOf(result: HighlightResult, lineStart: (Int) -> Int, lineEnd: (Int) -> Int): List<MatchRun> {
    val lines = result.lines.filter { it.block in CODE_LINES }.sortedBy { it.line }
    val out = ArrayList<MatchRun>()
    var index = 0
    while (index < lines.size) {
        val first = lines[index]
        var last = first.line
        var next = index + 1
        while (next < lines.size && lines[next].line == last + 1 && lines[next].block != "fence-open") {
            last = lines[next].line
            next++
            if (lines[next - 1].block == "fence-close") break
        }
        val start = lineStart(first.line)
        val end = lineEnd(last)
        if (end >= start) out += MatchRun(start, end)
        index = next
    }
    return out
}

/** Hlavička vnořeného calloutu: aspoň dvě `>` a hned za nimi `[!druh]`. */
private val NESTED_CALLOUT_HEADER = Regex("^[ \\t]*>[ \\t]*(?:>[ \\t]*)+\\[!([^\\]\\s]+)][+-]?")

/**
 * Hlavičky vnořených calloutů (`> > [!druh] Titulek`): jádro je hlásí jako řádky `callout-body`
 * vnějšího calloutu, druh se proto pozná z textu řádku. Každá je jednořádkový [CalloutRun] s
 * [CalloutRun.nested].
 */
fun nestedCalloutsOf(text: String, result: HighlightResult, lineStart: (Int) -> Int, lineEnd: (Int) -> Int): List<CalloutRun> {
    val out = ArrayList<CalloutRun>()
    for (info in result.lines) {
        if (info.block != "callout-body") continue
        val start = lineStart(info.line)
        val end = lineEnd(info.line)
        if (start !in 0..end || end > text.length) continue
        val match = NESTED_CALLOUT_HEADER.find(text.subSequence(start, end)) ?: continue
        out += CalloutRun(start, end, end, match.groupValues[1].lowercase(), nested = true)
    }
    return out
}

/** Barva calloutu podle druhu, stejně jako desktop (`callout_tone` v `samar-app`). */
enum class CalloutTone { ACCENT, WARNING, ERROR, MUTED }

fun calloutTone(kind: String): CalloutTone =
    when (kind.lowercase()) {
        "warning", "caution", "attention" -> CalloutTone.WARNING
        "danger", "error", "bug", "failure", "fail", "missing" -> CalloutTone.ERROR
        "quote", "cite" -> CalloutTone.MUTED
        else -> CalloutTone.ACCENT
    }

/** Ikona calloutu podle druhu (jako ikony Obsidianu, z dostupné sady Material). */
enum class CalloutIcon { NOTE, INFO, TIP, SUCCESS, QUESTION, WARNING, FAILURE, DANGER, BUG, EXAMPLE, QUOTE, TODO, ABSTRACT }

fun calloutIcon(kind: String): CalloutIcon =
    when (kind.lowercase()) {
        "info" -> CalloutIcon.INFO
        "tip", "hint", "important" -> CalloutIcon.TIP
        "success", "check", "done" -> CalloutIcon.SUCCESS
        "question", "help", "faq" -> CalloutIcon.QUESTION
        "warning", "caution", "attention" -> CalloutIcon.WARNING
        "failure", "fail", "missing" -> CalloutIcon.FAILURE
        "danger", "error" -> CalloutIcon.DANGER
        "bug" -> CalloutIcon.BUG
        "example" -> CalloutIcon.EXAMPLE
        "quote", "cite" -> CalloutIcon.QUOTE
        "todo" -> CalloutIcon.TODO
        "abstract", "summary", "tldr" -> CalloutIcon.ABSTRACT
        else -> CalloutIcon.NOTE
    }

// --- Náhledy -------------------------------------------------------------------------------------

/** Co se v náhledu pod řádkem ukáže. [key] je stálý podle obsahu (výška se pamatuje podle něj). */
sealed interface PreviewItem {
    val key: String

    data class Diagram(val source: String) : PreviewItem {
        override val key: String get() = "mermaid:$source"
    }

    data class Formula(val latex: String, val display: Boolean) : PreviewItem {
        override val key: String get() = (if (display) "math-block:" else "math:") + latex
    }

    data class Picture(val path: String) : PreviewItem {
        override val key: String get() = "image:$path"
    }
}

/** Úsek [start]..[end] se dotýká výběru [selStart]..[selEnd] (včetně krajů)? */
fun touches(selStart: Int, selEnd: Int, start: Int, end: Int): Boolean = selStart <= end && selEnd >= start

/** Nad tolik znaků se zvýrazňuje s delší prodlevou a bez kontroly neexistujících odkazů. */
const val SLOW_HIGHLIGHT_CHARS = 150_000
