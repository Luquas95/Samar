package io.github.luquas95.samar.ui.vault

import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.EntryKind
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.IndexReport
import io.github.luquas95.samar.core.NoteContent
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.RenamePlan
import io.github.luquas95.samar.core.RenameResult
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.StartupPage
import io.github.luquas95.samar.core.TreeEntry
import io.github.luquas95.samar.core.TreeSort
import io.github.luquas95.samar.core.VaultInfo
import java.time.LocalDate
import java.time.LocalDateTime
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Vault v paměti: složky a poznámky s textem. Chování podle interního dokumentu FFI. */
class FakeVault(override val root: String = "/storage/emulated/0/projekty") : VaultFiles {
    val folders = sortedSetOf<String>()
    val files = sortedMapOf<String, String>()

    /** Odkazy, které by přejmenování přepsalo: cesta → poznámky. */
    val linkedFrom = mutableMapOf<String, List<String>>()
    var dailyPath = "Deník/2026-12-17.md"
    var dailyTemplate: String? = null
    var templates = mapOf<String, String>()

    /** Pozice kurzoru (`{{cursor}}`), kterou vrátí vyplnění šablony. */
    var templateCursor: Int? = null
    var noteTemplate: String? = null

    /** Chyba, kterou hodí příští volání dané funkce (jméno funkce → chyba). */
    val failures = mutableMapOf<String, SamarException>()
    val calls = mutableListOf<String>()
    var renameCalls = mutableListOf<Triple<String, String, Boolean>>()

    private fun call(name: String) {
        calls += name
        failures.remove(name)?.let { throw it }
    }

    fun addNote(path: String, text: String = "") {
        files[path] = text
        folders += VaultPaths.ancestors(path)
    }

    fun addFolder(path: String) {
        folders += VaultPaths.ancestors(path) + path
    }

    override suspend fun info(): VaultInfo {
        call("info")
        return VaultInfo(name = root.substringAfterLast('/'), root = root)
    }

    override suspend fun syncIndex(rebuild: Boolean): IndexReport {
        call("syncIndex")
        return IndexReport(0, 0, 0, files.size)
    }

    override suspend fun tree(expanded: Set<String>, sort: TreeSort): List<TreeEntry> {
        call("tree")
        val result = mutableListOf<TreeEntry>()

        fun walk(parent: String, depth: Int) {
            val childFolders = folders.filter { VaultPaths.parentOf(it) == parent && it != parent }
            val childFiles = files.keys.filter { VaultPaths.parentOf(it) == parent }
            val orderedFolders = if (sort == TreeSort.NAME_DESC) childFolders.sortedDescending() else childFolders.sorted()
            val orderedFiles = if (sort == TreeSort.NAME_DESC) childFiles.sortedDescending() else childFiles.sorted()
            for (folder in orderedFolders) {
                result += TreeEntry(folder, VaultPaths.nameOf(folder), depth, EntryKind.FOLDER)
                if (folder in expanded) walk(folder, depth + 1)
            }
            for (file in orderedFiles) {
                val kind = if (VaultPaths.isNoteName(file)) EntryKind.NOTE else EntryKind.ATTACHMENT
                result += TreeEntry(file, VaultPaths.nameOf(file), depth, kind)
            }
        }
        walk("", 0)
        return result
    }

    override suspend fun listFolders(): List<String> {
        call("listFolders")
        return folders.toList()
    }

    override suspend fun createNote(path: String): CreatedNote {
        call("createNote")
        if (path in files) throw SamarException(ErrorCode.ALREADY_EXISTS, "Soubor $path už existuje.")
        val parent = VaultPaths.parentOf(path)
        if (parent.isNotEmpty() && parent !in folders) throw SamarException(ErrorCode.NOT_FOUND, "Složka $parent neexistuje.")
        files[path] = ""
        return CreatedNote(path, noteTemplate)
    }

    override suspend fun createFolder(path: String) {
        call("createFolder")
        if (path in folders) throw SamarException(ErrorCode.ALREADY_EXISTS, "Složka $path už existuje.")
        addFolder(path)
    }

    override suspend fun planRename(from: String, to: String): RenamePlan {
        call("planRename")
        if (from !in files && from !in folders) throw SamarException(ErrorCode.NOT_FOUND, "$from neexistuje.")
        return RenamePlan(from, to, linkedFrom[from].orEmpty())
    }

    override suspend fun rename(from: String, to: String, updateLinks: Boolean): RenameResult {
        call("rename")
        renameCalls += Triple(from, to, updateLinks)
        if (to in files || to in folders) throw SamarException(ErrorCode.ALREADY_EXISTS, "$to už existuje.")
        if (from in files) {
            files[to] = files.remove(from).orEmpty()
        } else {
            val moved = folders.filter { VaultPaths.isSameOrInside(it, from) }
            folders.removeAll(moved.toSet())
            moved.forEach { folders += to + it.substring(from.length) }
            val movedFiles = files.keys.filter { VaultPaths.isSameOrInside(it, from) }
            movedFiles.forEach { files[to + it.substring(from.length)] = files.remove(it).orEmpty() }
        }
        return RenameResult(if (updateLinks) linkedFrom[from].orEmpty() else emptyList())
    }

    /** Koš: původní cesta → smazané soubory (s textem) a složky. */
    val trashed = mutableMapOf<String, Pair<Map<String, String>, Set<String>>>()

    /** Volba „Kam mazat“ = smazat přímo (bez koše). */
    var direct = false

    override suspend fun deletesDirectly(): Boolean = direct

    override suspend fun trash(path: String) {
        call("trash")
        if (path !in files && path !in folders) throw SamarException(ErrorCode.NOT_FOUND, "$path neexistuje.")
        val removedFiles = files.filterKeys { VaultPaths.isSameOrInside(it, path) }
        val removedFolders = folders.filter { VaultPaths.isSameOrInside(it, path) }.toSet()
        removedFiles.keys.forEach { files.remove(it) }
        folders.removeAll(removedFolders)
        if (!direct) trashed[path] = removedFiles to removedFolders
    }

    override suspend fun restoreTrashed(path: String): String {
        call("restoreTrashed")
        val (removedFiles, removedFolders) =
            trashed.remove(path) ?: throw SamarException(ErrorCode.NOT_FOUND, "„$path“ v koši není.")
        // Jako jádro: obsazené místo = volné jméno („Složka 1“), nic se nepřepíše.
        val target = if (path in files || path in folders) "$path 1" else path
        val moved = { p: String -> target + p.removePrefix(path) }
        folders += removedFolders.map(moved) + VaultPaths.ancestors(target)
        removedFiles.forEach { (p, text) -> files[moved(p)] = text }
        return target
    }

    override suspend fun readNote(path: String): NoteContent {
        call("readNote")
        val text = files[path] ?: throw SamarException(ErrorCode.NOT_FOUND, "$path neexistuje.")
        return NoteContent(path, text, bom = false, crlf = false)
    }

    override suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult {
        call("saveNote")
        files[path] = text
        return SaveResult(saved = true)
    }

    override suspend fun dailyNote(date: LocalDate): PeriodicNote {
        call("dailyNote")
        return PeriodicNote(dailyPath, dailyPath in files, dailyTemplate)
    }

    override suspend fun renderTemplate(name: String, notePath: String, now: LocalDateTime): RenderedTemplate {
        call("renderTemplate")
        return RenderedTemplate(templates[name].orEmpty(), cursor = templateCursor)
    }

    /** Výsledek `homepage()` (jádro vrací jen existující poznámku). */
    var homepagePath: String? = null

    /** `[new-notes] location`: `root`, `current` nebo `folder` s [newNotesFolder] (jako jádro). */
    var newNotesLocation = "root"
    var newNotesFolder = ""

    /** Aktivní poznámky, se kterými se volalo `newNoteFolder`. */
    val newNoteCurrents = mutableListOf<String?>()

    override suspend fun homepage(): String? {
        call("homepage")
        return homepagePath
    }

    /** Výslovná volba „Při spuštění otevřít“; `null` = nenastavená (jako jádro: vybraná poznámka, jinak Domů). */
    var startupChoice: String? = null

    override suspend fun startup(): StartupPage {
        call("startup")
        val explicit = startupChoice != null
        return StartupPage(choice = startupChoice ?: if (homepagePath != null) "note" else "home", explicit = explicit, homepage = homepagePath)
    }

    override suspend fun newNoteFolder(current: String?): String {
        call("newNoteFolder")
        newNoteCurrents += current
        return when (newNotesLocation) {
            "current" -> current?.let(VaultPaths::parentOf).orEmpty()
            "folder" -> newNotesFolder
            else -> ""
        }
    }
}

class FakeSession(initial: VaultFiles? = null) : VaultSession {
    val state = MutableStateFlow(initial)
    override val current: StateFlow<VaultFiles?> = state

    /** Vaulty, které jde otevřít (cesta → vault); jiné cesty hlásí not_found. */
    val openable = mutableMapOf<String, VaultFiles>()
    val opened = mutableListOf<String>()
    var closed = 0

    override fun currentNow(): VaultFiles? = state.value

    override suspend fun open(root: String): VaultFiles {
        opened += root
        val vault = openable[root] ?: throw SamarException(ErrorCode.NOT_FOUND, "Složka $root neexistuje.")
        state.value = vault
        return vault
    }

    override suspend fun close() {
        closed++
        state.value = null
    }
}

class FakeHistory : VaultHistory {
    val recentList = mutableListOf<String>()
    val expandedByRoot = mutableMapOf<String, Set<String>>()

    override fun recent(): List<String> = recentList.toList()

    override fun addRecent(root: String) {
        recentList.remove(root)
        recentList.add(0, root)
    }

    override fun removeRecent(root: String) {
        recentList.remove(root)
        if (last == root) last = null
    }

    override var last: String? = null
    override var lastBrowse: String? = null
    override var sort: TreeSort = TreeSort.NAME_ASC

    override fun expanded(root: String): Set<String> = expandedByRoot[root].orEmpty()

    override fun setExpanded(root: String, paths: Set<String>) {
        expandedByRoot[root] = paths
    }
}

class FakeFolders(override val storageRoot: String = "/storage/emulated/0") : LocalFolders {
    val dirs = sortedSetOf(storageRoot)

    /** Skutečné cesty ([realPath]): uložená cesta → cesta na disku. */
    val real = mutableMapOf<String, String>()

    override suspend fun realPath(path: String): String = real[path] ?: path

    override fun isDirectory(path: String): Boolean = path in dirs

    override suspend fun list(path: String): List<FolderItem> {
        if (path !in dirs) throw FolderException(FolderProblem.NOT_FOUND)
        return dirs
            .filter { it != path && it.substringBeforeLast('/') == path }
            .map { FolderItem(it, it.substringAfterLast('/'), vaultLike = false) }
    }

    override suspend fun create(parent: String, name: String): String {
        val path = "$parent/$name"
        if (path in dirs) throw FolderException(FolderProblem.EXISTS)
        dirs += path
        return path
    }
}

class FakeImporter : ContentImporter {
    val sources = mutableMapOf<ImportSource, ImportedFile>()

    override suspend fun read(source: ImportSource): ImportedFile =
        sources[source] ?: throw ImportException(ImportProblem.UNREADABLE)
}

/** Poslední poznámka v paměti (místo SharedPreferences). */
class FakeLastNotes : io.github.luquas95.samar.ui.common.LastNoteStore {
    val notes = mutableMapOf<String, io.github.luquas95.samar.ui.common.LastNote>()

    override fun get(root: String): io.github.luquas95.samar.ui.common.LastNote? = notes[root]

    override fun put(root: String, note: io.github.luquas95.samar.ui.common.LastNote) {
        notes[root] = note
    }

    override fun clear(root: String) {
        notes.remove(root)
    }
}
