package io.github.luquas95.samar.ui.editor

import android.content.Context
import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.text.Editable
import android.text.SpanWatcher
import android.text.Spannable
import android.text.Spanned
import android.text.TextPaint
import android.text.TextWatcher
import android.text.style.CharacterStyle
import android.text.style.LineBackgroundSpan
import android.text.style.LineHeightSpan
import android.text.style.MetricAffectingSpan
import android.text.style.TabStopSpan
import android.text.style.UpdateAppearance
import android.text.style.UpdateLayout
import android.widget.TextView
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import io.github.luquas95.samar.R
import java.util.IdentityHashMap
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// Rozpětí (spany) pole editoru (ADR 0055). Jeden úsek zvýraznění = jedno rozpětí se sloučeným
// stylem ([DecoStyle]): barvy jen překreslí ([DecoColorSpan]), řez, písmo kódu a velikost mění
// sazbu ([DecoMetricSpan], `DynamicLayout` přesází odstavec s rozpětím). Dekorace za textem
// (callouty, bloky kódu) jsou `LineBackgroundSpan`: kreslí je `Layout` jen pro viditelné řádky.
// Místo pro náhledy a panel vlastností rezervuje `LineHeightSpan` (s `UpdateLayout`, aby
// přidání a odebrání přesázelo řádek).

/** Priorita rozpětí vrstvy [layer]: pozdější vrstva se aplikuje později (přebije barvu). */
internal fun spanFlags(layer: Int): Int =
    Spanned.SPAN_EXCLUSIVE_EXCLUSIVE or ((200 - layer * 10).coerceIn(1, 255) shl Spanned.SPAN_PRIORITY_SHIFT)

/**
 * Řezy písma pole: Liberation Sans (jako desktop) a písmo s pevnou šířkou, obojí ve čtyřech
 * řezech (index = bity [Typeface.BOLD] a [Typeface.ITALIC]). Rozpětí řez skládají: tučné
 * v kódu zůstane kódem a naopak.
 */
internal class FieldFaces(context: Context) {
    private val sans: Array<Typeface>
    private val mono: Array<Typeface> = Array(4) { Typeface.create(Typeface.MONOSPACE, it) }
    private val known = IdentityHashMap<Typeface, Int>()

    init {
        fun font(id: Int, fallback: Int): Typeface =
            try {
                context.resources.getFont(id)
            } catch (error: Resources.NotFoundException) {
                Typeface.defaultFromStyle(fallback)
            }
        sans =
            arrayOf(
                font(R.font.liberation_sans_regular, Typeface.NORMAL),
                font(R.font.liberation_sans_bold, Typeface.BOLD),
                font(R.font.liberation_sans_italic, Typeface.ITALIC),
                font(R.font.liberation_sans_bold_italic, Typeface.BOLD_ITALIC),
            )
        sans.forEachIndexed { bits, face -> known[face] = bits }
        mono.forEachIndexed { bits, face -> known[face] = bits or MONO_BIT }
    }

    val regular: Typeface get() = sans[0]

    /** Řez po přidání tučného, kurzívy nebo písma kódu k dosavadnímu [current]. */
    fun resolve(current: Typeface?, bold: Boolean, italic: Boolean, mono: Boolean): Typeface {
        val state = current?.let { known[it] } ?: 0
        var bits = state and 3
        if (bold) bits = bits or Typeface.BOLD
        if (italic) bits = bits or Typeface.ITALIC
        return if (mono || (state and MONO_BIT) != 0) this.mono[bits] else sans[bits]
    }

    private companion object {
        const val MONO_BIT = 4
    }
}

/** Rozpětí stylu bez vlivu na sazbu: barva, podklad, podtržení, přeškrtnutí. */
internal class DecoColorSpan(val style: DecoStyle) :
    CharacterStyle(),
    UpdateAppearance,
    FieldSpan {
    override fun updateDrawState(tp: TextPaint) = applyColors(tp, style)
}

/** Rozpětí stylu, které mění sazbu (řez, písmo kódu, velikost nadpisu), i s barvami. */
internal class DecoMetricSpan(val style: DecoStyle, private val faces: FieldFaces) :
    MetricAffectingSpan(),
    FieldSpan {
    override fun updateMeasureState(textPaint: TextPaint) = applyMetrics(textPaint)

    override fun updateDrawState(tp: TextPaint) {
        applyMetrics(tp)
        applyColors(tp, style)
    }

    private fun applyMetrics(tp: TextPaint) {
        if (style.bold || style.italic || style.mono) tp.typeface = faces.resolve(tp.typeface, style.bold, style.italic, style.mono)
        if (style.scale != 1f) tp.textSize *= style.scale
    }
}

private fun applyColors(tp: TextPaint, style: DecoStyle) {
    // Tučné a kurzíva mimo nadpis uměle (šířka znaků stejná, bez nové sazby, [splitMetric]).
    val face = tp.typeface
    if (style.bold && face?.isBold != true) tp.isFakeBoldText = true
    if (style.italic && face?.isItalic != true) tp.textSkewX = FAKE_ITALIC_SKEW
    style.fg?.let { tp.color = it }
    style.bg?.let { tp.bgColor = it }
    if (style.underline) tp.isUnderlineText = true
    if (style.strike) tp.isStrikeThruText = true
}

/** Sklon umělé kurzívy (jako platforma u písma bez kurzívy). */
private const val FAKE_ITALIC_SKEW = -0.25f

/** Rozpětí pro styl [style]: s vlivem na sazbu, jen když ho styl má. */
internal fun spanFor(style: DecoStyle, faces: FieldFaces): CharacterStyle =
    if (style.metric) DecoMetricSpan(style, faces) else DecoColorSpan(style)

/** Rozměry dekorací za textem (px). */
internal class LineLook(density: Float) {
    val bar = 3 * density
    val gap = 8 * density
    val stroke = (1 * density).coerceAtLeast(1f)
    val iconMax = 18 * density
    val iconGap = 4 * density
}

/** Viditelná šířka textu pole v souřadnicích rozložení (u nezalomených řádků je rozložení širší). */
private fun visibleRight(view: TextView): Float = (view.scrollX + view.width - view.totalPaddingLeft - view.totalPaddingRight).toFloat()

/**
 * Callout za textem: podklad a pruh vlevo v barvě druhu ([color]), na řádku hlavičky ikona druhu
 * vpravo (když tam titulek nesahá). Vnořený callout ([nested]) má jen ikonu (pozadí a pruh kreslí
 * vnější).
 */
internal class CalloutLineSpan(
    val kind: String,
    val nested: Boolean,
    private val color: Int,
    private val view: TextView,
    private val look: LineLook,
    private val icon: (sizePx: Int) -> Bitmap?,
) : LineBackgroundSpan,
    FieldSpan {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    override fun drawBackground(
        canvas: Canvas,
        p: Paint,
        left: Int,
        right: Int,
        top: Int,
        baseline: Int,
        bottom: Int,
        text: CharSequence,
        start: Int,
        end: Int,
        lineNumber: Int,
    ) {
        val spanned = text as? Spanned ?: return
        val visible = min(right.toFloat(), visibleRight(view))
        if (!nested) {
            paint.color = color
            paint.alpha = (255 * 0.08f).roundToInt()
            canvas.drawRect(left - look.gap, top.toFloat(), visible + look.gap, bottom.toFloat(), paint)
            paint.alpha = 255
            canvas.drawRect(left - look.gap, top.toFloat(), left - look.gap + look.bar, bottom.toFloat(), paint)
        }
        // Ikona jen na prvním řádku hlavičky.
        if (start != spanned.getSpanStart(this)) return
        val layout = view.layout ?: return
        val lineHeight = bottom - top
        val size = min(look.iconMax, lineHeight * 0.85f).roundToInt()
        if (size <= 0) return
        val iconLeft = visible - size
        if (lineNumber < layout.lineCount && layout.getLineRight(lineNumber) + look.iconGap > iconLeft) return
        val bitmap = icon(size) ?: return
        canvas.drawBitmap(bitmap, iconLeft, top + (lineHeight - size) / 2f, null)
    }
}

/** Ohrazený blok kódu: tenké orámování barvou `border` (bloky se odlišují čarou, ne plochou). */
internal class CodeLineSpan(private val color: Int, private val view: TextView, private val look: LineLook) :
    LineBackgroundSpan,
    FieldSpan {
    private val paint = Paint().apply { style = Paint.Style.FILL }

    override fun drawBackground(
        canvas: Canvas,
        p: Paint,
        left: Int,
        right: Int,
        top: Int,
        baseline: Int,
        bottom: Int,
        text: CharSequence,
        start: Int,
        end: Int,
        lineNumber: Int,
    ) {
        val spanned = text as? Spanned ?: return
        paint.color = color
        val l = left - look.gap / 2
        val r = min(right.toFloat(), visibleRight(view)) + look.gap / 2
        val t = top.toFloat()
        val b = bottom.toFloat()
        canvas.drawRect(l, t, l + look.stroke, b, paint)
        canvas.drawRect(r - look.stroke, t, r, b, paint)
        if (start == spanned.getSpanStart(this)) canvas.drawRect(l, t, r, t + look.stroke, paint)
        if (end >= spanned.getSpanEnd(this)) canvas.drawRect(l, b - look.stroke, r, b, paint)
    }
}

/**
 * Místo pro náhledy pod posledním řádkem odstavce s rozpětím: zvětší jeho spodní okraj o
 * [heightPx]. Text poznámky se nemění (kurzor, výběr a úpravy o náhledu nevědí); obrázek kreslí
 * pole ([FieldDecorator.drawPreviews]).
 */
internal class PreviewSpan(val key: String, val heightPx: Int) :
    LineHeightSpan,
    UpdateLayout,
    FieldSpan {
    override fun chooseHeight(text: CharSequence, start: Int, end: Int, spanstartv: Int, lineHeight: Int, fm: Paint.FontMetricsInt) {
        val spanned = text as? Spanned ?: return
        if (end < spanned.getSpanEnd(this)) return
        fm.descent += heightPx
        fm.bottom += heightPx
    }
}

/**
 * Místo pro panel vlastností nad prvním řádkem: zvětší horní okraj prvního řádku o [heightPx].
 * Změna výšky panelu tak přesází jen první odstavec (změna okraje pole by přesázela celý text).
 */
/**
 * Zarážka tabulátoru odstavce na [index]-násobku [widthPx] (šířka [TAB_SPACES] mezer, jako
 * desktop; odstavec dostane řadu [TAB_STOPS] zarážek). Android má
 * jinak pevné zarážky po 20 px, takže odsazení tabulátorem je skoro neviditelné. Mění sazbu
 * (`UpdateLayout`): přidání a odebrání přesází jen svůj odstavec.
 */
internal class TabSpan(val widthPx: Int, index: Int) :
    TabStopSpan.Standard(widthPx * index),
    UpdateLayout,
    FieldSpan

/** Šířka tabulátoru v mezerách (desktop: `TAB_WIDTH` editoru). */
internal const val TAB_SPACES = 4

/** Kolik zarážek dostane odstavec s tabulátorem ([TAB_SPACES] × 16 = 64 mezer, dál po 20 px). */
internal const val TAB_STOPS = 16

internal class HeaderSpan(val heightPx: Int) :
    LineHeightSpan,
    UpdateLayout,
    FieldSpan {
    override fun chooseHeight(text: CharSequence, start: Int, end: Int, spanstartv: Int, lineHeight: Int, fm: Paint.FontMetricsInt) {
        if (start != 0) return
        fm.ascent -= heightPx
        fm.top -= heightPx
    }
}

/**
 * Kurzor pole: svislá čára barvy [color]. Nad [skipAbove] (místo panelu vlastností na prvním
 * řádku, [HeaderSpan]) se nekreslí, jinak by kurzor na prvním řádku sahal přes celý panel.
 */
internal class FieldCursorDrawable(color: Int, private val widthPx: Int) : Drawable() {
    var skipAbove = 0
    private val paint = Paint().apply { this.color = color }

    override fun draw(canvas: Canvas) {
        val b = bounds
        val top = max(b.top, skipAbove)
        if (b.bottom <= top) return
        canvas.drawRect(b.left.toFloat(), top.toFloat(), (b.left + widthPx).toFloat(), b.bottom.toFloat(), paint)
    }

    override fun getIntrinsicWidth(): Int = widthPx

    override fun setAlpha(alpha: Int) {
        paint.alpha = alpha
    }

    override fun setColorFilter(colorFilter: ColorFilter?) {
        paint.colorFilter = colorFilter
    }

    @Deprecated("Deprecated in Java")
    override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
}

/**
 * Ikony calloutů jako bitmapy (vektory Material z Compose vykreslené jednou pro velikost a barvu).
 * [painters] dodá složení (`rememberVectorPainter`).
 */
internal class CalloutIcons(private val painters: Map<CalloutIcon, Painter>, private val density: Density) {
    private val cache = HashMap<Triple<CalloutIcon, Int, Int>, Bitmap>()

    fun bitmap(icon: CalloutIcon, color: Int, sizePx: Int): Bitmap? {
        if (sizePx <= 0) return null
        return cache.getOrPut(Triple(icon, color, sizePx)) {
            val painter = painters[icon] ?: return null
            val image = ImageBitmap(sizePx, sizePx)
            val canvas = androidx.compose.ui.graphics.Canvas(image)
            CanvasDrawScope().draw(density, LayoutDirection.Ltr, canvas, Size(sizePx.toFloat(), sizePx.toFloat())) {
                with(painter) {
                    draw(size, colorFilter = androidx.compose.ui.graphics.ColorFilter.tint(androidx.compose.ui.graphics.Color(color)))
                }
            }
            image.asAndroidBitmap()
        }
    }
}

/** Rozpětí bez vzhledu: jen označí bloky textu k překreslení ([FieldDecorator]). */
internal class RefreshSpan :
    CharacterStyle(),
    UpdateAppearance {
    override fun updateDrawState(tp: TextPaint) = Unit
}

/** Rozpětí, které do textu dává pole ([FieldDecorator]); jeho pouhý posun s textem neřeší [ShiftFilter]. */
internal interface FieldSpan

/**
 * Prostředník mezi textem a sledovačem změn rozložení (`DynamicLayout`) nebo pole (`TextView`).
 * `SpannableStringBuilder` po každé úpravě ohlásí změnu všem rozpětím za ní, i když se jen
 * posunula s textem. `DynamicLayout` pak každé rozpětí měnící sazbu ([DecoMetricSpan], místo
 * náhledu) přesází dvakrát (v obřím odstavci celý odstavec) a `TextView` označí k překreslení
 * bloky textu pod každým posunutým rozpětím. Posun vlastního rozpětí ([FieldSpan]) o délku
 * úpravy za jejím koncem se proto dál nepošle: obsah i rozpětí jeho odstavce jsou stejné
 * a upravený odstavec už přesázel `onTextChanged`. Vše ostatní (přidání, odebrání, změna
 * rozsahu, výběr, rozpětí klávesnice) jde beze změny.
 *
 * Sledovač pole navíc před každou úpravou zkopíruje celý text (`mBeforeText` pro událost
 * přístupnosti), jakmile v systému běží jakákoli služba přístupnosti. Při vkládání načteného
 * textu po částech ([quiet]) by to byly stovky kopií rostoucího textu (u 600 kB pětina času
 * načtení), proto se mu `beforeTextChanged` tehdy nepošle: vkládá se jen na konec, bez výběru
 * a rozpětí klávesnice, a pole je do té doby bez vstupu.
 */
internal class ShiftFilter(val target: Any, private val quiet: () -> Boolean = { false }) :
    TextWatcher,
    SpanWatcher {
    private val textWatcher = target as? TextWatcher
    private val spanWatcher = target as? SpanWatcher
    private val viewWatcher = target.javaClass.name == VIEW_WATCHER

    /** Konec poslední úpravy v novém textu a změna délky (z `onTextChanged`). */
    private var editEnd = Int.MAX_VALUE
    private var delta = 0

    override fun beforeTextChanged(s: CharSequence, start: Int, count: Int, after: Int) {
        if (viewWatcher && quiet()) return
        textWatcher?.beforeTextChanged(s, start, count, after)
    }

    override fun onTextChanged(s: CharSequence, start: Int, before: Int, count: Int) {
        editEnd = start + count
        delta = count - before
        textWatcher?.onTextChanged(s, start, before, count)
    }

    override fun afterTextChanged(s: Editable) {
        textWatcher?.afterTextChanged(s)
    }

    override fun onSpanAdded(text: Spannable, what: Any, start: Int, end: Int) {
        spanWatcher?.onSpanAdded(text, what, start, end)
    }

    override fun onSpanRemoved(text: Spannable, what: Any, start: Int, end: Int) {
        spanWatcher?.onSpanRemoved(text, what, start, end)
    }

    override fun onSpanChanged(text: Spannable, what: Any, ostart: Int, oend: Int, nstart: Int, nend: Int) {
        if (what is FieldSpan && isShift(ostart, oend, nstart, nend)) return
        spanWatcher?.onSpanChanged(text, what, ostart, oend, nstart, nend)
    }

    private fun isShift(ostart: Int, oend: Int, nstart: Int, nend: Int): Boolean =
        isPureShift(editEnd, delta, ostart, oend, nstart, nend)

    companion object {
        private const val LAYOUT_WATCHER = "android.text.DynamicLayout\$ChangeWatcher"
        private const val VIEW_WATCHER = "android.widget.TextView\$ChangeWatcher"

        /**
         * Obalí sledovače rozložení a pole v [text] prostředníkem. Volá se po každém novém
         * rozložení: nové `DynamicLayout` vloží vlastní sledovač (starý prostředník pak
         * patří zaniklému rozložení a odebere se). Sledovač, který v textu není (jiná verze
         * systému), zůstane, jak je.
         */
        fun install(text: Spannable, quiet: () -> Boolean = { false }) {
            val watchers = text.getSpans(0, text.length, SpanWatcher::class.java)
            for (kind in arrayOf(LAYOUT_WATCHER, VIEW_WATCHER)) {
                val raw = watchers.filter { it !is ShiftFilter && it.javaClass.name == kind }
                if (raw.isEmpty()) continue
                for (old in watchers) if (old is ShiftFilter && old.target.javaClass.name == kind) text.removeSpan(old)
                for (watcher in raw) {
                    val start = text.getSpanStart(watcher)
                    val end = text.getSpanEnd(watcher)
                    val flags = text.getSpanFlags(watcher)
                    if (start < 0 || end < start) continue
                    text.removeSpan(watcher)
                    text.setSpan(ShiftFilter(watcher, quiet), start, end, flags)
                }
            }
        }
    }
}

/**
 * Je změna rozpětí ([ostart]..[oend] → [nstart]..[nend]) jen posunem s úpravou textu, která
 * končí v novém textu na [editEnd] a změnila délku o [delta]? (Rozpětí celé za úpravou.)
 */
internal fun isPureShift(editEnd: Int, delta: Int, ostart: Int, oend: Int, nstart: Int, nend: Int): Boolean =
    delta != 0 && nstart >= editEnd && nstart - ostart == delta && nend - oend == delta
