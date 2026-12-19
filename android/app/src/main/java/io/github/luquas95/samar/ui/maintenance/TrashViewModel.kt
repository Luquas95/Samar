package io.github.luquas95.samar.ui.maintenance

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.OrphanHistory
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.TrashItem
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Fáze načítání obrazovek údržby. */
enum class MaintenancePhase { WAITING_VAULT, LOADING, READY, FAILED }

/** Potvrzení nevratné akce v koši. */
sealed interface TrashConfirm {
    data class PurgeItem(val path: String) : TrashConfirm

    data class ForgetOrphan(val path: String) : TrashConfirm

    /** Vysypat koš i historii smazaných poznámek. */
    data object EmptyAll : TrashConfirm
}

/** Výsledek poslední akce k ohlášení (jednorázově, pak [TrashViewModel.messageShown]). */
sealed interface TrashMessage {
    /**
     * Obnoveno na [path]; obrazovka nabídne Otevřít. [renamedFrom] = původní cesta, když byla
     * obsazená a položka dostala volný název (`Kos 1.md`); jinak `null`.
     */
    data class Restored(val path: String, val renamedFrom: String? = null) : TrashMessage

    data class Failed(val text: String) : TrashMessage
}

data class TrashUiState(
    val phase: MaintenancePhase = MaintenancePhase.WAITING_VAULT,
    val trash: List<TrashItem> = emptyList(),
    val orphans: List<OrphanHistory> = emptyList(),
    /** Modul `history` zapnutý: ukazuje se i historie smazaných poznámek. */
    val historyOn: Boolean = true,
    val busy: Boolean = false,
    val loadError: String? = null,
    val confirm: TrashConfirm? = null,
    val message: TrashMessage? = null,
) {
    /** Historie smazaných, jak se ukazuje (vypnutý modul `history` = nic). */
    val shownOrphans: List<OrphanHistory> get() = if (historyOn) orphans else emptyList()

    val isEmpty: Boolean get() = trash.isEmpty() && shownOrphans.isEmpty()
}

/**
 * Koš vaultu (`.samar/trash`) a historie smazaných poznámek, jako pohled „Smazané a historie“
 * na desktopu: obnova, trvalé smazání, vysypání. [vaults] = otevřený vault, [modules] = zapnuté
 * moduly (`VaultManager.modules`).
 */
class TrashViewModel(
    vaults: Flow<MaintenanceBackend?>,
    modules: Flow<Set<String>?>,
) : ViewModel() {
    private val mutable = MutableStateFlow(TrashUiState())
    val state: StateFlow<TrashUiState> = mutable.asStateFlow()

    private var backend: MaintenanceBackend? = null

    init {
        viewModelScope.launch {
            vaults.collectLatest { next ->
                backend = next
                if (next == null) {
                    mutable.update { TrashUiState(historyOn = it.historyOn) }
                } else {
                    load(next)
                }
            }
        }
        viewModelScope.launch {
            modules.collectLatest { enabled ->
                mutable.update { it.copy(historyOn = ModuleIds.on(enabled, ModuleIds.HISTORY)) }
            }
        }
    }

    private suspend fun load(target: MaintenanceBackend) {
        if (mutable.value.phase != MaintenancePhase.READY) {
            mutable.update { it.copy(phase = MaintenancePhase.LOADING, loadError = null) }
        }
        try {
            val items = target.deletedItems()
            if (backend != target) return
            mutable.update {
                it.copy(phase = MaintenancePhase.READY, trash = items.trash, orphans = items.orphans, loadError = null)
            }
        } catch (error: SamarException) {
            mutable.update { it.copy(phase = MaintenancePhase.FAILED, loadError = error.message.orEmpty()) }
        }
    }

    fun reload() {
        val target = backend ?: return
        viewModelScope.launch { load(target) }
    }

    /** Spustí akci nad vaultem (jedna najednou), pak seznam načte znovu. */
    private fun operation(block: suspend (MaintenanceBackend) -> TrashMessage?) {
        val target = backend ?: return
        if (mutable.value.busy) return
        mutable.update { it.copy(busy = true, confirm = null) }
        viewModelScope.launch {
            val message =
                try {
                    block(target)
                } catch (error: SamarException) {
                    TrashMessage.Failed(error.message.orEmpty())
                }
            load(target)
            mutable.update { it.copy(busy = false, message = message ?: it.message) }
        }
    }

    fun restore(item: TrashItem) = operation { restored(item.path, it.restoreTrashed(item.path)) }

    fun restoreOrphan(history: OrphanHistory) = operation { restored(history.path, it.restoreOrphan(history.path)) }

    private fun restored(original: String, result: String): TrashMessage =
        TrashMessage.Restored(result, renamedFrom = original.takeIf { it != result })

    fun askPurge(item: TrashItem) {
        mutable.update { it.copy(confirm = TrashConfirm.PurgeItem(item.path)) }
    }

    fun askForget(history: OrphanHistory) {
        mutable.update { it.copy(confirm = TrashConfirm.ForgetOrphan(history.path)) }
    }

    fun askEmpty() {
        mutable.update { it.copy(confirm = TrashConfirm.EmptyAll) }
    }

    fun dismissConfirm() {
        mutable.update { it.copy(confirm = null) }
    }

    /** Provede potvrzenou akci. */
    fun confirm() {
        when (val confirm = mutable.value.confirm ?: return) {
            is TrashConfirm.PurgeItem -> operation { target ->
                target.purgeTrashed(confirm.path)
                null
            }
            is TrashConfirm.ForgetOrphan -> operation { target ->
                target.forgetHistory(confirm.path)
                null
            }
            TrashConfirm.EmptyAll -> operation { target ->
                target.purgeTrashed(null)
                null
            }
        }
    }

    fun messageShown() {
        mutable.update { it.copy(message = null) }
    }

    /** Vezme zprávu k ohlášení (jen jednou: další volání vrátí `null`, dokud nepřijde nová). */
    fun takeMessage(): TrashMessage? {
        var taken: TrashMessage? = null
        mutable.update {
            taken = it.message
            it.copy(message = null)
        }
        return taken
    }
}
