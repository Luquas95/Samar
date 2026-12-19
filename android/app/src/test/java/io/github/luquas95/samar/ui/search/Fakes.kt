package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.OutgoingLink
import io.github.luquas95.samar.core.PropertiesResult
import io.github.luquas95.samar.core.Property
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.core.SwitchHit
import io.github.luquas95.samar.core.TagCount
import io.github.luquas95.samar.core.TextEdit
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent

/** Virtuální čas, za který doběhne každá práce kontrolérů (prodlevy hledání jsou pod sekundu). */
private const val SETTLE_MILLIS = 60_000L

/**
 * Nechá doběhnout korutiny kontrolérů spuštěné v `backgroundScope`. `advanceUntilIdle()` to
 * neumí: skončí, jakmile nezbývá žádná úloha v popředí, a úlohy na pozadí přeskočí. Posun
 * virtuálního času spustí všechny úlohy, které mezitím přijdou na řadu, i ty na pozadí.
 */
@OptIn(ExperimentalCoroutinesApi::class)
fun TestScope.settle() {
    advanceTimeBy(SETTLE_MILLIS)
    runCurrent()
}

/** Falešný vault v paměti; zaznamenává volání a umí hlásit chyby. */
class FakeSearchSource(override val root: String = "/vault") : SearchSource {
    val files = linkedMapOf<String, String>()
    var switchHits: (String) -> List<SwitchHit> = { emptyList() }
    var searchHits: (String) -> List<SearchHit> = { emptyList() }
    var backlinks: List<Backlink> = emptyList()
    var outgoing: List<OutgoingLink> = emptyList()
    var mentions: List<io.github.luquas95.samar.core.Mention> = emptyList()
    var tags: List<TagCount> = emptyList()
    var notesByTag: Map<String, List<String>> = emptyMap()
    var properties: (String) -> PropertiesResult = { PropertiesResult(valid = true) }
    var edit: (text: String, key: String, kind: PropertyKind, input: String?) -> TextEdit? = { _, _, _, _ -> null }
    var saveResult: SaveResult = SaveResult(saved = true)

    /** Chyba, kterou hodí příští volání dané funkce (podle jména). */
    val failures = mutableMapOf<String, SamarException>()

    val switchQueries = mutableListOf<String>()
    val searchQueries = mutableListOf<String>()
    val saved = mutableListOf<Pair<String, String>>()
    val created = mutableListOf<String>()
    var readNotes = 0

    private fun check(name: String) {
        failures.remove(name)?.let { throw it }
    }

    override suspend fun quickSwitch(query: String, limit: Int): List<SwitchHit> {
        switchQueries += query
        check("quickSwitch")
        return switchHits(query).take(limit)
    }

    override suspend fun search(query: String, limit: Int): List<SearchHit> {
        searchQueries += query
        check("search")
        return searchHits(query).take(limit)
    }

    /** Srovnání indexu s diskem: počet volání a co při něm „index“ zjistí. */
    var syncs = 0
    var onSync: () -> Unit = {}

    override suspend fun syncIndex() {
        syncs++
        check("syncIndex")
        onSync()
    }

    override suspend fun backlinks(path: String): List<Backlink> {
        check("backlinks")
        return backlinks
    }

    override suspend fun outgoingLinks(path: String): List<OutgoingLink> {
        check("outgoingLinks")
        return outgoing
    }

    override suspend fun unlinkedMentions(path: String): List<io.github.luquas95.samar.core.Mention> {
        check("unlinkedMentions")
        return mentions
    }

    override suspend fun tags(): List<TagCount> {
        check("tags")
        return tags
    }

    override suspend fun notesWithTag(tag: String): List<String> {
        check("notesWithTag")
        return notesByTag[tag].orEmpty()
    }

    override suspend fun readNote(path: String): String {
        readNotes++
        check("readNote")
        return files[path] ?: throw SamarException(ErrorCode.NOT_FOUND, "Soubor $path neexistuje.")
    }

    override suspend fun saveNote(path: String, text: String): SaveResult {
        check("saveNote")
        if (saveResult.saved) {
            files[path] = text
            saved += path to text
        }
        return saveResult
    }

    override suspend fun createNote(path: String): CreatedNote {
        check("createNote")
        if (path in files) throw SamarException(ErrorCode.ALREADY_EXISTS, "Poznámka $path už existuje.")
        files[path] = ""
        created += path
        return CreatedNote(path, templateFor(path))
    }

    /** Šablona, kterou [createNote] přiřadí nové poznámce, a její vyplněný text. */
    var templateFor: (String) -> String? = { null }
    var renderedTemplate: (String, String) -> RenderedTemplate = { _, _ -> RenderedTemplate(text = "") }

    override suspend fun renderTemplate(name: String, notePath: String): RenderedTemplate {
        check("renderTemplate")
        return renderedTemplate(name, notePath)
    }

    override suspend fun properties(text: String): PropertiesResult = properties.invoke(text)

    override suspend fun setProperty(text: String, key: String, kind: PropertyKind, input: String?): TextEdit? {
        check("setProperty")
        return edit(text, key, kind, input)
    }

    override suspend fun readFileText(path: String): String? = files[path]

    override suspend fun existingNotes(paths: List<String>): List<String> = paths.filter { it in files }
}

/** Historie v paměti. */
class FakeHistoryStore : HistoryStore {
    val notes = mutableMapOf<String, List<String>>()
    val queries = mutableMapOf<String, List<String>>()

    override fun recentNotes(root: String): List<String> = notes[root].orEmpty()

    override fun saveRecentNotes(root: String, paths: List<String>) {
        notes[root] = paths
    }

    override fun recentQueries(root: String): List<String> = queries[root].orEmpty()

    override fun saveRecentQueries(root: String, queries: List<String>) {
        this.queries[root] = queries
    }
}

/** Jednoduchý „frontmatter“ pro testy: řádky `klíč: hodnota` mezi `---`. */
fun fakeProperties(text: String): PropertiesResult {
    val front = frontmatterOf(text) ?: return PropertiesResult(valid = true)
    if (front.contains("::")) return PropertiesResult(valid = false)
    val entries =
        front.lines().filter { it.contains(':') }.map {
            Property(key = it.substringBefore(':').trim(), kind = PropertyKind.TEXT, text = it.substringAfter(':').trim())
        }
    return PropertiesResult(valid = true, entries = entries)
}
