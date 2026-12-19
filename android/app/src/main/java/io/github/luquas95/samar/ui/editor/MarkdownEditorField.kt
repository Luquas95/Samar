package io.github.luquas95.samar.ui.editor

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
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

/** Rezerva výšky místa náhledu nad změřenou výškou (zaokrouhlení výšky řádku), px na dp. */
internal const val SLOT_RESERVE_DP = 4f

/** Nejširší text editoru na tabletu (čitelnost); okraje zůstanou prázdné. */
private val MAX_TEXT_WIDTH = 760.dp

/** Vodorovný okraj textu v poli. */
private val FIELD_PADDING_H = 16.dp

/** Svislý okraj textu v poli (nad prvním a pod posledním řádkem okna). */
private val FIELD_PADDING_V = 12.dp

/** Nejmenší výška pole (okno bez omezené výšky, např. v náhledu). */
private val MIN_FIELD_HEIGHT = 120.dp

/**
 * Hlavička nad polem (panel vlastností) se schová dřív, než se začne posouvat text: tah nahoru
 * nejdřív posune hlavičku ([header]), zbytek dostane pole. Tah dolů dostane nejdřív pole a
 * hlavička se vrátí, až je text na začátku (zbytek tahu jde rodiči, `verticalScroll`).
 */
private class HeaderCollapse(private val header: ScrollState) : NestedScrollConnection {
    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
        if (available.y >= 0f) return Offset.Zero
        val consumed = header.dispatchRawDelta(-available.y)
        return Offset(0f, -consumed)
    }
}

/**
 * Plocha klepnutí na zaškrtávátko [box]: do stran štědrá ([horizontalSlop]), svisle jen vlastní
 * řádek (box znaků `[x]` má výšku řádku), aby klepnutí na sousední řádek úkol nepřeplo.
 */
internal fun taskTouchArea(box: Rect, horizontalSlop: Float): Rect =
    Rect(box.left - horizontalSlop, box.top, box.right + horizontalSlop, box.bottom)

/**
 * Má klepnutí na odkaz [link] otevřít, i když v něm už kurzor je ([before])? Ano, když tam
 * kurzor zůstal po klepnutí, které odkaz otevřelo (návrat Zpět): [openedStart] je začátek toho
 * odkazu a [openedLength] délka textu tehdy. Jinak klepnutí do odkazu s kurzorem jen edituje.
 */
internal fun opensLink(link: StyleRun, before: TextRange, textLength: Int, openedStart: Int, openedLength: Int): Boolean {
    if (before.min !in link.start..link.end) return true
    return before.collapsed && openedStart == link.start && openedLength == textLength
}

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
 *
 * Pole má výšku okna a text posouvá samo ([scrollState], vnitřní posun [BasicTextField]): vrstva
 * pole je jen tak velká jako okno, takže se při každém překreslení (bliknutí kurzoru, psaní)
 * kreslí jen viditelné řádky. Dřív bylo pole vysoké jako celý text uvnitř `verticalScroll` a
 * každé bliknutí kurzoru překreslilo celý text (u 10 000 řádků sekundy na snímek).
 * [header] (panel vlastností) je nad polem a při posunu textu nahoru se schová ([HeaderCollapse]).
 * [wrapLines] = `[editor] wrap`: bez zalamování se dlouhé řádky nezalomí a text se posouvá i do
 * strany (jako desktop).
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

    // Pole má výšku okna a posouvá text samo ([scrollState]): sází se celý text, ale kreslí se
    // jen viditelné řádky. Hlavička (vlastnosti) se posouvá zvlášť ([headerScroll]).
    val headerScroll = rememberScrollState()
    val headerCollapse = remember(headerScroll) { HeaderCollapse(headerScroll) }
    var fieldHeightPx by remember { mutableIntStateOf(0) }
    var focused by remember { mutableStateOf(false) }
    val touchSlopPx = with(density) { 12.dp.toPx() }
    val cursorMarginPx = with(density) { 48.dp.toPx() }

    // Odkaz otevřený klepnutím (začátek a délka textu tehdy): klepnutí na něj po návratu Zpět
    // ho otevře znovu, i když v něm zůstal kurzor (přežije návrat, složení je nové).
    var openedLinkStart by rememberSaveable { mutableIntStateOf(-1) }
    var openedLinkLength by rememberSaveable { mutableIntStateOf(-1) }

    val focusManager = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val scope = rememberCoroutineScope()
    val currentTasksEnabled by rememberUpdatedState(tasksEnabled)

    /** Bod pole (souřadnice okna pole) → bod v rozložení celého textu (přičte posun). */
    fun contentPosition(position: Offset): Offset = Offset(position.x, position.y + scrollState.value)

    /** Zaškrtávátko úkolu pod bodem [position] pole, nebo `null`. */
    fun taskAt(position: Offset): TaskRun? {
        if (!currentTasksEnabled) return null
        val result = layout() ?: return null
        val current = plan.value
        if (!matches(result, current)) return null
        val point = contentPosition(position)
        val offset = current.offsets.toOriginal(result.getOffsetForPosition(point)).coerceIn(0, current.textLength)
        return current.tasks.firstOrNull { task ->
            abs(task.start - offset) < 64 &&
                boxOf(result, current, task.start, task.end)?.let { taskTouchArea(it, touchSlopPx) }?.contains(point) == true
        }
    }

    fun handleTap(position: Offset, before: TextRange) {
        val result = layout() ?: return
        val current = plan.value
        if (!matches(result, current)) return
        val offset = current.offsets.toOriginal(result.getOffsetForPosition(contentPosition(position))).coerceIn(0, current.textLength)
        // Odkaz a tag se otevřou prvním klepnutím; když už v nich kurzor je, klepnutí jen edituje
        // (kromě kurzoru, který v odkazu zůstal po jeho otevření, [opensLink]).
        val link = current.linkAt(offset)
        if (link != null) {
            if (opensLink(link, before, current.textLength, openedLinkStart, openedLinkLength)) {
                openedLinkStart = link.start
                openedLinkLength = current.textLength
                currentActions.onOpenLink(offset)
            }
            return
        }
        val tag = current.tagAt(offset)
        if (tag != null && before.min !in tag.start..tag.end) currentActions.onOpenTag(tag.name)
    }

    /** Posune text tak, aby pozice [offset] poznámky byla v [fraction] výšky pole. */
    suspend fun scrollToOffset(offset: Int, fraction: Float) {
        val result = layout() ?: return
        val current = plan.value
        if (!matches(result, current)) return
        val t = current.offsets.toTransformedEnd(offset.coerceIn(0, current.textLength)).coerceIn(0, result.layoutInput.text.length)
        val top = result.getLineTop(result.getLineForOffset(t))
        val target = (top - fieldHeightPx * fraction).roundToInt().coerceIn(0, scrollState.maxValue)
        // Skok dovnitř poznámky schová hlavičku, aby cíl nebyl pod ní.
        if (target > 0) headerScroll.scrollTo(headerScroll.maxValue)
        scrollState.scrollTo(target)
    }

    /** Čeká, než rozložení odpovídá aktuálnímu plánu. */
    suspend fun awaitLayout() {
        snapshotFlow { layout()?.takeIf { matches(it, plan.value) } }.filterNotNull().first()
        withFrameNanos { }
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
            val transformed = result.getOffsetForPosition(Offset(0f, scroll.toFloat()))
            currentActions.onAnchorChanged(lineStartAt(state.text.toString(), current.offsets.toOriginal(transformed)))
        }
    }

    // Kurzor zůstane vidět při psaní a po otevření klávesnice (menší okno). Pole samo drží
    // kurzor ve svém okně; tady se navíc nechá okraj a schová hlavička, pod kterou by spodek
    // pole jinak zůstal (pole má výšku okna, hlavička ho posouvá dolů).
    LaunchedEffect(state) {
        snapshotFlow { Triple(state.selection, state.text.length, fieldHeightPx) }.collectLatest {
            if (!focused || fieldHeightPx == 0) return@collectLatest
            withFrameNanos { }
            val result = layout() ?: return@collectLatest
            val current = plan.value
            if (!matches(result, current)) return@collectLatest
            val cursor = current.offsets.toTransformedEnd(state.selection.end.coerceIn(0, current.textLength))
            if (cursor > result.layoutInput.text.length) return@collectLatest
            val rect = result.getCursorRect(cursor)
            val scroll = scrollState.value
            val hidden = (headerScroll.maxValue - headerScroll.value).toFloat()
            val visibleBottom = scroll + fieldHeightPx - hidden
            val margin = min(cursorMarginPx, fieldHeightPx / 4f)
            when {
                rect.bottom + margin > visibleBottom -> {
                    var need = rect.bottom + margin - visibleBottom
                    val collapse = min(need, hidden)
                    if (collapse > 0f) {
                        headerScroll.scrollBy(collapse)
                        need -= collapse
                    }
                    if (need > 0f) scrollState.scrollTo((scroll + need).roundToInt().coerceIn(0, scrollState.maxValue))
                }
                rect.top - margin < scroll && rect.top >= 0 ->
                    scrollState.scrollTo((rect.top - margin).roundToInt().coerceIn(0, scrollState.maxValue))
            }
        }
    }

    val toggleLabel = stringResource(R.string.editor_a11y_toggle_task)
    val linkLabel = stringResource(R.string.editor_a11y_open_link)
    val textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.fg, lineHeight = TextUnit.Unspecified)
    val horizontalScroll = rememberScrollState()

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val fieldHeight =
            if (constraints.hasBoundedHeight) (maxHeight - FIELD_PADDING_V * 2).coerceAtLeast(MIN_FIELD_HEIGHT) else MIN_FIELD_HEIGHT
        Column(
            modifier =
                Modifier
                    .fillMaxSize()
                    .nestedScroll(headerCollapse)
                    .verticalScroll(headerScroll),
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
                    BasicTextField(
                        state = state,
                        modifier =
                            Modifier
                                .then(if (wrapLines) Modifier.fillMaxWidth() else Modifier.widthIn(min = textWidth))
                                .height(fieldHeight)
                                .onSizeChanged { fieldHeightPx = it.height }
                                .focusRequester(focusRequester)
                                .onFocusChanged { focused = it.isFocused }
                                .drawBehind {
                                    val result = layout() ?: return@drawBehind
                                    val current = plan.value
                                    if (current.callouts.isEmpty() || !current.decorate || !matches(result, current)) return@drawBehind
                                    val length = result.layoutInput.text.length
                                    val bar = 3.dp.toPx()
                                    val gap = 8.dp.toPx()
                                    // Rozložení je celého textu; kreslí se jen callouty v okně pole.
                                    val scroll = scrollState.value.toFloat()
                                    val windowBottom = scroll + size.height
                                    clipRect(left = -gap, top = 0f, right = size.width, bottom = size.height) {
                                        translate(top = -scroll) {
                                            for (callout in current.callouts) {
                                                val s = current.offsets.toTransformedStart(callout.start).coerceIn(0, length)
                                                val e = current.offsets.toTransformedEnd(callout.end).coerceIn(s, length)
                                                val top = result.getLineTop(result.getLineForOffset(s))
                                                if (top > windowBottom) continue
                                                val last = maxOf(s, e - 1).coerceAtMost(maxOf(0, length - 1))
                                                val bottom = result.getLineBottom(result.getLineForOffset(last))
                                                if (bottom <= top || bottom < scroll) continue
                                                val color = styles.calloutColor(callout.kind)
                                                drawRect(color = color.copy(alpha = 0.08f), topLeft = Offset(-gap, top), size = Size(size.width + gap, bottom - top))
                                                drawRect(color = color, topLeft = Offset(-gap, top), size = Size(bar, bottom - top))
                                            }
                                        }
                                    }
                                }.pointerInput(Unit) {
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
                                        val up = waitForUpOrCancellation(pass = PointerEventPass.Initial) ?: return@awaitEachGesture
                                        if (up.uptimeMillis - down.uptimeMillis > viewConfiguration.longPressTimeoutMillis) {
                                            return@awaitEachGesture
                                        }
                                        if ((up.position - down.position).getDistance() > viewConfiguration.touchSlop) {
                                            return@awaitEachGesture
                                        }
                                        handleTap(up.position, before)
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
                        cursorBrush = SolidColor(palette.accent),
                        outputTransformation = output,
                        scrollState = scrollState,
                    )
                    // Náhledy (obrázky, diagramy) nad místy v textu, posunuté spolu s textem pole
                    // a oříznuté jeho oknem; široké nejvýš jako okno, i když pole ne.
                    Box(Modifier.widthIn(max = textWidth).height(fieldHeight).clipToBounds()) {
                        PreviewOverlay(plan, ::layout, { scrollState.value }, heights, ratios, vaultRoot, marginPx)
                    }
                }
            }
        }
    }
}

/** Náhledy nad místy vloženými do výstupu pole; jejich změřená výška se vrací do [heights]. */
@Composable
private fun PreviewOverlay(
    planState: State<RenderPlan>,
    layoutOf: () -> TextLayoutResult?,
    scroll: () -> Int,
    heights: SnapshotStateMap<String, Int>,
    ratios: SlotRatios,
    vaultRoot: String?,
    marginPx: Float,
) {
    // Stav se čte až tady: nové rozložení nebo plán složí znovu jen náhledy, ne celé pole.
    val plan = planState.value
    val layout = layoutOf()
    if (layout == null || plan.slots.isEmpty() || !matches(layout, plan)) return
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
                        .offset { IntOffset(0, top.roundToInt() - scroll()) }
                        .onSizeChanged { size -> if (heights[slot.key] != size.height) heights[slot.key] = size.height },
            )
        }
    }
}
