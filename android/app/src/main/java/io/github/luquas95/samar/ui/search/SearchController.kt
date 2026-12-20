package io.github.luquas95.samar.ui.search

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SearchHit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Stav fulltextového hledání. */
data class SearchState(
    val query: String = "",
    val loading: Boolean = false,
    /** `null` = zatím se nehledalo (prázdný nebo krátký dotaz). */
    val hits: List<SearchHit>? = null,
    val history: List<String> = emptyList(),
    val error: LoadError? = null,
    /** Poznámka se chystá otevřít (dohledává se řádek úryvku). */
    val opening: Boolean = false,
    val open: OpenRequest? = null,
    /** Výsledků je tolik, kolik je limit: shod může být víc („prvních 100“). */
    val limited: Boolean = false,
    /** Výsledek, jehož poznámka mezitím zmizela z disku (odebral se ze seznamu); do dalšího hledání. */
    val removed: String? = null,
) {
    val tooShort: Boolean get() = query.isNotBlank() && query.trim().length < SearchController.MIN_LENGTH

    val showsHistory: Boolean get() = query.isBlank()
}

/**
 * Logika fulltextu: dotaz jde jádru po [debounceMillis] od posledního znaku, nový zruší
 * předchozí. Při otevření výsledku dohledá řádek úryvku, aby editor skočil na místo shody.
 */
class SearchController(
    private val scope: CoroutineScope,
    private val source: () -> SearchSource?,
    private val history: HistoryStore,
    initialQuery: String = "",
    private val debounceMillis: Long = DEBOUNCE_MILLIS,
    private val limit: Int = LIMIT,
) {
    private val runner = LatestRunner(scope)
    private var openJob: Job? = null

    /** Poznámky, které se ukázaly jako smazané mimo aplikaci; index je může ještě chvíli vracet. */
    private val missing = HashSet<String>()
    private val mutableState = MutableStateFlow(SearchState(query = initialQuery))

    val state: StateFlow<SearchState> = mutableState.asStateFlow()

    init {
        loadHistory()
        submit(initialQuery, immediate = true)
    }

    fun onQueryChange(query: String) {
        if (query == mutableState.value.query) return
        mutableState.update { it.copy(query = query) }
        submit(query, immediate = false)
    }

    /** Potvrzení dotazu (klávesa Hledat): hledá hned a zapíše dotaz do historie. */
    fun onSubmit() {
        val query = mutableState.value.query
        rememberQuery(query)
        submit(query, immediate = true)
    }

    /**
     * Ruční obnova (tah dolů, Zkusit znovu): nejdřív srovná index s diskem (stejně jako strom při návratu do aplikace
     * a tažení dolů), aby se našly i poznámky založené nebo změněné mimo aplikaci, pak hledá znovu.
     */
    fun refresh() = submit(mutableState.value.query, immediate = true, syncIndex = true)

    /** Klepnutí na dotaz z historie. */
    fun useHistory(query: String) {
        mutableState.update { it.copy(query = query) }
        rememberQuery(query)
        submit(query, immediate = true)
    }

    fun removeHistory(query: String) {
        val vault = source() ?: return
        val updated = history.recentQueries(vault.root).filter { it != query }
        history.saveRecentQueries(vault.root, updated)
        mutableState.update { it.copy(history = updated) }
    }

    /** Vymaže poslední hledání; vrátí seznam před vymazáním pro [restoreHistory] (prázdný = nic). */
    fun clearHistory(): List<String> {
        val vault = source() ?: return emptyList()
        val previous = history.recentQueries(vault.root)
        history.saveRecentQueries(vault.root, emptyList())
        mutableState.update { it.copy(history = emptyList()) }
        return previous
    }

    /** Akce „Vrátit“ po [clearHistory]: vrátí [previous], dotazy zadané mezitím zůstanou navrchu. */
    fun restoreHistory(previous: List<String>) {
        if (previous.isEmpty()) return
        val vault = source() ?: return
        val updated = RecentList.restore(history.recentQueries(vault.root), previous, RecentList.MAX_QUERIES)
        history.saveRecentQueries(vault.root, updated)
        mutableState.update { it.copy(history = updated) }
    }

    private var resumed = false

    /**
     * Návrat na obrazovku (z editoru): výsledky zadaného dotazu se načtou znovu, protože se
     * poznámky mohly změnit. První volání po otevření obrazovky se přeskočí (hledá `init`).
     */
    fun onResume() {
        if (!resumed) {
            resumed = true
            return
        }
        val query = mutableState.value.query
        if (query.trim().length >= MIN_LENGTH) submit(query, immediate = true)
    }

    /** Otevře výsledek: zapíše dotaz do historie a dohledá řádek úryvku. */
    fun open(hit: SearchHit) {
        rememberQuery(mutableState.value.query)
        openJob?.cancel()
        mutableState.update { it.copy(opening = true) }
        openJob =
            scope.launch {
                val vault = source()
                val text = vault?.readFileText(hit.path)
                if (text == null && vault != null && vault.existingNotes(listOf(hit.path)).isEmpty()) {
                    // Smazaná mimo aplikaci (index o tom ještě neví): neotevírat, odebrat z výsledků.
                    missing += hit.path
                    mutableState.update { state ->
                        state.copy(opening = false, hits = state.hits?.filter { it.path != hit.path }, removed = hit.path)
                    }
                    return@launch
                }
                val line = text?.let { lineOfSnippet(it, hit.snippet) }
                mutableState.update { it.copy(opening = false, open = OpenRequest(hit.path, line)) }
            }
    }

    /** Obrazovka provedla [SearchState.open]. */
    fun onOpened() {
        mutableState.update { it.copy(open = null) }
    }

    private fun rememberQuery(query: String) {
        if (query.trim().length < MIN_LENGTH) return
        val vault = source() ?: return
        val updated = RecentList.pushQuery(history.recentQueries(vault.root), query)
        history.saveRecentQueries(vault.root, updated)
        mutableState.update { it.copy(history = updated) }
    }

    private fun loadHistory() {
        val vault = source() ?: return
        mutableState.update { it.copy(history = history.recentQueries(vault.root)) }
    }

    private fun submit(query: String, immediate: Boolean, syncIndex: Boolean = false) {
        if (query.trim().length < MIN_LENGTH) {
            runner.cancel()
            mutableState.update { it.copy(loading = false, hits = null, error = null, limited = false, removed = null) }
            if (syncIndex) runner.launchLatest { source()?.let { syncQuietly(it) } }
            return
        }
        mutableState.update { it.copy(loading = true, removed = null) }
        runner.launchLatest(if (immediate) 0 else debounceMillis) {
            val vault = source()
            if (vault == null) {
                finish(query) { it.copy(loading = false, hits = null, error = LoadError.NoVault) }
                return@launchLatest
            }
            if (syncIndex) syncQuietly(vault)
            try {
                val found = vault.search(query.trim(), limit)
                val hits = if (missing.isEmpty()) found else found.filter { it.path !in missing }
                finish(query) { it.copy(loading = false, hits = hits, error = null, limited = found.size >= limit) }
            } catch (error: SamarException) {
                finish(query) { it.copy(loading = false, hits = null, error = LoadError.Core(error)) }
            }
        }
    }

    /**
     * Srovná index s diskem (jádro běží mimo hlavní vlákno, [SearchSource.syncIndex]). Chyba
     * srovnání hledání nezastaví: hledá se v indexu, jaký je. Poznámky, které se mezitím na disk
     * vrátily (stejná cesta založená znovu), přestanou být skryté jako smazané.
     */
    private suspend fun syncQuietly(vault: SearchSource) {
        try {
            vault.syncIndex()
        } catch (error: SamarException) {
            return
        }
        if (missing.isNotEmpty()) missing.removeAll(vault.existingNotes(missing.toList()).toSet())
    }

    private inline fun finish(query: String, change: (SearchState) -> SearchState) {
        mutableState.update { if (it.query == query) change(it) else it }
    }

    companion object {
        const val DEBOUNCE_MILLIS = 250L
        const val LIMIT = 100
        const val MIN_LENGTH = 2
    }
}

/** ViewModel hledání; dotaz přežije i ukončení procesu ([SavedStateHandle]). */
class SearchViewModel(
    source: () -> SearchSource?,
    history: HistoryStore,
    private val saved: SavedStateHandle,
) : ViewModel() {
    private val controller =
        SearchController(viewModelScope, source, history, saved.get<String>(KEY_QUERY).orEmpty())

    val state: StateFlow<SearchState> = controller.state

    fun onQueryChange(query: String) {
        saved[KEY_QUERY] = query
        controller.onQueryChange(query)
    }

    fun onSubmit() = controller.onSubmit()

    fun refresh() = controller.refresh()

    fun useHistory(query: String) {
        saved[KEY_QUERY] = query
        controller.useHistory(query)
    }

    fun removeHistory(query: String) = controller.removeHistory(query)

    fun clearHistory(): List<String> = controller.clearHistory()

    fun restoreHistory(previous: List<String>) = controller.restoreHistory(previous)

    fun onResume() = controller.onResume()

    fun open(hit: SearchHit) = controller.open(hit)

    fun onOpened() = controller.onOpened()

    private companion object {
        const val KEY_QUERY = "query"
    }
}
