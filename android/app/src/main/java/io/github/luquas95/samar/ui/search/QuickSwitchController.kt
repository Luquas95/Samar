package io.github.luquas95.samar.ui.search

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SwitchHit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** Stav rychlého otevření. Prázdný dotaz ukazuje [recent], jinak [hits]. */
data class QuickSwitchState(
    val query: String = "",
    val loading: Boolean = false,
    val hits: List<SwitchHit> = emptyList(),
    val recent: List<String> = emptyList(),
    val error: LoadError? = null,
) {
    val showsRecent: Boolean get() = query.isBlank()

    /** Co otevřít klávesou Enter: první výsledek, u prázdného dotazu první nedávná poznámka. */
    val firstTarget: String?
        get() = if (showsRecent) recent.firstOrNull() else hits.firstOrNull()?.path
}

/**
 * Logika rychlého otevření (fuzzy podle cesty). Dotaz se posílá jádru po [debounceMillis]
 * od posledního znaku; nový dotaz předchozí zruší.
 */
class QuickSwitchController(
    scope: CoroutineScope,
    private val source: () -> SearchSource?,
    private val history: HistoryStore,
    initialQuery: String = "",
    private val debounceMillis: Long = DEBOUNCE_MILLIS,
    private val limit: Int = LIMIT,
) {
    private val runner = LatestRunner(scope)
    private val mutableState = MutableStateFlow(QuickSwitchState(query = initialQuery))

    val state: StateFlow<QuickSwitchState> = mutableState.asStateFlow()

    init {
        submit(initialQuery, immediate = true)
    }

    fun onQueryChange(query: String) {
        if (query == mutableState.value.query) return
        mutableState.update { it.copy(query = query) }
        submit(query, immediate = false)
    }

    /** Znovu načte aktuální dotaz (po chybě nebo po návratu na obrazovku). */
    fun refresh() = submit(mutableState.value.query, immediate = true)

    /** Poznámka se otevírá: zapíše se mezi nedávné. */
    fun onOpen(path: String) {
        val vault = source() ?: return
        val updated = RecentList.push(history.recentNotes(vault.root), path, RecentList.MAX_NOTES)
        history.saveRecentNotes(vault.root, updated)
        mutableState.update { it.copy(recent = updated) }
    }

    fun removeRecent(path: String) {
        val vault = source() ?: return
        val updated = history.recentNotes(vault.root).filter { it != path }
        history.saveRecentNotes(vault.root, updated)
        mutableState.update { it.copy(recent = updated) }
    }

    /** Vymaže nedávné poznámky; vrátí seznam před vymazáním pro [restoreRecent] (prázdný = nic). */
    fun clearRecent(): List<String> {
        val vault = source() ?: return emptyList()
        val previous = history.recentNotes(vault.root)
        history.saveRecentNotes(vault.root, emptyList())
        mutableState.update { it.copy(recent = emptyList()) }
        return previous
    }

    /** Akce „Vrátit“ po [clearRecent]: vrátí [previous], poznámky otevřené mezitím zůstanou navrchu. */
    fun restoreRecent(previous: List<String>) {
        if (previous.isEmpty()) return
        val vault = source() ?: return
        val updated = RecentList.restore(history.recentNotes(vault.root), previous, RecentList.MAX_NOTES)
        history.saveRecentNotes(vault.root, updated)
        mutableState.update { it.copy(recent = updated) }
    }

    private fun submit(query: String, immediate: Boolean) {
        if (query.isBlank()) {
            loadRecent()
            return
        }
        mutableState.update { it.copy(loading = true) }
        runner.launchLatest(if (immediate) 0 else debounceMillis) {
            val vault = source()
            if (vault == null) {
                finish(query) { it.copy(loading = false, hits = emptyList(), error = LoadError.NoVault) }
                return@launchLatest
            }
            try {
                val hits = vault.quickSwitch(query.trim(), limit)
                finish(query) { it.copy(loading = false, hits = hits, error = null) }
            } catch (error: SamarException) {
                finish(query) { it.copy(loading = false, hits = emptyList(), error = LoadError.Core(error)) }
            }
        }
    }

    private fun loadRecent() {
        mutableState.update { it.copy(loading = false, hits = emptyList(), error = null) }
        runner.launchLatest {
            val vault = source()
            if (vault == null) {
                mutableState.update { it.copy(recent = emptyList(), error = LoadError.NoVault) }
                return@launchLatest
            }
            val stored = history.recentNotes(vault.root)
            val existing = vault.existingNotes(stored)
            if (existing.size != stored.size) history.saveRecentNotes(vault.root, existing)
            mutableState.update { it.copy(recent = existing, error = null) }
        }
    }

    /** Výsledek se použije, jen když mezitím nepřišel jiný dotaz. */
    private inline fun finish(query: String, change: (QuickSwitchState) -> QuickSwitchState) {
        mutableState.update { if (it.query == query) change(it) else it }
    }

    companion object {
        const val DEBOUNCE_MILLIS = 80L
        const val LIMIT = 50
    }
}

/** ViewModel rychlého otevření; dotaz přežije i ukončení procesu ([SavedStateHandle]). */
class QuickSwitchViewModel(
    source: () -> SearchSource?,
    history: HistoryStore,
    private val saved: SavedStateHandle,
) : ViewModel() {
    private val controller =
        QuickSwitchController(viewModelScope, source, history, saved.get<String>(KEY_QUERY).orEmpty())

    val state: StateFlow<QuickSwitchState> = controller.state

    fun onQueryChange(query: String) {
        saved[KEY_QUERY] = query
        controller.onQueryChange(query)
    }

    fun refresh() = controller.refresh()

    fun onOpen(path: String) = controller.onOpen(path)

    fun removeRecent(path: String) = controller.removeRecent(path)

    fun clearRecent(): List<String> = controller.clearRecent()

    fun restoreRecent(previous: List<String>) = controller.restoreRecent(previous)

    private companion object {
        const val KEY_QUERY = "query"
    }
}
