package io.github.luquas95.samar.ui.tasks

import io.github.luquas95.samar.core.QuestionType
import io.github.luquas95.samar.core.TemplateQuestion

/**
 * Otázky šablony a rozepsané odpovědi (klíč otázky → odpověď). Drží ji ViewModel, takže
 * odpovědi přežijí otočení obrazovky.
 */
data class TemplateForm(
    val template: String,
    val questions: List<TemplateQuestion>,
    val answers: Map<String, String>,
) {
    fun withAnswer(key: String, value: String): TemplateForm = copy(answers = answers + (key to value))

    /** Odpověď na otázku (u výběru vždy jedna z možností). */
    fun answerOf(question: TemplateQuestion): String = answers[question.key] ?: ""

    companion object {
        /** Formulář s výchozími odpověďmi: výběr = první možnost, text = prázdný. */
        fun of(template: String, questions: List<TemplateQuestion>): TemplateForm =
            TemplateForm(
                template = template,
                questions = questions,
                answers =
                    questions.associate { question ->
                        val initial =
                            if (question.type == QuestionType.SELECT) question.options.firstOrNull().orEmpty() else ""
                        question.key to initial
                    },
            )
    }
}

/** Vyplněná šablona s chybami výrazů: obrazovka se zeptá, zda ji použít i tak. */
data class TemplateWarnings(val template: String, val errors: List<String>)
