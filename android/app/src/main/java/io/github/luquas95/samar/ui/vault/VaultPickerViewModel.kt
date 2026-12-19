package io.github.luquas95.samar.ui.vault

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Stav oprávnění k úložišti, jak ho naposledy zjistila obrazovka. */
enum class PermissionStatus { UNKNOWN, GRANTED, DENIED }

/** Naposledy otevřený vault; [available] = složka na disku existuje. */
data class RecentVault(val path: String, val name: String, val available: Boolean)

/** Dialog výběru vaultu. */
sealed interface PickerDialog {
    /** Nová složka v procházené složce. */
    data class NewFolder(val name: String = "", val error: UiMessage? = null) : PickerDialog
}

data class VaultPickerUiState(
    val permission: PermissionStatus = PermissionStatus.UNKNOWN,
    val recent: List<RecentVault> = emptyList(),
    /** Procházená složka (absolutní cesta). */
    val browsePath: String = "",
    val storageRoot: String = "",
    val folders: List<FolderItem> = emptyList(),
    val browseLoading: Boolean = false,
    val browseError: UiMessage? = null,
    /** Vault, který se právě otevírá (ukazuje se průběh). */
    val opening: String? = null,
    val dialog: PickerDialog? = null,
    val notices: List<Notice> = emptyList(),
    /** Otevřený vault, na který má obrazovka přejít (jednorázově, pak [VaultPickerViewModel.navigated]). */
    val openedRoot: String? = null,
) {
    val atStorageRoot: Boolean get() = browsePath == storageRoot
    val browseName: String get() = browsePath.substringAfterLast('/')
}

/**
 * Výběr vaultu: naposledy otevřené vaulty, procházení úložiště, založení složky a otevření.
 * Při prvním udělení oprávnění otevře naposledy použitý vault ([VaultHistory.last]).
 */
class VaultPickerViewModel(
    private val session: VaultSession,
    private val history: VaultHistory,
    private val folders: LocalFolders,
) : ViewModel() {
    private val state = MutableStateFlow(VaultPickerUiState(storageRoot = folders.storageRoot))
    val uiState: StateFlow<VaultPickerUiState> = state.asStateFlow()

    private var autoOpenTried = false
    private var caseFixed = false
    private var browseJob: Job? = null
    private var noticeId = 0L

    init {
        val open = session.currentNow()
        if (open != null) {
            // Vault už je otevřený (návrat na výběr bez zavření): rovnou na strom.
            state.update { it.copy(openedRoot = open.root) }
            autoOpenTried = true
        }
        val start = history.lastBrowse?.takeIf { isInsideStorage(it) && folders.isDirectory(it) } ?: folders.storageRoot
        state.update { it.copy(browsePath = start, recent = loadRecent()) }
    }

    /** Obrazovka zjistila stav oprávnění (při startu a po každém návratu do aplikace). */
    fun onPermissionChecked(granted: Boolean) {
        val previous = state.value.permission
        val status = if (granted) PermissionStatus.GRANTED else PermissionStatus.DENIED
        state.update { it.copy(permission = status, recent = if (granted) loadRecent() else it.recent) }
        if (!granted) return
        if (previous != PermissionStatus.GRANTED) refreshBrowse()
        maybeAutoOpen()
        fixStoredCase()
    }

    /**
     * Uložené cesty (nedávné vaulty, procházená složka) se skutečnou velikostí písmen: starší verze
     * mohla uložit třeba `…/documents/Vault` místo `…/Documents/Vault`. Jednou za život obrazovky,
     * mimo hlavní vlákno ([LocalFolders.realPath]); pořadí nedávných i rozbalené složky zůstanou.
     */
    private fun fixStoredCase() {
        if (caseFixed) return
        caseFixed = true
        viewModelScope.launch {
            val recent = history.recent()
            val fixed = recent.map { folders.realPath(it) }
            if (fixed != recent) {
                val last = history.last
                for ((old, new) in recent.zip(fixed).reversed()) {
                    if (old != new) {
                        if (history.expanded(new).isEmpty()) history.setExpanded(new, history.expanded(old))
                        history.removeRecent(old)
                    }
                    history.addRecent(new)
                }
                // removeRecent zapomene i naposledy otevřený vault: vrátit pod opravenou cestou
                // (pokud ho mezitím nepřepsalo otevření vaultu).
                val current = history.last
                if (last != null && (current == null || current == last)) {
                    history.last = fixed.getOrNull(recent.indexOf(last)) ?: last
                }
                state.update { it.copy(recent = loadRecent()) }
            }
            val browse = history.lastBrowse
            if (browse != null) {
                val real = folders.realPath(browse)
                if (real != browse) history.lastBrowse = real
            }
        }
    }

    private fun maybeAutoOpen() {
        if (autoOpenTried) return
        autoOpenTried = true
        val last = history.last ?: return
        if (folders.isDirectory(last)) openVault(last)
    }

    fun openVault(path: String) {
        if (state.value.opening != null) return
        if (normalize(path) == normalize(folders.storageRoot)) {
            notify(UiMessage.Res(R.string.vault_picker_root_not_allowed))
            return
        }
        state.update { it.copy(opening = path) }
        viewModelScope.launch {
            try {
                // Uloženou cestu (i starou, např. s malým `documents`) srovnat se skutečnou.
                val real = folders.realPath(path)
                val vault = session.open(real)
                if (real != path) {
                    // Rozbalené složky stromu patří k cestě vaultu: převzít je pod skutečnou cestou.
                    if (history.expanded(real).isEmpty()) history.setExpanded(real, history.expanded(path))
                    history.removeRecent(path)
                }
                history.addRecent(vault.root)
                history.last = vault.root
                state.update { it.copy(opening = null, openedRoot = vault.root, recent = loadRecent()) }
            } catch (error: SamarException) {
                state.update { it.copy(opening = null, recent = loadRecent()) }
                notify(UiMessage.of(error))
                if (error.code == ErrorCode.NOT_FOUND && history.last == path) history.last = null
            }
        }
    }

    /** Obrazovka přešla na strom. */
    fun navigated() {
        state.update { it.copy(openedRoot = null) }
    }

    fun removeRecent(path: String) {
        history.removeRecent(path)
        state.update { it.copy(recent = loadRecent()) }
    }

    fun browse(path: String) {
        if (!isInsideStorage(path)) return
        state.update { it.copy(browsePath = path) }
        history.lastBrowse = path
        refreshBrowse()
    }

    /** O úroveň výš; vrátí false, když už je procházení v kořeni úložiště. */
    fun browseUp(): Boolean {
        val current = state.value.browsePath
        if (current == folders.storageRoot) return false
        val parent = current.substringBeforeLast('/', missingDelimiterValue = folders.storageRoot)
        browse(if (isInsideStorage(parent)) parent else folders.storageRoot)
        return true
    }

    fun refreshBrowse() {
        val path = state.value.browsePath
        browseJob?.cancel()
        state.update { it.copy(browseLoading = true, browseError = null) }
        browseJob =
            viewModelScope.launch {
                try {
                    val items = folders.list(path)
                    state.update { it.copy(folders = items, browseLoading = false) }
                } catch (error: FolderException) {
                    state.update {
                        it.copy(folders = emptyList(), browseLoading = false, browseError = UiMessage.Res(error.problem.messageRes()))
                    }
                }
            }
    }

    fun showNewFolder() {
        state.update { it.copy(dialog = PickerDialog.NewFolder()) }
    }

    fun onNewFolderName(name: String) {
        state.update { current ->
            val dialog = current.dialog as? PickerDialog.NewFolder ?: return@update current
            current.copy(dialog = dialog.copy(name = name, error = null))
        }
    }

    fun dismissDialog() {
        state.update { it.copy(dialog = null) }
    }

    /** Založí složku; s [openAsVault] ji rovnou otevře jako nový vault, jinak do ní vejde. */
    fun confirmNewFolder(openAsVault: Boolean) {
        val dialog = state.value.dialog as? PickerDialog.NewFolder ?: return
        val problem = VaultPaths.validateName(dialog.name)
        if (problem != null) {
            state.update { it.copy(dialog = dialog.copy(error = UiMessage.Res(problem.messageRes()))) }
            return
        }
        val parent = state.value.browsePath
        viewModelScope.launch {
            try {
                val created = folders.create(parent, dialog.name.trim())
                state.update { it.copy(dialog = null) }
                if (openAsVault) {
                    refreshBrowse()
                    openVault(created)
                } else {
                    browse(created)
                }
            } catch (error: FolderException) {
                state.update { current ->
                    val open = current.dialog as? PickerDialog.NewFolder ?: return@update current
                    current.copy(dialog = open.copy(error = UiMessage.Res(error.problem.messageRes())))
                }
            }
        }
    }

    fun noticeShown(id: Long) {
        state.update { current -> current.copy(notices = current.notices.filterNot { it.id == id }) }
    }

    private fun notify(message: UiMessage) {
        val notice = Notice(++noticeId, message)
        state.update { it.copy(notices = it.notices + notice) }
    }

    private fun loadRecent(): List<RecentVault> =
        history.recent().map { path ->
            RecentVault(path = path, name = path.trimEnd('/').substringAfterLast('/'), available = folders.isDirectory(path))
        }

    private fun normalize(path: String): String = VaultPaths.normalizeAbsolute(path)

    private fun isInsideStorage(path: String): Boolean {
        val root = normalize(folders.storageRoot)
        val target = normalize(path)
        return target == root || target.startsWith("$root/")
    }
}
