package io.github.luquas95.samar.ui.editor

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.SystemClock
import android.text.Editable
import android.text.InputType
import android.text.Layout
import android.text.Selection
import android.text.Spannable
import android.text.method.ArrowKeyMovementMethod
import android.text.method.Touch
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.TextView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.render.ZoomDialog
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.SamarPalette
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.suspendCancellableCoroutine

/** Reakce pole na klepnutí a pohyb (implementuje ViewModel editoru). */
internal class EditorFieldActions(
    val onJumpConsumed: () -> Unit,
    val onAnchorChanged: (offset: Int) -> Unit,
    /** Přepnout úkol na řádku (začátek řádku v textu, text řádku). */
    val onToggleTaskLine: (lineStart: Int, line: String) -> Unit,
    /** Otevřít odkaz na řádku (text řádku, pozice v řádku). */
    val onOpenLinkInLine: (line: String, offset: Int) -> Unit,
    /** Holá adresa: do prohlížeče. */
    val onOpenUrl: (url: String) -> Unit,
    val onOpenTag: (name: String) -> Unit,
    val onToggleTaskAtCursor: () -> Unit,
    val onOpenLinkAtCursor: () -> Unit,
    /** Pole získalo nebo ztratilo fokus (doplňování jen s fokusem). */
    val onFocusChanged: (focused: Boolean) -> Unit = {},
)

/** Nejširší text na tabletu (čitelnost); okraje zůstanou prázdné. */
private val MAX_TEXT_WIDTH = 760.dp

/** Prodleva, po které se zapamatuje horní řádek okna (pro obnovení posunu). */
private const val ANCHOR_DELAY_MS = 300L

/** Značka v logcatu: každá sazba celého textu pole (má být jedna na otevření). */
private const val LOG_TAG = "SamarEditor"

/**
 * `EditText` editoru.
 * - Kontrola pravopisu systému je vypnutá ([isSuggestionsEnabled]): u stovek kB textu by přidala
 *   tisíce rozpětí; návrhy klávesnice zůstávají.
 * - Po textu kreslí náhledy ([FieldDecorator.drawPreviews]).
 * - Každá nová sazba celého textu (nové rozložení při měření) se zapíše do logcatu ([LOG_TAG]).
 * - Sledovače rozložení a pole dostanou po každém novém rozložení prostředníka [ShiftFilter]
 *   (posun rozpětí s textem nepřesází ani nepřekreslí text za úpravou).
 * - Pro přístupnost je to editovatelný text s nápovědou (ne popisem, ten by čtečka četla místo
 *   textu) a je vidět i nástrojům automatizace ([showHolderToAutomation]).
 */
@SuppressLint("AppCompatCustomView")
internal class NoteEditText(context: Context) : EditText(context) {
    var decorator: FieldDecorator? = null

    /** Rozložení, jehož sledovač už má prostředníka [ShiftFilter]. */
    private var filteredLayout: Layout? = null

    /** Odložené zapamatování horního řádku (při zániku pole se zruší). */
    var anchorSaver: Runnable? = null

    /** Nápověda pro čtečku obrazovky (pole ji nekreslí). */
    var accessibilityHint: CharSequence? = null

    override fun isSuggestionsEnabled(): Boolean = false

    override fun onDraw(canvas: Canvas) {
        filterShifts()
        super.onDraw(canvas)
        decorator?.drawPreviews(canvas)
    }

    /** Nové rozložení (nebo nově připojený text): sledovače změn znovu přes [ShiftFilter]. */
    fun filterShifts() {
        val current = layout ?: return
        if (current === filteredLayout) return
        val spannable = text ?: return
        ShiftFilter.install(spannable)
        filteredLayout = current
    }

    /** Po připojení textu (`setText`) se sledovač pole vloží znovu. */
    fun forgetFilter() {
        filteredLayout = null
    }

    private val panSlop = ViewConfiguration.get(context).scaledTouchSlop
    private var panDownX = 0f
    private var panDownY = 0f
    private var panLastX = 0f

    /** Vodorovný tah prstem bez zalamování právě posouvá text do strany (viz [onTouchEvent]). */
    private var panning = false

    /**
     * Bez zalamování posouvá vodorovný tah text do strany. `EditText` by ho jinak vzal jako tažení
     * kurzoru (Android 11+ táhne kurzor vodorovným tahem odkudkoli) a text by se do strany posunul
     * jen šikmým tahem. Tah po dlouhém stisku (výběr) zůstává poli.
     */
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!noWrap) return super.onTouchEvent(event)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                panning = false
                panDownX = event.x
                panDownY = event.y
                panLastX = event.x
            }
            MotionEvent.ACTION_MOVE -> if (!panning) {
                val dx = abs(event.x - panDownX)
                val quick = event.eventTime - event.downTime < ViewConfiguration.getLongPressTimeout()
                if (quick && dx > panSlop && dx > abs(event.y - panDownY)) {
                    panning = true
                    // Pole dostane tah jako zrušený (žádné tažení kurzoru ani dlouhý stisk).
                    val cancel = MotionEvent.obtain(event)
                    cancel.action = MotionEvent.ACTION_CANCEL
                    super.onTouchEvent(cancel)
                    cancel.recycle()
                    parent?.requestDisallowInterceptTouchEvent(true)
                }
            }
        }
        if (!panning) return super.onTouchEvent(event)
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE -> {
                // Touch.scrollTo omezí posun na šířku viditelných řádků.
                layout?.let { Touch.scrollTo(this, it, (scrollX + panLastX - event.x).roundToInt(), scrollY) }
                panLastX = event.x
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> panning = false
        }
        return true
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        accessibilityHint?.let { info.hintText = it }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        // Obal pole (Compose) dostane delegáta přístupnosti při připojení; až po něm se obalí.
        post { showHolderToAutomation(this) }
    }

    /** Bez zalamování řádků (vodorovný posun), viz [onMeasure]. */
    var noWrap = false

    /** Šířka z posledního měření, které došlo až do `TextView` (0 = žádné). */
    private var measuredWidthSpec = 0

    /**
     * Bez zalamování (`setHorizontallyScrolling`) má editovatelné rozložení zkrácenou šířku rovnou
     * své (velmi velké) šířce, `TextView` ji ale při měření porovnává se šířkou pole, takže každé
     * měření (nový řádek, vkládání po částech, klávesnice) sází celý text znovu (u 500 kB přes
     * sekundu). Rozložení na výšce pole nezávisí: při stejné šířce a pevných rozměrech se jen
     * převezmou rozměry. Jiná šířka nebo nové rozložení (písmo, téma) jdou přes `TextView`.
     */
    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val current = layout
        val exact =
            View.MeasureSpec.getMode(widthMeasureSpec) == View.MeasureSpec.EXACTLY &&
                View.MeasureSpec.getMode(heightMeasureSpec) == View.MeasureSpec.EXACTLY
        if (noWrap && exact && current != null && widthMeasureSpec == measuredWidthSpec && current.width > View.MeasureSpec.getSize(widthMeasureSpec)) {
            setMeasuredDimension(View.MeasureSpec.getSize(widthMeasureSpec), View.MeasureSpec.getSize(heightMeasureSpec))
            return
        }
        measuredWidthSpec = widthMeasureSpec
        val before = layout
        val start = SystemClock.uptimeMillis()
        super.onMeasure(widthMeasureSpec, heightMeasureSpec)
        if (layout !== before && text.length > 1_000) {
            Log.i(LOG_TAG, "sazba při měření ${SystemClock.uptimeMillis() - start} ms, ${text.length} znaků, šířka ${View.MeasureSpec.getSize(widthMeasureSpec)}")
        }
    }
}

/**
 * Compose označí obal pohledu (`AndroidView`) za neviditelný pro přístupnost, aby na něj čtečka
 * obrazovky nedala fokus místo na pole. Nástroje automatizace (`uiautomator`) ale neviditelný uzel
 * přeskočí i s polem. Bez průzkumu dotykem (TalkBack) je proto obal viditelný; s ním zůstane, jak
 * ho Compose nastavil. Obal pozná podle delegáta (jen jednou).
 */
private fun showHolderToAutomation(view: View) {
    val holder = view.parent as? View ?: return
    val original = ViewCompat.getAccessibilityDelegate(holder) ?: return
    if (original is AutomationVisibleHolder) return
    ViewCompat.setAccessibilityDelegate(holder, AutomationVisibleHolder(original))
}

private class AutomationVisibleHolder(private val original: AccessibilityDelegateCompat) : AccessibilityDelegateCompat() {
    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
        original.onInitializeAccessibilityNodeInfo(host, info)
        val manager = host.context.getSystemService(AccessibilityManager::class.java)
        if (manager?.isTouchExplorationEnabled != true) info.isVisibleToUser = true
    }
}

/**
 * Pohyb kurzoru jako v běžném `EditText`, jen posun prstem kurzor nepřesune (platforma ho po
 * posunu přesouvá na viditelný řádek, `moveCursorToVisibleOffset`).
 */
private class KeepCursorMovement : ArrowKeyMovementMethod() {
    override fun onTouchEvent(widget: TextView, buffer: Spannable, event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_UP && widget.isFocused) {
            val startX = Touch.getInitialScrollX(widget, buffer)
            val startY = Touch.getInitialScrollY(widget, buffer)
            val scrolled = (startY >= 0 && startY != widget.scrollY) || (startX >= 0 && startX != widget.scrollX)
            if (scrolled) return Touch.onTouchEvent(widget, buffer, event)
        }
        return super.onTouchEvent(widget, buffer, event)
    }
}

/** Vzhled pole, podle kterého se pozná, jestli je ho třeba nastavit znovu. */
private data class FieldLook(val palette: SamarPalette, val style: TextStyle, val wrapLines: Boolean)

/**
 * Pole editoru (ADR 0055): platformní `EditText` nad `Editable` z [source]. `DynamicLayout`
 * přesazuje jen změněný odstavec a kreslí jen viditelné řádky; zvýraznění z jádra ([decor])
 * a výskyty hledání ([find]) dává do textu jen pro viditelné řádky s rezervou [FieldDecorator],
 * který kreslí i callouty, bloky kódu a náhledy. Klepnutí na odkaz, adresu, tag a zaškrtávátko
 * se pozná z řádku pod prstem ([lineTapTarget], [taskBoxIn]); odkaz se otevře, když se nepíše
 * (nebo kurzor v odkazu není). [header] (panel vlastností) je nad prvním řádkem a posouvá se
 * s textem; místo pro něj rezervuje [HeaderSpan].
 *
 * Text se do pole vloží jednou: krátký hned, dlouhý ([FILL_AT_ONCE_CHARS]) po částech po prvním
 * rozvržení prázdného pole v konečné šířce ([PlatformTextSource.fillStep], „Načítá se“ ukazuje
 * průběh). Stejně se plní každé nové pole nad textem, který už ve ViewModelu je (návrat z jiné
 * obrazovky, otočení), bez ztráty neuložených změn, historie, kurzoru i posunu. [hidden] = režim
 * čtení: pole zůstane (skryté), aby se po návratu nesázelo znovu.
 */
@Composable
internal fun EditorField(
    source: PlatformTextSource,
    decor: () -> DecorState?,
    find: () -> FindDecor,
    jumpTo: Int?,
    restoreAnchor: Int?,
    wrapLines: Boolean,
    vaultRoot: String?,
    actions: EditorFieldActions,
    modifier: Modifier = Modifier,
    tasksEnabled: Boolean = true,
    diagrams: Boolean = true,
    formulas: Boolean = true,
    hidden: Boolean = false,
    focusOnStart: Boolean = false,
    header: @Composable () -> Unit = {},
) {
    val palette = LocalSamarPalette.current
    val density = LocalDensity.current
    val style = MaterialTheme.typography.bodyLarge
    val description = stringResource(R.string.editor_text_a11y)
    val toggleLabel = stringResource(R.string.editor_a11y_toggle_task)
    val linkLabel = stringResource(R.string.editor_a11y_open_link)
    val zoomDescription = stringResource(R.string.editor_preview_description, "")
    val currentActions by rememberUpdatedState(actions)
    val currentTasksEnabled by rememberUpdatedState(tasksEnabled)
    val scope = rememberCoroutineScope()
    var editor by remember(source) { mutableStateOf<NoteEditText?>(null) }
    var attached by remember(source) { mutableStateOf(false) }
    var headerOffset by remember { mutableIntStateOf(0) }
    var headerHeight by remember { mutableIntStateOf(0) }
    var zoom by remember { mutableStateOf<PreviewHit?>(null) }
    val calloutPainters = CalloutIcon.entries.associateWith { rememberVectorPainter(calloutIconVector(it)) }
    val icons = remember(density) { CalloutIcons(calloutPainters, density) }
    val decoPalette = remember(palette) { DecoPalette.of(palette) }
    val fontSize = if (style.fontSize.isSp) style.fontSize.value else 16f
    val env =
        PreviewEnv(
            dark = palette.isDark,
            density = density.density,
            fontScale = density.fontScale,
            fontSizeSp = fontSize,
            fg = palette.fg.toArgb(),
            error = palette.error.toArgb(),
            muted = palette.muted.toArgb(),
            vaultRoot = vaultRoot,
        )

    // Text do pole: krátký už ve `factory`, dlouhý po prvním rozvržení prázdného pole po částech.
    LaunchedEffect(editor) {
        val view = editor ?: return@LaunchedEffect
        if (view.text !== source.editable) {
            while (!view.isLaidOut || view.width == 0) withFrameNanos { }
            // Snímek s hláškou „Načítá se“ se vykreslí dřív, než sazba zabere hlavní vlákno.
            withFrameNanos { }
            awaitPosted(view) { attachText(view, source) }
        }
        // Každé (i opakované, po změně souboru zvenku) načtení dlouhého textu se vkládá po částech.
        snapshotFlow { source.filling }.collect { filling ->
            if (filling) {
                attached = false
                // Do vložení celého textu pole vstup nepřijímá: bez fokusu a s ním bez klávesnice.
                setAcceptsInput(view, false)
                fillInChunks(source)
            }
            setAcceptsInput(view, true)
            attached = true
            view.decorator?.onAttached()
        }
    }
    // Zvýraznění, hledání a kurzor (náhledy na řádku kurzoru se skryjí) do pole.
    LaunchedEffect(editor) {
        val decorator = editor?.decorator ?: return@LaunchedEffect
        snapshotFlow { decor() }.collect { decorator.setDecor(it) }
    }
    LaunchedEffect(editor) {
        val decorator = editor?.decorator ?: return@LaunchedEffect
        snapshotFlow { find() }.collect { decorator.setFind(it) }
    }
    LaunchedEffect(editor) {
        val decorator = editor?.decorator ?: return@LaunchedEffect
        snapshotFlow { source.selection }.collect { decorator.onSelection() }
    }
    LaunchedEffect(editor, headerHeight) { editor?.let { setHeader(it, headerHeight) } }
    // Pole je vidět až s celým textem (do té doby „Načítá se“) a ne ve čtení.
    LaunchedEffect(hidden, attached, editor) {
        editor?.visibility = if (hidden || !attached) View.INVISIBLE else View.VISIBLE
    }
    // Skok na pozici (hledání, osnova, odkaz na nadpis): řádek do třetiny okna.
    LaunchedEffect(jumpTo, attached) {
        val target = jumpTo ?: return@LaunchedEffect
        val view = editor ?: return@LaunchedEffect
        if (!attached) return@LaunchedEffect
        awaitSettled(view)
        scrollToOffset(view, target, 0.3f)
        currentActions.onJumpConsumed()
    }
    // Obnovení posunu po otočení nebo po návratu k poznámce.
    LaunchedEffect(attached) {
        val view = editor ?: return@LaunchedEffect
        if (!attached || restoreAnchor == null || jumpTo != null) return@LaunchedEffect
        awaitSettled(view)
        scrollToOffset(view, restoreAnchor, 0f)
    }
    // Nová prázdná poznámka: rovnou psát.
    LaunchedEffect(attached) {
        val view = editor ?: return@LaunchedEffect
        if (!attached || !focusOnStart || hidden || source.length > 0) return@LaunchedEffect
        awaitSettled(view)
        if (view.requestFocus()) view.context.getSystemService(InputMethodManager::class.java)?.showSoftInput(view, 0)
    }
    // Čtení: pole se skryje (klávesnice pryč), pozice se zapamatuje hned.
    LaunchedEffect(hidden, editor) {
        val view = editor ?: return@LaunchedEffect
        if (hidden && attached) {
            rememberTopLine(view, source.editable) { offset -> currentActions.onAnchorChanged(offset) }
            if (view.hasFocus()) dropKeyboard(view)
        }
    }
    DisposableEffect(source) { onDispose { currentActions.onFocusChanged(false) } }

    // Ořez: panel vlastností odjetý nahoru nesmí kreslit přes lištu nad polem.
    Box(modifier = modifier.fillMaxSize().clipToBounds(), contentAlignment = Alignment.TopCenter) {
        key(source) {
            AndroidView(
                factory = { context ->
                    NoteEditText(context).also { view ->
                        val faces = FieldFaces(context)
                        val decorator = FieldDecorator(view, source, faces, LineLook(context.resources.displayMetrics.density), scope)
                        view.decorator = decorator
                        setUp(
                            view = view,
                            source = source,
                            faces = faces,
                            onAnchor = { offset -> currentActions.onAnchorChanged(offset) },
                            onScroll = { y ->
                                decorator.onScroll()
                                val clamped = min(y, headerHeight + 1)
                                if (clamped != headerOffset) headerOffset = clamped
                            },
                            onTap = { field, x, y -> handleTap(field, source, decorator, x, y, currentTasksEnabled, currentActions) { zoom = it } },
                            onFocus = { focused -> currentActions.onFocusChanged(focused) },
                        )
                        ViewCompat.addAccessibilityAction(view, toggleLabel) { _, _ ->
                            currentActions.onToggleTaskAtCursor()
                            true
                        }
                        ViewCompat.addAccessibilityAction(view, linkLabel) { _, _ ->
                            currentActions.onOpenLinkAtCursor()
                            true
                        }
                        applyLook(view, FieldLook(palette, style, wrapLines))
                        decorator.palette = decoPalette
                        decorator.icons = icons
                        decorator.env = env
                        view.accessibilityHint = description
                        // Krátký text hned: sází se jednou při prvním měření v konečné šířce.
                        if (!source.filling && source.length <= FILL_AT_ONCE_CHARS) {
                            attachText(view, source)
                            attached = true
                        }
                        editor = view
                    }
                },
                modifier = Modifier.widthIn(max = MAX_TEXT_WIDTH).fillMaxSize(),
                update = { view ->
                    // Jen při skutečné změně: každé nastavení písma po vložení textu = nová sazba.
                    val look = FieldLook(palette, style, wrapLines)
                    if (view.tag != look) applyLook(view, look)
                    view.accessibilityHint = description
                    view.decorator?.let { decorator ->
                        decorator.palette = decoPalette
                        decorator.icons = icons
                        decorator.env = env
                        decorator.diagrams = diagrams
                        decorator.formulas = formulas
                    }
                },
                onRelease = { view ->
                    view.setOnScrollChangeListener(null)
                    // Jen vlastní zprávy pole (handler patří celému oknu, nejen poli).
                    view.anchorSaver?.let(view::removeCallbacks)
                    view.decorator?.release()
                    view.decorator = null
                    // Pohled zaniká, text (a ViewModel) žije dál: sledovače a rozpětí pohledu z textu pryč.
                    source.detachViews()
                },
            )
        }
        // Panel vlastností nad prvním řádkem, posouvá se s textem (místo pro něj drží [HeaderSpan]).
        if (attached && !hidden) {
            Box(
                Modifier
                    .widthIn(max = MAX_TEXT_WIDTH)
                    .fillMaxWidth()
                    .offset { IntOffset(0, -headerOffset) }
                    .onSizeChanged { if (headerHeight != it.height) headerHeight = it.height }
                    .background(palette.bg)
                    // Klepnutí do panelu (i mimo jeho prvky) nepropadne do textu pod ním.
                    .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { if (!it.isConsumed) it.consume() } } },
            ) {
                header()
            }
        }
        if (!attached && !hidden) {
            val percent = (source.fillProgress * 100).toInt().coerceIn(0, 100)
            Text(
                text = stringResource(R.string.editor_loading) + if (percent > 0) " $percent %" else "",
                color = palette.muted,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.align(Alignment.Center).padding(16.dp),
            )
        }
    }
    zoom?.let { hit ->
        val label =
            when (val item = hit.item) {
                is PreviewItem.Diagram -> item.source.lineSequence().firstOrNull().orEmpty()
                is PreviewItem.Formula -> item.latex
                is PreviewItem.Picture -> item.path
            }
        ZoomDialog(bitmap = hit.bitmap.asImageBitmap(), description = zoomDescription + label, onDismiss = { zoom = null })
    }
}

/** Místo pro panel vlastností nad prvním řádkem a kurzor, který přes něj nesahá. */
private fun setHeader(view: NoteEditText, height: Int) {
    view.decorator?.setHeaderHeight(height)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) (view.textCursorDrawable as? FieldCursorDrawable)?.skipAbove = height
}

/** Jednorázové nastavení prázdného pole (vše, co ovlivňuje sazbu, před vložením textu). */
// WrongConstant: lint chce LineBreaker (API 29), Layout má od API 23 tutéž hodnotu.
@SuppressLint("ClickableViewAccessibility", "WrongConstant")
private fun setUp(
    view: NoteEditText,
    source: PlatformTextSource,
    faces: FieldFaces,
    onAnchor: (Int) -> Unit,
    onScroll: (y: Int) -> Unit,
    onTap: (field: TextView, x: Float, y: Float) -> Boolean,
    onFocus: (Boolean) -> Unit,
) {
    val density = view.resources.displayMetrics.density
    // Rozměr rodiče: měří se vždy přesně (EXACTLY), text se při vložení sází hned v této šířce.
    view.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    // Víceřádkový text, velké písmeno na začátku věty, automatické opravy podle klávesnice.
    view.inputType =
        InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or
        InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
    view.movementMethod = KeepCursorMovement()
    // Celoobrazovková klávesnice na šířku by si stahovala celý text.
    view.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
    view.gravity = Gravity.TOP or Gravity.START
    view.background = null
    view.includeFontPadding = false
    // Rychlejší sazba: jednoduché lámání řádků bez dělení slov (jako výchozí u EditText).
    view.breakStrategy = Layout.BREAK_STRATEGY_SIMPLE
    view.hyphenationFrequency = Layout.HYPHENATION_FREQUENCY_NONE
    view.setPadding((16 * density).roundToInt(), (12 * density).roundToInt(), (16 * density).roundToInt(), (12 * density).roundToInt())
    view.isVerticalScrollBarEnabled = true
    // Posuvník u pravého okraje pole, ne uvnitř odsazení přes konec řádků. Pole vytvořené v kódu
    // (bez `android:scrollbars` ve stylu) má posuvník bez mizení, který se proto nikdy neukáže:
    // mizení se zapíná výslovně (ukáže se při posunu, pak zmizí).
    view.scrollBarStyle = View.SCROLLBARS_OUTSIDE_OVERLAY
    view.isScrollbarFadingEnabled = true
    // Text drží ViewModel: stav pohledu by do balíčku uložil stovky kB (TransactionTooLarge).
    view.isSaveEnabled = false
    view.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
    // Zachytávání obsahu systému (Android 11+) by si při každé změně bralo celý text.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        view.importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
    }
    view.typeface = faces.regular
    // Pole používá přímo Editable ViewModelu (žádná kopie textu, přežije otočení).
    val shared = source.editable
    view.setEditableFactory(
        object : Editable.Factory() {
            override fun newEditable(source: CharSequence): Editable = if (source === shared) shared else super.newEditable(source)
        },
    )

    // Horní řádek okna se pamatuje s prodlevou (obnovení posunu po otočení a návratu).
    // Během vkládání po částech se nepamatuje: horní řádek ještě není ten obnovený.
    val saveAnchor = Runnable { if (!source.filling) rememberTopLine(view, shared, onAnchor) }
    view.anchorSaver = saveAnchor
    view.setOnScrollChangeListener { v, _, scrollY, _, _ ->
        v.removeCallbacks(saveAnchor)
        v.postDelayed(saveAnchor, ANCHOR_DELAY_MS)
        onScroll(scrollY)
    }
    // Pole ztratilo fokus a klávesnice patří pořád jemu (odchod z obrazovky): klávesnice se zavře.
    // Jinak by zůstala otevřená i po návratu, napojená na zaniklé pole. Přechod fokusu na jiné
    // textové pole (hledání) klávesnici nechá: ta už patří jemu.
    view.setOnFocusChangeListener { v, focused ->
        onFocus(focused)
        if (focused) return@setOnFocusChangeListener
        val ime = v.context.getSystemService(InputMethodManager::class.java) ?: return@setOnFocusChangeListener
        if (ime.isActive(v)) v.windowToken?.let { token -> ime.hideSoftInputFromWindow(token, 0) }
    }
    // Klávesnice zmenší okno: kurzor zůstane vidět.
    view.addOnLayoutChangeListener { v, _, top, _, bottom, _, oldTop, _, oldBottom ->
        if (bottom - top < oldBottom - oldTop && v.hasFocus()) {
            v.post { (v as? TextView)?.let { it.bringPointIntoView(it.selectionEnd.coerceAtLeast(0)) } }
        }
    }
    // Pojistka prvního klepnutí: když pole fokus nedostalo nebo se klávesnice neotevřela, zaostří
    // ho, dá kurzor na místo klepnutí a klávesnici otevře. Událost se nespotřebuje.
    val tapSlop = ViewConfiguration.get(view.context).scaledTouchSlop
    var downX = 0f
    var downY = 0f
    view.setOnTouchListener { v, event ->
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.x
                downY = event.y
            }
            MotionEvent.ACTION_UP -> {
                val x = event.x
                val y = event.y
                // Posun prstem není klepnutí.
                val tap = abs(x - downX) < tapSlop && abs(y - downY) < tapSlop
                val quick = event.eventTime - event.downTime < ViewConfiguration.getLongPressTimeout()
                // Cíl klepnutí podle místa dotyku (při zvednutí prst může o kus ujet).
                if (tap && quick && v.isShown && v is TextView && onTap(v, downX, downY)) {
                    // Klepnutí obsloužil odkaz, zaškrtávátko nebo náhled: pole ho dostane jako
                    // zrušené (bez fokusu, klávesnice a přesunu kurzoru).
                    val cancel = MotionEvent.obtain(event)
                    cancel.action = MotionEvent.ACTION_CANCEL
                    v.onTouchEvent(cancel)
                    cancel.recycle()
                    return@setOnTouchListener true
                }
                // Klepnutí, které pole zaostří: kurzor na místo klepnutí ještě před zaostřením
                // (klávesnice si po připojení srovná kurzor podle `EditorInfo`, HyperOS).
                if (tap && quick && v.isShown && !v.hasFocus() && v.isFocusableInTouchMode && v is TextView) {
                    if (v.layout != null && v.text === shared) {
                        val offset = v.getOffsetForPosition(x, y)
                        if (offset >= 0) Selection.setSelection(shared, offset.coerceIn(0, shared.length))
                    }
                }
                if (tap && v.isShown) {
                    v.post {
                        val field = v as? TextView ?: return@post
                        if (field.layout == null || field.text !== shared) return@post
                        if (!field.hasFocus()) {
                            if (!field.requestFocus()) return@post
                            val offset = field.getOffsetForPosition(x, y)
                            if (offset >= 0) Selection.setSelection(shared, offset.coerceIn(0, shared.length))
                        }
                        val ime = field.context.getSystemService(InputMethodManager::class.java) ?: return@post
                        if (!ime.isActive(field)) ime.showSoftInput(field, 0)
                    }
                }
            }
        }
        false
    }
}

/**
 * Vkládá zbytek načteného textu do pole po částech: v každém snímku nejvýš [FILL_BUDGET_MS] ms,
 * velikost části podle naměřené rychlosti ([nextFillChunk]).
 */
private suspend fun fillInChunks(source: PlatformTextSource) {
    val started = SystemClock.uptimeMillis()
    var chunk = FILL_FIRST_CHUNK
    var parts = 0
    var longest = 0L
    var done = false
    while (!done) {
        withFrameNanos { }
        val frameStart = System.nanoTime()
        do {
            val before = source.filledLength
            val partStart = System.nanoTime()
            done = source.fillStep(chunk)
            val took = System.nanoTime() - partStart
            parts++
            longest = max(longest, took / 1_000_000)
            chunk = nextFillChunk(chunk, source.filledLength - before, took)
        } while (!done && System.nanoTime() - frameStart < FILL_BUDGET_MS * 1_000_000)
    }
    Log.i(
        LOG_TAG,
        "text vložen po částech (${source.filledLength} znaků, $parts částí) za ${SystemClock.uptimeMillis() - started} ms, nejdelší část $longest ms",
    )
}

/** Zavře klávesnici okna a vezme poli fokus: stav klávesnice a fokusu je vždy v souladu. */
private fun dropKeyboard(view: View) {
    view.windowToken?.let { token -> view.context.getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(token, 0) }
    view.clearFocus()
}

/** Přijímá pole vstup (fokus, klávesnici)? Během vkládání po částech ne. */
private fun setAcceptsInput(view: View, accepts: Boolean) {
    if (!accepts && view.hasFocus()) dropKeyboard(view)
    view.isFocusable = accepts
    view.isFocusableInTouchMode = accepts
}

/** Je otevřená klávesnice (pole má fokus a uživatel píše)? */
private fun imeShown(view: View): Boolean = ViewCompat.getRootWindowInsets(view)?.isVisible(WindowInsetsCompat.Type.ime()) == true

/**
 * Klepnutí na bod [x], [y] pole (souřadnice pohledu): náhled zvětší, zaškrtávátko úkolu přepne,
 * odkaz, adresu nebo tag otevře. Vrátí `true`, když klepnutí obsloužilo (pole ho pak nedostane).
 * Zaškrtávátko vždy (svisle přesně jeho řádek, do stran s rezervou 12 dp), odkaz a adresa, když
 * se nepíše nebo kurzor v nich není ([opensLink]), tag, když v něm kurzor není ([opensTag]).
 * V kódu (podle zvýraznění) se nic neotevírá.
 */
private fun handleTap(
    field: TextView,
    source: PlatformTextSource,
    decorator: FieldDecorator,
    x: Float,
    y: Float,
    tasksEnabled: Boolean,
    actions: EditorFieldActions,
    onZoom: (PreviewHit) -> Unit,
): Boolean {
    val text = source.editable
    val layout = field.layout ?: return false
    if (field.text !== text || source.filling) return false
    decorator.previewAt(x, y)?.let { hit ->
        if (field.hasFocus()) dropKeyboard(field)
        onZoom(hit)
        return true
    }
    // Místo náhledu pod řádkem není text: klepnutí kurzor nepřesune.
    if (decorator.inPreviewArea(y)) return true
    val lx = x - field.totalPaddingLeft + field.scrollX
    val ly = y - field.totalPaddingTop + field.scrollY
    if (ly < 0 || ly > layout.height) return false
    val visualLine = layout.getLineForVertical(ly.toInt())
    val offset = layout.getOffsetForHorizontal(visualLine, lx).coerceIn(0, text.length)
    val lineStart = lineStartAt(text, offset)
    val lineEnd = lineEndAt(text, offset)
    // Obří řádek (statisíce znaků bez konce řádku) se při klepnutí nekopíruje.
    if (lineEnd - lineStart > MAX_TAP_LINE_CHARS) return false
    val line = text.subSequence(lineStart, lineEnd).toString()
    if (tasksEnabled) {
        taskBoxIn(line)?.let { box ->
            val start = lineStart + box.start
            val end = lineStart + box.end
            val boxLine = layout.getLineForOffset(start)
            // Svisle přesně řádek zaškrtávátka (bez rezervy).
            if (!decorator.inCode(start) && boxLine == visualLine && ly >= layout.getLineTop(boxLine) && ly < layout.getLineBottom(boxLine)) {
                val slop = TASK_TAP_SLOP_DP * field.resources.displayMetrics.density
                if (hitsTaskBox(lx, layout.getPrimaryHorizontal(start), layout.getPrimaryHorizontal(end), slop)) {
                    actions.onToggleTaskLine(lineStart, line)
                    return true
                }
            }
        }
    }
    // Klepnutí za koncem řádku na nic neukazuje.
    if (lx > layout.getLineRight(visualLine) || lx < layout.getLineLeft(visualLine)) return false
    // Znak pod prstem: getOffsetForHorizontal vrací nejbližší hranici znaků.
    var index = offset
    if (index > layout.getLineStart(visualLine) && lx < layout.getPrimaryHorizontal(index)) index--
    if (decorator.inCode(index)) return false
    val target = lineTapTarget(line, index - lineStart) ?: return false
    val editing = field.hasFocus() && imeShown(field)
    val cursor = source.selection.min - lineStart
    when (target) {
        is LineTap.Link -> {
            if (!opensLink(target.start, target.end, cursor, editing)) return false
            if (field.hasFocus()) dropKeyboard(field)
            actions.onOpenLinkInLine(line, index - lineStart)
        }
        is LineTap.Url -> {
            if (!opensLink(target.start, target.end, cursor, editing)) return false
            if (field.hasFocus()) dropKeyboard(field)
            actions.onOpenUrl(target.url)
        }
        is LineTap.Tag -> {
            if (!opensTag(target.start, target.end, cursor)) return false
            if (field.hasFocus()) dropKeyboard(field)
            actions.onOpenTag(target.name)
        }
        is LineTap.Task -> return false
    }
    return true
}

/** Nejdelší řádek, na kterém se při klepnutí hledá odkaz (kopie řádku). */
private const val MAX_TAP_LINE_CHARS = 20_000

/** Rezerva klepnutí na zaškrtávátko do stran (dp). */
private const val TASK_TAP_SLOP_DP = 12f

/**
 * Připojí sdílený text k poli a vrátí výběr, který `setText` posune na začátek. Dlouhý text, který
 * už v něm je (nové pole po návratu z jiné obrazovky nebo po otočení), se nejdřív vyjme a vloží
 * znovu po částech ([PlatformTextSource.prepareRefill]), takže `setText` sází prázdný text.
 */
private fun attachText(view: EditText, source: PlatformTextSource) {
    source.prepareRefill()
    val selection = source.selection
    val start = SystemClock.uptimeMillis()
    view.setText(source.editable, TextView.BufferType.EDITABLE)
    (view as? NoteEditText)?.forgetFilter()
    source.select(selection)
    // Během vkládání po částech bez kurzoru: jinak by ho pole posouvalo s koncem textu.
    if (source.filling) Selection.removeSelection(source.editable)
    Log.i(LOG_TAG, "pole připojeno (${source.editable.length} znaků už v poli) za ${SystemClock.uptimeMillis() - start} ms")
}

/** Zapamatuje začátek horního viditelného řádku. */
private fun rememberTopLine(view: TextView, text: CharSequence, onAnchor: (Int) -> Unit) {
    val layout = view.layout ?: return
    if (text.isEmpty() || view.text !== text) return
    val line = layout.getLineForVertical((view.scrollY - view.totalPaddingTop).coerceAtLeast(0))
    onAnchor(lineStartAt(text, layout.getLineStart(line)))
}

/** Barvy a písmo podle tématu (AMOLED: černé pozadí, zelený kurzor a výběr) a zalamování. */
private fun applyLook(view: EditText, look: FieldLook) {
    val palette = look.palette
    val style = look.style
    view.tag = look
    view.setTextColor(palette.fg.toArgb())
    view.highlightColor = palette.selection.toArgb()
    if (style.fontSize.isSp) view.setTextSize(TypedValue.COMPLEX_UNIT_SP, style.fontSize.value)
    if (style.letterSpacing.isSp && style.fontSize.isSp && style.fontSize.value > 0f) {
        view.letterSpacing = style.letterSpacing.value / style.fontSize.value
    }
    (view as? NoteEditText)?.noWrap = !look.wrapLines
    view.setHorizontallyScrolling(!look.wrapLines)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val accent = palette.accent.toArgb()
        val density = view.resources.displayMetrics.density
        // Posuvník: pole vytvořené v kódu nemá obrázek jezdce ze stylu, bez něj se nekreslí.
        view.verticalScrollbarThumbDrawable =
            GradientDrawable().apply {
                setColor(palette.muted.toArgb())
                cornerRadius = 2 * density
            }
        view.scrollBarSize = (4 * density).roundToInt().coerceAtLeast(1)
        val skip = (view.textCursorDrawable as? FieldCursorDrawable)?.skipAbove ?: 0
        view.textCursorDrawable = FieldCursorDrawable(accent, (2 * density).roundToInt().coerceAtLeast(1)).also { it.skipAbove = skip }
        view.textSelectHandle?.mutate()?.let { handle ->
            handle.setTint(accent)
            view.setTextSelectHandle(handle)
        }
        view.textSelectHandleLeft?.mutate()?.let { handle ->
            handle.setTint(accent)
            view.setTextSelectHandleLeft(handle)
        }
        view.textSelectHandleRight?.mutate()?.let { handle ->
            handle.setTint(accent)
            view.setTextSelectHandleRight(handle)
        }
    }
}

/** Spustí [block] až po aktuálním snímku (zprávou na hlavním vlákně) a počká na něj. */
private suspend fun awaitPosted(view: View, block: () -> Unit) =
    suspendCancellableCoroutine { continuation ->
        val runnable =
            Runnable {
                block()
                continuation.resume(Unit)
            }
        view.post(runnable)
        continuation.invokeOnCancellation { view.removeCallbacks(runnable) }
    }

/** Počká na rozložení s textem a ještě jeden snímek (pole samo posune kurzor do okna). */
private suspend fun awaitSettled(view: TextView) {
    while (view.layout == null || !view.isLaidOut) withFrameNanos { }
    withFrameNanos { }
}

/** Posune pole tak, aby řádek s pozicí [offset] byl v [fraction] výšky okna. */
private fun scrollToOffset(view: TextView, offset: Int, fraction: Float) {
    val layout = view.layout ?: return
    val line = layout.getLineForOffset(offset.coerceIn(0, view.text.length))
    val max = (layout.height + view.totalPaddingTop + view.totalPaddingBottom - view.height).coerceAtLeast(0)
    val target = (layout.getLineTop(line) - view.height * fraction).roundToInt().coerceIn(0, max)
    view.scrollTo(view.scrollX, target)
}
