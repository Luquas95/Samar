package io.github.luquas95.samar.ui.vault

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.EntryKind
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.RenamePlan
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.TreeEntry
import io.github.luquas95.samar.core.TreeSort
import io.github.luquas95.samar.ui.common.LastNoteStore
import io.github.luquas95.samar.ui.common.createNoteWithTemplate
import java.io.File
import java.time.LocalDate
import java.time.LocalDateTime
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Co přišlo z jiné aplikace, převedené na data bez Androidu (viz `IncomingRequests.kt`). */
sealed interface IncomingRequest {
    /** Soubor na disku (absolutní cesta): ve vaultu se otevře, mimo vault se nabídne kopie. */
    data class OpenPath(val path: String) : IncomingRequest

    /** `content://`, který nejde převést na cestu: zkopírovat do vaultu. */
    data class ImportContent(val uri: String) : IncomingRequest

    data class ShareText(val text: String, val subject: String?) : IncomingRequest
}

/** Kam má obrazovka stromu přejít (jednorázově, pak [FilesViewModel.navigated]). */
sealed interface FilesTarget {
    /** [cursor] = kam postavit kurzor (UTF-16, značka `{{cursor}}` šablony právě založené poznámky). */
    data class OpenNote(val path: String, val cursor: Int? = null) : FilesTarget

    /** Soubor, který Samar neupravuje: otevřít v jiné aplikaci (absolutní cesta). */
    data class OpenExternal(val absolutePath: String) : FilesTarget

    /** Vault je zavřený a nejde znovu otevřít: zpět na výběr. */
    data object VaultPicker : FilesTarget
}

/** Druh dialogu se jménem. */
enum class NameAction { NEW_NOTE, NEW_FOLDER, RENAME }

/** Dialogy stromu. Stav je ve ViewModelu, takže přežijí otočení obrazovky. */
sealed interface FilesDialog {
    /** Nabídka akcí položky (dlouhé podržení). */
    data class EntryMenu(val entry: TreeEntry) : FilesDialog

    /** Zadání jména: nová poznámka nebo složka v [parent], nebo přejmenování [entry]. */
    data class Name(
        val action: NameAction,
        val parent: String,
        val entry: TreeEntry? = null,
        val name: String = "",
        val error: UiMessage? = null,
    ) : FilesDialog

    /** Výběr cílové složky přesunu; [targets] `null` = načítá se. */
    data class Move(val entry: TreeEntry, val targets: List<String>? = null) : FilesDialog

    /** Potvrzení přejmenování nebo přesunu, které změní odkazy v jiných poznámkách. */
    data class ConfirmRename(val plan: RenamePlan, val isFolder: Boolean, val updateLinks: Boolean = true) : FilesDialog

    /** Potvrzení smazání; [direct] = maže se přímo, bez koše Samaru a bez „Vrátit“. */
    data class ConfirmTrash(val entry: TreeEntry, val direct: Boolean = false) : FilesDialog

    data class Sort(val current: TreeSort) : FilesDialog

    data class Warnings(val warnings: List<String>) : FilesDialog

    data object ConfirmRebuild : FilesDialog

    /** Kopie souboru z jiné aplikace do vaultu. */
    data class Import(
        val text: String,
        val name: String,
        val folder: String = "",
        val folders: List<String> = emptyList(),
        val error: UiMessage? = null,
    ) : FilesDialog

    /** Sdílený text: nová poznámka ([name] v [folder]), nebo připojení k denní poznámce. */
    data class ShareText(
        val text: String,
        val name: String,
        val folder: String = "",
        val folders: List<String> = emptyList(),
        val error: UiMessage? = null,
    ) : FilesDialog
}

data class FilesUiState(
    val vaultName: String = "",
    val vaultRoot: String = "",
    val warnings: List<String> = emptyList(),
    /** První načtení stromu (celá obrazovka čeká). */
    val loading: Boolean = true,
    /** Obnovení stromu na pozadí (strom zůstává vidět). */
    val refreshing: Boolean = false,
    val entries: List<TreeEntry> = emptyList(),
    val expanded: Set<String> = emptySet(),
    val sort: TreeSort = TreeSort.NAME_ASC,
    /** Strom nejde načíst vůbec (ukazuje se místo stromu s tlačítkem Zkusit znovu). */
    val loadError: UiMessage? = null,
    /** Operace se soubory právě běží. */
    val busy: Boolean = false,
    val dialog: FilesDialog? = null,
    /** Naposledy otevřená poznámka (ve stromu zvýrazněná, STR-3); `null` = žádná. */
    val activeNote: String? = null,
    /** Maže se přímo, bez koše Samaru (volba „Kam mazat“); mění texty mazání. */
    val deletesDirectly: Boolean = false,
    val notices: List<Notice> = emptyList(),
    val target: FilesTarget? = null,
) {
    val hasVault: Boolean get() = vaultRoot.isNotEmpty()
}

/**
 * Domovská poznámka (`homepage`) se otevře jednou po otevření vaultu, jako na desktopu, ne při
 * každém novém ViewModelu stromu (návrat z výběru vaultu, nová instance obrazovky). Po obnovení
 * procesu brána začíná znovu; tehdy rozhoduje uložený stav obrazovky ([FilesViewModel]).
 */
/** Klíč uloženého stavu: kořen vaultu, pro který už se o domovské poznámce rozhodlo. */
internal const val HOMEPAGE_ROOT_KEY = "homepageRoot"

/** Hodnoty volby „Při spuštění otevřít“ (`startup`), kromě `home` (zůstat na ploše Domů). */
internal const val STARTUP_LAST = "last"
internal const val STARTUP_DAILY = "daily"
internal const val STARTUP_NOTE = "note"

internal object HomepageGate {
    private var shownFor: VaultFiles? = null

    /** `true` jen poprvé pro daný otevřený vault ([VaultFiles] se porovnávají podle repozitáře). */
    @Synchronized
    fun claim(vault: VaultFiles): Boolean {
        if (shownFor == vault) return false
        shownFor = vault
        return true
    }
}

/**
 * Strom souborů otevřeného vaultu a operace s ním. Rozbalené složky a řazení ukládá do
 * [VaultHistory], takže přežijí restart. Když vault zmizí (konec procesu), zkusí otevřít
 * naposledy použitý; jinak pošle obrazovku na výběr vaultu.
 *
 * [activeNote] = naposledy otevřená poznámka vaultu (pro `[new-notes] location = "current"`),
 * [hasIncoming] = čeká příchozí intent (pak se domovská poznámka neotevře, má přednost intent).
 * [saved] = uložený stav obrazovky; pamatuje si vault, pro který už se o domovské poznámce
 * rozhodlo, takže ji neotevře obnovení procesu (Android vrátí zásobník s editorem nahoře a strom
 * vznikne až po návratu z editoru).
 */
class FilesViewModel(
    private val session: VaultSession,
    private val history: VaultHistory,
    private val importer: ContentImporter,
    private val activeNote: (root: String) -> String? = { null },
    private val hasIncoming: () -> Boolean = { false },
    private val saved: SavedStateHandle,
    private val lastNotes: LastNoteStore? = null,
    private val fileExists: suspend (root: String, path: String) -> Boolean = { root, path ->
        withContext(Dispatchers.IO) {
            try {
                File(root, path).isFile
            } catch (error: SecurityException) {
                false
            }
        }
    },
    /**
     * Skutečná cesta vaultu ([LocalFolders.realPath]): uložená cesta naposledy otevřeného vaultu
     * může mít jinou velikost písmen (`…/documents/…`), Nastavení by ji tak i ukazovalo (NAS-5).
     */
    private val realPath: suspend (String) -> String = { it },
    private val clock: () -> LocalDateTime = LocalDateTime::now,
) : ViewModel() {
    private val state = MutableStateFlow(FilesUiState(sort = history.sort))
    val uiState: StateFlow<FilesUiState> = state.asStateFlow()

    private var vault: VaultFiles? = null
    private var reopenTried = false
    private var closing = false
    private var treeJob: Job? = null
    private var refreshJob: Job? = null
    private var refreshGeneration = 0
    private var noticeId = 0L

    init {
        viewModelScope.launch {
            session.current.distinctUntilChanged().collect { onVault(it) }
        }
    }

    /** Historie vaultu pod skutečnou cestou [real] místo uložené [stored] (stejně jako výběr vaultu). */
    private fun adoptRealPath(stored: String, real: String) {
        if (history.expanded(real).isEmpty()) history.setExpanded(real, history.expanded(stored))
        // removeRecent zapomene i naposledy otevřený vault: nastavit znovu pod skutečnou cestou.
        history.removeRecent(stored)
        history.addRecent(real)
        history.last = real
    }

    private fun onVault(current: VaultFiles?) {
        if (current == null) {
            vault = null
            state.update { it.copy(vaultRoot = "", vaultName = "", entries = emptyList(), dialog = null) }
            val last = history.last
            if (closing || reopenTried || last == null) {
                state.update { it.copy(loading = false, target = FilesTarget.VaultPicker) }
                return
            }
            reopenTried = true
            state.update { it.copy(loading = true) }
            viewModelScope.launch {
                try {
                    val real = realPath(last)
                    if (real != last) adoptRealPath(last, real)
                    session.open(real)
                } catch (error: SamarException) {
                    notify(UiMessage.of(error))
                    state.update { it.copy(loading = false, target = FilesTarget.VaultPicker) }
                }
            }
            return
        }
        if (vault == current) return
        vault = current
        state.update {
            it.copy(
                vaultRoot = current.root,
                vaultName = current.root.trimEnd('/').substringAfterLast('/'),
                expanded = history.expanded(current.root),
                sort = history.sort,
                entries = emptyList(),
                loading = true,
                loadError = null,
                dialog = null,
            )
        }
        loadInfo(current)
        reloadTree()
        openHomepage(current)
    }

    /**
     * Po otevření vaultu otevře, co říká volba „Při spuštění otevřít“ (`startupPage`, stejné
     * pravidlo jako na počítači): plocha Domů (zůstane se na ní), poslední poznámka
     * ([LastNoteStore], přežije ukončení procesu; pozici obnoví editor, neexistující se zapomene),
     * dnešní denní poznámka (jen když existuje) nebo vybraná poznámka (`homepage`). Bez výslovné
     * volby platí vybraná poznámka, je-li vyplněná, jinak plocha Domů.
     */
    private fun openHomepage(current: VaultFiles) {
        val claimed = HomepageGate.claim(current)
        // Obnovená obrazovka (konec procesu) už o tomto vaultu rozhodla: vault se neotevřel znovu.
        val restored = saved.get<String>(HOMEPAGE_ROOT_KEY) == current.root
        saved[HOMEPAGE_ROOT_KEY] = current.root
        if (!claimed || restored || hasIncoming()) return
        viewModelScope.launch {
            val target =
                try {
                    when (current.startup().choice) {
                        STARTUP_LAST -> lastNoteOf(current)
                        STARTUP_DAILY -> current.dailyNote(LocalDate.now()).takeIf { it.exists }?.path
                        STARTUP_NOTE -> current.homepage()
                        else -> null
                    }
                } catch (error: SamarException) {
                    // Zůstane plocha Domů; chybu nastavení ukážou varování vaultu.
                    null
                } ?: return@launch
            if (vault != current || hasIncoming()) return@launch
            state.update { if (it.target == null) it.copy(target = FilesTarget.OpenNote(target)) else it }
        }
    }

    /** Poslední poznámka vaultu, jen když soubor ještě existuje (jinak se zapomene). */
    private suspend fun lastNoteOf(current: VaultFiles): String? {
        val store = lastNotes ?: return null
        val last = store.get(current.root) ?: return null
        if (!VaultPaths.isNoteName(last.path)) return null
        if (fileExists(current.root, last.path)) return last.path
        store.clear(current.root)
        return null
    }

    private fun loadInfo(current: VaultFiles) {
        viewModelScope.launch {
            try {
                val info = current.info()
                if (vault == current) state.update { it.copy(vaultName = info.name, warnings = info.warnings) }
            } catch (error: SamarException) {
                // Jméno zůstane podle složky; chyba se ukáže při načtení stromu.
            }
        }
    }

    // --- Načtení a obnovení ---------------------------------------------------------------------

    /** Znovu načte strom (bez srovnání indexu). */
    fun reloadTree() {
        val current = vault ?: return
        val expanded = state.value.expanded
        val sort = state.value.sort
        treeJob?.cancel()
        treeJob =
            viewModelScope.launch {
                try {
                    val entries = current.tree(expanded, sort)
                    val direct = current.deletesDirectly()
                    if (vault == current) {
                        state.update {
                            it.copy(
                                entries = entries,
                                loading = false,
                                loadError = null,
                                activeNote = activeNote(current.root),
                                deletesDirectly = direct,
                            )
                        }
                    }
                } catch (error: SamarException) {
                    onLoadFailed(error)
                }
            }
    }

    /** Srovná index s diskem a obnoví strom (návrat do aplikace, tažení dolů, nabídka). */
    fun refresh(rebuild: Boolean = false) {
        val current = vault ?: return
        if (refreshJob?.isActive == true) {
            // Probíhající obnovení stačí; sestavení indexu znovu ho nahradí.
            if (!rebuild) return
            refreshJob?.cancel()
        }
        val generation = ++refreshGeneration
        state.update { it.copy(refreshing = true, dialog = if (rebuild) null else it.dialog) }
        refreshJob =
            viewModelScope.launch {
                try {
                    current.syncIndex(rebuild)
                    if (vault != current) return@launch
                    val entries = current.tree(state.value.expanded, state.value.sort)
                    if (vault == current) {
                        state.update {
                            it.copy(entries = entries, loading = false, loadError = null, activeNote = activeNote(current.root))
                        }
                    }
                    if (rebuild) notify(UiMessage.Res(R.string.vault_index_rebuilt))
                } catch (error: SamarException) {
                    onLoadFailed(error)
                } finally {
                    if (generation == refreshGeneration) state.update { it.copy(refreshing = false) }
                }
            }
    }

    /** Návrat do aplikace (`ON_RESUME`). */
    fun onResume() {
        if (vault != null) refresh()
    }

    private fun onLoadFailed(error: SamarException) {
        if (state.value.entries.isEmpty()) {
            state.update { it.copy(loading = false, loadError = UiMessage.of(error)) }
        } else {
            val action =
                when (error.code) {
                    ErrorCode.INDEX -> NoticeAction.REBUILD_INDEX
                    else -> NoticeAction.RETRY_REFRESH
                }
            state.update { it.copy(loading = false) }
            notify(UiMessage.of(error), action)
        }
    }

    fun onNoticeAction(action: NoticeAction) {
        when (action) {
            NoticeAction.REBUILD_INDEX -> refresh(rebuild = true)
            NoticeAction.RETRY_REFRESH -> refresh()
            is NoticeAction.UndoTrash -> undoTrash(action.path)
            is NoticeAction.UndoMove -> undoMove(action)
        }
    }

    /**
     * „Vrátit“ po smazání: položka se vrátí z koše, smazaná složka celá i s podsložkami
     * (obsazené místo = volné jméno, nic se nepřepíše; pak o tom hláška).
     */
    private fun undoTrash(path: String) {
        operation { current ->
            try {
                val restored = current.restoreTrashed(path)
                // Jádro po obnově zapíše do indexu jen obnovenou cestu; poznámky uvnitř obnovené
                // složky by hledání, tagy a úkoly neviděly až do příštího srovnání indexu.
                try {
                    current.syncIndex(rebuild = false)
                } catch (error: SamarException) {
                    // Položka je zpět na disku; index se srovná při návratu do aplikace.
                }
                expandTo(current, restored)
                reloadTree()
                if (restored != path) {
                    notify(UiMessage.Res(R.string.vault_restored_elsewhere, listOf(path, restored)))
                }
            } catch (error: SamarException) {
                notify(UiMessage.of(error))
            }
        }
    }

    /** „Vrátit“ po přesunu: zpětný přesun, odkazy se přepíšou stejně jako při přesunu. */
    private fun undoMove(action: NoticeAction.UndoMove) {
        operation { current ->
            try {
                current.rename(action.to, action.from, action.updateLinks)
                val expanded = VaultPaths.renameExpanded(state.value.expanded, action.to, action.from)
                setExpanded(current, expanded + VaultPaths.ancestors(action.from))
                reloadTree()
            } catch (error: SamarException) {
                notify(UiMessage.of(error))
                if (error.code == ErrorCode.NOT_FOUND) refresh()
            }
        }
    }

    // --- Strom ----------------------------------------------------------------------------------

    fun toggleFolder(path: String) {
        val current = vault ?: return
        val expanded = state.value.expanded.let { if (path in it) it - path else it + path }
        setExpanded(current, expanded)
        reloadTree()
    }

    fun collapseAll() {
        val current = vault ?: return
        setExpanded(current, emptySet())
        reloadTree()
    }

    fun showSort() {
        state.update { it.copy(dialog = FilesDialog.Sort(it.sort)) }
    }

    fun setSort(sort: TreeSort) {
        history.sort = sort
        state.update { it.copy(sort = sort, dialog = null) }
        reloadTree()
    }

    fun openEntry(entry: TreeEntry) {
        when (entry.kind) {
            EntryKind.FOLDER -> toggleFolder(entry.path)
            EntryKind.NOTE -> state.update { it.copy(target = FilesTarget.OpenNote(entry.path)) }
            else -> {
                val root = vault?.root ?: return
                state.update { it.copy(target = FilesTarget.OpenExternal(root.trimEnd('/') + "/" + entry.path)) }
            }
        }
    }

    fun navigated() {
        state.update { it.copy(target = null) }
    }

    /** Poznámka otevřená v editoru: panel ji ve stromu zvýrazní (jen když už je jiná). */
    fun showActive(path: String) {
        if (state.value.activeNote != path) state.update { it.copy(activeNote = path) }
    }

    /** Obrazovka nedokázala soubor otevřít v jiné aplikaci. */
    fun onExternalOpenFailed() {
        notify(UiMessage.Res(R.string.vault_open_external_failed))
    }

    // --- Dialogy --------------------------------------------------------------------------------

    fun showEntryMenu(entry: TreeEntry) {
        state.update { it.copy(dialog = FilesDialog.EntryMenu(entry)) }
        refreshDeleteMode()
    }

    /**
     * Načte znovu, jestli se maže přímo: volba se mění v Nastavení, zatímco strom zůstává
     * otevřený, a nabídka položky podle ní volí popisek („Smazat do koše“ / „Smazat“).
     */
    private fun refreshDeleteMode() {
        val current = vault ?: return
        viewModelScope.launch {
            try {
                val direct = current.deletesDirectly()
                if (vault == current) state.update { it.copy(deletesDirectly = direct) }
            } catch (_: SamarException) {
                // Zůstane poslední známý stav; před smazáním se volba ověří znovu.
            }
        }
    }

    fun showWarnings() {
        state.update { it.copy(dialog = FilesDialog.Warnings(it.warnings)) }
    }

    fun showRebuild() {
        state.update { it.copy(dialog = FilesDialog.ConfirmRebuild) }
    }

    fun dismissDialog() {
        if (state.value.busy) return
        state.update { it.copy(dialog = null) }
    }

    /**
     * Nová poznámka v [parent] (kontextové menu složky). Bez [parent] (tlačítko, nabídka) do složky
     * podle `[new-notes] location`, stejně jako lišta a Ctrl+N na desktopu.
     */
    fun showNewNote(parent: String? = null) {
        showName(NameAction.NEW_NOTE, parent)
    }

    /** Nová složka; bez [parent] jako [showNewNote]. */
    fun showNewFolder(parent: String? = null) {
        showName(NameAction.NEW_FOLDER, parent)
    }

    private fun showName(action: NameAction, parent: String?) {
        if (parent != null) {
            state.update { it.copy(dialog = FilesDialog.Name(action, parent)) }
            return
        }
        val current = vault ?: return
        viewModelScope.launch {
            val folder =
                try {
                    current.newNoteFolder(activeNote(current.root))
                } catch (error: SamarException) {
                    // Nastavení nejde vyhodnotit: kořen vaultu (výchozí hodnota volby).
                    ""
                }
            if (vault == current) state.update { it.copy(dialog = FilesDialog.Name(action, folder)) }
        }
    }

    fun showRename(entry: TreeEntry) {
        val name = VaultPaths.displayName(entry.name, entry.kind)
        state.update {
            it.copy(dialog = FilesDialog.Name(NameAction.RENAME, VaultPaths.parentOf(entry.path), entry, name))
        }
    }

    fun onNameChange(name: String) {
        updateDialog<FilesDialog.Name> { it.copy(name = name, error = null) }
    }

    fun confirmName() {
        val dialog = state.value.dialog as? FilesDialog.Name ?: return
        val isNote = dialog.action == NameAction.NEW_NOTE || (dialog.action == NameAction.RENAME && dialog.entry?.kind == EntryKind.NOTE)
        val problem = if (isNote) VaultPaths.validateNoteName(dialog.name) else VaultPaths.validateName(dialog.name)
        if (problem != null) {
            updateDialog<FilesDialog.Name> { it.copy(error = UiMessage.Res(problem.messageRes())) }
            return
        }
        val fileName = if (isNote) VaultPaths.noteFileName(dialog.name) else dialog.name.trim()
        when (dialog.action) {
            NameAction.NEW_NOTE -> createNote(dialog, VaultPaths.join(dialog.parent, fileName))
            NameAction.NEW_FOLDER -> createFolder(dialog, VaultPaths.join(dialog.parent, fileName))
            NameAction.RENAME -> {
                val entry = dialog.entry ?: return
                val to = VaultPaths.join(dialog.parent, fileName)
                if (to == entry.path) {
                    state.update { it.copy(dialog = null) }
                } else {
                    planRename(entry, to)
                }
            }
        }
    }

    private fun createNote(dialog: FilesDialog.Name, path: String) {
        operation { current ->
            try {
                val created =
                    createNoteWithTemplate(
                        path = path,
                        create = { current.createNote(it) },
                        render = { template, notePath -> current.renderTemplate(template, notePath, clock()) },
                        save = { notePath, text -> current.saveNote(notePath, text, overwrite = false) },
                    )
                created.templateProblem?.let { notify(UiMessage.Res(R.string.vault_template_failed, listOf(it))) }
                expandTo(current, created.path)
                state.update { it.copy(dialog = null, target = FilesTarget.OpenNote(created.path, created.cursor)) }
                reloadTree()
            } catch (error: SamarException) {
                nameFailed(dialog, error, isNote = true)
            }
        }
    }

    private fun createFolder(dialog: FilesDialog.Name, path: String) {
        operation { current ->
            try {
                current.createFolder(path)
                expandTo(current, path)
                state.update { it.copy(dialog = null) }
                reloadTree()
            } catch (error: SamarException) {
                nameFailed(dialog, error, isNote = false)
            }
        }
    }

    /** Chyba jména: u existujícího cíle nabídne další volné jméno, jinak ukáže zprávu v dialogu. */
    private fun nameFailed(dialog: FilesDialog.Name, error: SamarException, isNote: Boolean) {
        if (error.code == ErrorCode.ALREADY_EXISTS) {
            val suggestion =
                if (isNote) {
                    VaultPaths.stemOf(VaultPaths.nextCandidate(VaultPaths.noteFileName(dialog.name)))
                } else {
                    VaultPaths.nextCandidate(dialog.name.trim(), hasExtension = false)
                }
            updateDialog<FilesDialog.Name> { it.copy(name = suggestion, error = UiMessage.Res(R.string.vault_name_exists)) }
        } else {
            updateDialog<FilesDialog.Name> { it.copy(error = UiMessage.of(error)) }
        }
    }

    fun showMove(entry: TreeEntry) {
        val current = vault ?: return
        state.update { it.copy(dialog = FilesDialog.Move(entry)) }
        viewModelScope.launch {
            try {
                val folders = current.listFolders()
                val targets = VaultPaths.moveTargets(folders, entry.path, entry.kind == EntryKind.FOLDER)
                updateDialog<FilesDialog.Move> { if (it.entry == entry) it.copy(targets = targets) else it }
            } catch (error: SamarException) {
                state.update { if (it.dialog is FilesDialog.Move) it.copy(dialog = null) else it }
                notify(UiMessage.of(error))
            }
        }
    }

    fun confirmMove(target: String) {
        val dialog = state.value.dialog as? FilesDialog.Move ?: return
        // Jméno souboru z cesty: `name` ze stromu je u poznámek bez `.md` (jen k zobrazení).
        planRename(dialog.entry, VaultPaths.join(target, VaultPaths.nameOf(dialog.entry.path)))
    }

    /** Zjistí dopad přejmenování; bez dotčených odkazů rovnou přejmenuje, jinak se zeptá. */
    private fun planRename(entry: TreeEntry, to: String) {
        operation { current ->
            try {
                val plan = current.planRename(entry.path, to)
                if (plan.changedNotes.isEmpty() && plan.ambiguous.isEmpty()) {
                    doRename(current, plan.from, plan.to, updateLinks = true)
                } else {
                    state.update { it.copy(dialog = FilesDialog.ConfirmRename(plan, entry.kind == EntryKind.FOLDER)) }
                }
            } catch (error: SamarException) {
                renameFailed(error)
            }
        }
    }

    fun setUpdateLinks(updateLinks: Boolean) {
        updateDialog<FilesDialog.ConfirmRename> { it.copy(updateLinks = updateLinks) }
    }

    fun confirmRename() {
        val dialog = state.value.dialog as? FilesDialog.ConfirmRename ?: return
        operation { current ->
            try {
                doRename(current, dialog.plan.from, dialog.plan.to, dialog.updateLinks)
            } catch (error: SamarException) {
                renameFailed(error)
            }
        }
    }

    private suspend fun doRename(current: VaultFiles, from: String, to: String, updateLinks: Boolean) {
        val result = current.rename(from, to, updateLinks)
        val expanded = VaultPaths.renameExpanded(state.value.expanded, from, to)
        setExpanded(current, expanded + VaultPaths.ancestors(to))
        state.update { it.copy(dialog = null) }
        val moved = VaultPaths.parentOf(from) != VaultPaths.parentOf(to)
        // U přesunu jen hláška s „Vrátit“: oznámení se ukazují po jednom, takže hláška
        // o přepsaných odkazech před ní by „Vrátit“ odsunula o několik sekund (test na tabletu).
        // Které poznámky se přepíšou, ukázal už dialog před přesunem.
        if (result.updated.isNotEmpty() && !moved) {
            notify(UiMessage.Plural(R.plurals.vault_links_updated, result.updated.size))
        }
        if (moved) {
            val folder = VaultPaths.parentOf(to)
            notify(
                UiMessage.Res(R.string.vault_moved, listOf(VaultPaths.nameOf(to), folder.ifEmpty { "/" })),
                NoticeAction.UndoMove(from = from, to = to, updateLinks = updateLinks),
            )
        }
        reloadTree()
    }

    private fun renameFailed(error: SamarException) {
        val dialog = state.value.dialog
        if (dialog is FilesDialog.Name && error.code == ErrorCode.ALREADY_EXISTS) {
            updateDialog<FilesDialog.Name> { it.copy(error = UiMessage.Res(R.string.vault_name_exists)) }
            return
        }
        if (dialog is FilesDialog.Name) {
            updateDialog<FilesDialog.Name> { it.copy(error = UiMessage.of(error)) }
            return
        }
        state.update { it.copy(dialog = null) }
        notify(UiMessage.of(error))
        if (error.code == ErrorCode.NOT_FOUND) refresh()
    }

    fun showTrash(entry: TreeEntry) {
        state.update { it.copy(dialog = FilesDialog.ConfirmTrash(entry, direct = it.deletesDirectly)) }
    }

    fun confirmTrash() {
        val dialog = state.value.dialog as? FilesDialog.ConfirmTrash ?: return
        operation { current ->
            try {
                // Volba se mohla změnit, když byl dialog otevřený: smaže se jen to, co dialog slíbil.
                val direct = current.deletesDirectly()
                if (direct != dialog.direct) {
                    state.update { it.copy(deletesDirectly = direct, dialog = dialog.copy(direct = direct)) }
                    return@operation
                }
                current.trash(dialog.entry.path)
                setExpanded(current, VaultPaths.removeExpanded(state.value.expanded, dialog.entry.path))
                state.update { it.copy(dialog = null) }
                val name = VaultPaths.displayName(dialog.entry.name, dialog.entry.kind)
                if (direct) {
                    notify(UiMessage.Res(R.string.vault_deleted, listOf(name)))
                } else {
                    notify(UiMessage.Res(R.string.vault_trashed, listOf(name)), NoticeAction.UndoTrash(dialog.entry.path))
                }
                reloadTree()
            } catch (error: SamarException) {
                state.update { it.copy(dialog = null) }
                notify(UiMessage.of(error))
                if (error.code == ErrorCode.NOT_FOUND) refresh()
            }
        }
    }

    /** Zavře vault a vrátí se na výběr (naposledy použitý se pak sám neotevře). */
    fun closeVault() {
        closing = true
        history.last = null
        viewModelScope.launch {
            session.close()
            state.update { it.copy(target = FilesTarget.VaultPicker) }
        }
    }

    // --- Příchozí soubory a text ----------------------------------------------------------------

    /** Zpracuje příchozí intent; obrazovka ho pak smaže (`IncomingIntents.consume`). */
    fun handleIncoming(request: IncomingRequest) {
        val current = vault ?: return
        when (request) {
            is IncomingRequest.OpenPath -> {
                // Kořen mohl být uložen s jinou velikostí písmen (`documents` × `Documents`).
                val ignoreCase = VaultPaths.isCaseInsensitiveStorage(current.root)
                val relative = VaultPaths.relativeToVault(current.root, request.path, ignoreCase)
                when {
                    relative == null -> startImport(current, ImportSource.LocalFile(request.path))
                    VaultPaths.isNoteName(relative) -> state.update { it.copy(target = FilesTarget.OpenNote(relative)) }
                    else -> state.update { it.copy(target = FilesTarget.OpenExternal(request.path)) }
                }
            }
            is IncomingRequest.ImportContent -> startImport(current, ImportSource.Content(request.uri))
            is IncomingRequest.ShareText -> {
                val name = VaultPaths.suggestNoteName(request.subject, request.text)
                state.update { it.copy(dialog = FilesDialog.ShareText(text = request.text, name = name)) }
                loadFolders(current, defaultFolder = true)
            }
        }
    }

    private fun startImport(current: VaultFiles, source: ImportSource) {
        operation(current) {
            try {
                val file = importer.read(source)
                val name = file.name?.let(VaultPaths::stemOf) ?: VaultPaths.suggestNoteName(null, file.text)
                state.update { it.copy(dialog = FilesDialog.Import(text = file.text, name = name)) }
                loadFolders(current, defaultFolder = true)
            } catch (error: ImportException) {
                notify(UiMessage.Res(error.problem.messageRes()))
            }
        }
    }

    /**
     * Načte složky pro dialog Import nebo ShareText. S [defaultFolder] nastaví výchozí cíl podle
     * `[new-notes] location` (jako nová poznámka z tlačítka); chybějící složka se nabídne taky
     * a založí se při uložení.
     */
    private fun loadFolders(current: VaultFiles, defaultFolder: Boolean = false) {
        viewModelScope.launch {
            val preferred =
                if (defaultFolder) {
                    try {
                        current.newNoteFolder(activeNote(current.root))
                    } catch (error: SamarException) {
                        ""
                    }
                } else {
                    null
                }
            try {
                val listed = listOf("") + current.listFolders()
                val folders = if (preferred != null && preferred !in listed) listed + preferred else listed
                state.update { s ->
                    when (val dialog = s.dialog) {
                        is FilesDialog.Import -> s.copy(dialog = dialog.copy(folders = folders, folder = preferred ?: dialog.folder))
                        is FilesDialog.ShareText -> s.copy(dialog = dialog.copy(folders = folders, folder = preferred ?: dialog.folder))
                        else -> s
                    }
                }
            } catch (error: SamarException) {
                // Bez seznamu složek jde poznámka uložit do kořene vaultu.
                val folders = if (preferred.isNullOrEmpty()) listOf("") else listOf("", preferred)
                state.update { s ->
                    when (val dialog = s.dialog) {
                        is FilesDialog.Import -> s.copy(dialog = dialog.copy(folders = folders, folder = preferred ?: dialog.folder))
                        is FilesDialog.ShareText -> s.copy(dialog = dialog.copy(folders = folders, folder = preferred ?: dialog.folder))
                        else -> s
                    }
                }
            }
        }
    }

    fun onImportName(name: String) {
        state.update { s ->
            when (val dialog = s.dialog) {
                is FilesDialog.Import -> s.copy(dialog = dialog.copy(name = name, error = null))
                is FilesDialog.ShareText -> s.copy(dialog = dialog.copy(name = name, error = null))
                else -> s
            }
        }
    }

    fun onImportFolder(folder: String) {
        state.update { s ->
            when (val dialog = s.dialog) {
                is FilesDialog.Import -> s.copy(dialog = dialog.copy(folder = folder))
                is FilesDialog.ShareText -> s.copy(dialog = dialog.copy(folder = folder))
                else -> s
            }
        }
    }

    /** Uloží text z dialogu Import nebo ShareText jako novou poznámku a otevře ji. */
    fun confirmImportAsNote() {
        val (text, name, folder) =
            when (val dialog = state.value.dialog) {
                is FilesDialog.Import -> Triple(dialog.text, dialog.name, dialog.folder)
                is FilesDialog.ShareText -> Triple(dialog.text, dialog.name, dialog.folder)
                else -> return
            }
        val problem = VaultPaths.validateNoteName(name)
        if (problem != null) {
            setImportError(UiMessage.Res(problem.messageRes()))
            return
        }
        val path = VaultPaths.join(folder, VaultPaths.noteFileName(name))
        operation { current ->
            try {
                // Výchozí složka podle `[new-notes]` ještě nemusí existovat.
                if (folder.isNotEmpty()) ensureFolder(current, folder)
                val created = current.createNote(path)
                val result = current.saveNote(created.path, VaultPaths.normalizeText(text), overwrite = false)
                if (!result.saved) {
                    setImportError(UiMessage.Res(R.string.vault_save_conflict))
                    return@operation
                }
                expandTo(current, created.path)
                state.update { it.copy(dialog = null, target = FilesTarget.OpenNote(created.path)) }
                reloadTree()
            } catch (error: SamarException) {
                if (error.code == ErrorCode.ALREADY_EXISTS) {
                    val suggestion = VaultPaths.stemOf(VaultPaths.nextCandidate(VaultPaths.noteFileName(name)))
                    onImportName(suggestion)
                    setImportError(UiMessage.Res(R.string.vault_name_exists))
                } else {
                    setImportError(UiMessage.of(error))
                }
            }
        }
    }

    /** Připojí sdílený text k dnešní denní poznámce (založí ji, když chybí) a otevře ji. */
    fun appendToDaily() {
        val dialog = state.value.dialog as? FilesDialog.ShareText ?: return
        val text = VaultPaths.normalizeText(dialog.text)
        operation { current ->
            try {
                val now = clock()
                val daily = current.dailyNote(now.toLocalDate())
                val base =
                    if (daily.exists) {
                        current.readNote(daily.path).text
                    } else {
                        val parent = VaultPaths.parentOf(daily.path)
                        if (parent.isNotEmpty()) ensureFolder(current, parent)
                        current.createNote(daily.path)
                        templateText(current, daily.template, daily.path, now)
                    }
                val result = current.saveNote(daily.path, VaultPaths.appendBlock(base, text), overwrite = false)
                if (!result.saved) {
                    setImportError(UiMessage.Res(R.string.vault_save_conflict))
                    return@operation
                }
                expandTo(current, daily.path)
                state.update { it.copy(dialog = null, target = FilesTarget.OpenNote(daily.path)) }
                reloadTree()
            } catch (error: SamarException) {
                setImportError(UiMessage.of(error))
            }
        }
    }

    private suspend fun ensureFolder(current: VaultFiles, path: String) {
        try {
            current.createFolder(path)
        } catch (error: SamarException) {
            if (error.code != ErrorCode.ALREADY_EXISTS) throw error
        }
    }

    private suspend fun templateText(current: VaultFiles, template: String?, path: String, now: LocalDateTime): String {
        if (template == null) return ""
        return try {
            current.renderTemplate(template, path, now).text
        } catch (error: SamarException) {
            if (error.code != ErrorCode.NOT_IMPLEMENTED) {
                notify(UiMessage.Res(R.string.vault_template_failed, listOf(error.message.orEmpty())))
            }
            ""
        }
    }

    private fun setImportError(message: UiMessage) {
        state.update { s ->
            when (val dialog = s.dialog) {
                is FilesDialog.Import -> s.copy(dialog = dialog.copy(error = message))
                is FilesDialog.ShareText -> s.copy(dialog = dialog.copy(error = message))
                else -> s
            }
        }
    }

    // --- Oznámení a pomocné ---------------------------------------------------------------------

    fun noticeShown(id: Long) {
        state.update { current -> current.copy(notices = current.notices.filterNot { it.id == id }) }
    }

    private fun notify(message: UiMessage, action: NoticeAction? = null) {
        val notice = Notice(++noticeId, message, action)
        state.update { it.copy(notices = it.notices + notice) }
    }

    private fun setExpanded(current: VaultFiles, expanded: Set<String>) {
        history.setExpanded(current.root, expanded)
        state.update { it.copy(expanded = expanded) }
    }

    /** Rozbalí nadřazené složky [path], aby byla nová položka ve stromu vidět. */
    private fun expandTo(current: VaultFiles, path: String) {
        val ancestors = VaultPaths.ancestors(path)
        if (!state.value.expanded.containsAll(ancestors)) setExpanded(current, state.value.expanded + ancestors)
    }

    private inline fun <reified D : FilesDialog> updateDialog(crossinline change: (D) -> FilesDialog) {
        state.update { current ->
            val dialog = current.dialog as? D ?: return@update current
            current.copy(dialog = change(dialog))
        }
    }

    /** Spustí operaci se soubory; souběžné spuštění (dvojí klepnutí) se ignoruje. */
    private fun operation(current: VaultFiles? = vault, block: suspend (VaultFiles) -> Unit) {
        val target = current ?: return
        if (state.value.busy) return
        state.update { it.copy(busy = true) }
        viewModelScope.launch {
            try {
                block(target)
            } finally {
                state.update { it.copy(busy = false) }
            }
        }
    }
}
