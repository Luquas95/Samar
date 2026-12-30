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
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth

/** Falešné jádro pro testy ViewModelů: odpovědi se nastavují, volání se zapisují. */
class FakeTasksBackend : TasksBackend {
    val queries = mutableListOf<String>()
    val toggles = mutableListOf<Triple<String, Int, String>>()
    val created = mutableListOf<String>()
    val saved = mutableMapOf<String, String>()
    val rendered = mutableListOf<Pair<String, Map<String, String>>>()

    /** Čas (`now`), se kterým se šablony vyplňovaly. */
    val renderedAt = mutableListOf<LocalDateTime>()

    var queryResult: (String) -> TaskQueryResult = { TaskQueryResult() }
    var toggleError: SamarException? = null
    var periodic: (Period, LocalDate) -> PeriodicNote = { _, date -> PeriodicNote("Deník/$date.md", exists = false) }
    var month: (YearMonth) -> CalendarMonth = { CalendarMonth() }
    var templates: List<String> = emptyList()
    var questions: Map<String, List<TemplateQuestion>> = emptyMap()
    var render: (String, Map<String, String>) -> RenderedTemplate = { name, _ -> RenderedTemplate("# $name\n") }
    var createdTemplate: String? = null
    var notImplemented: Boolean = false

    private fun check() {
        if (notImplemented) throw SamarException(ErrorCode.NOT_IMPLEMENTED, "Funkce zatím není hotová.")
    }

    override suspend fun info(): VaultInfo = VaultInfo(name = "proj", root = "/vault")

    override suspend fun runTaskQuery(source: String, notePath: String?, today: LocalDate): TaskQueryResult {
        queries += source
        return queryResult(source)
    }

    override suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate) {
        toggleError?.let { throw it }
        toggles += Triple(path, line, expectedText)
    }

    override suspend fun periodicNote(period: Period, date: LocalDate): PeriodicNote {
        check()
        return periodic(period, date)
    }

    override suspend fun periodicMonth(month: YearMonth): CalendarMonth {
        check()
        return this.month(month)
    }

    override suspend fun listTemplates(): List<String> {
        check()
        return templates
    }

    override suspend fun templateQuestions(name: String): List<TemplateQuestion> {
        check()
        return questions[name] ?: emptyList()
    }

    override suspend fun renderTemplate(
        name: String,
        notePath: String,
        answers: Map<String, String>,
        now: LocalDateTime,
    ): RenderedTemplate {
        check()
        rendered += name to answers
        renderedAt += now
        return render(name, answers)
    }

    override suspend fun createNote(path: String): CreatedNote {
        if (path in created) throw SamarException(ErrorCode.ALREADY_EXISTS, "Poznámka už existuje.")
        created += path
        return CreatedNote(path, createdTemplate)
    }

    override suspend fun saveNote(path: String, text: String): SaveResult {
        saved[path] = text
        return SaveResult(saved = true)
    }
}

/** Uložené volby v paměti. */
class FakeTaskPrefs(
    override var preset: TaskPreset = TaskPreset.TODAY,
    override var grouping: TaskGrouping = TaskGrouping.FILENAME,
    override var customQuery: String = "not done",
) : TaskPrefs
