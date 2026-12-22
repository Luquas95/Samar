package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import io.github.luquas95.samar.ui.theme.SamarPalette
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

// Zvýraznění editoru jen pro viditelnou část (ADR 0055): čistá logika bez Androidu, aby šla
// testovat. Výsledek zvýraznění jádra ([HighlightSnapshot]) se jednou (mimo hlavní vlákno)
// převede na úseky s indexem pro dotaz na rozsah ([DecorData]). Pole pak pro rozsah viditelných
// řádků s rezervou ([decorationLines]) vybere úseky ([collectDecos], [collectLineDecos],
// [collectSlots]) posunuté na aktuální text přes [TextDelta] a s aplikovanými rozpětími je porovná
// ([diffDecos]), takže mění jen rozdíl. Rozpětí v Androidu jsou v `EditorSpans.kt`.

// --- Index úseků ---------------------------------------------------------------------------------

/** Úsek `[start, end)` textu. */
interface Ranged {
    val start: Int
    val end: Int
}

/**
 * Úseky seřazené podle začátku s průběžným maximem konce: dotaz na úseky, které zasahují do
 * rozsahu, stojí log n + počet výsledků, i když jsou některé úseky dlouhé (frontmatter, blok).
 */
class RunIndex<T : Ranged>(runs: List<T>) {
    private val sorted: List<T> = runs.sortedBy { it.start }
    private val maxEnd = IntArray(sorted.size)

    init {
        var running = Int.MIN_VALUE
        for (i in sorted.indices) {
            running = max(running, sorted[i].end)
            maxEnd[i] = running
        }
    }

    val size: Int get() = sorted.size

    val all: List<T> get() = sorted

    /** Úseky, které zasahují do `[from, to)` (i prázdný úsek uvnitř), vzestupně podle začátku. */
    fun query(from: Int, to: Int): List<T> {
        if (sorted.isEmpty() || to <= from) return emptyList()
        // První úsek, do kterého (včetně předchozích) už nějaký konec dosáhne na `from`.
        var low = 0
        var high = sorted.size
        while (low < high) {
            val mid = (low + high) ushr 1
            if (maxEnd[mid] >= from) high = mid else low = mid + 1
        }
        val out = ArrayList<T>()
        for (i in low until sorted.size) {
            val run = sorted[i]
            if (run.start >= to) break
            if (run.end > from || (run.end == run.start && run.start >= from)) out += run
        }
        return out
    }
}

// --- Úseky zvýraznění ----------------------------------------------------------------------------

/** Vrstvy zvýraznění: pozdější vrstva má přednost (barva textu přebije dřívější). */
object DecoLayer {
    const val CALLOUT_HEADER = 0
    const val HEADING = 1
    const val KIND = 2
    const val FILL = 3
    const val TINT = 4
    const val TAG = 5
    const val UNRESOLVED = 6
    const val TASK = 7
    const val MATCH = 8
}

/** Co úsek zvýrazní (bez barev tématu, ty dodá [styleOf]). */
sealed interface RunPaint {
    data class Kind(val kind: StyleKind, val bold: Boolean, val italic: Boolean) : RunPaint

    data class Heading(val level: Int) : RunPaint

    data class CalloutHeader(val kind: String) : RunPaint

    data class Fill(val argb: Long?) : RunPaint

    data class Tint(val argb: Long) : RunPaint

    data object Tag : RunPaint

    data object Unresolved : RunPaint

    data class Task(val checked: Boolean) : RunPaint

    data object Match : RunPaint

    data object CurrentMatch : RunPaint
}

/** Úsek zvýraznění v souřadnicích textu, ze kterého je ([DecorData]). */
data class PaintRun(override val start: Int, override val end: Int, val layer: Int, val paint: RunPaint) : Ranged

/** Druh řádkové dekorace (kreslí se za textem přes celou šířku). */
sealed interface LineKind {
    /** Callout: pruh, podklad a ikona; [nested] = jen ikona na řádku hlavičky vnořeného. */
    data class Callout(val kind: String, val nested: Boolean) : LineKind

    /** Ohrazený blok kódu: orámování barvou `border`. */
    data object Code : LineKind
}

/** Řádková dekorace od začátku prvního do konce posledního řádku. */
data class LineRun(override val start: Int, override val end: Int, val kind: LineKind) : Ranged

/**
 * Místo pro náhledy pod řádkem: blok, vzorec nebo obrázek. [start] = začátek prvního řádku
 * (kurzor na řádcích `[start, anchor]` náhled skryje), [anchor] = konec posledního řádku (pod ním
 * je náhled). [key] je stálý podle obsahu (výška se pamatuje podle něj).
 */
data class SlotRun(override val start: Int, val anchor: Int, val items: List<PreviewItem>, val key: String) : Ranged {
    override val end: Int get() = anchor
}

/** Zvýraznění připravené k dotazům na rozsah (sestavuje se mimo hlavní vlákno). */
class DecorData(
    /** Úseky uvnitř řádků (styly, barvy, tagy, úkoly, hlavičky calloutů, nadpisy). */
    val inline: RunIndex<PaintRun>,
    /** Řádkové dekorace (callouty, bloky kódu). */
    val lines: RunIndex<LineRun>,
    /** Místa náhledů (všechny druhy; vypnuté moduly odfiltruje [collectSlots]). */
    val slots: RunIndex<SlotRun>,
    /** Nadpisy a úkoly pro panel informací. */
    val headings: Int,
    val tasks: List<TaskRun>,
) {
    /** Leží [offset] (souřadnice tohoto zvýraznění) v kódu (kód v řádku nebo blok kódu)? */
    fun inCode(offset: Int): Boolean {
        if (lines.query(offset, offset + 1).any { it.kind == LineKind.Code }) return true
        return inline.query(offset, offset + 1).any { run ->
            val paint = run.paint
            paint is RunPaint.Kind && (paint.kind == StyleKind.CODE || paint.kind.name.startsWith("TOKEN_")) && offset < run.end
        }
    }

    companion object {
        val EMPTY = DecorData(RunIndex(emptyList()), RunIndex(emptyList()), RunIndex(emptyList()), 0, emptyList())
    }
}

/** Převede výsledek zvýraznění na úseky s indexem ([DecorData]). */
fun decorDataOf(snapshot: HighlightSnapshot): DecorData {
    val inline = ArrayList<PaintRun>()
    for (callout in snapshot.callouts) {
        if (callout.headerEnd > callout.start) inline += PaintRun(callout.start, callout.headerEnd, DecoLayer.CALLOUT_HEADER, RunPaint.CalloutHeader(callout.kind))
    }
    for (heading in snapshot.headings) inline += PaintRun(heading.start, heading.end, DecoLayer.HEADING, RunPaint.Heading(heading.level))
    for (run in snapshot.styles) {
        if (run.kind == StyleKind.TEXT || run.kind == StyleKind.UNKNOWN) {
            if (!run.bold && !run.italic) continue
        }
        inline += PaintRun(run.start, run.end, DecoLayer.KIND, RunPaint.Kind(run.kind, run.bold, run.italic))
    }
    for (fill in snapshot.fills) inline += PaintRun(fill.start, fill.end, DecoLayer.FILL, RunPaint.Fill(fill.argb))
    for (tint in snapshot.tints) tint.argb?.let { inline += PaintRun(tint.start, tint.end, DecoLayer.TINT, RunPaint.Tint(it)) }
    for (tag in snapshot.tags) inline += PaintRun(tag.start, tag.end, DecoLayer.TAG, RunPaint.Tag)
    for (link in snapshot.unresolved) inline += PaintRun(link.start, link.end, DecoLayer.UNRESOLVED, RunPaint.Unresolved)
    for (task in snapshot.tasks) inline += PaintRun(task.start, task.end, DecoLayer.TASK, RunPaint.Task(task.checked))
    val lines = ArrayList<LineRun>()
    for (callout in snapshot.callouts) lines += LineRun(callout.start, callout.end, LineKind.Callout(callout.kind, callout.nested))
    for (block in snapshot.codeBlocks) lines += LineRun(block.start, block.end, LineKind.Code)
    return DecorData(
        inline = RunIndex(inline),
        lines = RunIndex(lines),
        slots = RunIndex(slotRunsOf(snapshot.text, snapshot.blocks, snapshot.math, snapshot.embeds)),
        headings = snapshot.headings.size,
        tasks = snapshot.tasks,
    )
}

/**
 * Místa náhledů v [text]: blok (diagram, blok vzorce) pod svým posledním řádkem, řádkové vzorce
 * a obrázky pod svým řádkem; náhledy na stejném řádku se spojí. Vzestupně podle [SlotRun.anchor].
 */
fun slotRunsOf(text: String, blocks: List<BlockRun>, math: List<MathRun>, embeds: List<EmbedRun>): List<SlotRun> {
    val byAnchor = sortedMapOf<Int, Pair<Int, MutableList<PreviewItem>>>()
    fun add(start: Int, anchor: Int, item: PreviewItem) {
        val entry = byAnchor.getOrPut(anchor) { start to ArrayList() }
        if (start < entry.first) byAnchor[anchor] = start to entry.second
        byAnchor.getValue(anchor).second += item
    }
    for (block in blocks) {
        if (block.source.isBlank()) continue
        val item = if (block.kind == "math") PreviewItem.Formula(block.source, display = true) else PreviewItem.Diagram(block.source)
        add(block.start, block.end, item)
    }
    fun inBlock(offset: Int) = blocks.any { offset >= it.start && offset <= it.end }
    for (formula in math) {
        if (formula.latex.isBlank() || inBlock(formula.start)) continue
        add(lineStartAt(text, formula.start), lineEndAt(text, formula.start), PreviewItem.Formula(formula.latex, display = false))
    }
    for (embed in embeds) add(lineStartAt(text, embed.start), lineEndAt(text, embed.start), PreviewItem.Picture(embed.path))
    val seen = HashMap<String, Int>()
    return byAnchor.map { (anchor, entry) ->
        val (start, items) = entry
        val base = items.joinToString("\u0000") { it.key }
        val occurrence = (seen[base] ?: 0) + 1
        seen[base] = occurrence
        SlotRun(start, anchor, items, if (occurrence == 1) base else "$base#$occurrence")
    }
}

// --- Barvy a styly -------------------------------------------------------------------------------

/** Barvy tématu jako ARGB (rozpětí Androidu barvy Compose neznají). */
data class DecoPalette(
    val bg: Int,
    val fg: Int,
    val heading: Int,
    val accent: Int,
    val border: Int,
    val muted: Int,
    val warning: Int,
    val error: Int,
    val selection: Int,
    val yellow: Int,
    val cyan: Int,
    val blue: Int,
    val orange: Int,
    val purple: Int,
    val isDark: Boolean,
) {
    companion object {
        fun of(palette: SamarPalette): DecoPalette {
            fun opaque(color: Color) = color.copy(alpha = 1f).toArgb()
            return DecoPalette(
                bg = palette.bg.toArgb(),
                fg = palette.fg.toArgb(),
                heading = palette.heading.toArgb(),
                accent = palette.accent.toArgb(),
                border = palette.border.toArgb(),
                muted = palette.muted.toArgb(),
                warning = palette.warning.toArgb(),
                error = palette.error.toArgb(),
                selection = palette.selection.toArgb(),
                yellow = palette.highlight.yellow.toArgb(),
                cyan = opaque(palette.highlight.cyan),
                blue = opaque(palette.highlight.blue),
                orange = opaque(palette.highlight.orange),
                purple = opaque(palette.highlight.purple),
                isDark = palette.isDark,
            )
        }
    }
}

/**
 * Sloučený styl úseku. Barvy ([fg], [bg]), podtržení, přeškrtnutí, tučné a kurzíva jen překreslí
 * (tučné a kurzíva mimo nadpis kreslí písmo uměle, šířka znaků se nemění); písmo s pevnou šířkou
 * a velikost nadpisu mění sazbu ([metric]). [layer] určuje přednost ([DecoLayer]).
 */
data class DecoStyle(
    val layer: Int,
    val fg: Int? = null,
    val bg: Int? = null,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val mono: Boolean = false,
    val underline: Boolean = false,
    val strike: Boolean = false,
    val scale: Float = 1f,
) {
    val metric: Boolean get() = mono || scale != 1f
}

/** Velikost nadpisu podle úrovně (jako pole Compose). */
private val HEADING_SCALES = floatArrayOf(1.6f, 1.4f, 1.25f, 1.12f, 1.05f, 1.0f)

/** Barva otázky `[?]` ve čtení (`ReadingPage`, `input.task.task-question`). */
private const val QUESTION_TASK_ARGB = 0xFFE5C07BL

/**
 * Černé nebo bílé písmo na podbarvení [fill] (průhledné se míchá s pozadím [background]): to,
 * které má podle WCAG větší kontrast. Stejné pravidlo jako desktop (`SyntaxColors::text_on`);
 * zelené písmo tématu je na barevném podbarvení špatně čitelné.
 */
fun textOnArgb(fill: Int, background: Int): Int {
    val alpha = ((fill ushr 24) and 0xFF) / 255f
    fun channel(shift: Int): Float {
        val mixed = ((fill shr shift) and 0xFF) * alpha + ((background shr shift) and 0xFF) * (1f - alpha)
        val c = mixed.roundToInt() / 255f
        return if (c <= 0.03928f) c / 12.92f else ((c + 0.055f) / 1.055f).pow(2.4f)
    }
    val luminance = 0.2126f * channel(16) + 0.7152f * channel(8) + 0.0722f * channel(0)
    val onBlack = (luminance + 0.05f) / 0.05f
    val onWhite = 1.05f / (luminance + 0.05f)
    return if (onBlack >= onWhite) TEXT_ON_BLACK else TEXT_ON_WHITE
}

private const val TEXT_ON_BLACK = 0xFF000000.toInt()
private const val TEXT_ON_WHITE = 0xFFFFFFFF.toInt()

/** Barva calloutu druhu [kind] (jako desktop, [calloutTone]). */
fun calloutArgb(palette: DecoPalette, kind: String): Int =
    when (calloutTone(kind)) {
        CalloutTone.WARNING -> palette.warning
        CalloutTone.ERROR -> palette.error
        CalloutTone.MUTED -> palette.muted
        CalloutTone.ACCENT -> palette.accent
    }

/**
 * Styl úseku [paint] v barvách [palette] (interní dokument Design); [status] = znak stavu zaškrtávátka
 * (`x`, ` `, `/`, `-`, `?`, `!`). Obyčejný text styl nemá (`null`).
 */
fun styleOf(paint: RunPaint, layer: Int, palette: DecoPalette, status: Char = ' '): DecoStyle? {
    val p = palette
    // Barvy tokenů kódu: v tmavém tématu pastelové barvy zvýraznění, ve světlém barvy textu tématu.
    fun token(dark: Int, light: Int) = if (p.isDark) dark else light
    return when (paint) {
        is RunPaint.Kind -> {
            val base =
                when (paint.kind) {
                    StyleKind.MARKER, StyleKind.FRONTMATTER, StyleKind.TASK_META -> DecoStyle(layer, fg = p.muted)
                    StyleKind.HEADING -> DecoStyle(layer, fg = p.accent, bold = true)
                    StyleKind.QUOTE -> DecoStyle(layer, fg = p.fg, italic = true)
                    StyleKind.CODE -> DecoStyle(layer, fg = p.accent, mono = true)
                    StyleKind.LINK -> DecoStyle(layer, fg = p.accent, underline = true)
                    StyleKind.TAG, StyleKind.FOOTNOTE -> DecoStyle(layer, fg = p.accent)
                    // Třída `highlight` je barva textu (štítek `[!druh]` calloutu, text `==…==`).
                    StyleKind.HIGHLIGHT -> DecoStyle(layer, fg = p.warning)
                    StyleKind.COMMENT -> DecoStyle(layer, fg = p.muted, italic = true)
                    StyleKind.STRIKE -> DecoStyle(layer, fg = p.muted, strike = true)
                    StyleKind.TOKEN_KEYWORD -> DecoStyle(layer, fg = p.accent, mono = true, bold = true)
                    StyleKind.TOKEN_FUNCTION -> DecoStyle(layer, fg = token(p.cyan, p.warning), mono = true)
                    StyleKind.TOKEN_TYPE -> DecoStyle(layer, fg = token(p.blue, p.accent), mono = true)
                    StyleKind.TOKEN_CONSTANT, StyleKind.TOKEN_NUMBER -> DecoStyle(layer, fg = token(p.orange, p.error), mono = true)
                    StyleKind.TOKEN_STRING -> DecoStyle(layer, fg = token(p.yellow or 0xFF000000.toInt(), p.warning), mono = true)
                    StyleKind.TOKEN_COMMENT -> DecoStyle(layer, fg = p.muted, mono = true, italic = true)
                    StyleKind.TOKEN_OPERATOR, StyleKind.TOKEN_VARIABLE -> DecoStyle(layer, fg = p.fg, mono = true)
                    StyleKind.TOKEN_PROPERTY -> DecoStyle(layer, fg = token(p.purple, p.muted), mono = true)
                    StyleKind.TEXT, StyleKind.UNKNOWN -> DecoStyle(layer)
                }
            val merged = base.copy(bold = base.bold || paint.bold, italic = base.italic || paint.italic)
            if (merged == DecoStyle(layer)) null else merged
        }
        is RunPaint.Heading -> DecoStyle(layer, fg = p.heading, bold = true, scale = HEADING_SCALES[(paint.level - 1).coerceIn(0, HEADING_SCALES.lastIndex)])
        is RunPaint.CalloutHeader -> DecoStyle(layer, fg = calloutArgb(p, paint.kind), bold = true)
        is RunPaint.Fill -> {
            val fill = paint.argb?.toInt() ?: p.yellow
            // Písmo černé nebo bílé podle kontrastu s podbarvením (interní dokument Design, jako desktop).
            DecoStyle(layer, fg = textOnArgb(fill, p.bg), bg = fill)
        }
        is RunPaint.Tint -> DecoStyle(layer, fg = readableTextArgb(paint.argb, p.isDark).toInt())
        RunPaint.Tag -> DecoStyle(layer, fg = p.accent)
        // Odkaz na neexistující poznámku: tlumený (Obsidian ho kreslí slaběji než platný).
        RunPaint.Unresolved -> DecoStyle(layer, fg = p.muted, underline = true)
        is RunPaint.Task ->
            // Vlastní stavy úkolů (jako Tasks v Obsidianu): rozpracovaný, zrušený, otázka, důležitý.
            when (status) {
                '/' -> DecoStyle(layer, fg = p.warning, bold = true, mono = true)
                '-' -> DecoStyle(layer, fg = p.muted, mono = true, strike = true)
                '?' -> DecoStyle(layer, fg = readableTextArgb(QUESTION_TASK_ARGB, p.isDark).toInt(), bold = true, mono = true)
                '!' -> DecoStyle(layer, fg = p.error, bold = true, mono = true)
                else -> if (paint.checked) DecoStyle(layer, fg = p.muted, mono = true) else DecoStyle(layer, fg = p.accent, bold = true, mono = true)
            }
        RunPaint.Match -> DecoStyle(layer, bg = p.selection)
        RunPaint.CurrentMatch -> DecoStyle(layer, fg = p.bg, bg = p.accent)
    }
}

// --- Výběr pro rozsah ----------------------------------------------------------------------------

/** Rozpětí k aplikaci: styl na úseku aktuálního textu. */
data class Deco(val start: Int, val end: Int, val style: DecoStyle)

/** Řádková dekorace v aktuálním textu; [headerEnd] = konec řádku hlavičky (callout). */
data class LineDeco(val start: Int, val end: Int, val kind: LineKind)

/** Náhledy pod řádkem [anchor] aktuálního textu. */
data class SlotDeco(val anchor: Int, val items: List<PreviewItem>, val key: String)

/** Rozsah starého textu, který po rozdílu [delta] pokrývá `[from, to)` nového (s rezervou). */
private fun oldRange(delta: TextDelta?, from: Int, to: Int): Pair<Int, Int> =
    if (delta == null) from to to else delta.toOldStart(from) to delta.toOldEnd(to)

/**
 * Rozpětí úseků [data] (v souřadnicích starého textu, [delta] = rozdíl starý → aktuální), které
 * zasahují do `[from, to)` aktuálního textu, a výskytů hledání [matches] (s vlastním rozdílem
 * [matchDelta]). Úsek, který úprava celý přepsala, zmizí (vrátí se s dalším zvýrazněním).
 * [statusAt] čte znak aktuálního textu (stav zaškrtávátka).
 */
fun collectDecos(
    data: DecorData?,
    delta: TextDelta?,
    from: Int,
    to: Int,
    palette: DecoPalette,
    statusAt: (Int) -> Char,
    matches: List<MatchRun> = emptyList(),
    currentMatch: Int = -1,
    matchDelta: TextDelta? = null,
): List<Deco> {
    val out = ArrayList<Deco>()
    if (data != null) {
        val (oldFrom, oldTo) = oldRange(delta, from, to)
        for (run in data.inline.query(oldFrom, oldTo)) {
            val (s, e) = (if (delta == null) run.start to run.end else delta.mapRange(run.start, run.end)) ?: continue
            if (e <= from || s >= to) continue
            val status = if (run.paint is RunPaint.Task) statusAt(s + 1) else ' '
            val style = styleOf(run.paint, run.layer, palette, status) ?: continue
            out += Deco(s, e, style)
        }
    }
    if (matches.isNotEmpty()) {
        val (oldFrom, oldTo) = oldRange(matchDelta, from, to)
        var index = firstEndingAfter(matches, oldFrom)
        while (index < matches.size && matches[index].start < oldTo) {
            val match = matches[index]
            val mapped = if (matchDelta == null) match.start to match.end else matchDelta.mapRange(match.start, match.end)
            if (mapped != null && mapped.second > from && mapped.first < to) {
                val paint = if (index == currentMatch) RunPaint.CurrentMatch else RunPaint.Match
                styleOf(paint, DecoLayer.MATCH, palette)?.let { out += Deco(mapped.first, mapped.second, it) }
            }
            index++
        }
    }
    return out
}

/**
 * Rozdělí rozpětí na barevná (jen překreslí) a co nejméně rozpětí měnících sazbu. Rozpětí, které
 * mění sazbu, totiž `EditText` při každém znaku napsaném před ním přesází (posun rozpětí hlásí
 * `SpannableStringBuilder` jako jeho změnu). Nadpis zůstane jedním úsekem (velikost a řez), písmo
 * kódu se sloučí do souvislých úseků spolu s bloky kódu [codeBlocks].
 */
fun splitMetric(decos: List<Deco>, codeBlocks: List<LineDeco> = emptyList()): List<Deco> {
    val out = ArrayList<Deco>(decos.size + 8)
    val mono = ArrayList<Pair<Int, Int>>()
    for (deco in decos) {
        val style = deco.style
        if (style.scale != 1f) {
            out += deco
            continue
        }
        if (style.mono) mono += deco.start to deco.end
        val color = style.copy(mono = false)
        if (color != DecoStyle(style.layer)) out += Deco(deco.start, deco.end, color)
    }
    for (block in codeBlocks) if (block.kind == LineKind.Code && block.end > block.start) mono += block.start to block.end
    if (mono.isEmpty()) return out
    mono.sortBy { it.first }
    var start = mono[0].first
    var end = mono[0].second
    for (i in 1 until mono.size) {
        val (s, e) = mono[i]
        if (s <= end) {
            end = max(end, e)
        } else {
            out += Deco(start, end, DecoStyle(DecoLayer.KIND, mono = true))
            start = s
            end = e
        }
    }
    out += Deco(start, end, DecoStyle(DecoLayer.KIND, mono = true))
    return out
}

/** Index prvního výskytu (seřazené, nepřekrývající se), který končí za [offset]. */
private fun firstEndingAfter(matches: List<MatchRun>, offset: Int): Int {
    var low = 0
    var high = matches.size
    while (low < high) {
        val mid = (low + high) ushr 1
        if (matches[mid].end > offset) high = mid else low = mid + 1
    }
    return low
}

/** Řádkové dekorace (callouty, bloky kódu), které zasahují do `[from, to)` aktuálního textu. */
fun collectLineDecos(data: DecorData?, delta: TextDelta?, from: Int, to: Int): List<LineDeco> {
    if (data == null) return emptyList()
    val (oldFrom, oldTo) = oldRange(delta, from, to)
    val out = ArrayList<LineDeco>()
    for (run in data.lines.query(oldFrom, oldTo)) {
        // Celek se posouvá; úprava uvnitř ho natáhne nebo zkrátí (hlavička zůstane).
        val s = delta?.mapStart(run.start) ?: run.start
        val e = delta?.mapEnd(run.end) ?: run.end
        // Celek, který úprava smazala, zmizí (prázdné rozpětí do textu vložit nejde).
        if (e <= s || e < from || s >= to) continue
        out += LineDeco(s, e, run.kind)
    }
    return out
}

/**
 * Místa náhledů zasahující do `[from, to)` aktuálního textu. Náhled se ukáže, jen když výběr
 * [selStart]..[selEnd] není na jeho řádcích a jeho blok úprava nezměnila; vypnuté moduly
 * ([diagrams], [formulas]) své náhledy nemají.
 */
fun collectSlots(
    data: DecorData?,
    delta: TextDelta?,
    from: Int,
    to: Int,
    selStart: Int,
    selEnd: Int,
    diagrams: Boolean,
    formulas: Boolean,
): List<SlotDeco> {
    if (data == null) return emptyList()
    val (oldFrom, oldTo) = oldRange(delta, from, to)
    val out = ArrayList<SlotDeco>()
    for (slot in data.slots.query(oldFrom, oldTo)) {
        // Blok, do kterého zasáhla úprava, se do dalšího zvýraznění nekreslí (zdroj se mění).
        if (delta != null && !(slot.anchor < delta.start || slot.start > delta.oldEnd)) continue
        val s = delta?.mapStart(slot.start) ?: slot.start
        val a = delta?.mapEnd(slot.anchor) ?: slot.anchor
        if (a < from || s >= to) continue
        if (touches(selStart, selEnd, s, a)) continue
        val items =
            slot.items.filter { item ->
                when (item) {
                    is PreviewItem.Diagram -> diagrams
                    is PreviewItem.Formula -> formulas
                    is PreviewItem.Picture -> true
                }
            }
        if (items.isEmpty()) continue
        out += SlotDeco(a, items, slot.key)
    }
    return out
}

// --- Rozdíl s aplikovanými rozpětími -------------------------------------------------------------

/** Co odebrat a co přidat, aby aplikované rozpětí odpovídala chtěným. */
class DecoDiff<K>(val remove: List<K>, val add: List<K>)

/**
 * Rozdíl aplikovaných klíčů [applied] (s aktuální polohou) a chtěných [desired]: stejné zůstanou
 * (bez nové sazby), [keep] = klíč mimo spravovaný rozsah, který se nemá odebrat.
 */
fun <K> diffDecos(applied: Collection<K>, desired: Collection<K>, keep: (K) -> Boolean = { false }): DecoDiff<K> {
    val wanted = HashSet(desired)
    val present = HashSet<K>(applied.size)
    val remove = ArrayList<K>()
    for (key in applied) {
        if (key in wanted && key !in present) present += key else if (!keep(key)) remove += key
    }
    val add = wanted.filter { it !in present }
    return DecoDiff(remove, add)
}

// --- Viditelný rozsah ----------------------------------------------------------------------------

/**
 * Řádky rozložení k ozdobení: viditelné [firstVisible]..[lastVisible] a z každé strany ještě
 * [reservePages] obrazovek (posun o kus nevyvolá nové zvýraznění, nový text je hotový dřív, než
 * dojede do okna).
 */
fun decorationLines(firstVisible: Int, lastVisible: Int, lineCount: Int, reservePages: Float = 1f): IntRange {
    if (lineCount <= 0) return IntRange.EMPTY
    val first = firstVisible.coerceIn(0, lineCount - 1)
    val last = lastVisible.coerceIn(first, lineCount - 1)
    val reserve = ((last - first + 1) * reservePages).roundToInt().coerceAtLeast(1)
    return (first - reserve).coerceAtLeast(0)..(last + reserve).coerceAtMost(lineCount - 1)
}

/** Pokrývá ozdobený úsek `[decoratedFrom, decoratedTo)` viditelný `[visibleFrom, visibleTo)`? */
fun coversVisible(decoratedFrom: Int, decoratedTo: Int, visibleFrom: Int, visibleTo: Int): Boolean =
    decoratedFrom <= visibleFrom && decoratedTo >= visibleTo

// --- Rozložení náhledů ---------------------------------------------------------------------------

/** Rozměr náhledu v px; [inline] = řádkový vzorec (řadí se vedle sebe), [centered] = blok na střed. */
data class PreviewBox(val width: Int, val height: Int, val inline: Boolean, val centered: Boolean)

/** Umístění náhledu v místě pod řádkem (px od levého horního rohu místa). */
data class PlacedBox(val x: Int, val y: Int, val width: Int, val height: Int)

/** Rozložení náhledů jednoho místa; [height] = výška místa pod řádkem. */
data class PreviewLayout(val boxes: List<PlacedBox>, val height: Int)

/**
 * Rozloží náhledy místa: souvislé řádkové vzorce vedle sebe (s mezerou [gapX], řádky po
 * [gapY]), ostatní pod sebou. Každý náhled nejvýš na šířku [maxWidth] (zmenší se s poměrem
 * stran, nezvětší). Kolem každé řady [itemPad], kolem celého místa [outerPad].
 */
fun layoutPreview(boxes: List<PreviewBox>, maxWidth: Int, gapX: Int, gapY: Int, itemPad: Int, outerPad: Int): PreviewLayout {
    val width = maxWidth.coerceAtLeast(1)
    fun fit(box: PreviewBox): Pair<Int, Int> {
        if (box.width <= width || box.width <= 0) return box.width.coerceAtLeast(0) to box.height.coerceAtLeast(0)
        val height = (box.height.toLong() * width / box.width).toInt()
        return width to height
    }
    val placed = ArrayList<PlacedBox>()
    var y = outerPad
    var index = 0
    while (index < boxes.size) {
        val box = boxes[index]
        if (box.inline) {
            // Řada řádkových vzorců: zleva, zalomí se, když se další nevejde.
            y += itemPad
            var x = 0
            var rowHeight = 0
            while (index < boxes.size && boxes[index].inline) {
                val (w, h) = fit(boxes[index])
                if (x > 0 && x + w > width) {
                    y += rowHeight + gapY
                    x = 0
                    rowHeight = 0
                }
                placed += PlacedBox(x, y, w, h)
                x += w + gapX
                rowHeight = max(rowHeight, h)
                index++
            }
            y += rowHeight + itemPad
        } else {
            val (w, h) = fit(box)
            y += itemPad
            val x = if (box.centered) (width - w) / 2 else 0
            placed += PlacedBox(x, y, w, h)
            y += h + itemPad
            index++
        }
    }
    return PreviewLayout(placed, if (placed.isEmpty()) 0 else y + outerPad)
}

// --- Klepnutí ------------------------------------------------------------------------------------

/**
 * Má klepnutí na odkaz nebo adresu `[start, end]` otevřít? Když se nepíše ([editing] = pole má
 * fokus a je otevřená klávesnice), vždy: kurzor v odkazu po návratu Zpět nebo po obnovení pozice
 * klepnutí nezablokuje. Při psaní otevře, jen když kurzor ([cursor]) v odkazu není.
 */
fun opensLink(start: Int, end: Int, cursor: Int, editing: Boolean): Boolean = !editing || cursor !in start..end

/** Tag `[start, end]` se otevře, jen když v něm kurzor není (jinak se v něm píše). */
fun opensTag(start: Int, end: Int, cursor: Int): Boolean = cursor !in start..end

/** Leží bod [x] v zaškrtávátku `[left, right]` s rezervou [slop] do stran? Svisle řeší řádek. */
fun hitsTaskBox(x: Float, left: Float, right: Float, slop: Float): Boolean = x >= min(left, right) - slop && x <= max(left, right) + slop
