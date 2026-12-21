package io.github.luquas95.samar.ui.editor

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.text.Layout
import android.text.Spanned
import android.text.TextPaint
import android.text.TextUtils
import android.text.style.CharacterStyle
import android.text.style.LineBackgroundSpan
import android.util.Log
import android.widget.TextView
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.core.graphics.withTranslation
import io.github.luquas95.samar.core.DiagramTheme
import io.github.luquas95.samar.ui.render.DiagramCache
import io.github.luquas95.samar.ui.render.DiagramKey
import io.github.luquas95.samar.ui.render.DiagramKind
import io.github.luquas95.samar.ui.render.DiagramResult
import io.github.luquas95.samar.ui.render.clampScale
import java.io.File
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Zvýraznění pro pole: výsledek jádra a značka úprav od kopie textu, ze které je. */
class DecorState(val data: DecorData, val mark: EditMark)

/** Výskyty hledání pro pole ([current] = index vybraného, -1 = žádný) a značka úprav od hledání. */
class FindDecor(val matches: List<MatchRun>, val current: Int, val mark: EditMark?) {
    companion object {
        val NONE = FindDecor(emptyList(), -1, null)
    }
}

/** Prostředí náhledů: téma, hustota a písmo (klíč obrázku v [DiagramCache]), kořen vaultu. */
internal data class PreviewEnv(
    val diagrams: DiagramTheme,
    val density: Float,
    val fontScale: Float,
    val fontSizeSp: Float,
    val fg: Int,
    val error: Int,
    val muted: Int,
    val vaultRoot: String?,
)

/** Náhled pod klepnutím: obrázek k zvětšení a jeho popis. */
internal class PreviewHit(val bitmap: Bitmap, val item: PreviewItem)

/**
 * Zvýraznění pole jen pro viditelnou část (ADR 0055). Drží evidenci rozpětí, která do textu
 * dalo, a pro rozsah viditelných řádků ± obrazovka ([decorationLines]) je srovná s chtěnými
 * ([collectDecos], [collectLineDecos], [collectSlots]): mění jen rozdíl ([diffDecos]), takže nové
 * zvýraznění se stejnými úseky pole nepřesází. Při psaní se rozpětí posouvají s textem sama; pole
 * se znovu srovná při posunu mimo ozdobený rozsah, novém zvýraznění, hledání, tématu a pohybu
 * kurzoru (jen náhledy). Rozpětí měnící sazbu mimo rozsah se při posunu nechávají (jinak by se
 * měnila výška obsahu nad oknem uprostřed švihu) a odeberou se až v klidu ([settle]); změnu výšky
 * nad oknem vyrovná posun ([withAnchor]). Kreslí i náhledy ([drawPreviews]).
 */
internal class FieldDecorator(
    private val view: TextView,
    private val source: PlatformTextSource,
    private val faces: FieldFaces,
    private val look: LineLook,
    private val scope: CoroutineScope,
) {
    private val text get() = source.editable

    var palette: DecoPalette? = null
        set(value) {
            if (field == value) return
            field = value
            // Nové barvy: všechna rozpětí znovu (téma se mění zřídka).
            removeAll()
            schedule(full = true)
        }

    var icons: CalloutIcons? = null

    var env: PreviewEnv? = null
        set(value) {
            if (field == value) return
            field = value
            states.clear()
            schedule(full = true)
        }

    var diagrams = true
        set(value) {
            if (field == value) return
            field = value
            schedule(full = true)
        }

    var formulas = true
        set(value) {
            if (field == value) return
            field = value
            schedule(full = true)
        }

    private var decor: DecorState? = null
    private var find: FindDecor = FindDecor.NONE

    // Ozdobený rozsah v aktuálním textu (posouvá se s úpravami), `to < 0` = nic.
    private var windowFrom = 0
    private var windowTo = -1

    private val inlineSpans = ArrayList<CharacterStyle>()
    private val lineSpans = ArrayList<LineBackgroundSpan>()
    private val previewSpans = ArrayList<PreviewSpan>()
    private val tabSpans = ArrayList<Array<TabSpan>>()
    private val slotItems = HashMap<String, List<PreviewItem>>()
    private var headerSpan: HeaderSpan? = null
    private var headerHeight = 0

    /** Stav obrázků náhledů podle klíče položky. */
    private val states = HashMap<String, ItemState>()

    private sealed interface ItemState {
        data object Loading : ItemState

        class Ready(val bitmap: Bitmap, val scale: Float) : ItemState

        class Failed(val message: String) : ItemState
    }

    private val logging = Log.isLoggable(LOG_TAG, Log.DEBUG)
    /**
     * Nejnižší pozice, od které se změnila výška řádků bez změny jejich počtu (rozpětí měnící
     * sazbu, místo náhledu, panel vlastností); `Int.MAX_VALUE` = nic. Viz [refreshBlocks].
     */
    private var heightsChangedFrom = Int.MAX_VALUE

    private var scheduled = false
    private var scheduledFull = false
    private val runnable =
        Runnable {
            scheduled = false
            val full = scheduledFull
            scheduledFull = false
            reconcile(removeOutside = full)
        }
    private val settleRunnable = Runnable { reconcile(removeOutside = true) }

    private val editListener: (Int, Int, Int) -> Unit = { start, removed, inserted ->
        if (windowTo >= 0) {
            val delta = TextDelta(start, start + removed, start + inserted)
            windowFrom = delta.mapStart(windowFrom)
            windowTo = delta.mapEnd(windowTo).coerceAtLeast(windowFrom)
        }
        checkVisible()
    }

    init {
        source.addEditListener(editListener)
    }

    fun release() {
        source.removeEditListener(editListener)
        view.removeCallbacks(runnable)
        view.removeCallbacks(settleRunnable)
        view.removeCallbacks(previewsRunnable)
    }

    fun setDecor(state: DecorState?) {
        if (decor === state) return
        decor = state
        schedule(full = true)
    }

    fun setFind(state: FindDecor) {
        if (find === state) return
        find = state
        schedule(full = true)
    }

    /** Text je celý v poli (po vložení po částech): ozdobit hned. */
    fun onAttached() = schedule(full = true)

    /**
     * Pohyb kurzoru (i každý napsaný znak): náhledy na řádku kurzoru se skryjí, jinde ukážou. Jen
     * místa náhledů, a jen když v poznámce nějaké jsou.
     */
    fun onSelection() {
        val slots = decor?.data?.slots ?: return
        if (slots.size == 0 && previewSpans.isEmpty()) return
        if (previewsScheduled) return
        previewsScheduled = true
        view.postOnAnimation(previewsRunnable)
    }

    private var previewsScheduled = false
    private val previewsRunnable =
        Runnable {
            previewsScheduled = false
            if (scheduled) return@Runnable
            val layout = view.layout ?: return@Runnable
            if (windowTo < 0 || source.filling || view.text !== text) return@Runnable
            withAnchor(layout) { applyPreviews(windowFrom, windowTo, removeOutside = false) }
            refreshBlocks()
        }

    /** Posun: když viditelné řádky vyjely z ozdobeného rozsahu, ozdobit nový; v klidu uklidit. */
    fun onScroll() {
        checkVisible()
        view.removeCallbacks(settleRunnable)
        view.postDelayed(settleRunnable, SETTLE_MS)
    }

    private fun checkVisible() {
        val layout = view.layout ?: return
        val (first, last) = visibleLines(layout)
        if (first > last) return
        val from = layout.getLineStart(first)
        val to = layout.getLineEnd(last)
        if (windowTo < 0 || !coversVisible(windowFrom, windowTo, from, to)) schedule(full = false)
    }

    private fun schedule(full: Boolean) {
        if (full) scheduledFull = true
        if (scheduled) return
        scheduled = true
        view.postOnAnimation(runnable)
    }

    private fun visibleLines(layout: Layout): Pair<Int, Int> {
        val top = (view.scrollY - view.totalPaddingTop).coerceAtLeast(0)
        val bottom = view.scrollY - view.totalPaddingTop + view.height
        return layout.getLineForVertical(top) to layout.getLineForVertical(bottom.coerceAtLeast(top))
    }

    /** Všechna vlastní rozpětí pryč (nové téma). */
    private fun removeAll() {
        for (span in inlineSpans) text.removeSpan(span)
        for (span in lineSpans) text.removeSpan(span)
        for (span in previewSpans) text.removeSpan(span)
        for (group in tabSpans) for (span in group) text.removeSpan(span)
        tabSpans.clear()
        inlineSpans.clear()
        lineSpans.clear()
        previewSpans.clear()
        windowTo = -1
    }

    /**
     * Srovná rozpětí s chtěnými pro rozsah viditelných řádků s rezervou. [removeOutside] = odebrat
     * i rozpětí měnící sazbu mimo rozsah (v klidu; při posunu by měnila výšku obsahu nad oknem).
     */
    fun reconcile(removeOutside: Boolean) {
        val layout = view.layout ?: return
        val palette = palette ?: return
        if (source.filling || view.text !== text || view.width == 0) return
        val started = System.nanoTime()
        val (first, last) = visibleLines(layout)
        val lines = decorationLines(first, last, layout.lineCount)
        if (lines.isEmpty()) return
        val from = layout.getLineStart(lines.first)
        val to = layout.getLineEnd(lines.last)
        windowFrom = from
        windowTo = to
        var changed = 0
        withAnchor(layout) {
            changed += applyInline(from, to, palette, removeOutside)
            changed += applyLines(from, to, palette)
            changed += applyPreviews(from, to, removeOutside)
            changed += applyTabs(from, to, removeOutside)
        }
        refreshBlocks()
        if (logging) {
            Log.d(LOG_TAG, "rozsah ${lines.first}..${lines.last}, změn $changed, ${(System.nanoTime() - started) / 1000} µs")
        }
    }

    /**
     * Provede [block] a vyrovná posun tak, aby horní viditelný řádek zůstal na místě (změna výšky
     * řádků nad oknem, např. nadpis nebo náhled v rezervě nad oknem).
     */
    private inline fun withAnchor(layout: Layout, block: () -> Unit) {
        val y = view.scrollY - view.totalPaddingTop
        if (y <= 0) {
            block()
            return
        }
        val line = layout.getLineForVertical(y)
        val anchor = layout.getLineStart(line)
        val within = y - layout.getLineTop(line)
        block()
        val current = view.layout ?: return
        val target = current.getLineTop(current.getLineForOffset(anchor.coerceAtMost(text.length))) + within
        if (target != y) view.scrollBy(0, target - y)
    }

    private fun applyInline(from: Int, to: Int, palette: DecoPalette, removeOutside: Boolean): Int {
        val state = decor
        val decos =
            collectDecos(
                data = state?.data,
                delta = state?.mark?.delta,
                from = from,
                to = to,
                palette = palette,
                statusAt = { i -> if (i in 0 until text.length) text[i] else ' ' },
                matches = find.matches,
                currentMatch = find.current,
                matchDelta = find.mark?.delta,
            )
        val desired = splitMetric(decos, collectLineDecos(state?.data, state?.mark?.delta, from, to))
        val current = HashMap<Deco, CharacterStyle>(inlineSpans.size)
        val stale = ArrayList<CharacterStyle>()
        for (span in inlineSpans) {
            val style = (span as? DecoColorSpan)?.style ?: (span as? DecoMetricSpan)?.style
            val s = text.getSpanStart(span)
            val e = text.getSpanEnd(span)
            if (style == null || s < 0 || e <= s) {
                stale += span
                continue
            }
            if (current.put(Deco(s, e, style), span) != null) stale += span
        }
        val diff = diffDecos(current.keys, desired) { key -> !removeOutside && key.style.metric && (key.end <= from || key.start >= to) }
        for (span in stale) {
            if (span is DecoMetricSpan) heightsChanged(text.getSpanStart(span))
            text.removeSpan(span)
        }
        for (key in diff.remove) {
            current.remove(key)?.let { span ->
                if (span is DecoMetricSpan) heightsChanged(key.start)
                text.removeSpan(span)
            }
        }
        val length = text.length
        for (deco in diff.add) {
            if (deco.start < 0 || deco.end > length || deco.end <= deco.start) continue
            if (deco.style.metric) heightsChanged(deco.start)
            val span = spanFor(deco.style, faces)
            text.setSpan(span, deco.start, deco.end, spanFlags(deco.style.layer))
            current[deco] = span
        }
        inlineSpans.clear()
        inlineSpans.addAll(current.values)
        return stale.size + diff.remove.size + diff.add.size
    }

    private fun applyLines(from: Int, to: Int, palette: DecoPalette): Int {
        val state = decor
        val desired = collectLineDecos(state?.data, state?.mark?.delta, from, to)
        val current = HashMap<LineDeco, LineBackgroundSpan>(lineSpans.size)
        val stale = ArrayList<LineBackgroundSpan>()
        for (span in lineSpans) {
            val kind =
                when (span) {
                    is CalloutLineSpan -> LineKind.Callout(span.kind, span.nested)
                    is CodeLineSpan -> LineKind.Code
                    else -> null
                }
            val s = text.getSpanStart(span)
            val e = text.getSpanEnd(span)
            if (kind == null || s < 0 || e < s) {
                stale += span
                continue
            }
            if (current.put(LineDeco(s, e, kind), span) != null) stale += span
        }
        val diff = diffDecos(current.keys, desired)
        for (span in stale) text.removeSpan(span)
        for (key in diff.remove) current.remove(key)?.let { text.removeSpan(it) }
        val length = text.length
        for (deco in diff.add) {
            if (deco.start < 0 || deco.end > length || deco.end <= deco.start) continue
            val span: LineBackgroundSpan =
                when (val kind = deco.kind) {
                    is LineKind.Callout -> {
                        val color = calloutArgb(palette, kind.kind)
                        val icon = calloutIcon(kind.kind)
                        CalloutLineSpan(kind.kind, kind.nested, color, view, look) { size -> icons?.bitmap(icon, color, size) }
                    }
                    LineKind.Code -> CodeLineSpan(palette.border, view, look)
                }
            text.setSpan(span, deco.start, deco.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            current[deco] = span
        }
        lineSpans.clear()
        lineSpans.addAll(current.values)
        return stale.size + diff.remove.size + diff.add.size
    }

    /** Úsek odstavce s tabulátorem a šířka zarážky. */
    private data class TabKey(val start: Int, val end: Int, val width: Int)

    /**
     * Zarážky tabulátoru ([TabSpan]) na odstavcích s tabulátorem v rozsahu. Šířka [TAB_SPACES]
     * mezer písma pole. Mimo rozsah se při posunu nechávají (mění sazbu, jako tučné a kód).
     */
    private fun applyTabs(from: Int, to: Int, removeOutside: Boolean): Int {
        val length = text.length
        val end = to.coerceAtMost(length)
        val width = (view.paint.measureText(" ") * TAB_SPACES).roundToInt().coerceAtLeast(1)
        val desired = ArrayList<TabKey>()
        var at = TextUtils.indexOf(text, '\t', from.coerceAtLeast(0), end)
        while (at in 0 until end) {
            val lineStart = TextUtils.lastIndexOf(text, '\n', at) + 1
            val newline = TextUtils.indexOf(text, '\n', at)
            val lineEnd = if (newline < 0) length else newline
            desired += TabKey(lineStart, lineEnd, width)
            if (newline < 0) break
            at = TextUtils.indexOf(text, '\t', newline, end)
        }
        if (desired.isEmpty() && tabSpans.isEmpty()) return 0
        val current = HashMap<TabKey, Array<TabSpan>>(tabSpans.size)
        val stale = ArrayList<Array<TabSpan>>()
        for (group in tabSpans) {
            val first = group.firstOrNull() ?: continue
            val s = text.getSpanStart(first)
            val e = text.getSpanEnd(first)
            if (s < 0 || e <= s || current.put(TabKey(s, e, first.widthPx), group) != null) stale += group
        }
        val diff = diffDecos(current.keys, desired) { key -> !removeOutside && (key.end <= from || key.start >= to) }
        for (group in stale) for (span in group) text.removeSpan(span)
        for (key in diff.remove) current.remove(key)?.let { group -> for (span in group) text.removeSpan(span) }
        for (key in diff.add) {
            if (key.start < 0 || key.end > length || key.end <= key.start) continue
            // Zarážka je rozpětí s jednou pozicí: celá řada zarážek po šířce tabulátoru.
            val group = Array(TAB_STOPS) { TabSpan(key.width, it + 1) }
            for (span in group) text.setSpan(span, key.start, key.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            current[key] = group
        }
        tabSpans.clear()
        tabSpans.addAll(current.values)
        return stale.size + diff.remove.size + diff.add.size
    }

    /** Klíč rozpětí náhledu: řádek, obsah a výška. */
    private data class PreviewKey(val start: Int, val anchor: Int, val key: String, val height: Int)

    private fun applyPreviews(from: Int, to: Int, removeOutside: Boolean): Int {
        val state = decor
        val selection = source.selection
        val slots = collectSlots(state?.data, state?.mark?.delta, from, to, selection.min, selection.max, diagrams, formulas)
        val maxWidth = textWidth()
        val desired = ArrayList<PreviewKey>(slots.size)
        for (slot in slots) {
            if (slot.anchor > text.length) continue
            slotItems[slot.key] = slot.items
            val height = layoutOf(slot.items, maxWidth).height
            if (height <= 0) continue
            desired += PreviewKey(lineStartAt(text, slot.anchor), slot.anchor, slot.key, height)
        }
        val current = HashMap<PreviewKey, PreviewSpan>(previewSpans.size)
        val stale = ArrayList<PreviewSpan>()
        for (span in previewSpans) {
            val s = text.getSpanStart(span)
            val e = text.getSpanEnd(span)
            if (s < 0 || e < s) {
                stale += span
                continue
            }
            if (current.put(PreviewKey(s, e, span.key, span.heightPx), span) != null) stale += span
        }
        val diff = diffDecos(current.keys, desired) { key -> !removeOutside && (key.anchor < from || key.start >= to) }
        for (span in stale) {
            heightsChanged(text.getSpanStart(span))
            text.removeSpan(span)
        }
        for (key in diff.remove) {
            current.remove(key)?.let { span ->
                heightsChanged(key.start)
                text.removeSpan(span)
            }
        }
        val length = text.length
        for (key in diff.add) {
            if (key.start < 0 || key.anchor > length || key.anchor <= key.start) continue
            heightsChanged(key.start)
            val span = PreviewSpan(key.key, key.height)
            text.setSpan(span, key.start, key.anchor, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            current[key] = span
        }
        previewSpans.clear()
        previewSpans.addAll(current.values)
        return stale.size + diff.remove.size + diff.add.size
    }

    /**
     * Místo pro panel vlastností nad prvním řádkem ([HeaderSpan]); 0 = bez panelu. Kurzor na
     * prvním řádku se nad místem nekreslí ([FieldCursorDrawable.skipAbove]).
     */
    fun setHeaderHeight(height: Int) {
        val length = text.length
        val span = headerSpan
        val end = if (length > 0) 1 else 0
        if (height == headerHeight && span != null && text.getSpanStart(span) == 0 && text.getSpanEnd(span) <= max(end, 1)) return
        if (height == headerHeight && span == null && height == 0) return
        headerHeight = height
        val layout = view.layout
        val apply = {
            span?.let { text.removeSpan(it) }
            headerSpan = null
            if (height > 0) {
                val next = HeaderSpan(height)
                text.setSpan(next, 0, end, Spanned.SPAN_INCLUSIVE_EXCLUSIVE)
                headerSpan = next
            }
        }
        if (layout != null) withAnchor(layout) { apply() } else apply()
        heightsChanged(0)
        refreshBlocks()
    }

    private fun heightsChanged(offset: Int) {
        if (offset >= 0 && offset < heightsChangedFrom) heightsChangedFrom = offset
    }

    /**
     * Vykreslení textu `EditText` (bloky `DynamicLayout`) přesune bloky pod změnou jen při změně
     * počtu řádků; změna výšky řádku bez nového řádku (nadpis, náhled, panel vlastností) by
     * nechala text pod ní na staré pozici. Prázdné rozpětí vzhledu přes zbytek textu, hned zase
     * odebrané, označí bloky od změny k překreslení (bez nové sazby): překreslí se jen viditelné,
     * ostatní, až do okna dojedou.
     */
    private fun refreshBlocks() {
        val from = heightsChangedFrom
        heightsChangedFrom = Int.MAX_VALUE
        val length = text.length
        // Prázdný text (nebo změna až na konci) nemá co překreslit; prázdné rozpětí vložit nejde.
        if (from >= length) return
        val marker = RefreshSpan()
        text.setSpan(marker, from.coerceAtLeast(0), length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        text.removeSpan(marker)
    }

    // --- Náhledy ---------------------------------------------------------------------------------

    private fun textWidth(): Int = (view.width - view.totalPaddingLeft - view.totalPaddingRight).coerceAtLeast(1)

    private fun dp(value: Float): Int = (value * (env?.density ?: 1f)).roundToInt()

    /** Rozložení náhledů místa podle stavu obrázků (načítaný má zástupnou výšku). */
    private fun layoutOf(items: List<PreviewItem>, maxWidth: Int): PreviewLayout {
        val boxes =
            items.map { item ->
                val inline = item is PreviewItem.Formula && !item.display
                val centered = item is PreviewItem.Diagram || (item is PreviewItem.Formula && item.display)
                when (val state = stateOf(item)) {
                    is ItemState.Ready ->
                        PreviewBox((state.bitmap.width * state.scale).roundToInt(), (state.bitmap.height * state.scale).roundToInt(), inline, centered)
                    ItemState.Loading -> PreviewBox(0, if (inline) dp(24f) else dp(48f), inline, centered)
                    is ItemState.Failed -> PreviewBox(maxWidth, dp(40f), false, false)
                }
            }
        return layoutPreview(boxes, maxWidth, gapX = dp(16f), gapY = dp(2f), itemPad = dp(2f), outerPad = dp(4f))
    }

    private fun itemKey(item: PreviewItem): String = item.key

    private fun stateOf(item: PreviewItem): ItemState {
        val key = itemKey(item)
        states[key]?.let { return it }
        val env = env ?: return ItemState.Loading
        states[key] = ItemState.Loading
        val maxWidth = textWidth()
        scope.launch {
            val result = load(item, env, maxWidth)
            states[key] = result
            // Nová výška místa: srovnat náhledy (s vyrovnáním posunu) a překreslit.
            schedule(full = true)
            view.invalidate()
        }
        return ItemState.Loading
    }

    private suspend fun load(item: PreviewItem, env: PreviewEnv, maxWidth: Int): ItemState =
        when (item) {
            is PreviewItem.Diagram -> diagram(DiagramKey(DiagramKind.MERMAID, item.source, env.diagrams, clampScale(env.density)), env.density)
            is PreviewItem.Formula -> {
                val wanted = env.density * env.fontScale
                diagram(DiagramKey(DiagramKind.MATH, item.latex, env.diagrams, clampScale(wanted), item.display, env.fontSizeSp, env.fg), wanted)
            }
            is PreviewItem.Picture -> {
                val root = env.vaultRoot
                val bitmap =
                    if (root == null) {
                        null
                    } else {
                        withContext(Dispatchers.IO) {
                            try {
                                EmbedImageCache.load(File(root, item.path), maxWidth)
                            } catch (error: OutOfMemoryError) {
                                null
                            } catch (error: SecurityException) {
                                null
                            }
                        }
                    }
                if (bitmap == null) ItemState.Failed(item.path) else ItemState.Ready(bitmap, 1f)
            }
        }

    /** Obrázek z [DiagramCache]; [wanted] = měřítko, ve kterém má být (obrázek je v `key.scale`). */
    private suspend fun diagram(key: DiagramKey, wanted: Float): ItemState =
        when (val result = DiagramCache.load(key)) {
            is DiagramResult.Image -> ItemState.Ready(result.bitmap.asAndroidBitmap(), wanted / key.scale)
            is DiagramResult.Failed -> ItemState.Failed(result.message.ifEmpty { key.source.lineSequence().firstOrNull().orEmpty() })
        }

    private val bitmapPaint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private val textPaint = TextPaint(Paint.ANTI_ALIAS_FLAG)
    private val dst = RectF()

    /** Místo náhledu pod řádkem: horní okraj v souřadnicích rozložení a rozpětí. */
    private inline fun forEachVisibleSlot(layout: Layout, top: Int, bottom: Int, action: (span: PreviewSpan, slotTop: Int) -> Unit) {
        for (span in previewSpans) {
            val anchor = text.getSpanEnd(span)
            if (anchor < 0) continue
            val line = layout.getLineForOffset(anchor)
            val lineBottom = layout.getLineBottom(line)
            val slotTop = lineBottom - span.heightPx
            if (lineBottom < top || slotTop > bottom) continue
            action(span, slotTop)
        }
    }

    /** Nakreslí náhledy viditelných řádků ([canvas] z `onDraw` pole, po textu). */
    fun drawPreviews(canvas: Canvas) {
        if (previewSpans.isEmpty()) return
        val layout = view.layout ?: return
        val env = env ?: return
        val top = view.scrollY - view.totalPaddingTop
        val bottom = top + view.height
        val maxWidth = textWidth()
        canvas.withTranslation(view.totalPaddingLeft.toFloat(), view.totalPaddingTop.toFloat()) {
            forEachVisibleSlot(layout, top, bottom) { span, slotTop ->
                val items = slotItems[span.key] ?: return@forEachVisibleSlot
                val placed = layoutOf(items, maxWidth)
                items.forEachIndexed { index, item ->
                    val box = placed.boxes.getOrNull(index) ?: return@forEachIndexed
                    when (val state = stateOf(item)) {
                        is ItemState.Ready -> {
                            dst.set(box.x.toFloat(), (slotTop + box.y).toFloat(), (box.x + box.width).toFloat(), (slotTop + box.y + box.height).toFloat())
                            canvas.drawBitmap(state.bitmap, null, dst, bitmapPaint)
                        }
                        is ItemState.Failed -> {
                            textPaint.textSize = env.fontSizeSp * env.density * env.fontScale * 0.85f
                            textPaint.color = env.error
                            val line = TextUtils.ellipsize(state.message, textPaint, maxWidth.toFloat(), TextUtils.TruncateAt.END)
                            canvas.drawText(line, 0, line.length, box.x.toFloat(), slotTop + box.y - textPaint.ascent(), textPaint)
                        }
                        ItemState.Loading -> Unit
                    }
                }
            }
        }
    }

    /** Náhled pod bodem [x], [y] (souřadnice pohledu), nebo `null`. */
    fun previewAt(x: Float, y: Float): PreviewHit? {
        if (previewSpans.isEmpty()) return null
        val layout = view.layout ?: return null
        val lx = x - view.totalPaddingLeft + view.scrollX
        val ly = y - view.totalPaddingTop + view.scrollY
        val maxWidth = textWidth()
        var hit: PreviewHit? = null
        forEachVisibleSlot(layout, ly.toInt(), ly.toInt()) { span, slotTop ->
            if (hit != null) return@forEachVisibleSlot
            val items = slotItems[span.key] ?: return@forEachVisibleSlot
            val placed = layoutOf(items, maxWidth)
            items.forEachIndexed { index, item ->
                val box = placed.boxes.getOrNull(index) ?: return@forEachIndexed
                val state = stateOf(item) as? ItemState.Ready ?: return@forEachIndexed
                if (lx >= box.x && lx <= box.x + box.width && ly >= slotTop + box.y && ly <= slotTop + box.y + box.height) {
                    hit = PreviewHit(state.bitmap, item)
                }
            }
        }
        return hit
    }

    /** Leží bod [y] (souřadnice pohledu) v místě náhledu pod řádkem (ne v textu)? */
    fun inPreviewArea(y: Float): Boolean {
        if (previewSpans.isEmpty()) return false
        val layout = view.layout ?: return false
        val ly = (y - view.totalPaddingTop + view.scrollY).toInt()
        var inside = false
        forEachVisibleSlot(layout, ly, ly) { _, slotTop -> if (ly >= slotTop) inside = true }
        return inside
    }

    /** Je pozice [offset] aktuálního textu v kódu (podle posledního zvýraznění)? */
    fun inCode(offset: Int): Boolean {
        val state = decor ?: return false
        val delta = state.mark.delta
        val old = delta?.toOldStart(offset) ?: offset
        if (delta != null && offset in delta.start until delta.newEnd) return false
        return state.data.inCode(old)
    }

    private companion object {
        /** Prodleva po posledním posunu, po které se uklidí rozpětí mimo rozsah. */
        const val SETTLE_MS = 300L

        /** Ladění: `adb shell setprop log.tag.SamarDecor DEBUG`. */
        const val LOG_TAG = "SamarDecor"
    }
}
