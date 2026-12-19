package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.HighlightResult

// Co a jak editor vykreslí: zvýraznění ze `highlight` jádra převedené na úseky v celém textu
// (UTF-16), posunuté na aktuální text, a náhledy obrázků (diagramy, vzorce, obrázky) vložené pod
// řádky. Čisté funkce bez Compose, aby šly testovat; styly a vykreslení jsou v MarkdownStyles.kt.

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

/**
 * Místo pro náhled pod řádkem: za konec obsahu řádku ([anchor], pozice `\n` nebo konec textu) se
 * ve výstupu vloží [PreviewOffsets.PLACEHOLDER] (nový řádek a znak nulové šířky). Ten řádek
 * dostane výšku [heightPx] a nad něj se nakreslí obrázky [items].
 */
data class PreviewSlot(val key: String, val anchor: Int, val items: List<PreviewItem>, val heightPx: Int)

/**
 * Převod pozic mezi textem poznámky a vykresleným textem s vloženými místy pro náhledy. Vložené
 * znaky nejsou součástí poznámky: kurzor ani úpravy do nich nevedou.
 */
class PreviewOffsets(private val anchors: IntArray) {
    val size: Int get() = anchors.size

    private fun countAtMost(offset: Int): Int {
        var low = 0
        var high = anchors.size
        while (low < high) {
            val mid = (low + high) ushr 1
            if (anchors[mid] <= offset) low = mid + 1 else high = mid
        }
        return low
    }

    private fun countBelow(offset: Int): Int {
        var low = 0
        var high = anchors.size
        while (low < high) {
            val mid = (low + high) ushr 1
            if (anchors[mid] < offset) low = mid + 1 else high = mid
        }
        return low
    }

    /** Začátek úseku: úsek začínající na místě vložení začne až za vloženými znaky. */
    fun toTransformedStart(offset: Int): Int = offset + INSERT_LENGTH * countAtMost(offset)

    /** Konec úseku: úsek končící na místě vložení skončí před vloženými znaky. */
    fun toTransformedEnd(offset: Int): Int = offset + INSERT_LENGTH * countBelow(offset)

    /** Pozice ve vykresleném textu → pozice v poznámce (vložené znaky → místo vložení). */
    fun toOriginal(transformed: Int): Int {
        var shift = 0
        for (anchor in anchors) {
            val at = anchor + shift
            if (transformed <= at) return transformed - shift
            if (transformed <= at + INSERT_LENGTH) return anchor
            shift += INSERT_LENGTH
        }
        return transformed - shift
    }

    /** Pozice znaku nulové šířky (řádek náhledu) místa [index] ve vykresleném textu. */
    fun placeholderOffset(index: Int): Int = anchors[index] + INSERT_LENGTH * index + 1

    companion object {
        /** Vkládá se za konec řádku: nový řádek a znak nulové šířky (nese výšku náhledu). */
        const val PLACEHOLDER: String = "\n​"
        const val INSERT_LENGTH: Int = 2
    }
}

/** Plán vykreslení aktuálního textu: všechny úseky v jeho souřadnicích a místa pro náhledy. */
data class RenderPlan(
    val textLength: Int,
    val styles: List<StyleRun> = emptyList(),
    val fills: List<ColorRun> = emptyList(),
    val tints: List<ColorRun> = emptyList(),
    val tags: List<TagRun> = emptyList(),
    val math: List<MathRun> = emptyList(),
    val headings: List<HeadingRun> = emptyList(),
    val tasks: List<TaskRun> = emptyList(),
    val blocks: List<BlockRun> = emptyList(),
    val embeds: List<EmbedRun> = emptyList(),
    val matches: List<MatchRun> = emptyList(),
    val currentMatch: Int = -1,
    val slots: List<PreviewSlot> = emptyList(),
    val callouts: List<CalloutRun> = emptyList(),
    val unresolved: List<MatchRun> = emptyList(),
    /**
     * Kreslit zvýraznění? U velké poznámky ([shouldDecorate]) ne: pole kreslí holý text (jen
     * výskyty hledání), úseky zůstávají jen pro klepnutí na odkaz, tag a zaškrtávátko.
     */
    val decorate: Boolean = true,
) {
    val offsets: PreviewOffsets by lazy { PreviewOffsets(slots.map { it.anchor }.toIntArray()) }

    /**
     * Co z plánu potřebuje výstup pole. Holý plán velké poznámky nese jen délku a výskyty
     * hledání, takže nové zvýraznění (stejný text) pole nepřekreslí ani znovu nesází.
     */
    fun forOutput(): RenderPlan =
        if (decorate) this else RenderPlan(textLength = textLength, matches = matches, currentMatch = currentMatch, decorate = false)

    /** Úsek odkazu (styl `link`) pod pozicí [offset], nebo `null`. */
    fun linkAt(offset: Int): StyleRun? = styles.firstOrNull { it.kind == StyleKind.LINK && offset >= it.start && offset < it.end }

    fun tagAt(offset: Int): TagRun? = tags.firstOrNull { offset >= it.start && offset < it.end }
}

/** Úsek [start]..[end] se dotýká výběru [selStart]..[selEnd] (včetně krajů)? */
fun touches(selStart: Int, selEnd: Int, start: Int, end: Int): Boolean = selStart <= end && selEnd >= start

/** Nad tolik znaků se poznámka kreslí bez zvýraznění (sazba celého textu by trvala sekundy). */
const val PLAIN_TEXT_CHARS = 150_000

/** Nad tolik stylovaných úseků taky (každý úsek je rozpětí, které Android při sazbě prochází). */
const val PLAIN_STYLE_RUNS = 8_000

/** Kreslit zvýraznění u textu délky [textLength] s [runs] stylovanými úseky? */
fun shouldDecorate(textLength: Int, runs: Int): Boolean = textLength <= PLAIN_TEXT_CHARS && runs <= PLAIN_STYLE_RUNS

/**
 * Plán bez míst pro náhledy ([RenderPlan.slots] prázdné) a text, ze kterého je. Nezávisí na
 * kurzoru, takže se při pohybu kurzoru nepočítá znovu (posun úseků je úměrný jejich počtu).
 */
class TextPlan(val text: String, val plan: RenderPlan)

/**
 * Úseky ze [snapshot] posunuté na aktuální [text] (snapshot může být ze starší verze textu,
 * posouvá se přes [diffTexts]) a výskyty hledání [matches].
 */
fun buildTextPlan(
    text: String,
    snapshot: HighlightSnapshot?,
    matches: List<MatchRun> = emptyList(),
    currentMatch: Int = -1,
): TextPlan {
    if (snapshot == null) {
        val plan = RenderPlan(textLength = text.length, matches = matches, currentMatch = currentMatch, decorate = text.length <= PLAIN_TEXT_CHARS)
        return TextPlan(text, plan)
    }
    val delta = diffTexts(snapshot.text, text)

    fun <T> List<T>.shift(start: (T) -> Int, end: (T) -> Int, copy: (T, Int, Int) -> T): List<T> {
        if (delta == null) return this
        return mapNotNull { item -> delta.mapRange(start(item), end(item))?.let { (s, e) -> copy(item, s, e) } }
    }

    val styles = snapshot.styles.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val fills = snapshot.fills.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val tints = snapshot.tints.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val tags = snapshot.tags.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val math = snapshot.math.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val headings = snapshot.headings.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val tasks = snapshot.tasks.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val embeds = snapshot.embeds.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    val unresolved = snapshot.unresolved.shift({ it.start }, { it.end }) { r, s, e -> r.copy(start = s, end = e) }
    // Callout se posouvá jako celek; úprava uvnitř ho natáhne nebo zkrátí (hlavička zůstane).
    val callouts =
        if (delta == null) {
            snapshot.callouts
        } else {
            snapshot.callouts.mapNotNull { c ->
                val s = delta.mapStart(c.start)
                val e = delta.mapEnd(c.end)
                val h = delta.mapEnd(c.headerEnd).coerceIn(s, maxOf(s, e))
                if (e >= s) c.copy(start = s, end = e, headerEnd = h) else null
            }
        }
    // Blok bez obsahu (prázdný řádek) má nulovou délku; posouvá se jako celek.
    val blocks =
        if (delta == null) {
            snapshot.blocks
        } else {
            snapshot.blocks.mapNotNull { b ->
                val s = delta.mapStart(b.start)
                val e = delta.mapEnd(b.end)
                if (e >= s && (b.end <= delta.start || b.start >= delta.oldEnd)) b.copy(start = s, end = e) else null
            }
        }
    val runs = styles.size + fills.size + tints.size + tags.size + headings.size + tasks.size + callouts.size + unresolved.size
    val plan =
        RenderPlan(
            textLength = text.length,
            styles = styles,
            fills = fills,
            tints = tints,
            tags = tags,
            math = math,
            headings = headings,
            tasks = tasks,
            blocks = blocks,
            embeds = embeds,
            matches = matches,
            currentMatch = currentMatch,
            callouts = callouts,
            unresolved = unresolved,
            decorate = shouldDecorate(text.length, runs),
        )
    return TextPlan(text, plan)
}

/**
 * Plán [base] s místy pro náhledy. Náhled bloku, vzorce nebo obrázku se ukáže, jen když kurzor
 * ([selStart]..[selEnd]) není na jeho řádcích; výška místa je z [heights] (změřená), jinak
 * [defaultHeightPx]. Holý plán velké poznámky náhledy nemá. Seznamy úseků se jen předají
 * (stejné instance), takže porovnání plánů při pohybu kurzoru je levné.
 */
fun withPreviewSlots(
    base: TextPlan,
    selStart: Int,
    selEnd: Int,
    heights: Map<String, Int> = emptyMap(),
    defaultHeightPx: Int = 0,
    previews: Boolean = true,
    diagrams: Boolean = true,
    formulas: Boolean = true,
): RenderPlan {
    val plan = base.plan
    if (!previews || !plan.decorate) return plan
    val shownBlocks = plan.blocks.filter { if (it.kind == "math") formulas else diagrams }
    val shownMath = if (formulas) plan.math else emptyList()
    if (shownBlocks.isEmpty() && shownMath.isEmpty() && plan.embeds.isEmpty()) return plan
    val slots = previewSlots(base.text, shownBlocks, shownMath, plan.embeds, selStart, selEnd, heights, defaultHeightPx)
    return if (slots.isEmpty()) plan else plan.copy(slots = slots)
}

/**
 * Sestaví plán pro aktuální [text] ([buildTextPlan] a [withPreviewSlots] najednou).
 */
fun buildRenderPlan(
    text: String,
    snapshot: HighlightSnapshot?,
    selStart: Int,
    selEnd: Int,
    heights: Map<String, Int> = emptyMap(),
    defaultHeightPx: Int = 0,
    matches: List<MatchRun> = emptyList(),
    currentMatch: Int = -1,
    previews: Boolean = true,
    diagrams: Boolean = true,
    formulas: Boolean = true,
): RenderPlan =
    withPreviewSlots(
        buildTextPlan(text, snapshot, matches, currentMatch),
        selStart,
        selEnd,
        heights,
        defaultHeightPx,
        previews,
        diagrams,
        formulas,
    )

/** Místa pro náhledy, vzestupně podle [PreviewSlot.anchor]; náhledy na stejném řádku se spojí. */
fun previewSlots(
    text: String,
    blocks: List<BlockRun>,
    math: List<MathRun>,
    embeds: List<EmbedRun>,
    selStart: Int,
    selEnd: Int,
    heights: Map<String, Int>,
    defaultHeightPx: Int,
): List<PreviewSlot> {
    val byAnchor = sortedMapOf<Int, MutableList<PreviewItem>>()
    for (block in blocks) {
        if (block.source.isBlank() || touches(selStart, selEnd, block.start, block.end)) continue
        val item =
            if (block.kind == "math") PreviewItem.Formula(block.source, display = true) else PreviewItem.Diagram(block.source)
        byAnchor.getOrPut(block.end) { ArrayList() } += item
    }
    fun inBlock(offset: Int) = blocks.any { offset >= it.start && offset <= it.end }
    for (formula in math) {
        if (formula.latex.isBlank() || inBlock(formula.start)) continue
        val lineStart = lineStartAt(text, formula.start)
        val lineEnd = lineEndAt(text, formula.start)
        if (touches(selStart, selEnd, lineStart, lineEnd)) continue
        byAnchor.getOrPut(lineEnd) { ArrayList() } += PreviewItem.Formula(formula.latex, display = false)
    }
    for (embed in embeds) {
        val lineStart = lineStartAt(text, embed.start)
        val lineEnd = lineEndAt(text, embed.start)
        if (touches(selStart, selEnd, lineStart, lineEnd)) continue
        byAnchor.getOrPut(lineEnd) { ArrayList() } += PreviewItem.Picture(embed.path)
    }
    val seen = HashMap<String, Int>()
    return byAnchor.map { (anchor, items) ->
        val base = items.joinToString("\u0000") { it.key }
        val occurrence = (seen[base] ?: 0) + 1
        seen[base] = occurrence
        val key = if (occurrence == 1) base else "$base#$occurrence"
        PreviewSlot(key = key, anchor = anchor, items = items, heightPx = heights[key] ?: defaultHeightPx)
    }
}
