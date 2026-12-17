package io.github.luquas95.samar.ui.tasks

import io.github.luquas95.samar.core.CalendarMonth
import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.TaskQueryResult
import io.github.luquas95.samar.core.TemplateQuestion
import io.github.luquas95.samar.core.VaultInfo
import io.github.luquas95.samar.core.VaultRepository
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth

/**
 * Funkce jádra, které balík D používá. Rozhraní odděluje ViewModely od [VaultRepository]
 * (třída se soukromým konstruktorem a nativními voláními), aby šly testovat s falešnou
 * implementací v JUnit. Chyby hlásí výjimkou [SamarException] stejně jako repozitář.
 */
interface TasksBackend {
    suspend fun info(): VaultInfo

    suspend fun runTaskQuery(source: String, notePath: String?, today: LocalDate): TaskQueryResult

    suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate)

    suspend fun periodicNote(period: Period, date: LocalDate): PeriodicNote

    suspend fun periodicMonth(month: YearMonth): CalendarMonth

    suspend fun listTemplates(): List<String>

    suspend fun templateQuestions(name: String): List<TemplateQuestion>

    suspend fun renderTemplate(
        name: String,
        notePath: String,
        answers: Map<String, String>,
        now: LocalDateTime,
    ): RenderedTemplate

    suspend fun createNote(path: String): CreatedNote

    suspend fun saveNote(path: String, text: String): SaveResult
}

/** Skutečné jádro: tenké přeposlání na otevřený [VaultRepository]. */
class RepositoryTasksBackend(private val repository: VaultRepository) : TasksBackend {
    override suspend fun info(): VaultInfo = repository.info()

    override suspend fun runTaskQuery(source: String, notePath: String?, today: LocalDate): TaskQueryResult =
        repository.runTaskQuery(source, notePath, today)

    override suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate) {
        repository.toggleTaskInFile(path, line, expectedText, today)
    }

    override suspend fun periodicNote(period: Period, date: LocalDate): PeriodicNote =
        repository.periodicNote(period, date)

    override suspend fun periodicMonth(month: YearMonth): CalendarMonth = repository.periodicMonth(month)

    override suspend fun listTemplates(): List<String> = repository.listTemplates()

    override suspend fun templateQuestions(name: String): List<TemplateQuestion> =
        repository.templateQuestions(name)

    override suspend fun renderTemplate(
        name: String,
        notePath: String,
        answers: Map<String, String>,
        now: LocalDateTime,
    ): RenderedTemplate = repository.renderTemplate(name, notePath, answers, now)

    override suspend fun createNote(path: String): CreatedNote = repository.createNote(path)

    override suspend fun saveNote(path: String, text: String): SaveResult = repository.saveNote(path, text)
}

/**
 * Chyba k zobrazení: [text] je česká zpráva jádra, [code] určuje radu (`hintOf`) a reakci.
 * Neměnná a bez výjimky, aby šla bezpečně držet ve stavu obrazovky.
 */
data class UiMessage(val text: String, val code: ErrorCode)

/** Převede výjimku jádra na zprávu pro stav obrazovky. */
fun SamarException.toUiMessage(): UiMessage = UiMessage(message.orEmpty(), code)

/** Funkce jádra zatím nemá tělo (`not_implemented`): obrazovka ukáže hlášku, ne poruchu. */
val UiMessage.isNotImplemented: Boolean get() = code == ErrorCode.NOT_IMPLEMENTED
