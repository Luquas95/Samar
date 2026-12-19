package io.github.luquas95.samar.ui.editor

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Resources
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
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.TextView
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.SamarPalette
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.suspendCancellableCoroutine

/** Nejširší text na tabletu (jako pole Compose). */
private val MAX_LARGE_TEXT_WIDTH = 760.dp

/** Prodleva, po které se zapamatuje horní řádek okna (pro obnovení posunu). */
private const val ANCHOR_DELAY_MS = 300L

/** Značka v logcatu: každá sazba textu pole (má být jedna na otevření). */
private const val LOG_TAG = "SamarLargeNote"

/**
 * `EditText` velké poznámky.
 * - Kontrola pravopisu systému je vypnutá ([isSuggestionsEnabled]): u stovek kB textu by přidala
 *   tisíce rozpětí; návrhy klávesnice zůstávají (typ vstupu jako u pole Compose).
 * - Každá nová sazba textu (nové rozložení při měření) se zapíše do logcatu ([LOG_TAG]) s časem
 *   a šířkou, aby šlo na zařízení ověřit, že se text sází jen jednou.
 */
@SuppressLint("AppCompatCustomView")
private class LargeNoteEditText(context: Context) : EditText(context) {
    override fun isSuggestionsEnabled(): Boolean = false

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val before = layout
        val start = SystemClock.uptimeMillis()
        super.onMeasure(widthMeasureSpec, heightMeasureSpec)
        if (layout !== before && text.length > 1_000) {
            Log.i(
                LOG_TAG,
                "sazba při měření ${SystemClock.uptimeMillis() - start} ms, šířka ${View.MeasureSpec.toString(widthMeasureSpec)}, " +
                    "výška ${View.MeasureSpec.toString(heightMeasureSpec)}",
            )
        }
    }
}

/**
 * Pohyb kurzoru jako v běžném `EditText`, jen posun prstem kurzor nepřesune (platforma ho po
 * posunu přesouvá na viditelný řádek, `moveCursorToVisibleOffset`; pole Compose to nedělá).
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
 * Pole velké poznámky ([LARGE_NOTE_CHARS]): platformní `EditText` nad `Editable` z [source], prostý
 * text bez zvýraznění a náhledů. `DynamicLayout` přesazuje jen změněný odstavec a kreslí jen
 * viditelné řádky, takže psaní i posun velkého textu jsou rychlé. Klepnutí na odkaz, adresu, tag
 * a zaškrtávátko se pozná až při klepnutí z jednoho řádku ([lineTapTarget], [taskBoxIn]); pravidlo
 * jako v běžném editoru: odkaz se otevře, když se nepíše (nebo kurzor v odkazu není).
 *
 * Text se sází **jednou a po částech**: všechny vlastnosti, které mění sazbu (písmo, velikost,
 * okraje, zalamování), se nastaví na prázdné pole; po jeho prvním rozvržení (známá šířka, pole má
 * rozměr rodiče a měří se vždy přesně, takže změna výšky, třeba klávesnicí, sazbu nevyvolá) se
 * text vkládá na konec po celých řádcích s rozpočtem [FILL_BUDGET_MS] na snímek
 * ([PlatformTextSource.fillStep]). Hlavní vlákno tak není zablokované sekundy v kuse (dřív jedna
 * sazba 508 000 znaků 2,2 s), „Načítá se“ ukazuje průběh a Zpět funguje. Stejně se plní každé
 * nové pole nad textem, který už ve ViewModelu je (návrat z jiné obrazovky, otočení): bez ztráty
 * neuložených změn, historie Zpět/Znovu, kurzoru i posunu ([PlatformTextSource.prepareRefill]).
 * [hidden] = režim čtení: pole zůstane (skryté), aby se po návratu nesázelo znovu.
 */
@Composable
internal fun LargeNoteField(
    source: PlatformTextSource,
    jumpTo: Int?,
    restoreAnchor: Int?,
    wrapLines: Boolean,
    actions: EditorFieldActions,
    modifier: Modifier = Modifier,
    tasksEnabled: Boolean = true,
    hidden: Boolean = false,
) {
    val palette = LocalSamarPalette.current
    val style = MaterialTheme.typography.bodyLarge
    val description = stringResource(R.string.editor_large_note_a11y)
    val currentActions by rememberUpdatedState(actions)
    val currentTasksEnabled by rememberUpdatedState(tasksEnabled)
    var editor by remember(source) { mutableStateOf<EditText?>(null) }
    var attached by remember(source) { mutableStateOf(false) }
    source.matchColor = palette.selection.toArgb()

    // Text do pole až po prvním rozvržení prázdného pole (sazba v konečné šířce), pak po částech.
    LaunchedEffect(editor) {
        val view = editor ?: return@LaunchedEffect
        while (!view.isLaidOut || view.width == 0) withFrameNanos { }
        // Snímek s hláškou „Načítá se“ se vykreslí dřív, než sazba zabere hlavní vlákno.
        withFrameNanos { }
        awaitPosted(view) { attachText(view, source) }
        // Každé (i opakované, po změně souboru zvenku) načtení se vkládá po částech.
        snapshotFlow { source.filling }.collect { filling ->
            if (filling) {
                attached = false
                // Do vložení celého textu pole vstup nepřijímá: bez fokusu a s ním bez klávesnice
                // (jinak by klávesnice zůstala otevřená bez cíle a psaní by se ztrácelo).
                setAcceptsInput(view, false)
                fillInChunks(source)
            }
            setAcceptsInput(view, true)
            attached = true
        }
    }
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
    // Čtení: pole se skryje (klávesnice pryč), pozice se zapamatuje hned.
    LaunchedEffect(hidden, editor) {
        val view = editor ?: return@LaunchedEffect
        if (hidden && attached) {
            rememberTopLine(view, source.editable) { offset -> currentActions.onAnchorChanged(offset) }
            if (view.hasFocus()) dropKeyboard(view)
        }
    }

    Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        key(source) {
            AndroidView(
                factory = { context ->
                    LargeNoteEditText(context).also { view ->
                        setUp(
                            view = view,
                            source = source,
                            onAnchor = { offset -> currentActions.onAnchorChanged(offset) },
                            onTap = { field, x, y -> handleTap(field, source, x, y, currentTasksEnabled, currentActions) },
                        )
                        applyLook(view, FieldLook(palette, style, wrapLines))
                        view.contentDescription = description
                        editor = view
                    }
                },
                modifier = Modifier.widthIn(max = MAX_LARGE_TEXT_WIDTH).fillMaxSize(),
                update = { view ->
                    // Jen při skutečné změně: každé nastavení písma po vložení textu = nová sazba.
                    val look = FieldLook(palette, style, wrapLines)
                    if (view.tag != look) applyLook(view, look)
                    view.contentDescription = description
                },
                onRelease = { view ->
                    view.setOnScrollChangeListener(null)
                    view.handler?.removeCallbacksAndMessages(null)
                    // Pohled zaniká, text (a ViewModel) žije dál: sledovače pohledu z textu pryč.
                    source.detachViews()
                },
            )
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
}

/** Jednorázové nastavení prázdného pole (vše, co ovlivňuje sazbu, před vložením textu). */
// WrongConstant: lint chce LineBreaker (API 29), Layout má od API 23 tutéž hodnotu.
@SuppressLint("ClickableViewAccessibility", "WrongConstant")
private fun setUp(
    view: EditText,
    source: PlatformTextSource,
    onAnchor: (Int) -> Unit,
    onTap: (field: TextView, x: Float, y: Float) -> Boolean,
) {
    val density = view.resources.displayMetrics.density
    // Rozměr rodiče: měří se vždy přesně (EXACTLY), text se při vložení sází hned v této šířce.
    view.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    // Stejný typ vstupu jako pole Compose: víceřádkový text, velké písmeno na začátku věty,
    // automatické opravy klávesnice podle jejího nastavení.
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
    // Text drží ViewModel: stav pohledu by do balíčku uložil stovky kB (TransactionTooLarge).
    view.isSaveEnabled = false
    view.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
    // Zachytávání obsahu systému (Android 11+) by si při každé změně bralo celý text.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        view.importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
    }
    try {
        view.typeface = view.resources.getFont(R.font.liberation_sans_regular)
    } catch (error: Resources.NotFoundException) {
        // Písmo chybí: zůstane systémové.
    }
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
    view.setOnScrollChangeListener { v, _, _, _, _ ->
        v.removeCallbacks(saveAnchor)
        v.postDelayed(saveAnchor, ANCHOR_DELAY_MS)
    }
    // Pole ztratilo fokus a klávesnice patří pořád jemu (odchod z obrazovky: odebrání pohledu fokus
    // vezme ještě před odpojením od okna): klávesnice se zavře. Jinak by zůstala otevřená i po
    // návratu, napojená na zaniklé pole, a nové pole by fokus nemělo (psaní by se ztrácelo,
    // systémové Zpět by zavřelo editor). Jako běžný editor: po návratu je pole bez fokusu
    // a klávesnice zavřená, kurzor na původním místě. Přechod fokusu na jiné textové pole
    // (hledání) klávesnici nechá: ta už patří jemu.
    view.setOnFocusChangeListener { v, focused ->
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
    // Pojistka prvního klepnutí: když pole fokus nedostalo (zůstal v Compose) nebo se klávesnice
    // neotevřela, zaostří ho, dá kurzor na místo klepnutí a klávesnici otevře. Událost se
    // nespotřebuje (zbytek řeší pole samo).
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
                    // Klepnutí obsloužil odkaz nebo zaškrtávátko: pole ho dostane jako zrušené
                    // (bez fokusu, klávesnice a přesunu kurzoru; zruší i čekající dlouhý stisk).
                    val cancel = MotionEvent.obtain(event)
                    cancel.action = MotionEvent.ACTION_CANCEL
                    v.onTouchEvent(cancel)
                    cancel.recycle()
                    return@setOnTouchListener true
                }
                // Klepnutí, které pole zaostří: kurzor na místo klepnutí ještě před zaostřením. Při
                // zaostření `Editor.onFocusChanged` vrátí předchozí výběr (obnovenou pozici) a s ním
                // vznikne `EditorInfo` pro klávesnici; kurzor na místo klepnutí dá pole až potom.
                // Klávesnice si ale po připojení kurzor srovná podle `EditorInfo` (volá
                // `setSelection` na předchozí pozici, pozorováno na HyperOS) a psaní pak skončilo
                // tam (u nové poznámky na začátku souboru).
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
 * velikost části podle naměřené rychlosti ([nextFillChunk]). Celkový čas a nejdelší část zapíše
 * do logcatu ([LOG_TAG]).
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
        "text vložen po částech (${source.filledLength} znaků, $parts částí) za ${SystemClock.uptimeMillis() - started} ms, " +
            "nejdelší část $longest ms",
    )
}

/** Zavře klávesnici okna a vezme poli fokus: stav klávesnice a fokusu je vždy v souladu. */
private fun dropKeyboard(view: View) {
    view.windowToken?.let { token -> view.context.getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(token, 0) }
    view.clearFocus()
}

/**
 * Přijímá pole vstup (fokus, klávesnici)? Během vkládání po částech ne: když pole fokus má,
 * klávesnice se zavře a fokus zmizí.
 */
private fun setAcceptsInput(view: View, accepts: Boolean) {
    if (!accepts && view.hasFocus()) dropKeyboard(view)
    view.isFocusable = accepts
    view.isFocusableInTouchMode = accepts
}

/** Je otevřená klávesnice (pole má fokus a uživatel píše)? */
private fun imeShown(view: View): Boolean =
    ViewCompat.getRootWindowInsets(view)?.isVisible(WindowInsetsCompat.Type.ime()) == true

/**
 * Klepnutí na bod [x], [y] pole (souřadnice pohledu): zaškrtávátko úkolu přepne, odkaz, adresu
 * nebo tag otevře. Vrátí `true`, když klepnutí obsloužilo (pole ho pak nedostane). Pravidla jako
 * v běžném editoru: zaškrtávátko vždy (svisle přesně jeho řádek, do stran s rezervou 12 dp), odkaz
 * a adresa, když se nepíše nebo kurzor v nich není, tag, když v něm kurzor není.
 */
private fun handleTap(
    field: TextView,
    source: PlatformTextSource,
    x: Float,
    y: Float,
    tasksEnabled: Boolean,
    actions: EditorFieldActions,
): Boolean {
    val text = source.editable
    val layout = field.layout ?: return false
    if (field.text !== text || source.filling) return false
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
            // Svisle přesně řádek zaškrtávátka (bez rezervy, jako v běžném editoru).
            if (boxLine == visualLine && ly >= layout.getLineTop(boxLine) && ly < layout.getLineBottom(boxLine)) {
                val slop = TASK_TAP_SLOP_DP * field.resources.displayMetrics.density
                val a = layout.getPrimaryHorizontal(start)
                val b = layout.getPrimaryHorizontal(end)
                if (lx >= min(a, b) - slop && lx <= max(a, b) + slop) {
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
    val target = lineTapTarget(line, index - lineStart) ?: return false
    val editing = field.hasFocus() && imeShown(field)
    val cursor = source.selection.min - lineStart
    when (target) {
        is LineTap.Link -> {
            if (editing && cursor in target.start..target.end) return false
            if (field.hasFocus()) dropKeyboard(field)
            actions.onOpenLinkInLine(line, index - lineStart)
        }
        is LineTap.Url -> {
            if (editing && cursor in target.start..target.end) return false
            if (field.hasFocus()) dropKeyboard(field)
            actions.onOpenUrl(target.url)
        }
        is LineTap.Tag -> {
            if (cursor in target.start..target.end) return false
            if (field.hasFocus()) dropKeyboard(field)
            actions.onOpenTag(target.name)
        }
        is LineTap.Task -> return false
    }
    return true
}

/** Nejdelší řádek, na kterém se při klepnutí hledá odkaz (kopie řádku). */
private const val MAX_TAP_LINE_CHARS = 20_000

/** Rezerva klepnutí na zaškrtávátko do stran (dp), jako v běžném editoru. */
private const val TASK_TAP_SLOP_DP = 12f

/**
 * Připojí sdílený text k poli a vrátí výběr, který `setText` posune na začátek. Text, který už
 * v něm je (nové pole po návratu z jiné obrazovky nebo po otočení), se nejdřív vyjme a vloží
 * znovu po částech ([PlatformTextSource.prepareRefill]), takže `setText` sází prázdný text.
 */
private fun attachText(view: EditText, source: PlatformTextSource) {
    source.prepareRefill()
    val selection = source.selection
    val start = SystemClock.uptimeMillis()
    view.setText(source.editable, TextView.BufferType.EDITABLE)
    source.select(selection)
    // Během vkládání po částech bez kurzoru: jinak by ho pole posouvalo s koncem textu a před
    // každým snímkem posouvalo text na něj. Výběr se nastaví po vložení celého textu.
    if (source.filling) Selection.removeSelection(source.editable)
    Log.i(LOG_TAG, "pole připojeno (${source.editable.length} znaků už v poli) za ${SystemClock.uptimeMillis() - start} ms, sazba hned: ${view.layout != null}")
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
    view.setHorizontallyScrolling(!look.wrapLines)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val accent = palette.accent.toArgb()
        val density = view.resources.displayMetrics.density
        view.textCursorDrawable =
            GradientDrawable().apply {
                setColor(accent)
                setSize((2 * density).roundToInt().coerceAtLeast(1), 1)
            }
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
