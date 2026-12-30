package io.github.luquas95.samar.ui.common

import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException

/**
 * Nově založená poznámka. [path] = skutečná cesta (jádro ji může upravit), [templateProblem] =
 * text chyby šablony k ohlášení (`null` = bez šablony, v pořádku, nebo šablony v jádru ještě nejsou).
 * [cursor] = kam má editor postavit kurzor (UTF-16 v uloženém textu, značka `{{cursor}}` šablony).
 */
data class NewNote(val path: String, val templateProblem: String? = null, val cursor: Int? = null)

/**
 * Založí poznámku [path] a vyplní šablonu, kterou k ní určila pravidla vaultu
 * ([CreatedNote.template]). Jeden postup pro strom (ui/vault), odkaz na neexistující poznámku
 * v editoru (ui/editor) i neexistující cíl na obrazovce Odkazy (ui/search).
 *
 * Chyba založení ([create]) se šíří dál, volající řeší např. [ErrorCode.ALREADY_EXISTS]. Chyba
 * šablony poznámku nezruší: zůstane prázdná a chyba se vrátí v [NewNote.templateProblem]
 * (kromě [ErrorCode.NOT_IMPLEMENTED], ta se přeskočí potichu).
 */
suspend fun createNoteWithTemplate(
    path: String,
    create: suspend (path: String) -> CreatedNote,
    render: suspend (template: String, notePath: String) -> RenderedTemplate,
    save: suspend (notePath: String, text: String) -> Unit,
): NewNote {
    val created = create(path)
    val template = created.template ?: return NewNote(created.path)
    return try {
        val rendered = render(template, created.path)
        if (rendered.text.isNotEmpty()) save(created.path, rendered.text)
        NewNote(
            created.path,
            rendered.errors.takeIf { it.isNotEmpty() }?.joinToString("; "),
            rendered.cursor?.coerceIn(0, rendered.text.length),
        )
    } catch (error: SamarException) {
        NewNote(created.path, if (error.code == ErrorCode.NOT_IMPLEMENTED) null else error.message.orEmpty())
    }
}
