package io.github.luquas95.samar.ui.editor

import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.text.TextRange
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.Completion
import io.github.luquas95.samar.core.CompletionKind
import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.DiagramTheme
import io.github.luquas95.samar.core.EditorOptions
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.HighlightResult
import io.github.luquas95.samar.core.LinkTarget
import io.github.luquas95.samar.core.NoteHeading
import io.github.luquas95.samar.core.PropertiesResult
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.VaultRepository
import io.github.luquas95.samar.ui.common.LastNote
import io.github.luquas95.samar.ui.common.LastNoteStore
import io.github.luquas95.samar.ui.common.createNoteWithTemplate
import io.github.luquas95.samar.ui.reading.ReadingAction
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Fáze otevírání poznámky. */
enum class EditorPhase {
    /** Vault ještě není otevřený (např. po obnovení procesu, než ho balík Vault otevře). */
    WAITING_VAULT,
    LOADING,
    READY,
    FAILED,
}

/** Stav ukládání pro titulek. */
enum class SaveStatus {
    SAVED,
    UNSAVED,
    SAVING,
}

/** Návrh doplňování: [label] k zobrazení, [value] k vložení. */
data class SuggestionItem(val label: String, val detail: String?, val value: String, val closing: CompletionClosing)

data class CompletionUi(val completion: Completion, val items: List<SuggestionItem>)

/** Údaje panelu informací, které se načítají z indexu (`null` = načítá se nebo chyba). */
data class NoteInfo(val backlinks: Int? = null, val outgoing: Int? = null)

/** Hledání v poznámce; [current] = index vybraného výskytu (-1 = žádný). */
data class FindState(
    val open: Boolean = false,
    val query: String = "",
    val replacement: String = "",
    val options: FindOptions = FindOptions(),
    val replaceOpen: Boolean = false,
    val current: Int = -1,
)

data class EditorUiState(
    val phase: EditorPhase = EditorPhase.WAITING_VAULT,
    val loadError: SamarException? = null,
    val save: SaveStatus = SaveStatus.SAVED,
    /** Konflikt uložení nebo cizí změna při návratu (MODIFIED / DELETED), čeká na rozhodnutí. */
    val conflict: ExternalState? = null,
    val completion: CompletionUi? = null,
    val properties: PropertiesResult? = null,
    val propertiesExpanded: Boolean = false,
    val infoOpen: Boolean = false,
    val info: NoteInfo = NoteInfo(),
    /** Cesta neexistující poznámky z odkazu, kterou nabídnout k založení. */
    val pendingCreate: String? = null,
    /** Pozice v textu, na kterou se má obsah posunout (jednorázově, potvrzuje [EditorViewModel.consumeJump]). */
    val jump: Int? = null,
    /** Režim čtení (vykreslená poznámka místo zdroje). */
    val reading: Boolean = false,
    /** HTML režimu čtení; `null` = vykresluje se. */
    val readingHtml: String? = null,
    /** Řádek, na který se má čtení posunout (jednorázově, [EditorViewModel.consumeReadingScroll]). */
    val readingLine: Int? = null,
    val outlineOpen: Boolean = false,
    /** Nadpisy osnovy; `null` = načítají se. */
    val outline: List<NoteHeading>? = null,
)

/** Jednorázové události pro obrazovku (navigace, prohlížeč, hlášky). */
sealed interface EditorEvent {
    /** [cursor] = přesná pozice kurzoru (UTF-16) v právě založené poznámce se šablonou. */
    data class OpenNote(val path: String, val line: Int?, val cursor: Int? = null) : EditorEvent

    data class OpenUrl(val url: String) : EditorEvent

    data class OpenTag(val tag: String) : EditorEvent

    /** Příloha (ne poznámka): otevřít v jiné aplikaci; [absolutePath] na disku, [path] ve vaultu. */
    data class OpenAttachment(val absolutePath: String, val path: String) : EditorEvent

    data object Close : EditorEvent

    /** Sdílet text poznámky ([subject] = název). */
    data class ShareText(val text: String, val subject: String) : EditorEvent

    /** Sdílet hotový soubor exportu ([file] v `cacheDir/shared/`). */
    data class ShareFile(val file: File, val mime: String) : EditorEvent

    /** Otevřít systémový výběr souboru pro vložení přílohy. */
    data object PickAttachment : EditorEvent

    data class Message(@StringRes val text: Int, val args: List<Any> = emptyList()) : EditorEvent

    data class Error(val error: SamarException) : EditorEvent
}

/**
 * Smí se ukázat doplňování? Jen u načtené poznámky, s kurzorem bez výběru a když pole má fokus
 * (uživatel píše). Kurzor v odkazu bez fokusu (návrat Zpět, obnovená pozice) lištu návrhů neukáže.
 */
internal fun completionAllowed(loaded: Boolean, fieldFocused: Boolean, selection: TextRange): Boolean =
    loaded && fieldFocused && selection.collapsed

/** Úklid po zavření editoru (poslední uložení) běží mimo životnost ViewModelu. */
internal object EditorPersistence {
    val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
}

/**
 * Stav editoru poznámky [path]. Text drží [source] (`Editable` platformního `EditText`, ADR 0055,
 * včetně historie Zpět/Znovu; přežije otočení obrazovky). Ostatní stav obrazovky je v [ui].
 * Zvýraznění ([decor]) a výskyty hledání ([findDecor]) se počítají z kopie textu mimo hlavní
 * vlákno a pole je posouvá o úpravy, které mezitím přišly ([EditMark]). Při psaní se celý text
 * nekopíruje: jen počítadlo změn ([PlatformTextSource.revision]) naplánuje uložení a zvýraznění.
 */
class EditorViewModel(
    private val vaults: StateFlow<VaultRepository?>,
    val path: String,
    initialLine: Int?,
    private val handle: SavedStateHandle,
    /** Naposledy otevřená poznámka vaultu a pozice v ní (přežije konec procesu); `null` = nepamatovat. */
    private val lastNotes: LastNoteStore? = null,
    startWriting: Boolean = false,
    /**
     * Přesná pozice kurzoru po načtení (UTF-16), např. značka `{{cursor}}` šablony právě založené
     * poznámky. Má přednost před [initialLine]; když v načteném textu nesedí (text je kratší),
     * použije se [initialLine], jinak konec textu.
     */
    initialCursor: Int? = null,
) : ViewModel() {
    /** Má pole po načtení dostat klávesnici, i když poznámka není prázdná? Platí jednou. */
    var startWriting = startWriting && handle.get<Boolean>(KEY_WRITING) != true
        private set

    fun writingStarted() {
        startWriting = false
        handle[KEY_WRITING] = true
    }

    /** Text poznámky (sdílený s polem editoru). */
    val source = PlatformTextSource()

    /** Poslední zvýraznění (kopie textu, ze které je; panel informací). */
    var highlight by mutableStateOf<HighlightSnapshot?>(null)
        private set

    /** Zvýraznění pro pole (úseky v indexu a značka úprav od kopie textu). */
    var decor by mutableStateOf<DecorState?>(null)
        private set

    /** Výskyty hledání pro pole a vybraný výskyt. */
    var findDecor by mutableStateOf(FindDecor.NONE)
        private set

    /** Počet výskytů hledání (počítá se mimo hlavní vlákno, [refreshFind]). */
    var findCount by mutableIntStateOf(0)
        private set

    var find by mutableStateOf(FindState())
        private set

    /**
     * Volby editoru z nastavení (`[editor] indent`, `wrap`, `autosave-delay`). Načtou se při
     * otevření vaultu a znovu při návratu na obrazovku (např. z Nastavení).
     */
    var options by mutableStateOf(EditorOptions())
        private set

    /** `[editor] indent` (0 = tabulátor). */
    val indentSpaces: Int get() = options.indent

    /** `[editor] wrap`: zalamovat dlouhé řádky (jinak se pole posouvá i do strany). */
    val wrapLines: Boolean get() = options.wrap

    var vaultRoot by mutableStateOf<String?>(null)
        private set

    private val state = MutableStateFlow(EditorUiState(reading = handle.get<Boolean>(KEY_READING) == true))
    val ui: StateFlow<EditorUiState> = state.asStateFlow()

    private val eventChannel = Channel<EditorEvent>(Channel.BUFFERED)
    val events: Flow<EditorEvent> = eventChannel.receiveAsFlow()

    private var backend: EditorBackend? = null
    private var controller: SaveController? = null
    private var loaded = false
    private var discarded = false

    // Výběr a horní řádek z minula (obnovení procesu); čte se před prvním zápisem do handle.
    private val restoredSelection: TextRange? =
        handle.get<Int>(KEY_SELECTION_START)?.let { start -> TextRange(start, handle.get<Int>(KEY_SELECTION_END) ?: start) }
    private var pendingLine: Int? = if (restoredSelection == null) initialLine else null
    private var pendingCursor: Int? = if (restoredSelection == null) initialCursor else null

    private var autosaveJob: Job? = null
    private var completionJob: Job? = null

    /**
     * Má pole editoru fokus (uživatel v něm píše)? Bez fokusu se doplňování neukazuje: kurzor,
     * který zůstal v odkazu po návratu Zpět nebo po obnovení pozice, by jinak ukázal lištu
     * návrhů a první Zpět by ji jen zavřel (vypadalo to jako poznámka v historii dvakrát).
     */
    private var fieldFocused = false
    private val highlightRequests = Channel<Unit>(Channel.CONFLATED)
    private var lastNoteJob: Job? = null
    private var readingJob: Job? = null

    /** Téma pro HTML čtení (tmavé, barva textu); nastavuje obrazovka. */
    private var readingTheme: Pair<DiagramTheme, Int>? = null
    private val embedCache = HashMap<String, String?>()
    private val noteTextCache = HashMap<String, String>()

    /** Existuje cíl odkazu `[[…]]` (podle obsahu závorek)? Maže se s [embedCache]. */
    private val linkCache = HashMap<String, Boolean>()

    /** Otevírání odkazu (klepnutí); další klepnutí, než doběhne, se ignoruje (jinak dvě navigace). */
    private var linkJob: Job? = null
    private var findJob: Job? = null

    init {
        source.onNewline = ::continueList
        viewModelScope.launch { vaults.collect { onVault(it) } }
        // Jen počítadlo změn: celý text se při znaku nekopíruje.
        viewModelScope.launch { snapshotFlow { source.revision }.collect { revision -> if (revision > 0) onTextChanged() } }
        viewModelScope.launch {
            snapshotFlow { source.selection }.collect { selection ->
                if (!loaded) return@collect
                handle[KEY_SELECTION_START] = selection.start
                handle[KEY_SELECTION_END] = selection.end
                scheduleCompletion()
                scheduleLastNote()
            }
        }
        viewModelScope.launch { highlightWorker() }
    }

    /** Celý text (kopie): jen pro uložení a jednorázové akce, ne při každém znaku. */
    private val currentText: String get() = source.snapshot()

    // --- Načtení a vault -------------------------------------------------------------------------

    private suspend fun onVault(repository: VaultRepository?) {
        if (repository == null) {
            if (controller == null) state.update { it.copy(phase = EditorPhase.WAITING_VAULT) }
            return
        }
        val newBackend = VaultEditorBackend(repository)
        backend = newBackend
        vaultRoot = repository.root
        embedCache.clear()
        linkCache.clear()
        options = newBackend.editorOptions()
        val existing = controller
        if (existing != null) {
            // Vault otevřený znovu (nový handle): sezení poznámky založí jádro při uložení samo.
            existing.files = newBackend
            if (!loaded) load(existing)
            return
        }
        val created = SaveController(newBackend, path)
        // Po každém uložení verze do historie (jádro hlídá modul `history` a interval).
        created.onSaved = { previous, text -> backend?.recordVersion(path, previous, text) }
        controller = created
        load(created)
    }

    private suspend fun load(saver: SaveController) {
        state.update { it.copy(phase = EditorPhase.LOADING, loadError = null) }
        try {
            val note = saver.load()
            val text = note.text
            val line = pendingLine
            val cursor = pendingCursor
            // Bez uložené pozice obrazovky a bez cílového řádku: pozice z minulého otevření
            // (naposledy otevřená poznámka vaultu, přežije i konec procesu).
            val last =
                if (restoredSelection == null && line == null && cursor == null) {
                    vaultRoot?.let { root -> lastNotePosition(lastNotes?.get(root), path, text.length) }
                } else {
                    null
                }
            if (last?.anchor != null && handle.get<Int>(KEY_ANCHOR) == null) handle[KEY_ANCHOR] = last.anchor
            val selection =
                restoredSelection?.let { TextRange(it.start.coerceIn(0, text.length), it.end.coerceIn(0, text.length)) }
                    ?: cursor?.let { TextRange(cursorOrFallback(text, it, line)) }
                    ?: line?.let { TextRange(lineStartOfIndex(text, it)) }
                    ?: last?.let { TextRange(it.selectionStart, it.selectionEnd) }
                    // Právě založená poznámka se šablonou: psát se začne za jejím textem.
                    ?: TextRange(if (startWriting) text.length else 0)
            source.load(text, selection)
            loaded = true
            pendingLine = null
            pendingCursor = null
            state.update {
                it.copy(
                    phase = EditorPhase.READY,
                    save = SaveStatus.SAVED,
                    jump = if (line != null || cursor != null) selection.start else it.jump,
                )
            }
            requestHighlight()
            // `samar-mode: reading` ve frontmatteru otevře poznámku ke čtení (jako desktop),
            // pokud obrazovka nemá uložený vlastní režim (otočení, obnovení procesu).
            if (handle.get<Boolean>(KEY_READING) == null && opensInReading(text)) {
                handle[KEY_READING] = true
                state.update { it.copy(reading = true) }
            }
            if (state.value.reading) renderReading()
        } catch (error: SamarException) {
            state.update { it.copy(phase = EditorPhase.FAILED, loadError = error) }
        }
    }

    /** Má poznámka ve frontmatteru `samar-mode: reading`? Chyba rozboru = ne. */
    private suspend fun opensInReading(text: String): Boolean {
        if (!text.startsWith("---") || MODE_PROPERTY !in text) return false
        val core = backend ?: return false
        val properties =
            try {
                core.properties(text)
            } catch (error: SamarException) {
                return false
            }
        return properties.entries.firstOrNull { it.key == MODE_PROPERTY }?.let(::isReadingMode) == true
    }

    /** Zkusit načíst znovu po chybě. */
    fun retryLoad() {
        val saver = controller ?: return
        viewModelScope.launch { load(saver) }
    }

    // --- Změny textu a ukládání ------------------------------------------------------------------

    /**
     * Změna textu: stav „neuloženo“, naplánované uložení, zvýraznění a doplňování. Jestli se text
     * opravdu liší od uloženého, zjistí až uložení (jedna kopie textu místo kopie při každém znaku).
     */
    private fun onTextChanged() {
        if (!loaded || controller == null) return
        state.update { it.copy(save = if (it.save == SaveStatus.SAVING) SaveStatus.SAVING else SaveStatus.UNSAVED) }
        scheduleAutosave()
        requestHighlight()
        scheduleCompletion()
        if (find.open) refreshFind(debounce = true)
        if (state.value.reading) renderReading(debounce = true)
    }

    /**
     * Enter v seznamu: pokračování odrážky, čísla nebo úkolu na výřezu textu. Až po dokončení
     * vstupu (klávesnice po vložení textu ještě nastavuje kurzor), a jen když kurzor pořád stojí
     * za novým řádkem.
     */
    private fun continueList(cursor: Int) {
        viewModelScope.launch(Dispatchers.Main) {
            val text = source.text
            if (source.selection != TextRange(cursor) || cursor <= 0 || cursor > text.length || text[cursor - 1] != '\n') return@launch
            continueListInWindow(text, cursor, indentSpaces)?.let(::applyChange)
        }
    }

    private fun scheduleAutosave() {
        autosaveJob?.cancel()
        autosaveJob =
            viewModelScope.launch {
                delay(options.autosaveDelayMs)
                save()
            }
    }

    /** Uloží, pokud je co; při konfliktu čeká na rozhodnutí uživatele (kromě [overwrite]). */
    private suspend fun save(overwrite: Boolean = false) {
        val saver = controller ?: return
        if (!loaded || discarded) return
        if (state.value.conflict != null && !overwrite) return
        val text = currentText
        if (!overwrite && !saver.isDirty(text)) {
            // Změna hlásí „neuloženo“ bez porovnání; text se vrátil k uloženému.
            state.update { if (it.save == SaveStatus.UNSAVED) it.copy(save = SaveStatus.SAVED) else it }
            return
        }
        state.update { it.copy(save = SaveStatus.SAVING) }
        val outcome = withContext(NonCancellable) { saver.save(text, overwrite) }
        val dirtyNow = saver.isDirty(currentText)
        when (outcome) {
            SaveOutcome.Saved, SaveOutcome.Unchanged ->
                state.update { it.copy(save = if (dirtyNow) SaveStatus.UNSAVED else SaveStatus.SAVED, conflict = null) }
            is SaveOutcome.Conflict -> state.update { it.copy(save = SaveStatus.UNSAVED, conflict = outcome.state) }
            is SaveOutcome.Failed -> {
                state.update { it.copy(save = SaveStatus.UNSAVED) }
                eventChannel.trySend(EditorEvent.Error(outcome.error))
            }
        }
        if (dirtyNow && outcome !is SaveOutcome.Conflict && outcome !is SaveOutcome.Failed) scheduleAutosave()
    }

    /** Uložit hned (při odchodu do pozadí, před navigací, z nabídky). */
    fun flush() {
        writeLastNote()
        autosaveJob?.cancel()
        val saver = controller ?: return
        if (!loaded || !saver.isDirty(currentText)) return
        viewModelScope.launch { save() }
    }

    override fun onCleared() {
        val saver = controller ?: return
        if (!loaded || discarded) return
        val text = currentText
        if (!saver.isDirty(text)) return
        val conflict = state.value.conflict
        EditorPersistence.scope.launch {
            val outcome = if (conflict == null) saver.save(text) else SaveOutcome.Conflict(conflict)
            if (outcome is SaveOutcome.Conflict || outcome is SaveOutcome.Failed) {
                // Dialog už nejde ukázat: text se uloží jako kopie vedle poznámky, nic se neztratí.
                saver.saveConflictCopy(text, CoreDates.syncStamp())
            }
        }
    }

    // --- Konflikt a cizí změny -------------------------------------------------------------------

    /** Konflikt: přepsat soubor textem editoru. */
    fun overwrite() {
        state.update { it.copy(conflict = null) }
        viewModelScope.launch { save(overwrite = true) }
    }

    /** Konflikt: načíst verzi z disku (jako úprava, takže jde vrátit tlačítkem Zpět). */
    fun reloadFromDisk() {
        val saver = controller ?: return
        viewModelScope.launch {
            try {
                val note = saver.load()
                replaceText(note.text)
                state.update { it.copy(conflict = null, save = SaveStatus.SAVED) }
                requestHighlight()
            } catch (error: SamarException) {
                eventChannel.trySend(EditorEvent.Error(error))
            }
        }
    }

    /** Konflikt se smazaným souborem: zavřít editor bez uložení. */
    fun closeWithoutSaving() {
        discarded = true
        autosaveJob?.cancel()
        state.update { it.copy(conflict = null) }
        eventChannel.trySend(EditorEvent.Close)
    }

    /** Návrat do aplikace: změnil poznámku jiný program (synchronizace, správce souborů)? */
    fun onResume() {
        // Nastavení se mohlo změnit (obrazovka Nastavení je nad editorem v zásobníku navigace).
        backend?.let { core -> viewModelScope.launch { options = core.editorOptions() } }
        val saver = controller ?: return
        if (!loaded || discarded) return
        embedCache.clear()
        linkCache.clear()
        noteTextCache.clear()
        viewModelScope.launch {
            if (state.value.conflict != null) return@launch
            val external =
                try {
                    saver.checkExternal()
                } catch (error: SamarException) {
                    return@launch
                }
            when (external) {
                ExternalState.MODIFIED ->
                    if (saver.isDirty(currentText)) {
                        state.update { it.copy(conflict = ExternalState.MODIFIED) }
                    } else {
                        try {
                            replaceText(saver.load().text)
                            eventChannel.trySend(EditorEvent.Message(R.string.editor_reloaded_external))
                        } catch (error: SamarException) {
                            eventChannel.trySend(EditorEvent.Error(error))
                        }
                    }
                ExternalState.DELETED -> state.update { it.copy(conflict = ExternalState.DELETED) }
                ExternalState.UNCHANGED, ExternalState.UNKNOWN -> requestHighlight()
            }
        }
    }

    /** Nahradí text novou verzí jen v místě rozdílu (kurzor a historie zůstanou rozumné). */
    private fun replaceText(newText: String) {
        val old = currentText
        val delta = diffTexts(old, newText) ?: return
        source.replace(delta.start, delta.oldEnd, newText.substring(delta.start, delta.newEnd), null)
    }

    // --- Zvýraznění ------------------------------------------------------------------------------

    private fun requestHighlight() {
        highlightRequests.trySend(Unit)
    }

    /**
     * Zvýraznění s debounce; při nepřetržitém psaní nejpozději po [HIGHLIGHT_MAX_WAIT_MS]. Velká
     * poznámka ([SLOW_HIGHLIGHT_CHARS]) se rozebírá řidčeji (rozbor stovek kB trvá desítky ms;
     * úseky z minula se mezitím posouvají s úpravami).
     */
    private suspend fun highlightWorker() {
        for (request in highlightRequests) {
            val large = source.length > SLOW_HIGHLIGHT_CHARS
            val step = if (large) LARGE_HIGHLIGHT_DEBOUNCE_MS else HIGHLIGHT_DEBOUNCE_MS
            val maxWait = if (large) LARGE_HIGHLIGHT_MAX_WAIT_MS else HIGHLIGHT_MAX_WAIT_MS
            var waited = 0L
            do {
                delay(step)
                waited += step
            } while (highlightRequests.tryReceive().isSuccess && waited < maxWait)
            runHighlight()
        }
    }

    private suspend fun runHighlight() {
        val core = backend ?: return
        if (!loaded) return
        // Značka od kopie textu: úpravy během rozboru posunou výsledek na aktuální text.
        val mark = source.track()
        val text = currentText
        try {
            val result = core.highlight(text)
            val embeds = resolveEmbeds(core, text)
            val unresolved = unresolvedLinks(core, text, result)
            // Převod úseků (u velké poznámky desítky tisíc) a index mimo hlavní vlákno.
            val (snapshot, data) =
                withContext(Dispatchers.Default) {
                    val snapshot = HighlightSnapshot.from(text, result, embeds, unresolved)
                    snapshot to decorDataOf(snapshot)
                }
            highlight = snapshot
            val previous = decor
            decor = DecorState(data, mark)
            source.untrack(previous?.mark)
        } catch (error: SamarException) {
            source.untrack(mark)
            // Bez zvýraznění jde psát dál; chyba jádra se ukáže jen jednou při prvním selhání.
            if (highlight == null) eventChannel.trySend(EditorEvent.Error(error))
        }
        try {
            val properties = core.properties(text)
            state.update { it.copy(properties = properties) }
        } catch (error: SamarException) {
            state.update { it.copy(properties = null) }
        }
    }

    /**
     * Odkazy `[[…]]` (jen ty, které zvýrazňovač označil jako odkaz, ne v kódu), jejichž cíl ve
     * vaultu neexistuje. Cíl se zjišťuje přes `linkAt` na samotném odkazu (ne na celém textu),
     * s pamětí podle obsahu závorek a nejvýš [MAX_LINK_CHECKS] nových cílů najednou.
     */
    private suspend fun unresolvedLinks(core: EditorBackend, text: String, result: HighlightResult): List<MatchRun> {
        val candidates =
            withContext(Dispatchers.Default) {
                val covered = BooleanArray(text.length + 1)
                for (span in result.spans) {
                    if (span.style != StyleKind.LINK.wire) continue
                    for (i in span.start.coerceAtLeast(0) until span.end.coerceAtMost(text.length)) covered[i] = true
                }
                wikilinkCandidates(text).filter { covered[(it.start + 2).coerceAtMost(text.length)] }
            }
        var checks = 0
        val out = ArrayList<MatchRun>()
        for (candidate in candidates) {
            val exists =
                linkCache[candidate.target] ?: run {
                    if (checks >= MAX_LINK_CHECKS) return@run null
                    checks++
                    val target =
                        try {
                            core.linkAt(path, "[[${candidate.target}]]", 2)
                        } catch (error: SamarException) {
                            null
                        }
                    // Neznámý výsledek (chyba, není odkaz) se bere jako existující: nic se nezvýrazní.
                    val value = target == null || target.external || target.resolved != null
                    linkCache[candidate.target] = value
                    value
                }
            if (exists == false) out += MatchRun(candidate.start, candidate.end)
        }
        return out
    }

    /**
     * Cesty vložených obrázků přes `linkAt` (s pamětí podle cíle odkazu). Jádru jde jen text
     * vložení (`![[…]]`), ne celá poznámka.
     */
    private suspend fun resolveEmbeds(core: EditorBackend, text: String): List<EmbedRun> =
        withContext(Dispatchers.Default) { embedCandidates(text) }.take(MAX_EMBEDS).mapNotNull { candidate ->
            val resolved =
                if (embedCache.containsKey(candidate.target)) {
                    embedCache[candidate.target]
                } else {
                    val embed = text.substring(candidate.start, candidate.end)
                    val cursor = embed.indexOf(candidate.target).takeIf { it >= 0 } ?: 1
                    val value =
                        try {
                            core.linkAt(path, embed, cursor)?.resolved
                        } catch (error: SamarException) {
                            null
                        }
                    embedCache[candidate.target] = value
                    value
                }
            resolved?.takeIf { isImagePath(it) }?.let { EmbedRun(candidate.start, candidate.end, it) }
        }

    // --- Úpravy ----------------------------------------------------------------------------------

    /** Použije úpravu jako jeden krok historie (Zpět ji vrátí celou). */
    private fun applyChange(change: TextChange) {
        if (!change.fits(source.length)) return
        source.replace(change.start, change.end, change.text, TextRange(change.selectionStart, change.selectionEnd))
    }

    /** Stejná úprava, ale výběr zůstane, kde byl (posunutý přes úpravu). */
    private fun applyKeepingSelection(change: TextChange) {
        val selection = source.selection
        applyChange(change.copy(selectionStart = change.mapOffset(selection.start), selectionEnd = change.mapOffset(selection.end)))
    }

    /** Tlačítko lišty. [tableHeader] = popisek sloupce nové tabulky. */
    fun onTool(tool: EditorTool, tableHeader: String) {
        if (!loaded) return
        when (tool) {
            EditorTool.UNDO -> source.undo()
            EditorTool.REDO -> source.redo()
            else -> {
                val selection = source.selection
                // Úprava na výřezu kolem výběru, ne na kopii celého textu.
                applyToolInWindow(tool, source.text, selection.start, selection.end, indentSpaces, tableHeader)?.let(::applyChange)
            }
        }
    }

    /** Vloží výsledek šablony na kurzor ([cursor] = pozice v [text], `null` = za konec). */
    fun insertTemplate(text: String, cursor: Int?) {
        if (!loaded) return
        val selection = source.selection
        val start = selection.min
        applyChange(TextChange(start, selection.max, text, start + (cursor?.coerceIn(0, text.length) ?: text.length)))
    }

    // --- Úkoly, odkazy, tagy ---------------------------------------------------------------------

    /** Přepne úkol na řádku pozice [offset] podle nastavení vaultu (datum dokončení, opakování). */
    fun toggleTaskAt(offset: Int) {
        if (!loaded) return
        val text = source.text
        val start = lineStartAt(text, offset.coerceIn(0, text.length))
        toggleTaskInLine(start, text.subSequence(start, lineEndAt(text, start)).toString())
    }

    /**
     * Přepne úkol na řádku [line], který v textu začíná na [lineStart] (jádru jde jen ten řádek, ne
     * celý text): datum dokončení, opakování podle nastavení vaultu. Když se řádek mezitím změnil,
     * nic se nestane.
     */
    fun toggleTaskInLine(lineStart: Int, line: String) {
        val core = backend ?: return
        if (!loaded) return
        viewModelScope.launch {
            val edit =
                try {
                    core.toggleTask(line, 0)
                } catch (error: SamarException) {
                    eventChannel.trySend(EditorEvent.Error(error))
                    return@launch
                } ?: return@launch
            if (!source.text.hasLineAt(lineStart, line)) return@launch
            applyKeepingSelection(edit.toChange().shifted(lineStart))
        }
    }

    /** Odkaz na řádku [line] pod pozicí [offset] v řádku; cíl vyřeší jádro. */
    fun openLinkInLine(line: String, offset: Int) = openLinkSource(line, offset)

    /** Holá adresa: do prohlížeče. */
    fun openUrl(url: String) {
        eventChannel.trySend(EditorEvent.OpenUrl(url))
    }

    fun toggleTaskAtCursor() = toggleTaskAt(source.selection.start)

    fun openLinkAtCursor() = openLinkAt(source.selection.start)

    /**
     * Odkaz na pozici [offset]: poznámka → editor, web → prohlížeč, neexistující cíl → nabídka
     * založení. Jádru jde jen řádek s odkazem.
     */
    fun openLinkAt(offset: Int) {
        if (!loaded) return
        val text = source.text
        val start = lineStartAt(text, offset.coerceIn(0, text.length))
        openLinkSource(text.subSequence(start, lineEndAt(text, start)).toString(), offset - start)
    }

    /**
     * Odkaz z režimu čtení: [source] je odkaz jako Markdown (`[[cíl]]` nebo `[x](cíl)`), [offset]
     * pozice uvnitř; cíl vyřeší jádro stejně jako klepnutí na odkaz v textu.
     */
    private fun openLinkSource(source: String, offset: Int) {
        val core = backend ?: return
        if (!loaded || linkJob?.isActive == true) return
        linkJob = viewModelScope.launch {
            val target =
                try {
                    core.linkAt(path, source, offset)
                } catch (error: SamarException) {
                    eventChannel.trySend(EditorEvent.Error(error))
                    return@launch
                } ?: return@launch
            openTarget(core, target)
        }
    }

    /** Otevře vyřešený odkaz: poznámka → editor, web → prohlížeč, neexistující → nabídka založení. */
    private suspend fun openTarget(core: EditorBackend, target: LinkTarget) {
        val text = currentText
        val resolved = target.resolved
        when {
            target.external -> eventChannel.trySend(EditorEvent.OpenUrl(target.target))
            resolved == null -> {
                // Cíl bez složky vznikne podle umístění nových poznámek (`[new-notes]`), jako
                // tlačítko Nová poznámka; bez odpovědi jádra vedle zdrojové poznámky.
                val folder =
                    try {
                        core.newNoteFolder(path)
                    } catch (error: SamarException) {
                        path.substringBeforeLast('/', "")
                    }
                state.update { it.copy(pendingCreate = newNotePathIn(target.target, folder)) }
            }
            resolved == path -> {
                // Odkaz na nadpis nebo blok v téže poznámce: jen posun.
                val line = targetLine(text, target.heading, target.block) ?: return
                goToLine(line)
            }
            resolved.endsWith(".md", ignoreCase = true) -> {
                flush()
                val line = if (target.heading != null || target.block != null) {
                    readVaultFile(resolved)?.let { targetLine(it, target.heading, target.block) }
                } else {
                    null
                }
                eventChannel.trySend(EditorEvent.OpenNote(resolved, line))
            }
            else -> eventChannel.trySend(EditorEvent.OpenAttachment(File(core.root, resolved).path, resolved))
        }
    }

    private fun targetLine(text: String, heading: String?, block: String?): Int? =
        when {
            block != null -> findBlockLine(text, block)
            heading != null -> findHeadingLine(text, heading)
            else -> null
        }

    /**
     * Text jiné poznámky přímo ze souboru (nadpisy pro doplňování a skok na nadpis). Nečte se přes
     * `readNote`, aby jádro nepřepsalo sezení té poznámky, kdyby byla otevřená v jiném editoru.
     */
    private suspend fun readVaultFile(relative: String): String? {
        val root = vaultRoot ?: return null
        noteTextCache[relative]?.let { return it }
        val text =
            withContext(Dispatchers.IO) {
                try {
                    File(root, relative).takeIf { it.isFile }?.readText()
                } catch (error: IOException) {
                    null
                } catch (error: SecurityException) {
                    null
                }
            }
        if (text != null) noteTextCache[relative] = text
        return text
    }

    fun openTag(name: String) {
        eventChannel.trySend(EditorEvent.OpenTag(name))
    }

    /** Založit poznámku z odkazu (s šablonou podle pravidel vaultu) a otevřít ji. */
    fun confirmCreate() {
        val target = state.value.pendingCreate ?: return
        val core = backend ?: return
        state.update { it.copy(pendingCreate = null) }
        viewModelScope.launch {
            try {
                val created =
                    createNoteWithTemplate(
                        path = target,
                        create = { core.createNote(it) },
                        render = { template, notePath -> core.renderTemplate(template, notePath) },
                        save = { notePath, text -> core.saveNote(notePath, text, false) },
                    )
                // Šablona je doplněk: při chybě zůstane poznámka prázdná a chyba se jen ohlásí.
                created.templateProblem?.let { eventChannel.trySend(EditorEvent.Message(R.string.editor_template_failed, listOf(it))) }
                flush()
                eventChannel.trySend(EditorEvent.OpenNote(created.path, null, created.cursor))
            } catch (error: SamarException) {
                if (error.code == ErrorCode.ALREADY_EXISTS) {
                    eventChannel.trySend(EditorEvent.OpenNote(target, null))
                } else {
                    eventChannel.trySend(EditorEvent.Error(error))
                }
            }
        }
    }

    fun dismissCreate() {
        state.update { it.copy(pendingCreate = null) }
    }

    // --- Doplňování ------------------------------------------------------------------------------

    private fun scheduleCompletion() {
        completionJob?.cancel()
        completionJob =
            viewModelScope.launch {
                delay(COMPLETION_DELAY_MS)
                computeCompletion()
            }
    }

    private suspend fun computeCompletion() {
        val core = backend ?: return
        val selection = source.selection
        if (!completionAllowed(loaded, fieldFocused, selection)) {
            state.update { it.copy(completion = null) }
            return
        }
        // Výřez kolem kurzoru (řádky před ním a řádek kurzoru), ne kopie celého textu.
        val live = source.text
        val window = editWindow(live, selection.start, selection.start, linesAfter = 0)
        val part = live.subSequence(window.start, window.end).toString()
        val revision = source.revision
        val local =
            try {
                core.completionAt(part, selection.start - window.start)
            } catch (error: SamarException) {
                null
            }
        if (local == null) {
            state.update { it.copy(completion = null) }
            return
        }
        val completion = local.copy(replaceStart = local.replaceStart + window.start, replaceEnd = local.replaceEnd + window.start)
        val items =
            try {
                suggestionsFor(core, completion) { currentText }
            } catch (error: SamarException) {
                emptyList()
            }
        if (source.selection != selection || source.revision != revision || !fieldFocused) return
        state.update { it.copy(completion = if (items.isEmpty()) null else CompletionUi(completion, items)) }
    }

    private suspend fun suggestionsFor(core: EditorBackend, completion: Completion, text: () -> String): List<SuggestionItem> =
        when (completion.kind) {
            CompletionKind.NOTE ->
                core.suggestLinks(completion.query, MAX_SUGGESTIONS).map { s ->
                    SuggestionItem(
                        label = s.alias ?: s.title,
                        detail = s.path,
                        value = if (s.alias != null) "${s.link}|${s.alias}" else s.link,
                        closing = CompletionClosing.LINK,
                    )
                }
            CompletionKind.TAG ->
                core.suggestTags(completion.query, MAX_SUGGESTIONS).map {
                    SuggestionItem(label = "#${it.name}", detail = it.files.toString(), value = it.name, closing = CompletionClosing.TAG)
                }
            CompletionKind.HEADING ->
                headingsIn(noteTextFor(core, completion.note, text))
                    .filter { it.contains(completion.query, ignoreCase = true) }
                    .distinct()
                    .take(MAX_SUGGESTIONS)
                    .map { SuggestionItem(label = it, detail = null, value = it, closing = CompletionClosing.LINK) }
            CompletionKind.BLOCK ->
                blockIdsIn(noteTextFor(core, completion.note, text))
                    .filter { it.startsWith(completion.query, ignoreCase = true) }
                    .distinct()
                    .take(MAX_SUGGESTIONS)
                    .map { SuggestionItem(label = "^$it", detail = null, value = it, closing = CompletionClosing.LINK) }
            CompletionKind.UNKNOWN -> emptyList()
        }

    /**
     * Text cílové poznámky doplňování nadpisu nebo bloku (prázdné jméno = tato poznámka, [current]
     * dodá kopii jejího textu).
     */
    private suspend fun noteTextFor(core: EditorBackend, note: String, current: () -> String): String {
        if (note.isBlank() || note.equals(noteTitle(path), ignoreCase = true)) return current()
        val suggestions = core.suggestLinks(note, 5)
        val target =
            suggestions.firstOrNull { it.link.equals(note, ignoreCase = true) || it.title.equals(note, ignoreCase = true) }
                ?: suggestions.firstOrNull()
                ?: return ""
        if (target.path == path) return current()
        return readVaultFile(target.path).orEmpty()
    }

    fun applySuggestion(item: SuggestionItem) {
        val completion = state.value.completion?.completion ?: return
        applyChange(completionChange(currentText, completion.replaceStart, completion.replaceEnd, item.value, item.closing))
        state.update { it.copy(completion = null) }
    }

    fun dismissCompletion() {
        completionJob?.cancel()
        state.update { it.copy(completion = null) }
    }

    /** Pole editoru získalo nebo ztratilo fokus (obrazovka; i při odchodu z obrazovky). */
    fun setFieldFocused(focused: Boolean) {
        if (fieldFocused == focused) return
        fieldFocused = focused
        if (focused) scheduleCompletion() else dismissCompletion()
    }

    // --- Vlastnosti a informace ------------------------------------------------------------------

    /** Nastaví vlastnost frontmatteru; [input] `null` ji odebere. Kurzor zůstane, kde byl. */
    fun setProperty(key: String, kind: PropertyKind, input: String?) {
        val core = backend ?: return
        if (!loaded || key.isBlank()) return
        viewModelScope.launch {
            val text = currentText
            val edit =
                try {
                    core.setProperty(text, key.trim(), kind, input)
                } catch (error: SamarException) {
                    eventChannel.trySend(EditorEvent.Error(error))
                    return@launch
                } ?: return@launch
            if (currentText != text) return@launch
            applyKeepingSelection(edit.toChange())
            requestHighlight()
        }
    }

    fun togglePropertiesExpanded() {
        state.update { it.copy(propertiesExpanded = !it.propertiesExpanded) }
    }

    fun openInfo() {
        state.update { it.copy(infoOpen = true, info = NoteInfo()) }
        val core = backend ?: return
        viewModelScope.launch {
            val backlinks =
                try {
                    core.backlinks(path).size
                } catch (error: SamarException) {
                    null
                }
            val outgoing =
                try {
                    core.outgoingLinks(path).size
                } catch (error: SamarException) {
                    null
                }
            state.update { it.copy(info = NoteInfo(backlinks, outgoing)) }
        }
    }

    fun closeInfo() {
        state.update { it.copy(infoOpen = false) }
    }

    // --- Hledání v poznámce ----------------------------------------------------------------------

    private fun currentMatches(): List<MatchRun> = findMatches(currentText, find.query, find.options)

    fun openFind() {
        find = find.copy(open = true)
        refreshFind()
    }

    /**
     * Výskyty hledání pro pole a počet ([findDecor], [findCount]): hledá se mimo hlavní vlákno
     * v kopii textu, úpravy mezitím posune značka. Při psaní s otevřeným hledáním s prodlevou.
     */
    private fun refreshFind(debounce: Boolean = false) {
        findJob?.cancel()
        val current = find
        if (!current.open || current.query.isEmpty()) {
            publishFind(emptyList(), -1, null)
            return
        }
        findJob =
            viewModelScope.launch {
                if (debounce) delay(FIND_DEBOUNCE_MS)
                val mark = source.track()
                val text = currentText
                val matches =
                    try {
                        withContext(Dispatchers.Default) { findMatches(text, current.query, current.options) }
                    } catch (error: kotlinx.coroutines.CancellationException) {
                        source.untrack(mark)
                        throw error
                    }
                publishFind(matches, find.current.takeIf { it in matches.indices } ?: -1, mark)
            }
    }

    /** Nové výskyty pro pole; [mark] = značka od kopie textu, ze které jsou (`null` = aktuální text). */
    private fun publishFind(matches: List<MatchRun>, current: Int, mark: EditMark?) {
        val previous = findDecor
        val tracked = mark ?: if (matches.isEmpty()) null else source.track()
        findDecor = if (matches.isEmpty()) FindDecor.NONE else FindDecor(matches, current, tracked)
        findCount = matches.size
        if (find.current != current) find = find.copy(current = current)
        if (previous.mark !== tracked) source.untrack(previous.mark)
        if (matches.isEmpty() && tracked != null) source.untrack(tracked)
    }

    fun closeFind() {
        findJob?.cancel()
        find = find.copy(open = false, current = -1)
        publishFind(emptyList(), -1, null)
    }

    fun setFindQuery(query: String) {
        find = find.copy(query = query, current = -1)
        findJob?.cancel()
        if (query.isEmpty()) {
            publishFind(emptyList(), -1, null)
            return
        }
        val matches = currentMatches()
        val index = nextMatchIndex(matches, source.selection.min)
        publishFind(matches, index, null)
        if (index >= 0) state.update { it.copy(jump = matches[index].start) }
    }

    fun setReplacement(replacement: String) {
        find = find.copy(replacement = replacement)
    }

    fun toggleCaseSensitive() {
        find = find.copy(options = find.options.copy(caseSensitive = !find.options.caseSensitive), current = -1)
        refreshFind()
    }

    fun toggleWholeWord() {
        find = find.copy(options = find.options.copy(wholeWord = !find.options.wholeWord), current = -1)
        refreshFind()
    }

    fun toggleReplace() {
        find = find.copy(replaceOpen = !find.replaceOpen)
    }

    private fun selectMatch(matches: List<MatchRun>, index: Int) {
        if (index !in matches.indices) return
        val match = matches[index]
        source.select(TextRange(match.start, match.end))
        // EditText kreslí výběr jen s fokusem (ten má lišta hledání): výskyt zvýrazní pole.
        publishFind(matches, index, null)
        state.update { it.copy(jump = match.start) }
    }

    fun findNext() {
        val matches = currentMatches()
        if (matches.isEmpty()) return
        val current = find.current
        val index = if (current in matches.indices) (current + 1) % matches.size else nextMatchIndex(matches, source.selection.min)
        selectMatch(matches, index)
    }

    fun findPrevious() {
        val matches = currentMatches()
        if (matches.isEmpty()) return
        val current = find.current
        val index =
            if (current in matches.indices) (current - 1 + matches.size) % matches.size else previousMatchIndex(matches, source.selection.min)
        selectMatch(matches, index)
    }

    fun replaceCurrent() {
        val matches = currentMatches()
        val match = matches.getOrNull(find.current)
        if (match == null) {
            findNext()
            return
        }
        val replacement = find.replacement
        applyChange(replaceMatch(match, replacement))
        val after = currentMatches()
        val next = after.indexOfFirst { it.start >= match.start + replacement.length }
        if (next >= 0) selectMatch(after, next) else publishFind(after, -1, null)
    }

    fun replaceAll() {
        val matches = currentMatches()
        val change = replaceAllMatches(currentText, matches, find.replacement) ?: return
        applyChange(change)
        publishFind(currentMatches(), -1, null)
        eventChannel.trySend(EditorEvent.Message(R.string.editor_replaced_count, listOf(matches.size)))
    }

    // --- Posun -----------------------------------------------------------------------------------

    fun consumeJump() {
        state.update { it.copy(jump = null) }
    }

    /** Horní řádek okna (pozice začátku řádku) pro obnovení posunu. */
    fun anchor(): Int? = handle.get<Int>(KEY_ANCHOR)

    fun rememberAnchor(offset: Int) {
        handle[KEY_ANCHOR] = offset
        scheduleLastNote()
    }

    // --- Poslední poznámka -----------------------------------------------------------------------

    private fun scheduleLastNote() {
        if (lastNotes == null || !loaded) return
        lastNoteJob?.cancel()
        lastNoteJob =
            viewModelScope.launch {
                delay(LAST_NOTE_DELAY_MS)
                writeLastNote()
            }
    }

    /** Zapíše tuto poznámku a pozici jako naposledy otevřenou (při odchodu do pozadí vždy). */
    fun writeLastNote() {
        val store = lastNotes ?: return
        val root = vaultRoot ?: return
        if (!loaded || discarded) return
        val selection = source.selection
        store.put(root, LastNote(path, selection.start, selection.end, handle.get<Int>(KEY_ANCHOR)))
    }

    // --- Osnova ----------------------------------------------------------------------------------

    fun openOutline() {
        val core = backend ?: return
        state.update { it.copy(outlineOpen = true, outline = null) }
        viewModelScope.launch {
            val headings =
                try {
                    core.headings(currentText)
                } catch (error: SamarException) {
                    eventChannel.trySend(EditorEvent.Error(error))
                    emptyList()
                }
            state.update { it.copy(outline = headings) }
        }
    }

    fun closeOutline() {
        state.update { it.copy(outlineOpen = false) }
    }

    /** Skok na řádek [line] (osnova, odkaz na nadpis): ve čtení posun stránky, ve zdroji kurzor. */
    fun goToLine(line: Int) {
        state.update { it.copy(outlineOpen = false) }
        if (state.value.reading) {
            state.update { it.copy(readingLine = line) }
            return
        }
        val start = lineStartOfIndex(source.text, line)
        source.select(TextRange(start))
        state.update { it.copy(jump = start) }
    }

    // --- Režim čtení -----------------------------------------------------------------------------

    /** Téma pro HTML čtení; změna tématu vykreslí čtení znovu. */
    fun setReadingTheme(diagrams: DiagramTheme, colorArgb: Int) {
        val theme = diagrams to colorArgb
        if (readingTheme == theme) return
        readingTheme = theme
        if (state.value.reading) renderReading()
    }

    /** Přepne zdroj ↔ čtení. Před čtením se poznámka uloží. */
    fun toggleReading() {
        val on = !state.value.reading
        handle[KEY_READING] = on
        state.update { it.copy(reading = on, completion = null, readingHtml = if (on) it.readingHtml else null) }
        if (on) {
            flush()
            renderReading()
        }
    }

    private fun renderReading(debounce: Boolean = false) {
        val core = backend ?: return
        if (!loaded) return
        val (diagrams, color) = readingTheme ?: (DEFAULT_DIAGRAM_THEME to DEFAULT_READING_COLOR)
        readingJob?.cancel()
        readingJob =
            viewModelScope.launch {
                if (debounce) delay(HIGHLIGHT_DEBOUNCE_MS)
                try {
                    val html = core.readingHtml(path, currentText, diagrams, color)
                    state.update { if (it.reading) it.copy(readingHtml = html.html) else it }
                } catch (error: SamarException) {
                    // Čtení nejde vykreslit: zpět na zdroj, chyba v hlášce.
                    handle[KEY_READING] = false
                    state.update { it.copy(reading = false, readingHtml = null) }
                    eventChannel.trySend(EditorEvent.Error(error))
                }
            }
    }

    fun consumeReadingScroll() {
        state.update { it.copy(readingLine = null) }
    }

    /** Klepnutí v režimu čtení (odkaz, tag, zaškrtávátko). */
    fun onReadingAction(action: ReadingAction) {
        when (action) {
            is ReadingAction.WikiLink -> openLinkSource("[[${action.target}]]", 2)
            is ReadingAction.MarkdownLink -> openLinkSource("[x](${action.target})", 1)
            is ReadingAction.Tag -> openTag(action.tag)
            is ReadingAction.External -> eventChannel.trySend(EditorEvent.OpenUrl(action.url))
            is ReadingAction.ToggleTask -> toggleTaskLine(action.line)
        }
    }

    /** Přepne úkol na řádku [line] a hned uloží (režim čtení). */
    private fun toggleTaskLine(line: Int) {
        val core = backend ?: return
        if (!loaded) return
        viewModelScope.launch {
            val text = currentText
            val edit =
                try {
                    core.toggleTask(text, line)
                } catch (error: SamarException) {
                    eventChannel.trySend(EditorEvent.Error(error))
                    return@launch
                } ?: return@launch
            if (currentText != text) return@launch
            applyKeepingSelection(edit.toChange())
            flush()
        }
    }

    // --- Historie verzí, export, přílohy ---------------------------------------------------------

    /** Obnoví verzi z historie jako jednu úpravu (jde vrátit tlačítkem Zpět). */
    fun restoreVersion(text: String) {
        if (!loaded) return
        restoreChange(currentText, text)?.let(::applyChange)
        eventChannel.trySend(EditorEvent.Message(R.string.editor_version_restored))
    }

    fun shareText() {
        if (!loaded) return
        eventChannel.trySend(EditorEvent.ShareText(currentText, noteTitle(path)))
    }

    /** Export do HTML nebo PDF ([command] EXPORT_HTML / EXPORT_PDF) do složky [dir], pak sdílení. */
    fun export(command: EditorCommand, dir: File) {
        val core = backend ?: return
        if (!loaded) return
        val text = currentText
        flush()
        eventChannel.trySend(EditorEvent.Message(R.string.editor_export_running))
        viewModelScope.launch {
            try {
                val (file, mime) =
                    when (command) {
                        EditorCommand.EXPORT_PDF -> {
                            val bytes = core.exportPdf(path, text)
                            val file = File(dir, exportFileName(path, "pdf"))
                            withContext(Dispatchers.IO) { file.writeBytes(bytes) }
                            file to "application/pdf"
                        }
                        else -> {
                            val html = core.exportHtml(path, text)
                            val file = File(dir, exportFileName(path, "html"))
                            withContext(Dispatchers.IO) { file.writeText(html) }
                            file to "text/html"
                        }
                    }
                eventChannel.trySend(EditorEvent.ShareFile(file, mime))
            } catch (error: SamarException) {
                eventChannel.trySend(EditorEvent.Error(error))
            } catch (error: IOException) {
                eventChannel.trySend(EditorEvent.Message(R.string.editor_export_failed))
            }
        }
    }

    fun pickAttachment() {
        if (!loaded) return
        eventChannel.trySend(EditorEvent.PickAttachment)
    }

    /**
     * Vloží přílohu z dočasné kopie [source] (jméno [name]) do složky příloh a embed na kurzor.
     * Dočasná kopie se pak smaže.
     */
    fun insertAttachment(source: File, name: String) {
        val core = backend ?: return
        viewModelScope.launch {
            try {
                if (!loaded) return@launch
                val stored = core.importAttachment(path, source, name)
                val selection = this@EditorViewModel.source.selection
                applyChange(embedInsertion(currentText, selection.min, selection.max, stored.embed))
                eventChannel.trySend(EditorEvent.Message(R.string.editor_attachment_inserted, listOf(stored.path)))
            } catch (error: SamarException) {
                eventChannel.trySend(EditorEvent.Error(error))
            } finally {
                withContext(NonCancellable + Dispatchers.IO) { source.delete() }
            }
        }
    }

    /** Výběr souboru nebo jeho kopie selhaly. */
    fun attachmentFailed() {
        eventChannel.trySend(EditorEvent.Message(R.string.editor_attachment_failed))
    }

    private companion object {
        const val KEY_SELECTION_START = "editor_selection_start"
        const val KEY_SELECTION_END = "editor_selection_end"
        const val KEY_ANCHOR = "editor_anchor"
        const val KEY_READING = "editor_reading"
        const val KEY_WRITING = "editor_writing"
        const val MODE_PROPERTY = "samar-mode"
        const val LAST_NOTE_DELAY_MS = 500L

        /** Barva textu čtení, než obrazovka dodá téma (zelená AMOLED). */
        const val DEFAULT_READING_COLOR = 0xFF00AA00.toInt()

        /** Téma diagramů do první kompozice (AMOLED); obrazovka ho hned nastaví podle palety. */
        val DEFAULT_DIAGRAM_THEME =
            DiagramTheme(dark = true, background = 0xFF000000.toInt(), text = DEFAULT_READING_COLOR, muted = 0xFF008F00.toInt(), accent = 0xFF00FF00.toInt())
        const val HIGHLIGHT_DEBOUNCE_MS = 150L
        const val HIGHLIGHT_MAX_WAIT_MS = 600L
        const val LARGE_HIGHLIGHT_DEBOUNCE_MS = 600L
        const val LARGE_HIGHLIGHT_MAX_WAIT_MS = 3_000L
        const val MAX_LINK_CHECKS = 200
        const val COMPLETION_DELAY_MS = 120L
        const val MAX_SUGGESTIONS = 20
        const val MAX_EMBEDS = 50
        const val FIND_DEBOUNCE_MS = 300L
    }
}
