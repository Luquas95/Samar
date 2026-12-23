package io.github.luquas95.samar.ui.home

import io.github.luquas95.samar.core.CodeBlock
import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardOp
import io.github.luquas95.samar.core.LocalGraph
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.ModuleToggleResult
import io.github.luquas95.samar.core.NoteExcerpt
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.RecentNote
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.core.VaultRepository
import io.github.luquas95.samar.ui.common.LastNoteStore
import java.time.LocalDate
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Funkce jádra, které plocha Domů používá. Rozhraní odděluje [HomeViewModel] od
 * [VaultRepository] (nativní volání), aby šel testovat s falešnou implementací v JUnit. Chyby
 * hlásí výjimkou [SamarException].
 */
interface HomeBackend {
    suspend fun dashboard(): Dashboard

    suspend fun edit(op: DashboardOp, save: Boolean): Dashboard

    suspend fun recentNotes(limit: Int): List<RecentNote>

    suspend fun runTaskQuery(source: String, notePath: String?, today: LocalDate): TaskQueryResult

    suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate)

    suspend fun periodicNote(period: Period, date: LocalDate): PeriodicNote

    suspend fun noteExcerpt(note: String, heading: String?): NoteExcerpt?

    suspend fun noteBlock(note: String, index: Int): CodeBlock?

    /** Okolí poznámky pro widget Graf ([center] `""` = naposledy upravená poznámka). */
    suspend fun localGraph(center: String, depth: Int): LocalGraph

    /** Naposledy otevřená poznámka vaultu (střed grafu bez výběru), `null` = žádná. */
    suspend fun lastOpenedNote(): String?

    suspend fun search(query: String, limit: Int): List<SearchHit>

    suspend fun appendToNote(path: String, text: String): String

    suspend fun modules(): List<ModuleInfo>

    suspend fun setModule(id: String, enabled: Boolean): ModuleToggleResult
}

/**
 * Skutečné jádro: tenké přeposlání na otevřený [VaultRepository]. [lastNotes] = úložiště
 * naposledy otevřené poznámky (zapisuje editor).
 */
class RepositoryHomeBackend(
    private val repository: VaultRepository,
    private val lastNotes: LastNoteStore? = null,
) : HomeBackend {
    override suspend fun dashboard(): Dashboard = repository.dashboard()

    override suspend fun edit(op: DashboardOp, save: Boolean): Dashboard = repository.editDashboard(op, save)

    override suspend fun recentNotes(limit: Int): List<RecentNote> = repository.recentNotes(limit)

    override suspend fun runTaskQuery(source: String, notePath: String?, today: LocalDate): TaskQueryResult =
        repository.runTaskQuery(source, notePath, today)

    override suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate) =
        repository.toggleTaskInFile(path, line, expectedText, today)

    override suspend fun periodicNote(period: Period, date: LocalDate): PeriodicNote = repository.periodicNote(period, date)

    override suspend fun noteExcerpt(note: String, heading: String?): NoteExcerpt? = repository.noteExcerpt(note, heading)

    override suspend fun noteBlock(note: String, index: Int): CodeBlock? = repository.noteBlock(note, index)

    override suspend fun localGraph(center: String, depth: Int): LocalGraph = repository.localGraph(center, depth)

    override suspend fun lastOpenedNote(): String? = withContext(Dispatchers.IO) { lastNotes?.get(repository.root)?.path }

    override suspend fun search(query: String, limit: Int): List<SearchHit> = repository.search(query, limit)

    override suspend fun appendToNote(path: String, text: String): String = repository.appendToNote(path, text)

    override suspend fun modules(): List<ModuleInfo> = repository.modules()

    override suspend fun setModule(id: String, enabled: Boolean): ModuleToggleResult = repository.setModule(id, enabled)

    override fun equals(other: Any?): Boolean = other is RepositoryHomeBackend && other.repository === repository

    override fun hashCode(): Int = System.identityHashCode(repository)
}
