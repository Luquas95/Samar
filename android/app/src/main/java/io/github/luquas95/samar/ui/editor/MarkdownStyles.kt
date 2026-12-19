package io.github.luquas95.samar.ui.editor

import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.OutputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Warning
import androidx.compose.runtime.State
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.em
import io.github.luquas95.samar.ui.theme.SamarPalette

/**
 * Styly zvýraznění v barvách tématu ([SamarPalette], `docs/DESIGN.md`): tlumené značky, nadpisy
 * podle úrovně, odkazy, tagy, kód písmem s pevnou šířkou, tokeny kódu, hledání.
 */
internal class MarkdownSpanStyles(private val palette: SamarPalette) {
    private fun opaque(color: Color): Color = color.copy(alpha = 1f)

    private val code = FontFamily.Monospace

    // Barvy tokenů kódu: v tmavém tématu pastelové barvy zvýraznění, ve světlém barvy textu tématu
    // (pastelové by na bílé neměly kontrast).
    private val tokenKeyword = palette.accent
    private val tokenFunction = if (palette.isDark) opaque(palette.highlight.cyan) else palette.warning
    private val tokenType = if (palette.isDark) opaque(palette.highlight.blue) else palette.accent
    private val tokenConstant = if (palette.isDark) opaque(palette.highlight.orange) else palette.error
    private val tokenString = if (palette.isDark) opaque(palette.highlight.yellow) else palette.warning
    private val tokenProperty = if (palette.isDark) opaque(palette.highlight.purple) else palette.muted

    private val byKind: Map<StyleKind, SpanStyle> =
        mapOf(
            StyleKind.MARKER to SpanStyle(color = palette.muted),
            StyleKind.HEADING to SpanStyle(color = palette.accent, fontWeight = FontWeight.Bold),
            StyleKind.QUOTE to SpanStyle(color = palette.fg, fontStyle = FontStyle.Italic),
            StyleKind.CODE to SpanStyle(color = palette.accent, fontFamily = code),
            StyleKind.LINK to SpanStyle(color = palette.accent, textDecoration = TextDecoration.Underline),
            StyleKind.TAG to SpanStyle(color = palette.accent),
            // Třída `highlight` je barva textu (jako desktop: štítek `[!druh]` calloutu, text
            // `==…==`); podklad zvýraznění dávají zvlášť `fills`.
            StyleKind.HIGHLIGHT to SpanStyle(color = palette.warning),
            StyleKind.COMMENT to SpanStyle(color = palette.muted, fontStyle = FontStyle.Italic),
            StyleKind.STRIKE to SpanStyle(color = palette.muted, textDecoration = TextDecoration.LineThrough),
            StyleKind.FRONTMATTER to SpanStyle(color = palette.muted),
            StyleKind.FOOTNOTE to SpanStyle(color = palette.accent),
            StyleKind.TASK_META to SpanStyle(color = palette.muted),
            StyleKind.TOKEN_KEYWORD to SpanStyle(color = tokenKeyword, fontFamily = code, fontWeight = FontWeight.Bold),
            StyleKind.TOKEN_FUNCTION to SpanStyle(color = tokenFunction, fontFamily = code),
            StyleKind.TOKEN_TYPE to SpanStyle(color = tokenType, fontFamily = code),
            StyleKind.TOKEN_CONSTANT to SpanStyle(color = tokenConstant, fontFamily = code),
            StyleKind.TOKEN_NUMBER to SpanStyle(color = tokenConstant, fontFamily = code),
            StyleKind.TOKEN_STRING to SpanStyle(color = tokenString, fontFamily = code),
            StyleKind.TOKEN_COMMENT to SpanStyle(color = palette.muted, fontFamily = code, fontStyle = FontStyle.Italic),
            StyleKind.TOKEN_OPERATOR to SpanStyle(color = palette.fg, fontFamily = code),
            StyleKind.TOKEN_PROPERTY to SpanStyle(color = tokenProperty, fontFamily = code),
            StyleKind.TOKEN_VARIABLE to SpanStyle(color = palette.fg, fontFamily = code),
        )

    val bold = SpanStyle(fontWeight = FontWeight.Bold)
    val italic = SpanStyle(fontStyle = FontStyle.Italic)
    val tag = SpanStyle(color = palette.accent)
    val taskOpen = SpanStyle(color = palette.accent, fontWeight = FontWeight.Bold, fontFamily = code)
    val taskDone = SpanStyle(color = palette.muted, fontFamily = code)

    // Vlastní stavy úkolů (jako Tasks v Obsidianu): rozpracovaný, zrušený, otázka, důležitý.
    val taskInProgress = SpanStyle(color = palette.warning, fontWeight = FontWeight.Bold, fontFamily = code)
    val taskCancelled = SpanStyle(color = palette.muted, fontFamily = code, textDecoration = TextDecoration.LineThrough)

    /** Otázka `[?]`: žlutá jako ve čtení (`input.task.task-question`), na bílé ztmavená. */
    val taskQuestion =
        SpanStyle(
            color = Color(readableTextArgb(QUESTION_TASK_ARGB, palette.isDark).toInt()),
            fontWeight = FontWeight.Bold,
            fontFamily = code,
        )

    /** Důležitý `[!]`: barva chyby jako ve čtení (`input.task.task-important`). */
    val taskImportant = SpanStyle(color = palette.error, fontWeight = FontWeight.Bold, fontFamily = code)

    /** Odkaz na neexistující poznámku: tlumený (Obsidian ho kreslí slaběji než platný). */
    val unresolvedLink = SpanStyle(color = palette.muted, textDecoration = TextDecoration.Underline)

    /** Styl zaškrtávátka podle znaku stavu [status] (`x`, ` `, `/`, `-`, `?`…). */
    fun task(status: Char, checked: Boolean): SpanStyle =
        when (status) {
            '/' -> taskInProgress
            '-' -> taskCancelled
            '?' -> taskQuestion
            '!' -> taskImportant
            else -> if (checked) taskDone else taskOpen
        }
    val match = SpanStyle(background = palette.selection)
    val currentMatch = SpanStyle(background = palette.accent, color = palette.bg)
    private val defaultFill = SpanStyle(background = palette.highlight.yellow)

    private val headings =
        listOf(1.6f, 1.4f, 1.25f, 1.12f, 1.05f, 1.0f).map { scale ->
            SpanStyle(fontSize = scale.em, fontWeight = FontWeight.Bold, color = palette.accent)
        }

    /** Styl druhu úseku; obyčejný a neznámý text styl nemá. */
    fun of(kind: StyleKind): SpanStyle? = byKind[kind]

    fun heading(level: Int): SpanStyle = headings[(level - 1).coerceIn(0, headings.lastIndex)]

    fun fill(argb: Long?): SpanStyle = if (argb == null) defaultFill else SpanStyle(background = Color(argb.toInt()))

    /** Barva textu z `<span style="color:…">`, upravená na čitelnou v tématu ([readableTextArgb]). */
    fun tint(argb: Long): SpanStyle = SpanStyle(color = Color(readableTextArgb(argb, palette.isDark).toInt()))

    /** Barva pruhu a titulku calloutu podle druhu (jako desktop, [calloutTone]). */
    fun calloutColor(kind: String): Color = calloutColorOf(palette, kind)

    private val calloutHeaders = HashMap<CalloutTone, SpanStyle>()

    /** Titulek calloutu: tučně v barvě druhu. */
    fun calloutHeader(kind: String): SpanStyle =
        calloutHeaders.getOrPut(calloutTone(kind)) { SpanStyle(color = calloutColor(kind), fontWeight = FontWeight.Bold) }
}

/** Přidá styl na úsek poznámky [start]..[end] převedený do vykresleného textu. */
private fun TextFieldBuffer.styleRange(style: SpanStyle, start: Int, end: Int, offsets: PreviewOffsets) {
    val s = offsets.toTransformedStart(start).coerceIn(0, length)
    val e = offsets.toTransformedEnd(end).coerceIn(0, length)
    if (e > s) addStyle(style, s, e)
}

/**
 * Zobrazení textu poznámky: styly z [plan] (čte se ze stavu, takže se pole překreslí při novém
 * zvýraznění i bez změny textu) a místa pro náhledy pod řádky. Poznámka se nemění, jen to, co
 * pole kreslí. [placeholderStyle] dá znaku nulové šířky místa výšku jeho náhledu. [plan] má být
 * [RenderPlan.forOutput]: holý plán velké poznámky ([RenderPlan.decorate] = `false`) přidá jen
 * výskyty hledání.
 */
internal class MarkdownOutputTransformation(
    private val plan: State<RenderPlan>,
    private val styles: MarkdownSpanStyles,
    private val placeholderStyle: (slot: PreviewSlot) -> SpanStyle,
) : OutputTransformation {
    override fun TextFieldBuffer.transformOutput() {
        val current = plan.value
        // Plán je odvozený ze stejného stavu jako text; nesouhlasí jen během přechodu (jeden snímek).
        if (current.textLength != length) return
        if (!current.decorate) {
            // Velká poznámka: bez zvýraznění (sazba tisíců úseků by při každém znaku trvala
            // sekundy), jen výskyty hledání, a to v rozumném počtu.
            if (current.matches.size > MAX_PLAIN_MATCHES) return
            val none = PreviewOffsets(IntArray(0))
            current.matches.forEachIndexed { index, match ->
                styleRange(if (index == current.currentMatch) styles.currentMatch else styles.match, match.start, match.end, none)
            }
            return
        }
        val slots = current.slots
        if (slots.any { it.anchor !in 0..length }) return
        for (index in slots.indices.reversed()) {
            val anchor = slots[index].anchor
            replace(anchor, anchor, PreviewOffsets.PLACEHOLDER)
        }
        val offsets = current.offsets

        for (callout in current.callouts) {
            styleRange(styles.calloutHeader(callout.kind), callout.start, callout.headerEnd, offsets)
        }
        for (heading in current.headings) styleRange(styles.heading(heading.level), heading.start, heading.end, offsets)
        for (run in current.styles) {
            styles.of(run.kind)?.let { styleRange(it, run.start, run.end, offsets) }
            if (run.bold) styleRange(styles.bold, run.start, run.end, offsets)
            if (run.italic) styleRange(styles.italic, run.start, run.end, offsets)
        }
        for (fill in current.fills) styleRange(styles.fill(fill.argb), fill.start, fill.end, offsets)
        for (tint in current.tints) tint.argb?.let { styleRange(styles.tint(it), tint.start, tint.end, offsets) }
        for (tag in current.tags) styleRange(styles.tag, tag.start, tag.end, offsets)
        for (link in current.unresolved) styleRange(styles.unresolvedLink, link.start, link.end, offsets)
        for (task in current.tasks) {
            // Znak stavu je uprostřed `[?]`; vložená místa náhledů leží jen na koncích řádků.
            val at = offsets.toTransformedStart(task.start) + 1
            val status = if (at in 0 until length) charAt(at) else ' '
            styleRange(styles.task(status, task.checked), task.start, task.end, offsets)
        }
        current.matches.forEachIndexed { index, match ->
            styleRange(if (index == current.currentMatch) styles.currentMatch else styles.match, match.start, match.end, offsets)
        }
        slots.forEachIndexed { index, slot ->
            val at = offsets.placeholderOffset(index)
            if (at + 1 <= length) addStyle(placeholderStyle(slot), at, at + 1)
        }
    }
}

/** Nejvíc výskytů hledání, které se v holém textu velké poznámky zvýrazní. */
private const val MAX_PLAIN_MATCHES = 2_000

/** Barva otázky `[?]` ve čtení (`ReadingPage`, `input.task.task-question`). */
private const val QUESTION_TASK_ARGB = 0xFFE5C07BL

/**
 * Enter v seznamu, úkolu nebo citaci: pokračování prefixu (jako na desktopu). Je součástí stejné
 * úpravy jako nový řádek, takže ji „Vrátit“ vezme najednou s Enterem.
 */
internal class ListContinuationTransformation(private val indentSpaces: () -> Int) : InputTransformation {
    override fun TextFieldBuffer.transformInput() {
        val selection = selection
        if (!selection.collapsed) return
        val cursor = selection.start
        if (cursor <= 0 || cursor > length || charAt(cursor - 1) != '\n') return
        // Jen když uživatel právě vložil text končící jediným novým řádkem přesně před kurzorem.
        var newline = false
        for (index in 0 until changes.changeCount) {
            val range = changes.getRange(index)
            val original = changes.getOriginalRange(index)
            if (range.end == cursor && range.length > original.length) {
                var count = 0
                for (i in range.start until range.end) if (charAt(i) == '\n') count++
                newline = count == 1
            }
        }
        if (!newline) return
        val change = continueListAfterNewline(toString(), cursor, indentSpaces()) ?: return
        replace(change.start, change.end, change.text)
        this.selection = TextRange(change.selectionStart, change.selectionEnd)
    }
}

/** Barva calloutu druhu [kind] v tématu [palette]. */
internal fun calloutColorOf(palette: SamarPalette, kind: String): Color =
    when (calloutTone(kind)) {
        CalloutTone.WARNING -> palette.warning
        CalloutTone.ERROR -> palette.error
        CalloutTone.MUTED -> palette.muted
        CalloutTone.ACCENT -> palette.accent
    }

/** Obrázek ikony calloutu ([calloutIcon]); sada Material nemá všechny ikony Obsidianu. */
@Suppress("DEPRECATION")
internal fun calloutIconVector(icon: CalloutIcon): ImageVector =
    when (icon) {
        CalloutIcon.NOTE -> Icons.Filled.Edit
        CalloutIcon.INFO -> Icons.Filled.Info
        CalloutIcon.TIP -> Icons.Filled.Star
        CalloutIcon.SUCCESS -> Icons.Filled.Done
        CalloutIcon.QUESTION -> Icons.Filled.Search
        CalloutIcon.WARNING -> Icons.Filled.Warning
        CalloutIcon.FAILURE -> Icons.Filled.Close
        CalloutIcon.DANGER -> Icons.Filled.Warning
        CalloutIcon.BUG -> Icons.Filled.Build
        CalloutIcon.EXAMPLE -> Icons.Filled.List
        CalloutIcon.QUOTE -> Icons.Filled.MoreVert
        CalloutIcon.TODO -> Icons.Filled.CheckCircle
        CalloutIcon.ABSTRACT -> Icons.Filled.List
    }
