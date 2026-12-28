package io.github.luquas95.samar.ui.vault

import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.IndexReport
import io.github.luquas95.samar.core.NoteContent
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.RenamePlan
import io.github.luquas95.samar.core.RenameResult
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.StartupPage
import io.github.luquas95.samar.core.TreeEntry
import io.github.luquas95.samar.core.TreeSort
import io.github.luquas95.samar.core.VaultInfo
import io.github.luquas95.samar.core.VaultManager
import io.github.luquas95.samar.core.VaultRepository
import java.time.LocalDate
import java.time.LocalDateTime
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

// Rozhraní, přes která ViewModely balíku A mluví s jádrem a s úložištěm. Skutečné implementace
// obalují VaultRepository a VaultManager; testy dosazují falešné (bez JNI a bez Androidu).

/** Funkce otevřeného vaultu, které balík A potřebuje (podmnožina [VaultRepository]). */
interface VaultFiles {
    /** Absolutní cesta složky vaultu. */
    val root: String

    suspend fun info(): VaultInfo

    suspend fun syncIndex(rebuild: Boolean): IndexReport

    suspend fun tree(expanded: Set<String>, sort: TreeSort): List<TreeEntry>

    suspend fun listFolders(): List<String>

    suspend fun createNote(path: String): CreatedNote

    suspend fun createFolder(path: String)

    suspend fun planRename(from: String, to: String): RenamePlan

    suspend fun rename(from: String, to: String, updateLinks: Boolean): RenameResult

    suspend fun trash(path: String)

    /** Maže [trash] přímo, bez koše Samaru (volba „Kam mazat“ = smazat přímo)? */
    suspend fun deletesDirectly(): Boolean

    /** Vrátí položku z koše na původní místo (obsazené = volné jméno); vrátí její cestu. */
    suspend fun restoreTrashed(path: String): String

    suspend fun readNote(path: String): NoteContent

    suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult

    /** Denní poznámka dne [date] (`periodicNote(DAY, date)`). */
    suspend fun dailyNote(date: LocalDate): PeriodicNote

    /** Vyplní šablonu bez otázek (odpovědi prázdné). */
    suspend fun renderTemplate(name: String, notePath: String, now: LocalDateTime): RenderedTemplate

    /** Domovská poznámka (`homepage`), jen když existuje; `null` = žádná. */
    suspend fun homepage(): String?

    /** „Při spuštění otevřít“ (`startupPage`): plocha Domů, poslední, denní nebo vybraná poznámka. */
    suspend fun startup(): StartupPage

    /** Složka pro novou poznámku podle `[new-notes] location`; [current] = aktivní poznámka. */
    suspend fun newNoteFolder(current: String?): String
}

/** Otevřený vault aplikace (obálka nad [VaultManager]). */
interface VaultSession {
    /** Otevřený vault, `null` = žádný. */
    val current: Flow<VaultFiles?>

    /** Okamžitá hodnota [current]. */
    fun currentNow(): VaultFiles?

    /** Otevře vault ve složce [root] (předchozí zavře) a srovná index. */
    suspend fun open(root: String): VaultFiles

    suspend fun close()
}

/** [VaultFiles] nad skutečným repozitářem. Rovnost podle instance repozitáře. */
internal data class RepositoryVaultFiles(private val repository: VaultRepository) : VaultFiles {
    override val root: String get() = repository.root

    override suspend fun info(): VaultInfo = repository.info()

    override suspend fun syncIndex(rebuild: Boolean): IndexReport = repository.syncIndex(rebuild)

    override suspend fun tree(expanded: Set<String>, sort: TreeSort): List<TreeEntry> = repository.tree(expanded, sort)

    override suspend fun listFolders(): List<String> = repository.listFolders()

    override suspend fun createNote(path: String): CreatedNote = repository.createNote(path)

    override suspend fun createFolder(path: String) {
        repository.createFolder(path)
    }

    override suspend fun planRename(from: String, to: String): RenamePlan = repository.planRename(from, to)

    override suspend fun rename(from: String, to: String, updateLinks: Boolean): RenameResult =
        repository.rename(from, to, updateLinks)

    override suspend fun trash(path: String) {
        repository.trash(path)
    }

    override suspend fun deletesDirectly(): Boolean = repository.deletesDirectly()

    override suspend fun restoreTrashed(path: String): String = repository.restoreTrashed(path)

    override suspend fun readNote(path: String): NoteContent = repository.readNote(path)

    override suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult =
        repository.saveNote(path, text, overwrite)

    override suspend fun dailyNote(date: LocalDate): PeriodicNote = repository.periodicNote(Period.DAY, date)

    override suspend fun renderTemplate(name: String, notePath: String, now: LocalDateTime): RenderedTemplate =
        repository.renderTemplate(name, notePath, emptyMap(), now)

    override suspend fun homepage(): String? = repository.homepage()

    override suspend fun startup(): StartupPage = repository.startupPage()

    override suspend fun newNoteFolder(current: String?): String = repository.newNoteFolder(current)
}

/** [VaultSession] nad [VaultManager] ze `SamarApplication`. */
internal class ManagerVaultSession(private val manager: VaultManager) : VaultSession {
    override val current: Flow<VaultFiles?> = manager.current.map { repository -> repository?.let(::RepositoryVaultFiles) }

    override fun currentNow(): VaultFiles? = manager.current.value?.let(::RepositoryVaultFiles)

    override suspend fun open(root: String): VaultFiles = RepositoryVaultFiles(manager.open(root))

    override suspend fun close() {
        manager.close()
    }
}
