package io.github.luquas95.samar.ui.editor

import android.util.Log
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** Reakce pole na klepnutí a pohyb (implementuje ViewModel editoru). */
internal class EditorFieldActions(
    val onToggleTask: (offset: Int) -> Unit,
    val onOpenLink: (offset: Int) -> Unit,
    val onOpenTag: (name: String) -> Unit,
    val onToggleTaskAtCursor: () -> Unit,
    val onOpenLinkAtCursor: () -> Unit,
    val onJumpConsumed: () -> Unit,
    val onAnchorChanged: (offset: Int) -> Unit,
    /** Velká poznámka: přepnout úkol na řádku (začátek řádku v textu, text řádku). */
    val onToggleTaskLine: (lineStart: Int, line: String) -> Unit = { _, _ -> },
    /** Velká poznámka: otevřít odkaz na řádku (text řádku, pozice v řádku). */
    val onOpenLinkInLine: (line: String, offset: Int) -> Unit = { _, _ -> },
    /** Holá adresa (velká poznámka). */
    val onOpenUrl: (url: String) -> Unit = {},
)

/** Poměr výšky řádku k velikosti písma (Liberation Sans); upřesní se měřením rozložení. */
internal const val DEFAULT_LINE_RATIO = 1.15f

/** Nejvýš tolik upřesnění poměru na jedno místo náhledu (pojistka proti zacyklení rozložení). */
internal const val MAX_RATIO_ADJUSTMENTS = 4

/**
 * Poměr výšky řádku k velikosti písma pro každé místo náhledu zvlášť. Místo s velkým náhledem
 * může mít jiný poměr než malé (zaokrouhlení, limity písma); společný poměr by se mezi místy
 * přetahoval a každá změna znamená nové rozložení celého textu (zamrznutí u dlouhé poznámky).
 * Počet upřesnění je navíc omezený [MAX_RATIO_ADJUSTMENTS].
 */
internal class SlotRatios {
    private val ratios = mutableStateMapOf<String, Float>()
    private val adjustments = HashMap<String, Int>()

    /** Chtěná výška, pro kterou se počítal rozpočet upřesnění (při změně výšky začíná znovu). */
    private val wanted = HashMap<String, Float>()

    fun of(key: String): Float = ratios[key] ?: DEFAULT_LINE_RATIO

    /** Kolik upřesnění místo [key] už pro aktuální výšku spotřebovalo (pro testy). */
    fun adjustmentsOf(key: String): Int = adjustments[key] ?: 0

    /**
     * Řádek místa [key] má výšku [lineHeight] px, chtěná výška je [wantedPx]. Rozpočet
     * [MAX_RATIO_ADJUSTMENTS] platí pro jednu chtěnou výšku: když se náhled zvětší (načte se druhý
     * vzorec téhož řádku), počítá se znovu, jinak by spodek náhledu zůstal oříznutý.
     */
    fun adjust(key: String, lineHeight: Float, wantedPx: Float) {
        val previous = wanted[key]
        if (previous == null || abs(previous - wantedPx) > 1f) {
            wanted[key] = wantedPx
            adjustments[key] = 0
        }
        val current = of(key)
        val fontPx = wantedPx / current
        if (fontPx <= 0f || lineHeight <= 0f) return
        val measured = lineHeight / fontPx
        if (measured <= 0.3f || measured >= 3f || abs(measured - current) <= 0.02f) return
        val done = adjustments[key] ?: 0
        if (done >= MAX_RATIO_ADJUSTMENTS) return
        adjustments[key] = done + 1
        ratios[key] = measured
    }
}

/** Značka logcatu pro ladění sazby pole ([MarkdownEditorField]). */
private const val LAYOUT_LOG_TAG = "SamarEditorLayout"

/** Rezerva výšky místa náhledu nad změřenou výškou (zaokrouhlení výšky řádku), px na dp. */
internal const val SLOT_RESERVE_DP = 4f

/** Nejširší text editoru na tabletu (čitelnost); okraje zůstanou prázdné. */
private val MAX_TEXT_WIDTH = 760.dp

/** Vodorovný okraj textu v poli. */
private val FIELD_PADDING_H = 16.dp

/** Svislý okraj textu v poli (nad prvním a pod posledním řádkem). */
private val FIELD_PADDING_V = 12.dp

/** Souřadnice sloupce s posunem a textového pole (pro převod pozic textu na posun). */
private class FieldGeometry {
    var column: LayoutCoordinates? = null
    var field: LayoutCoordinates? = null

    /** Horní okraj pole v obsahu posuvného sloupce (nezávisí na posunu). */
    fun fieldTop(): Float {
        val c = column ?: return 0f
        val f = field ?: return 0f
        if (!c.isAttached || !f.isAttached) return 0f
        return c.localPositionOf(f, Offset.Zero).y
    }
}

/**
 * Plocha klepnutí na zaškrtávátko [box]: do stran štědrá ([horizontalSlop]), svisle jen vlastní
 * řádek (box znaků `[x]` má výšku řádku), aby klepnutí na sousední řádek úkol nepřeplo.
 */
internal fun taskTouchArea(box: Rect, horizontalSlop: Float): Rect =
    Rect(box.left - horizontalSlop, box.top, box.right + horizontalSlop, box.bottom)

/**
 * Má klepnutí na odkaz [link] otevřít? Když se v poli nepíše ([editing] = pole má fokus a je
 * otevřená klávesnice), vždy: kurzor v odkazu po návratu Zpět nebo po obnovení pozice (rychlé
 * přepínání) klepnutí nezablokuje. Při psaní otevře, jen když kurzor ([before]) v odkazu není;
 * klepnutí do odkazu s kurzorem jen edituje.
 */
internal fun opensLink(link: StyleRun, before: TextRange, editing: Boolean): Boolean =
    !editing || before.min !in link.start..link.end

/** Je rozložení [layout] z textu, ke kterému patří [plan] (stejný počet vložených znaků)? */
private fun matches(layout: TextLayoutResult, plan: RenderPlan): Boolean =
    layout.layoutInput.text.length == plan.textLength + PreviewOffsets.INSERT_LENGTH * plan.slots.size

/** Obdélník úseku [start]..[end] poznámky ve vykresleném textu. */
private fun boxOf(layout: TextLayoutResult, plan: RenderPlan, start: Int, end: Int): Rect? {
    val s = plan.offsets.toTransformedStart(start)
    val e = plan.offsets.toTransformedEnd(end)
    val length = layout.layoutInput.text.length
    if (e <= s || e > length) return null
    val first = layout.getBoundingBox(s)
    val last = layout.getBoundingBox(e - 1)
    return Rect(min(first.left, last.left), min(first.top, last.top), max(first.right, last.right), max(first.bottom, last.bottom))
}

/**
 * Textové pole editoru: nativní vstup, výběr a schránka systému ([BasicTextField] s
 * [TextFieldState]), zvýraznění a náhledy z [plan], klepnutí na zaškrtávátko, odkaz a tag,
 * posun na kurzor, na řádek ([jumpTo]) a obnovení posunu po otočení ([restoreAnchor]).
 * [header] (panel vlastností) se posouvá spolu s textem. [wrapLines] = `[editor] wrap`: bez
 * zalamování se dlouhé řádky nezalomí a text se posouvá i do strany (jako desktop).
 *
 * Pole je vysoké jako celý text uvnitř `verticalScroll` ([scrollState]). Posun tak jen posouvá
 * vrstvu (`placeRelativeWithLayer`), text se znovu nesází ani nekreslí. Omezení rozvržení textu
 * nezávisí na výšce okna (klávesnice, panely), takže se kvůli nim text znovu nesází. (Pole
 * s výškou okna a vlastním posunem sázelo celý text při každé změně výšky okna: vnitřní `Box`
 * pole předává `minHeight` až do rozvržení textu; a při každém kroku posunu kreslilo všechny
 * řádky, protože `TextAndroidCanvas.getClipBounds` vrací neomezenou výšku.) Každé překreslení
 * pole ale kreslí celý text (velká poznámka proto má vlastní pole, [LargeNoteField]). Pole má
 * vlastní vrstvu a vše, co se mění bez změny textu, kreslí sourozenci s vlastní vrstvou: kurzor
 * ([CursorLayer]), callouty a náhledy. Bliknutí kurzoru ani nové zvýraznění tak text znovu
 * nenahrávají.
 */
@Composable
internal fun MarkdownEditorField(
    state: TextFieldState,
    plan: State<RenderPlan>,
    heights: SnapshotStateMap<String, Int>,
    vaultRoot: String?,
    scrollState: ScrollState,
    jumpTo: Int?,
    restoreAnchor: Int?,
    indentSpaces: () -> Int,
    wrapLines: Boolean,
    focusRequester: FocusRequester,
    actions: EditorFieldActions,
    modifier: Modifier = Modifier,
    tasksEnabled: Boolean = true,
    header: @Composable ColumnScope.() -> Unit = {},
) {
    val palette = LocalSamarPalette.current
    val density = LocalDensity.current
    val styles = remember(palette) { MarkdownSpanStyles(palette) }
    // Ikony calloutů (kreslí se na řádku titulku vpravo, [drawCalloutIcon]).
    val calloutPainters = CalloutIcon.entries.associateWith { rememberVectorPainter(calloutIconVector(it)) }
    val ratios = remember { SlotRatios() }
    val marginPx = with(density) { (8f + SLOT_RESERVE_DP).dp.toPx() }
    // Výstup pole čte jen to, co kreslí: u velké poznámky nové zvýraznění pole znovu nesází.
    val outputPlan = remember(plan) { derivedStateOf(structuralEqualityPolicy()) { plan.value.forOutput() } }
    val output =
        remember(styles, density, outputPlan) {
            MarkdownOutputTransformation(outputPlan, styles) { slot ->
                val px = (slot.heightPx + marginPx) / ratios.of(slot.key)
                SpanStyle(fontSize = with(density) { px.toSp() })
            }
        }
    val currentIndent = rememberUpdatedState(indentSpaces)
    val input = remember { ListContinuationTransformation { currentIndent.value() } }
    val currentActions by rememberUpdatedState(actions)

    val layoutGetter = remember { mutableStateOf<(() -> TextLayoutResult?)?>(null) }
    fun layout(): TextLayoutResult? = layoutGetter.value?.invoke()

    val geometry = remember { FieldGeometry() }
    var viewport by remember { mutableIntStateOf(0) }
    val focusedState = remember { mutableStateOf(false) }
    var focused by focusedState
    val touchSlopPx = with(density) { 12.dp.toPx() }
    val cursorMarginPx = with(density) { 48.dp.toPx() }
    // Klávesnice (výška vložení IME); čte se až při klepnutí, složení na ní nezávisí.
    val imeInsets = WindowInsets.ime

    val focusManager = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val scope = rememberCoroutineScope()
    val currentTasksEnabled by rememberUpdatedState(tasksEnabled)

    /** Zaškrtávátko úkolu pod bodem [position] pole, nebo `null`. */
    fun taskAt(position: Offset): TaskRun? {
        if (!currentTasksEnabled) return null
        val current = plan.value
        if (current.tasks.isEmpty()) return null
        val result = layout() ?: return null
        if (!matches(result, current)) return null
        val offset = current.offsets.toOriginal(result.getOffsetForPosition(position)).coerceIn(0, current.textLength)
        return current.tasks.firstOrNull { task ->
            abs(task.start - offset) < 64 &&
                boxOf(result, current, task.start, task.end)?.let { taskTouchArea(it, touchSlopPx) }?.contains(position) == true
        }
    }

    fun handleTap(position: Offset, before: TextRange, editing: Boolean) {
        val result = layout() ?: return
        val current = plan.value
        if (!matches(result, current)) return
        val offset = current.offsets.toOriginal(result.getOffsetForPosition(position)).coerceIn(0, current.textLength)
        // Odkaz a tag se otevřou prvním klepnutím; když už v nich kurzor je a uživatel píše,
        // klepnutí jen edituje ([opensLink]).
        val link = current.linkAt(offset)
        if (link != null) {
            if (opensLink(link, before, editing)) {
                currentActions.onOpenLink(offset)
                if (!editing) {
                    // Klepnutí bez psaní otevírá odkaz, ne klávesnici: kdyby pole klepnutím
                    // získalo fokus (a ukázalo klávesnici), hned ho zase pustí.
                    scope.launch {
                        withFrameNanos { }
                        if (focused) {
                            focusManager.clearFocus()
                            keyboard?.hide()
                        }
                    }
                }
            }
            return
        }
        val tag = current.tagAt(offset)
        if (tag != null && before.min !in tag.start..tag.end) currentActions.onOpenTag(tag.name)
    }

    /** Posune obsah tak, aby pozice [offset] poznámky byla v [fraction] výšky okna. */
    suspend fun scrollToOffset(offset: Int, fraction: Float) {
        val result = layout() ?: return
        val current = plan.value
        if (!matches(result, current)) return
        val t = current.offsets.toTransformedEnd(offset.coerceIn(0, current.textLength)).coerceIn(0, result.layoutInput.text.length)
        val top = geometry.fieldTop() + result.getLineTop(result.getLineForOffset(t))
        val target = (top - viewport * fraction).roundToInt().coerceIn(0, scrollState.maxValue)
        scrollState.scrollTo(target)
    }

    /** Čeká, než rozložení odpovídá aktuálnímu plánu. */
    suspend fun awaitLayout() {
        snapshotFlow { layout()?.takeIf { matches(it, plan.value) } }.filterNotNull().first()
        withFrameNanos { }
    }

    // Ladění sazby (`adb shell setprop log.tag.SamarEditorLayout DEBUG`, pak znovu otevřít poznámku):
    // každá nová sazba textu pole se zapíše s počtem sazeb od poslední změny textu. Cíl: jedna
    // sazba na změnu textu (druhá jen po novém zvýraznění s jinými styly). Bez nastavené značky
    // se nic nesleduje.
    val logLayouts = remember { Log.isLoggable(LAYOUT_LOG_TAG, Log.DEBUG) }
    if (logLayouts) {
        LaunchedEffect(state) {
            // Změna textu se pozná z textu samotné sazby (porovnání s předchozí), ne z odděleného
            // počítadla změn: jeho sběrač mohl doběhnout až po snímku s novou sazbou, takže sazba
            // po změně se pak hlásila jako „2.“.
            var last: TextLayoutResult? = null
            var lastText: String? = null
            var sinceChange = 0
            while (true) {
                withFrameNanos { }
                val result = layout() ?: continue
                if (result === last) continue
                last = result
                val text = result.layoutInput.text.text
                if (text != lastText) {
                    lastText = text
                    sinceChange = 0
                }
                sinceChange++
                Log.d(LAYOUT_LOG_TAG, "sazba: ${result.layoutInput.text.length} znaků, $sinceChange. od změny textu")
            }
        }
    }

    // Skok na řádek (z hledání, odkazu, Route.Editor.line).
    LaunchedEffect(jumpTo) {
        val target = jumpTo ?: return@LaunchedEffect
        awaitLayout()
        scrollToOffset(target, 0.3f)
        currentActions.onJumpConsumed()
    }

    // Obnovení posunu po otočení nebo obnovení procesu, pak průběžné pamatování horního řádku.
    LaunchedEffect(Unit) {
        if (restoreAnchor != null && jumpTo == null) {
            awaitLayout()
            scrollToOffset(restoreAnchor, 0f)
        }
        snapshotFlow { scrollState.value }.collectLatest { scroll ->
            delay(300)
            val result = layout() ?: return@collectLatest
            val current = plan.value
            if (!matches(result, current)) return@collectLatest
            val y = (scroll - geometry.fieldTop()).coerceAtLeast(0f)
            val transformed = result.getOffsetForPosition(Offset(0f, y))
            currentActions.onAnchorChanged(lineStartAt(state.text, current.offsets.toOriginal(transformed)))
        }
    }

    // Kurzor zůstane vidět při psaní a po otevření klávesnice (menší okno).
    LaunchedEffect(state) {
        snapshotFlow { Triple(state.selection, state.text.length, viewport) }.collectLatest {
            if (!focused || viewport == 0) return@collectLatest
            withFrameNanos { }
            val result = layout() ?: return@collectLatest
            val current = plan.value
            if (!matches(result, current)) return@collectLatest
            val cursor = current.offsets.toTransformedEnd(state.selection.end.coerceIn(0, current.textLength))
            if (cursor > result.layoutInput.text.length) return@collectLatest
            val rect = result.getCursorRect(cursor)
            val top = geometry.fieldTop() + rect.top
            val bottom = geometry.fieldTop() + rect.bottom
            val scroll = scrollState.value
            val margin = min(cursorMarginPx, viewport / 4f)
            when {
                bottom + margin > scroll + viewport ->
                    scrollState.scrollTo((bottom + margin - viewport).roundToInt().coerceIn(0, scrollState.maxValue))
                top - margin < scroll && top >= 0 ->
                    scrollState.scrollTo((top - margin).roundToInt().coerceIn(0, scrollState.maxValue))
            }
        }
    }

    val toggleLabel = stringResource(R.string.editor_a11y_toggle_task)
    val linkLabel = stringResource(R.string.editor_a11y_open_link)
    val textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.fg, lineHeight = TextUnit.Unspecified)
    val horizontalScroll = rememberScrollState()

    Box(modifier = modifier.fillMaxSize().onSizeChanged { viewport = it.height }) {
        Column(
            modifier =
                Modifier
                    .fillMaxSize()
                    .verticalScroll(scrollState)
                    .onPlaced { geometry.column = it },
        ) {
            header()
            BoxWithConstraints(
                modifier =
                    Modifier
                        .align(Alignment.CenterHorizontally)
                        .widthIn(max = MAX_TEXT_WIDTH)
                        .fillMaxWidth(),
            ) {
                // Bez zalamování dostane pole neomezenou šířku (řádky se nezalomí) a celý blok
                // i s náhledy se posouvá do strany; nejméně je ale široké jako okno.
                val textWidth = (maxWidth - FIELD_PADDING_H * 2).coerceAtLeast(0.dp)
                Box(
                    modifier =
                        Modifier
                            .then(if (wrapLines) Modifier.fillMaxWidth() else Modifier.horizontalScroll(horizontalScroll))
                            .padding(horizontal = FIELD_PADDING_H, vertical = FIELD_PADDING_V),
                ) {
                    // Callouty (pozadí, pruh, ikona) ve vlastní vrstvě za textem: nové zvýraznění po každém
                    // znaku (nový plán) překreslí jen je, ne celý text.
                    Box(
                        Modifier
                            .matchParentSize()
                            .graphicsLayer()
                            .drawBehind {
                                // Plán se čte dřív než rozložení: bez calloutů se nic nečte.
                                val current = plan.value
                                if (current.callouts.isEmpty() || !current.decorate) return@drawBehind
                                val result = layout() ?: return@drawBehind
                                if (!matches(result, current)) return@drawBehind
                                val length = result.layoutInput.text.length
                                val bar = 3.dp.toPx()
                                val gap = 8.dp.toPx()
                                for (callout in current.callouts) {
                                    val s = current.offsets.toTransformedStart(callout.start).coerceIn(0, length)
                                    val e = current.offsets.toTransformedEnd(callout.end).coerceIn(s, length)
                                    val top = result.getLineTop(result.getLineForOffset(s))
                                    val last = maxOf(s, e - 1).coerceAtMost(maxOf(0, length - 1))
                                    val bottom = result.getLineBottom(result.getLineForOffset(last))
                                    if (bottom <= top) continue
                                    val color = styles.calloutColor(callout.kind)
                                    // Vnořený callout: jen ikona (pozadí a pruh kreslí vnější).
                                    if (!callout.nested) {
                                        drawRect(color = color.copy(alpha = 0.08f), topLeft = Offset(-gap, top), size = Size(size.width + gap, bottom - top))
                                        drawRect(color = color, topLeft = Offset(-gap, top), size = Size(bar, bottom - top))
                                    }
                                    calloutPainters[calloutIcon(callout.kind)]?.let { painter ->
                                        drawCalloutIcon(painter, color, result, s, size.width)
                                    }
                                }
                            },
                    )
                    BasicTextField(
                        state = state,
                        modifier =
                            Modifier
                                .then(if (wrapLines) Modifier.fillMaxWidth() else Modifier.widthIn(min = textWidth))
                                .onPlaced { geometry.field = it }
                                .focusRequester(focusRequester)
                                .onFocusChanged { focused = it.isFocused }
                                // Vlastní vrstva: překreslení kurzoru, calloutů a náhledů text znovu nenahrává.
                                .graphicsLayer()
                                .pointerInput(Unit) {
                                    awaitEachGesture {
                                        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                                        // Klepnutí na zaškrtávátko pole nedostane: jinak by se zaostřilo
                                        // a otevřela by se klávesnice (zaškrtnutí není psaní).
                                        val task = taskAt(down.position)
                                        if (task != null) {
                                            val wasFocused = focused
                                            down.consume()
                                            val up = waitForUpOrCancellation(pass = PointerEventPass.Initial) ?: return@awaitEachGesture
                                            up.consume()
                                            if ((up.position - down.position).getDistance() > viewConfiguration.touchSlop) {
                                                return@awaitEachGesture
                                            }
                                            currentActions.onToggleTask(task.start)
                                            if (!wasFocused) {
                                                // Pojistka: kdyby se pole přesto zaostřilo, klávesnice se zavře.
                                                scope.launch {
                                                    withFrameNanos { }
                                                    if (focused) {
                                                        focusManager.clearFocus()
                                                        keyboard?.hide()
                                                    }
                                                }
                                            }
                                            return@awaitEachGesture
                                        }
                                        val before = state.selection
                                        // Píše se (fokus a otevřená klávesnice) už před klepnutím?
                                        val editing = focused && imeInsets.getBottom(this) > 0
                                        val up = waitForUpOrCancellation(pass = PointerEventPass.Initial) ?: return@awaitEachGesture
                                        if (up.uptimeMillis - down.uptimeMillis > viewConfiguration.longPressTimeoutMillis) {
                                            return@awaitEachGesture
                                        }
                                        if ((up.position - down.position).getDistance() > viewConfiguration.touchSlop) {
                                            return@awaitEachGesture
                                        }
                                        handleTap(up.position, before, editing)
                                    }
                                }.semantics {
                                    customActions =
                                        listOf(
                                            CustomAccessibilityAction(toggleLabel) {
                                                currentActions.onToggleTaskAtCursor()
                                                true
                                            },
                                            CustomAccessibilityAction(linkLabel) {
                                                currentActions.onOpenLinkAtCursor()
                                                true
                                            },
                                        )
                                },
                        inputTransformation = input,
                        textStyle = textStyle,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                        lineLimits = TextFieldLineLimits.MultiLine(),
                        onTextLayout = { getResult -> layoutGetter.value = getResult },
                        // Kurzor kreslí [CursorLayer] ve vlastní vrstvě (nespecifikovaný štětec = pole kurzor
                        // nekreslí ani nebliká); úchyty výběru zůstávají.
                        cursorBrush = SolidColor(Color.Unspecified),
                        outputTransformation = output,
                    )
                    // Náhledy (obrázky, diagramy) zůstanou široké nejvýš jako okno, i když pole ne.
                    Box(Modifier.widthIn(max = textWidth)) {
                        PreviewOverlay(plan, ::layout, heights, ratios, vaultRoot, marginPx)
                    }
                    CursorLayer(state, plan, ::layout, focusedState, palette.accent)
                }
            }
            // Místo pod textem, aby šel poslední řádek posunout výš než ke spodnímu okraji.
            Spacer(Modifier.height(with(density) { (viewport / 3).toDp() }))
        }
    }
}

/** Půl periody blikání kurzoru (jako pole Compose: 500 ms vidět, 500 ms skrytý). */
private const val CURSOR_BLINK_MS = 500L

/** Šířka kurzoru (jako pole Compose). */
private val CURSOR_THICKNESS = 2.dp

/**
 * Kurzor pole ve vlastní vrstvě. Pole Compose kreslí kurzor ve stejném uzlu jako text, takže každé
 * bliknutí znovu nahrálo celý text: všechny řádky a s nimi háčky písma systému za každý úsek textu
 * (na telefonu s HyperOS ~25 ms za snímek i u poznámky s 1 400 znaky). Tady bliknutí překreslí jen
 * tuto vrstvu. Bliká jako pole Compose: po změně textu nebo výběru je vidět, pak střídavě
 * [CURSOR_BLINK_MS] skrytý a vidět; jen když má pole fokus, okno je aktivní a výběr je prázdný.
 */
@Composable
private fun BoxScope.CursorLayer(
    state: TextFieldState,
    plan: State<RenderPlan>,
    layoutOf: () -> TextLayoutResult?,
    focused: State<Boolean>,
    color: Color,
) {
    val window = LocalWindowInfo.current
    val shown = remember { mutableStateOf(true) }
    LaunchedEffect(state) {
        snapshotFlow { Triple(state.selection, state.text.length, focused.value && window.isWindowFocused) }
            .collectLatest { (_, _, active) ->
                shown.value = true
                if (!active) return@collectLatest
                while (true) {
                    delay(CURSOR_BLINK_MS)
                    shown.value = !shown.value
                }
            }
    }
    Box(
        Modifier
            .matchParentSize()
            .graphicsLayer()
            .drawBehind {
                // Fáze blikání se čte první: skrytý kurzor nic dalšího nečte.
                if (!shown.value || !focused.value || !window.isWindowFocused) return@drawBehind
                val selection = state.selection
                if (!selection.collapsed) return@drawBehind
                val result = layoutOf() ?: return@drawBehind
                val current = plan.value
                val offset =
                    when {
                        matches(result, current) -> current.offsets.toTransformedStart(selection.start.coerceIn(0, current.textLength))
                        // Zvýraznění ještě nedoběhlo: pole ukazuje text bez vložených míst náhledů.
                        result.layoutInput.text.length == state.text.length -> selection.start
                        else -> return@drawBehind
                    }
                if (offset !in 0..result.layoutInput.text.length) return@drawBehind
                val rect = result.getCursorRect(offset)
                val width = ceil(CURSOR_THICKNESS.toPx())
                val x = (rect.left + width / 2).coerceAtMost(size.width - width / 2).coerceAtLeast(width / 2)
                drawLine(color, Offset(x, rect.top), Offset(x, rect.bottom), width)
            },
    )
}

/**
 * Ikona calloutu na řádku titulku (začíná na [headerStart] ve vykresleném textu) u pravého okraje
 * pole ([fieldWidth]). Okraj pole se kvůli ní nemění: když titulek sahá až k ní, nekreslí se.
 */
private fun DrawScope.drawCalloutIcon(painter: Painter, color: Color, layout: TextLayoutResult, headerStart: Int, fieldWidth: Float) {
    val line = layout.getLineForOffset(headerStart)
    val top = layout.getLineTop(line)
    val lineHeight = layout.getLineBottom(line) - top
    val iconSize = min(18.dp.toPx(), lineHeight * 0.85f)
    if (iconSize <= 0f) return
    val left = fieldWidth - iconSize
    if (layout.getLineRight(line) + 4.dp.toPx() > left) return
    translate(left = left, top = top + (lineHeight - iconSize) / 2f) {
        with(painter) { draw(Size(iconSize, iconSize), colorFilter = ColorFilter.tint(color)) }
    }
}

/** Náhledy nad místy vloženými do výstupu pole; jejich změřená výška se vrací do [heights]. */
@Composable
private fun PreviewOverlay(
    planState: State<RenderPlan>,
    layoutOf: () -> TextLayoutResult?,
    heights: SnapshotStateMap<String, Int>,
    ratios: SlotRatios,
    vaultRoot: String?,
    marginPx: Float,
) {
    // Stav se čte až tady: nové rozložení nebo plán složí znovu jen náhledy, ne celé pole.
    // Bez náhledů se rozložení nečte vůbec (čtení v kompozici by ho mohlo spočítat znovu).
    val plan = planState.value
    if (plan.slots.isEmpty()) return
    val layout = layoutOf()
    if (layout == null || !matches(layout, plan)) return
    val textLength = layout.layoutInput.text.length
    plan.slots.forEachIndexed { index, slot ->
        val at = plan.offsets.placeholderOffset(index)
        if (at >= textLength) return@forEachIndexed
        val line = layout.getLineForOffset(at)
        val top = layout.getLineTop(line)
        val lineHeight = layout.getLineBottom(line) - top
        key(slot.key) {
            // Upřesní poměr výšky řádku k písmu, aby místo sedělo na výšku náhledu.
            LaunchedEffect(lineHeight, slot.heightPx) {
                if (slot.heightPx > 0) ratios.adjust(slot.key, lineHeight, slot.heightPx + marginPx)
            }
            PreviewSlotContent(
                slot = slot,
                vaultRoot = vaultRoot,
                modifier =
                    Modifier
                        .offset { IntOffset(0, top.roundToInt()) }
                        .onSizeChanged { size -> if (heights[slot.key] != size.height) heights[slot.key] = size.height },
            )
        }
    }
}
