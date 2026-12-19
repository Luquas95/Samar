package io.github.luquas95.samar.ui.editor

import android.os.SystemClock
import android.text.Editable
import android.text.Selection
import android.text.SpanWatcher
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.BackgroundColorSpan
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange

/**
 * Zdroj textu editoru: pole Compose ([ComposeTextSource]) nebo platformní `EditText` u velké
 * poznámky ([PlatformTextSource]). ViewModel přes něj ukládá, upravuje a vrací úpravy, aniž by
 * věděl, které pole text drží. [selection], [canUndo] a [canRedo] jsou stav Compose.
 */
interface EditorTextSource {
    /** Živý text (bez kopie); jen pro čtení na hlavním vlákně, např. výřez kolem výběru. */
    val text: CharSequence

    val length: Int get() = text.length

    val selection: TextRange

    val canUndo: Boolean

    val canRedo: Boolean

    /** Celý text jako řetězec: kopie, jen pro uložení a jednorázové akce (ne při každém znaku). */
    fun snapshot(): String = text.toString()

    /** Načte text poznámky (bez historie Zpět). */
    fun load(text: String, selection: TextRange)

    /** Nahradí [start]..[end] textem [replacement] jako jeden krok historie; [selection] po úpravě. */
    fun replace(start: Int, end: Int, replacement: String, selection: TextRange?)

    fun select(selection: TextRange)

    fun undo()

    fun redo()
}

/** Text v poli Compose ([TextFieldState], historie Zpět/Znovu pole). */
class ComposeTextSource(val state: TextFieldState) : EditorTextSource {
    override val text: CharSequence get() = state.text
    override val selection: TextRange get() = state.selection
    override val canUndo: Boolean get() = state.undoState.canUndo
    override val canRedo: Boolean get() = state.undoState.canRedo

    override fun load(text: String, selection: TextRange) {
        state.edit {
            replace(0, length, text)
            this.selection = selection
        }
        state.undoState.clearHistory()
    }

    override fun replace(start: Int, end: Int, replacement: String, selection: TextRange?) {
        state.edit {
            if (start < 0 || end > length || start > end) return@edit
            replace(start, end, replacement)
            if (selection != null) this.selection = TextRange(selection.start.coerceIn(0, length), selection.end.coerceIn(0, length))
        }
    }

    override fun select(selection: TextRange) {
        state.edit { this.selection = TextRange(selection.start.coerceIn(0, length), selection.end.coerceIn(0, length)) }
    }

    override fun undo() {
        if (state.undoState.canUndo) state.undoState.undo()
    }

    override fun redo() {
        if (state.undoState.canRedo) state.undoState.redo()
    }
}

/**
 * Text velké poznámky v [editable], které sdílí `EditText` (vlastní `Editable.Factory`, takže
 * přežije otočení obrazovky i bez pohledu). Změny hlásí sledovač vložený jako rozpětí do textu
 * ([TextWatcher] a [SpanWatcher]): zvýší [revision], zapíše krok do [EditHistory] (jen změněný
 * úsek) a sleduje výběr. Nic z toho celý text nekopíruje.
 */
class PlatformTextSource(initial: String, initialSelection: TextRange) : EditorTextSource {
    val editable: Editable = SpannableStringBuilder(initial)

    /** Počítadlo změn textu (stav Compose): ViewModel z něj plánuje uložení. */
    var revision by mutableIntStateOf(0)
        private set

    private var selectionState by mutableStateOf(initialSelection)
    private var undoAvailable by mutableStateOf(false)
    private var redoAvailable by mutableStateOf(false)
    private val history = EditHistory()

    /** Úpravu dělá historie (Zpět/Znovu): nezapisuje se jako nový krok. */
    private var applyingHistory = false

    /** Načítá se text poznámky ([load]): není to úprava, [revision] se nemění. */
    private var loading = false

    /** Odebraný text čekající na `onTextChanged` (z `beforeTextChanged`). */
    private var pendingRemoved = ""

    /** Pozice za právě napsaným Enterem (z `onTextChanged` pro `afterTextChanged`), jinak -1. */
    private var newlineAt = -1

    /** Pokračování seznamu po Enteru (nastaví ViewModel; `null` = vypnuto). */
    var onNewline: ((cursor: Int) -> Unit)? = null

    private val watcher =
        object : TextWatcher, SpanWatcher {
            override fun beforeTextChanged(s: CharSequence, start: Int, count: Int, after: Int) {
                pendingRemoved = if (count == 0) "" else s.subSequence(start, start + count).toString()
            }

            override fun onTextChanged(s: CharSequence, start: Int, before: Int, count: Int) {
                val inserted = if (count == 0) "" else s.subSequence(start, start + count).toString()
                if (!applyingHistory) history.record(start, pendingRemoved, inserted, SystemClock.uptimeMillis())
                pendingRemoved = ""
                if (!loading) revision++
                updateHistoryState()
                if (!applyingHistory && inserted == "\n" && before == 0) newlineAt = start + 1
            }

            override fun afterTextChanged(s: Editable) {
                val at = newlineAt
                newlineAt = -1
                if (at >= 0) onNewline?.invoke(at)
            }

            override fun onSpanAdded(text: Spannable, what: Any, start: Int, end: Int) {
                if (what === Selection.SELECTION_START || what === Selection.SELECTION_END) readSelection()
            }

            override fun onSpanRemoved(text: Spannable, what: Any, start: Int, end: Int) = Unit

            override fun onSpanChanged(text: Spannable, what: Any, ostart: Int, oend: Int, nstart: Int, nend: Int) {
                if (what === Selection.SELECTION_START || what === Selection.SELECTION_END) readSelection()
            }
        }

    init {
        val length = editable.length
        Selection.setSelection(editable, initialSelection.start.coerceIn(0, length), initialSelection.end.coerceIn(0, length))
        editable.setSpan(watcher, 0, length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
        readSelection()
    }

    private fun readSelection() {
        val start = Selection.getSelectionStart(editable)
        val end = Selection.getSelectionEnd(editable)
        if (start < 0 || end < 0) return
        val range = TextRange(start, end)
        if (range != selectionState) selectionState = range
    }

    private fun updateHistoryState() {
        undoAvailable = history.canUndo
        redoAvailable = history.canRedo
    }

    /**
     * Pole zaniklo (otočení, odchod z obrazovky): odebere z textu rozpětí, která tam nechal
     * `EditText` (jeho sledovače změn, rozložení, stav klávesnice), aby text nedržel starý pohled.
     * Zůstane jen výběr a vlastní sledovač. Nové pole si své sledovače přidá při `setText`.
     */
    fun detachViews() {
        for (span in editable.getSpans(0, editable.length, Any::class.java)) {
            if (span === watcher || span === Selection.SELECTION_START || span === Selection.SELECTION_END) continue
            if (span === matchSpan) continue
            editable.removeSpan(span)
        }
    }

    /** Barva zvýraznění aktuálního výskytu hledání (nastavuje pole podle tématu). */
    var matchColor: Int = 0x6600AA00

    /** Jediné rozpětí na aktuálním výskytu hledání (žádná rozpětí přes celý text). */
    private var matchSpan: BackgroundColorSpan? = null

    /** Zvýrazní aktuální výskyt hledání `[start, end)`; prázdný rozsah zvýraznění zruší. */
    fun highlightMatch(start: Int, end: Int) {
        matchSpan?.let { editable.removeSpan(it) }
        matchSpan = null
        if (start < 0 || end <= start || end > editable.length) return
        val span = BackgroundColorSpan(matchColor)
        editable.setSpan(span, start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        matchSpan = span
    }

    override val text: CharSequence get() = editable
    override val selection: TextRange get() = selectionState
    override val canUndo: Boolean get() = undoAvailable
    override val canRedo: Boolean get() = redoAvailable

    override fun load(text: String, selection: TextRange) {
        applyingHistory = true
        loading = true
        try {
            editable.replace(0, editable.length, text)
        } finally {
            applyingHistory = false
            loading = false
        }
        history.clear()
        updateHistoryState()
        select(selection)
    }

    override fun replace(start: Int, end: Int, replacement: String, selection: TextRange?) {
        if (start < 0 || end > editable.length || start > end) return
        history.breakMerge()
        editable.replace(start, end, replacement)
        history.breakMerge()
        if (selection != null) select(selection)
    }

    override fun select(selection: TextRange) {
        val length = editable.length
        Selection.setSelection(editable, selection.start.coerceIn(0, length), selection.end.coerceIn(0, length))
    }

    override fun undo() {
        val entry = history.undo() ?: return
        applyHistory(entry.start, entry.start + entry.inserted.length, entry.removed)
    }

    override fun redo() {
        val entry = history.redo() ?: return
        applyHistory(entry.start, entry.start + entry.removed.length, entry.inserted)
    }

    private fun applyHistory(start: Int, end: Int, replacement: String) {
        if (start < 0 || end > editable.length || start > end) {
            updateHistoryState()
            return
        }
        applyingHistory = true
        try {
            editable.replace(start, end, replacement)
        } finally {
            applyingHistory = false
        }
        updateHistoryState()
        select(TextRange(start + replacement.length))
    }
}
