package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.Completion
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.HighlightResult
import io.github.luquas95.samar.core.LinkSuggestion
import io.github.luquas95.samar.core.LinkTarget
import io.github.luquas95.samar.core.NoteContent
import io.github.luquas95.samar.core.OutgoingLink
import io.github.luquas95.samar.core.PropertiesResult
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.TagCount
import io.github.luquas95.samar.core.TextEdit
import io.github.luquas95.samar.core.VaultRepository
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.intOrNull

/** Čtení a ukládání poznámky (oddělené kvůli testům [SaveController] s falešnou implementací). */
interface NoteFiles {
    suspend fun readNote(path: String): NoteContent

    suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult

    suspend fun checkExternal(path: String): ExternalState

    suspend fun createNote(path: String): CreatedNote
}

/** Všechno, co editor potřebuje od jádra: otevřený vault ([VaultRepository]) a [CoreTools]. */
interface EditorBackend : NoteFiles {
    /** Kořen vaultu (absolutní cesta) pro náhledy obrázků. */
    val root: String

    suspend fun renderTemplate(name: String, notePath: String): RenderedTemplate

    suspend fun suggestLinks(query: String, limit: Int): List<LinkSuggestion>

    suspend fun suggestTags(query: String, limit: Int): List<TagCount>

    suspend fun linkAt(path: String, text: String, cursor: Int): LinkTarget?

    suspend fun toggleTask(text: String, line: Int): TextEdit?

    suspend fun backlinks(path: String): List<Backlink>

    suspend fun outgoingLinks(path: String): List<OutgoingLink>

    /** `[editor] indent` z nastavení vaultu (0 = tabulátor). */
    suspend fun indentSpaces(): Int

    suspend fun highlight(text: String): HighlightResult

    suspend fun completionAt(text: String, cursor: Int): Completion?

    suspend fun properties(text: String): PropertiesResult

    suspend fun setProperty(text: String, key: String, kind: PropertyKind, input: String?): TextEdit?
}

/** [EditorBackend] nad otevřeným vaultem. */
class VaultEditorBackend(private val vault: VaultRepository) : EditorBackend {
    override val root: String get() = vault.root

    override suspend fun readNote(path: String): NoteContent = vault.readNote(path)

    override suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult =
        vault.saveNote(path, text, overwrite)

    override suspend fun checkExternal(path: String): ExternalState = vault.checkExternal(path)

    override suspend fun createNote(path: String): CreatedNote = vault.createNote(path)

    override suspend fun renderTemplate(name: String, notePath: String): RenderedTemplate =
        vault.renderTemplate(name, notePath)

    override suspend fun suggestLinks(query: String, limit: Int): List<LinkSuggestion> = vault.suggestLinks(query, limit)

    override suspend fun suggestTags(query: String, limit: Int): List<TagCount> = vault.suggestTags(query, limit)

    override suspend fun linkAt(path: String, text: String, cursor: Int): LinkTarget? = vault.linkAt(path, text, cursor)

    override suspend fun toggleTask(text: String, line: Int): TextEdit? = vault.toggleTask(text, line)

    override suspend fun backlinks(path: String): List<Backlink> = vault.backlinks(path)

    override suspend fun outgoingLinks(path: String): List<OutgoingLink> = vault.outgoingLinks(path)

    override suspend fun indentSpaces(): Int =
        try {
            val editor = vault.readConfig(ConfigScope.MERGED)["editor"] as? JsonObject
            ((editor?.get("indent") as? JsonPrimitive)?.intOrNull ?: 0).coerceIn(0, 8)
        } catch (error: SamarException) {
            // Chybějící nebo nečitelné nastavení: výchozí odsazení tabulátorem.
            0
        }

    override suspend fun highlight(text: String): HighlightResult = CoreTools.highlight(text)

    override suspend fun completionAt(text: String, cursor: Int): Completion? = CoreTools.completionAt(text, cursor)

    override suspend fun properties(text: String): PropertiesResult = CoreTools.properties(text)

    override suspend fun setProperty(text: String, key: String, kind: PropertyKind, input: String?): TextEdit? =
        CoreTools.setProperty(text, key, kind, input)
}
