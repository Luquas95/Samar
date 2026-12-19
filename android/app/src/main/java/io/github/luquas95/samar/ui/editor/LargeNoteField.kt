package io.github.luquas95.samar.ui.editor

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Resources
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.text.Editable
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.TextView
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.SamarPalette
import kotlin.math.roundToInt

/** Nejširší text na tabletu (jako pole Compose). */
private val MAX_LARGE_TEXT_WIDTH = 760.dp

/** Prodleva, po které se zapamatuje horní řádek okna (pro obnovení posunu). */
private const val ANCHOR_DELAY_MS = 300L

/**
 * `EditText` velké poznámky. Kontrola pravopisu systému je vypnutá ([isSuggestionsEnabled]):
 * u stovek kB textu by přidala tisíce rozpětí a každá úprava by je procházela; návrhy klávesnice
 * zůstávají (typ vstupu je stejný jako u pole Compose).
 */
@SuppressLint("AppCompatCustomView")
private class LargeNoteEditText(context: Context) : EditText(context) {
    override fun isSuggestionsEnabled(): Boolean = false
}

/**
 * Pole velké poznámky ([LARGE_NOTE_CHARS]): platformní `EditText` nad `Editable` z [source], prostý
 * text bez zvýraznění, náhledů a klepání na odkaz či zaškrtávátko. `DynamicLayout` přesazuje jen
 * změněný odstavec a kreslí jen viditelné řádky, takže psaní i posun velkého textu jsou rychlé.
 * Text se do pole nastaví jednou (sdílený [PlatformTextSource.editable]); ViewModel ho čte až při
 * uložení. Skok na pozici ([jumpTo]), obnovení posunu ([restoreAnchor]) a pamatování horního
 * řádku jako u pole Compose.
 */
@Composable
internal fun LargeNoteField(
    source: PlatformTextSource,
    jumpTo: Int?,
    restoreAnchor: Int?,
    wrapLines: Boolean,
    actions: EditorFieldActions,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val style = MaterialTheme.typography.bodyLarge
    val description = stringResource(R.string.editor_large_note_a11y)
    val currentActions by rememberUpdatedState(actions)
    var editor by remember(source) { mutableStateOf<EditText?>(null) }

    // Skok na pozici (hledání, osnova, odkaz na nadpis): řádek do třetiny okna.
    LaunchedEffect(jumpTo, editor) {
        val target = jumpTo ?: return@LaunchedEffect
        val view = editor ?: return@LaunchedEffect
        awaitTextLayout(view)
        scrollToOffset(view, target, 0.3f)
        currentActions.onJumpConsumed()
    }
    // Obnovení posunu po otočení nebo po návratu k poznámce.
    LaunchedEffect(editor) {
        val view = editor ?: return@LaunchedEffect
        if (restoreAnchor == null || jumpTo != null) return@LaunchedEffect
        awaitTextLayout(view)
        scrollToOffset(view, restoreAnchor, 0f)
    }

    Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        key(source) {
            AndroidView(
                factory = { context ->
                    LargeNoteEditText(context).also { view ->
                        setUp(view, source) { offset -> currentActions.onAnchorChanged(offset) }
                        editor = view
                    }
                },
                modifier = Modifier.widthIn(max = MAX_LARGE_TEXT_WIDTH).fillMaxSize(),
                update = { view ->
                    applyStyle(view, palette, style, wrapLines)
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
    }
}

/** Jednorázové nastavení pole: sdílený text, typ vstupu, okraje, pamatování posunu. */
private fun setUp(view: EditText, source: PlatformTextSource, onAnchor: (Int) -> Unit) {
    val density = view.resources.displayMetrics.density
    // Stejný typ vstupu jako pole Compose: víceřádkový text, velké písmeno na začátku věty,
    // automatické opravy klávesnice podle jejího nastavení.
    view.inputType =
        InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or
        InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
    // Celoobrazovková klávesnice na šířku by si stahovala celý text.
    view.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
    view.gravity = Gravity.TOP or Gravity.START
    view.background = null
    view.includeFontPadding = false
    view.setPadding((16 * density).roundToInt(), (12 * density).roundToInt(), (16 * density).roundToInt(), (12 * density).roundToInt())
    view.isVerticalScrollBarEnabled = true
    // Text drží ViewModel: stav pohledu by do balíčku uložil stovky kB (TransactionTooLarge).
    view.isSaveEnabled = false
    view.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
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
    val selection = source.selection
    view.setText(shared, TextView.BufferType.EDITABLE)
    // `setText` posune kurzor na začátek (inicializace pohybu kurzoru): vrátit výběr.
    source.select(selection)

    // Horní řádek okna se pamatuje s prodlevou (obnovení posunu po otočení a návratu).
    val saveAnchor =
        Runnable {
            val layout = view.layout ?: return@Runnable
            val line = layout.getLineForVertical((view.scrollY - view.totalPaddingTop).coerceAtLeast(0))
            onAnchor(lineStartAt(shared, layout.getLineStart(line)))
        }
    view.setOnScrollChangeListener { v, _, _, _, _ ->
        v.removeCallbacks(saveAnchor)
        v.postDelayed(saveAnchor, ANCHOR_DELAY_MS)
    }
    // Klávesnice zmenší okno: kurzor zůstane vidět.
    view.addOnLayoutChangeListener { v, _, top, _, bottom, _, oldTop, _, oldBottom ->
        if (bottom - top < oldBottom - oldTop && v.hasFocus()) {
            v.post { (v as? TextView)?.let { it.bringPointIntoView(it.selectionEnd.coerceAtLeast(0)) } }
        }
    }
}

/** Barvy a písmo podle tématu (AMOLED: černé pozadí, zelený kurzor a výběr) a zalamování. */
private fun applyStyle(view: EditText, palette: SamarPalette, style: TextStyle, wrapLines: Boolean) {
    view.setTextColor(palette.fg.toArgb())
    view.highlightColor = palette.selection.toArgb()
    if (style.fontSize.isSp) view.setTextSize(TypedValue.COMPLEX_UNIT_SP, style.fontSize.value)
    if (style.letterSpacing.isSp && style.fontSize.isSp && style.fontSize.value > 0f) {
        view.letterSpacing = style.letterSpacing.value / style.fontSize.value
    }
    view.setHorizontallyScrolling(!wrapLines)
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

/** Počká, než má pole rozložení textu (první snímek po připojení) a usadí se výběr. */
private suspend fun awaitTextLayout(view: TextView) {
    while (view.layout == null || !view.isLaidOut) withFrameNanos { }
    // Ještě jeden snímek: pole po změně výběru samo posune kurzor do okna (`bringPointIntoView`).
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
