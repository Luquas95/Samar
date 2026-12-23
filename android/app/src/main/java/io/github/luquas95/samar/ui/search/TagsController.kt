package io.github.luquas95.samar.ui.search

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.TagCount
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class TagsState(
    val tags: Load<List<TagCount>> = Load.Loading,
    val tree: List<TagNode> = emptyList(),
    /** Řádky k zobrazení (strom podle [expanded], nebo filtrovaný plochý seznam). */
    val rows: List<TagRow> = emptyList(),
    val expanded: Set<String> = emptySet(),
    val filter: String = "",
    /** Vybraný tag, jehož poznámky se ukazují. */
    val selected: String? = null,
    val notes: Load<List<String>> = Load.Ready(emptyList()),
)

/** Logika záložky Tagy na obrazovce Hledání: strom tagů s počty a poznámky vybraného tagu. */
class TagsController(
    private val scope: CoroutineScope,
    private val source: () -> SearchSource?,
    initialTag: String? = null,
    initialExpanded: Set<String> = emptySet(),
    initialFilter: String = "",
    /** Volá se po každé změně rozbalení, výběru nebo filtru (uložení stavu). */
    private val onPersist: (TagsState) -> Unit = {},
) {
    private val mutableState: MutableStateFlow<TagsState>
    private var tagsJob: Job? = null
    private var notesJob: Job? = null

    val state: StateFlow<TagsState>

    init {
        val tag = initialTag?.let(::normalizeTag)?.takeIf { it.isNotEmpty() }
        val expanded = if (tag != null) initialExpanded + ancestorsOf(tag) else initialExpanded
        mutableState = MutableStateFlow(TagsState(expanded = expanded, filter = initialFilter, selected = tag))
        state = mutableState.asStateFlow()
        refresh()
    }

    fun refresh() {
        tagsJob?.cancel()
        mutableState.update { it.copy(tags = Load.Loading) }
        tagsJob =
            scope.launch {
                val vault = source()
                val result: Load<List<TagCount>> =
                    if (vault == null) {
                        Load.Failed(LoadError.NoVault)
                    } else {
                        try {
                            Load.Ready(vault.tags())
                        } catch (error: SamarException) {
                            Load.Failed(LoadError.Core(error))
                        }
                    }
                val tree = result.valueOrNull?.let(::buildTagTree).orEmpty()
                mutableState.update { recompute(it.copy(tags = result, tree = tree)) }
            }
        mutableState.value.selected?.let(::loadNotes)
    }

    /** Rozbalí nebo sbalí uzel [name]. */
    fun toggle(name: String) {
        mutableState.update {
            val expanded = if (name in it.expanded) it.expanded - name else it.expanded + name
            recompute(it.copy(expanded = expanded))
        }
        onPersist(mutableState.value)
    }

    fun setFilter(filter: String) {
        mutableState.update { recompute(it.copy(filter = filter)) }
        onPersist(mutableState.value)
    }

    /** Vybere tag a načte jeho poznámky (včetně vnořených tagů). */
    fun select(name: String) {
        val tag = normalizeTag(name)
        if (tag.isEmpty()) return
        mutableState.update { it.copy(selected = tag) }
        onPersist(mutableState.value)
        loadNotes(tag)
    }

    /**
     * Vybere tag [name], jen když ve vaultu je (i jako rodič vnořeného tagu, bez ohledu na
     * velikost písmen); vrátí, jestli vybral. Řádek „Zobrazit tag“ na záložce Text.
     */
    fun selectIfExists(name: String): Boolean {
        val tag = findTag(mutableState.value.tags.valueOrNull.orEmpty(), name) ?: return false
        select(tag)
        return true
    }

    fun clearSelection() {
        notesJob?.cancel()
        mutableState.update { it.copy(selected = null, notes = Load.Ready(emptyList())) }
        onPersist(mutableState.value)
    }

    private fun loadNotes(tag: String) {
        notesJob?.cancel()
        mutableState.update { it.copy(notes = Load.Loading) }
        notesJob =
            scope.launch {
                val vault = source()
                val result: Load<List<String>> =
                    if (vault == null) {
                        Load.Failed(LoadError.NoVault)
                    } else {
                        try {
                            Load.Ready(vault.notesWithTag(tag).sortedWith(String.CASE_INSENSITIVE_ORDER))
                        } catch (error: SamarException) {
                            Load.Failed(LoadError.Core(error))
                        }
                    }
                mutableState.update { if (it.selected == tag) it.copy(notes = result) else it }
            }
    }

    private fun recompute(state: TagsState): TagsState {
        val tags = state.tags.valueOrNull.orEmpty()
        val rows =
            if (state.filter.isBlank()) visibleRows(state.tree, state.expanded) else filterRows(tags, state.filter)
        return state.copy(rows = rows)
    }
}

/** ViewModel tagů; rozbalení, filtr a výběr přežijí i ukončení procesu ([SavedStateHandle]). */
class TagsViewModel(
    source: () -> SearchSource?,
    initialTag: String?,
    private val saved: SavedStateHandle,
) : ViewModel() {
    private val controller =
        TagsController(
            scope = viewModelScope,
            source = source,
            initialTag = saved.get<String>(KEY_SELECTED) ?: initialTag?.takeUnless { saved.contains(KEY_SELECTED_SET) },
            initialExpanded = saved.get<ArrayList<String>>(KEY_EXPANDED)?.toSet().orEmpty(),
            initialFilter = saved.get<String>(KEY_FILTER).orEmpty(),
            onPersist = { state ->
                saved[KEY_EXPANDED] = ArrayList(state.expanded)
                saved[KEY_FILTER] = state.filter
                saved[KEY_SELECTED] = state.selected
                saved[KEY_SELECTED_SET] = true
            },
        )

    val state: StateFlow<TagsState> = controller.state

    fun refresh() = controller.refresh()

    fun toggle(name: String) = controller.toggle(name)

    fun setFilter(filter: String) = controller.setFilter(filter)

    fun select(name: String) = controller.select(name)

    fun selectIfExists(name: String): Boolean = controller.selectIfExists(name)

    fun clearSelection() = controller.clearSelection()

    private companion object {
        const val KEY_EXPANDED = "expanded"
        const val KEY_FILTER = "filter"
        const val KEY_SELECTED = "selected"

        /** Výběr už uživatel změnil (po obnovení se nemá vrátit tag z cíle navigace). */
        const val KEY_SELECTED_SET = "selected_set"
    }
}
