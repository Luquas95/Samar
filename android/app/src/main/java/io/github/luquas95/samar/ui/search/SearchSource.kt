package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.Mention
import io.github.luquas95.samar.core.OutgoingLink
import io.github.luquas95.samar.core.PropertiesResult
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.core.SwitchHit
import io.github.luquas95.samar.core.TagCount
import io.github.luquas95.samar.core.TextEdit
import io.github.luquas95.samar.core.VaultManager
import io.github.luquas95.samar.core.VaultRepository
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Funkce jádra, které balík C potřebuje. Obrazovky nevolají [VaultRepository] přímo, ale přes
 * toto rozhraní, aby šly ViewModely testovat s falešným zdrojem. Chyby jsou [SamarException].
 */
interface SearchSource {
    /** Kořen vaultu; podle něj se oddělují nedávné poznámky a dotazy různých vaultů. */
    val root: String

    suspend fun quickSwitch(query: String, limit: Int): List<SwitchHit>

    suspend fun search(query: String, limit: Int): List<SearchHit>

    /**
     * Srovná index s diskem (FFI `syncIndex`, totéž volá strom při návratu do aplikace a tažení
     * dolů): najde poznámky založené, změněné nebo smazané mimo aplikaci.
     */
    suspend fun syncIndex() {}

    suspend fun backlinks(path: String): List<Backlink>

    suspend fun outgoingLinks(path: String): List<OutgoingLink>

    /** Nepropojené zmínky: název nebo alias poznámky [path] v textu bez odkazu. */
    suspend fun unlinkedMentions(path: String): List<Mention> = emptyList()

    suspend fun tags(): List<TagCount>

    suspend fun notesWithTag(tag: String): List<String>

    /** Text poznámky přes jádro (založí sezení, aby uložení poznalo cizí změnu). */
    suspend fun readNote(path: String): String

    suspend fun saveNote(path: String, text: String): SaveResult

    suspend fun createNote(path: String): CreatedNote

    /** Vyplní šablonu [name] pro novou poznámku [notePath] (bez otázek, odpovědi prázdné). */
    suspend fun renderTemplate(name: String, notePath: String): RenderedTemplate

    suspend fun properties(text: String): PropertiesResult

    suspend fun setProperty(text: String, key: String, kind: PropertyKind, input: String?): TextEdit?

    /**
     * Text souboru čtený přímo z disku, bez sezení jádra (jen pro dohledání řádku úryvku).
     * `null`, když soubor nejde přečíst.
     */
    suspend fun readFileText(path: String): String?

    /** Z [paths] vrátí jen ty, které na disku pořád existují (v původním pořadí). */
    suspend fun existingNotes(paths: List<String>): List<String>
}

/** Zdroj nad otevřeným vaultem; vlastnosti počítá [CoreTools]. */
class VaultSearchSource(private val vault: VaultRepository) : SearchSource {
    override val root: String get() = vault.root

    override suspend fun quickSwitch(query: String, limit: Int): List<SwitchHit> = vault.quickSwitch(query, limit)

    override suspend fun search(query: String, limit: Int): List<SearchHit> = vault.search(query, limit)

    override suspend fun syncIndex() {
        vault.syncIndex()
    }

    override suspend fun backlinks(path: String): List<Backlink> = vault.backlinks(path)

    override suspend fun outgoingLinks(path: String): List<OutgoingLink> = vault.outgoingLinks(path)

    override suspend fun unlinkedMentions(path: String): List<Mention> = vault.unlinkedMentions(path)

    override suspend fun tags(): List<TagCount> = vault.tags()

    override suspend fun notesWithTag(tag: String): List<String> = vault.notesWithTag(tag)

    override suspend fun readNote(path: String): String = vault.readNote(path).text

    override suspend fun saveNote(path: String, text: String): SaveResult = vault.saveNote(path, text, overwrite = false)

    override suspend fun createNote(path: String): CreatedNote = vault.createNote(path)

    override suspend fun renderTemplate(name: String, notePath: String): RenderedTemplate =
        vault.renderTemplate(name, notePath)

    override suspend fun properties(text: String): PropertiesResult = CoreTools.properties(text)

    override suspend fun setProperty(text: String, key: String, kind: PropertyKind, input: String?): TextEdit? =
        CoreTools.setProperty(text, key, kind, input)

    override suspend fun readFileText(path: String): String? =
        withContext(Dispatchers.IO) {
            val file = File(vault.root, path)
            try {
                if (file.isFile) file.readText() else null
            } catch (ignored: IOException) {
                null
            } catch (ignored: SecurityException) {
                null
            }
        }

    override suspend fun existingNotes(paths: List<String>): List<String> =
        withContext(Dispatchers.IO) {
            paths.filter { path ->
                try {
                    File(vault.root, path).isFile
                } catch (ignored: SecurityException) {
                    false
                }
            }
        }
}

/** Zdroj z právě otevřeného vaultu; `null` = žádný vault není otevřený. */
fun VaultManager.searchSource(): () -> SearchSource? = { current.value?.let(::VaultSearchSource) }
