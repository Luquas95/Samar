package io.github.luquas95.samar.ui.editor

import android.os.SystemClock
import android.text.Editable
import android.text.Selection
import android.text.SpanWatcher
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextWatcher
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange

/**
 * Rozdíl textu od chvíle, kdy značka vznikla ([PlatformTextSource.track]): zvýraznění a výskyty
 * hledání se počítají z kopie textu mimo hlavní vlákno; úpravy, které mezitím přijdou, se sečtou
 * do [delta] a výsledek se jím posune na aktuální text.
 */
class EditMark internal constructor() {
    /** Starý text (v okamžiku značky) → aktuální text; `null` = beze změny. */
    var delta: TextDelta? = null
        internal set
}

/**
 * Text poznámky v [editable], které sdílí `EditText` (vlastní `Editable.Factory`, takže
 * přežije otočení obrazovky i bez pohledu). Změny hlásí sledovač vložený jako rozpětí do textu
 * ([TextWatcher] a [SpanWatcher]): zvýší [revision], zapíše krok do [EditHistory] (jen změněný
 * úsek) a sleduje výběr. Nic z toho celý text nekopíruje.
 *
 * Načtený text ([load]) delší než [FILL_AT_ONCE_CHARS] se do [editable] nevloží najednou: pole ho
 * vkládá po částech ([fillStep], [EditorField]), aby sazba stovek kB neblokovala hlavní vlákno
 * sekundy v kuse. Do té doby [snapshot] a [length] vracejí celý text (vložená část + zbytek),
 * [selection] výběr, který se nastaví po vložení, a úprava ([replace], čtení živého [text])
 * zbytek nejdřív vloží celý. Kratší text se vloží hned.
 */
class PlatformTextSource(initial: String = "", initialSelection: TextRange = TextRange(0)) {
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

    /** Text se vyjímá a vkládá zpět beze změny ([prepareRefill]): značky úprav se neposouvají. */
    private var refilling = false

    /**
     * Do pole se právě vkládá další část načteného textu ([fillStep]): není to úprava, značky úprav
     * se neposouvají (zvýraznění se počítá z celého textu včetně nevložené části) a pole ji nemusí
     * hlásit službám přístupnosti ([ShiftFilter]).
     */
    var appending = false
        private set

    /** Živé značky úprav ([track]). */
    private val marks = ArrayList<EditMark>()

    /** Posluchači každé změny textu (pole: posun ozdobeného rozsahu). */
    private val editListeners = ArrayList<(start: Int, removed: Int, inserted: Int) -> Unit>()

    /** Pozice za právě napsaným Enterem (z `onTextChanged` pro `afterTextChanged`), jinak -1. */
    private var newlineAt = -1

    /** Pokračování seznamu po Enteru (nastaví ViewModel; `null` = vypnuto). */
    var onNewline: ((cursor: Int) -> Unit)? = null

    /** Načtený text, jehož zbytek od [pendingFrom] čeká na vložení do pole; `null` = vše vloženo. */
    private var pending: String? = null
    private var pendingFrom = 0

    /** Výběr, který se nastaví po vložení celého textu. */
    private var pendingSelection = initialSelection

    /** Text se vkládá do pole po částech (stav Compose: pole do té doby ukazuje „Načítá se“). */
    var filling by mutableStateOf(false)
        private set

    /** Kolik načteného textu už je v poli (0..1). */
    var fillProgress by mutableFloatStateOf(1f)
        private set

    /** Počet znaků už vložených do pole. */
    val filledLength: Int get() = editable.length

    private val watcher =
        object : TextWatcher, SpanWatcher {
            override fun beforeTextChanged(s: CharSequence, start: Int, count: Int, after: Int) {
                if (loading) return
                pendingRemoved = if (count == 0) "" else s.subSequence(start, start + count).toString()
            }

            override fun onTextChanged(s: CharSequence, start: Int, before: Int, count: Int) {
                if (!refilling && !appending) {
                    for (mark in marks) mark.delta = mark.delta.then(start, before, count)
                    for (listener in editListeners) listener(start, before, count)
                }
                // Načítání a vkládání po částech není úprava: bez kopie vloženého textu.
                if (loading) return
                val inserted = if (count == 0) "" else s.subSequence(start, start + count).toString()
                if (!applyingHistory) history.record(start, pendingRemoved, inserted, SystemClock.uptimeMillis())
                pendingRemoved = ""
                revision++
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
        // Během vkládání po částech platí výběr k nastavení po vložení (kurzor v poli neexistuje).
        if (pending != null) return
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
            editable.removeSpan(span)
        }
    }

    /** Značka úprav od teď (viz [EditMark]); po použití ji uvolni přes [untrack]. */
    fun track(): EditMark = EditMark().also { marks += it }

    fun untrack(mark: EditMark?) {
        if (mark != null) marks.remove(mark)
    }

    fun addEditListener(listener: (start: Int, removed: Int, inserted: Int) -> Unit) {
        editListeners += listener
    }

    fun removeEditListener(listener: (start: Int, removed: Int, inserted: Int) -> Unit) {
        editListeners -= listener
    }

    /** Živý text; když se ještě vkládá po částech, zbytek se nejdřív vloží celý (vzácné akce). */
    val text: CharSequence
        get() {
            completeFill()
            return editable
        }

    val length: Int get() = editable.length + ((pending?.length ?: 0) - pendingFrom).coerceAtLeast(0)

    /** Celý text jako řetězec: kopie, jen pro uložení a jednorázové akce (ne při každém znaku). */
    fun snapshot(): String {
        val rest = pending ?: return editable.toString()
        if (editable.isEmpty() && pendingFrom == 0) return rest
        return editable.toString() + rest.substring(pendingFrom)
    }

    val selection: TextRange get() = selectionState
    val canUndo: Boolean get() = undoAvailable
    val canRedo: Boolean get() = redoAvailable

    /**
     * Načte text poznámky (bez historie Zpět). Krátký text se vloží hned, delší čeká na vložení po
     * částech ([fillStep]); výběr se do té doby nehlásí jako změněný (ViewModel by si zapamatoval
     * začátek textu).
     */
    fun load(text: String, selection: TextRange) {
        refilling = false
        applyingHistory = true
        loading = true
        try {
            Selection.removeSelection(editable)
            editable.replace(0, editable.length, "")
        } finally {
            applyingHistory = false
            loading = false
        }
        history.clear()
        updateHistoryState()
        if (text.length <= FILL_AT_ONCE_CHARS) {
            applyingHistory = true
            loading = true
            try {
                editable.replace(0, editable.length, text)
            } finally {
                applyingHistory = false
                loading = false
            }
            pending = null
            fillProgress = 1f
            filling = false
            select(selection)
            readSelection()
            return
        }
        pending = text
        pendingFrom = 0
        pendingSelection = selection
        selectionState = selection
        fillProgress = 0f
        filling = true
        if (text.isEmpty()) finishFill()
    }

    /**
     * Nové pole (návrat z jiné obrazovky, otočení): text, který už v [editable] je, se z něj vyjme
     * a vloží znovu po částech ([fillStep]) jako při načtení, aby `setText` nesázel stovky kB
     * najednou (dřív 2,1 s zamrznutí). Není to úprava: [revision] se nemění (bez „neuloženo“
     * a automatického uložení), historie Zpět/Znovu zůstane (pozice v ní platí, text je týž)
     * a výběr se po vložení vrátí. Krátký text ([FILL_AT_ONCE_CHARS]) zůstane, jak je (pole ho
     * vysází najednou).
     */
    fun prepareRefill() {
        if (length <= FILL_AT_ONCE_CHARS) return
        val all = snapshot()
        val selection = if (pending != null) pendingSelection else selectionState
        // Nejdřív `pending`: odebrání výběru se pak nehlásí jako jeho změna (readSelection).
        pending = all
        pendingFrom = 0
        pendingSelection = selection
        selectionState = selection
        applyingHistory = true
        loading = true
        refilling = true
        try {
            Selection.removeSelection(editable)
            editable.replace(0, editable.length, "")
        } finally {
            applyingHistory = false
            loading = false
        }
        fillProgress = 0f
        filling = true
    }

    /**
     * Vloží do pole další část načteného textu, nejvýš asi [maxChars] znaků ([fillChunkEnd]: celé
     * řádky, dlouhý odstavec celý). Vrátí `true`, když je vložený celý text.
     */
    fun fillStep(maxChars: Int): Boolean {
        val text = pending ?: return true
        val end = fillChunkEnd(text, pendingFrom, maxChars)
        applyingHistory = true
        loading = true
        appending = true
        try {
            editable.append(text, pendingFrom, end)
        } finally {
            applyingHistory = false
            loading = false
            appending = false
        }
        pendingFrom = end
        if (end >= text.length) {
            finishFill()
            return true
        }
        val progress = end.toFloat() / text.length
        // Stav Compose jen po celých procentech (jinak překreslení obrazovky s každou částí).
        if ((progress * 100).toInt() != (fillProgress * 100).toInt()) fillProgress = progress
        return false
    }

    /** Vloží zbytek načteného textu najednou (úprava nebo akce před dokončením vkládání). */
    fun completeFill() {
        while (pending != null) fillStep(Int.MAX_VALUE)
    }

    private fun finishFill() {
        refilling = false
        pending = null
        pendingFrom = 0
        fillProgress = 1f
        filling = false
        select(pendingSelection)
        readSelection()
    }

    /** Nahradí [start]..[end] textem [replacement] jako jeden krok historie; [selection] po úpravě. */
    fun replace(start: Int, end: Int, replacement: String, selection: TextRange?) {
        completeFill()
        if (start < 0 || end > editable.length || start > end) return
        history.breakMerge()
        editable.replace(start, end, replacement)
        history.breakMerge()
        if (selection != null) select(selection)
    }

    fun select(selection: TextRange) {
        if (pending != null) {
            pendingSelection = selection
            selectionState = selection
            return
        }
        val length = editable.length
        Selection.setSelection(editable, selection.start.coerceIn(0, length), selection.end.coerceIn(0, length))
    }

    fun undo() {
        completeFill()
        val entry = history.undo() ?: return
        applyHistory(entry.start, entry.start + entry.inserted.length, entry.removed)
    }

    fun redo() {
        completeFill()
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
