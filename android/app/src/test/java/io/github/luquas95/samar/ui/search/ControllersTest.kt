package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.Mention
import io.github.luquas95.samar.core.OutgoingLink
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.core.SwitchHit
import io.github.luquas95.samar.core.TagCount
import io.github.luquas95.samar.core.TextEdit
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class QuickSwitchControllerTest {
    private val source = FakeSearchSource()
    private val history = FakeHistoryStore()

    private fun hit(path: String) = SwitchHit(path = path, title = titleOf(path), score = 1, positions = listOf(0))

    @Test
    fun typingIsDebouncedAndOnlyLastQueryRuns() =
        runTest {
            source.switchHits = { query -> listOf(hit("$query.md")) }
            val controller = QuickSwitchController(backgroundScope, { source }, history)
            controller.onQueryChange("u")
            advanceTimeBy(50)
            controller.onQueryChange("uv")
            advanceTimeBy(50)
            controller.onQueryChange("uvo")
            assertTrue(controller.state.value.loading)
            advanceTimeBy(QuickSwitchController.DEBOUNCE_MILLIS + 1)
            runCurrent()
            assertEquals(listOf("uvo"), source.switchQueries)
            assertEquals(listOf("uvo.md"), controller.state.value.hits.map { it.path })
            assertFalse(controller.state.value.loading)
            assertEquals("uvo.md", controller.state.value.firstTarget)
        }

    @Test
    fun emptyQueryShowsExistingRecentNotes() =
        runTest {
            source.files["a.md"] = ""
            source.files["c.md"] = ""
            history.notes[source.root] = listOf("c.md", "smazaná.md", "a.md")
            val controller = QuickSwitchController(backgroundScope, { source }, history)
            settle()
            assertEquals(listOf("c.md", "a.md"), controller.state.value.recent)
            // Smazaná poznámka zmizí i z uložené historie.
            assertEquals(listOf("c.md", "a.md"), history.notes[source.root])
            assertTrue(controller.state.value.showsRecent)
            assertEquals("c.md", controller.state.value.firstTarget)
        }

    @Test
    fun clearingQueryCancelsPendingSearch() =
        runTest {
            val controller = QuickSwitchController(backgroundScope, { source }, history)
            controller.onQueryChange("abc")
            advanceTimeBy(10)
            controller.onQueryChange("")
            settle()
            assertTrue(source.switchQueries.isEmpty())
            assertFalse(controller.state.value.loading)
        }

    @Test
    fun openingRecordsRecentNote() =
        runTest {
            history.notes[source.root] = listOf("a.md", "b.md")
            val controller = QuickSwitchController(backgroundScope, { source }, history)
            controller.onOpen("b.md")
            assertEquals(listOf("b.md", "a.md"), history.notes[source.root])
            controller.removeRecent("a.md")
            assertEquals(listOf("b.md"), controller.state.value.recent)
            controller.clearRecent()
            assertTrue(history.notes[source.root].orEmpty().isEmpty())
        }

    @Test
    fun clearedRecentNotesCanBeRestored() =
        runTest {
            source.files["a.md"] = ""
            source.files["b.md"] = ""
            history.notes[source.root] = listOf("a.md", "b.md")
            val controller = QuickSwitchController(backgroundScope, { source }, history)
            settle()
            val previous = controller.clearRecent()
            assertEquals(listOf("a.md", "b.md"), previous)
            assertTrue(controller.state.value.recent.isEmpty())
            // Mezitím otevřená poznámka zůstane navrchu, vrácené bez duplicit pod ní.
            controller.onOpen("b.md")
            controller.restoreRecent(previous)
            assertEquals(listOf("b.md", "a.md"), controller.state.value.recent)
            assertEquals(listOf("b.md", "a.md"), history.notes[source.root])
            // Vymazání prázdné historie nic nevrací (hláška s „Vrátit“ se neukáže).
            history.notes[source.root] = emptyList()
            assertTrue(controller.clearRecent().isEmpty())
        }

    @Test
    fun errorsAndMissingVaultAreReported() =
        runTest {
            source.failures["quickSwitch"] = SamarException(ErrorCode.INDEX, "Index je poškozený.")
            val controller = QuickSwitchController(backgroundScope, { source }, history, initialQuery = "x")
            settle()
            val error = controller.state.value.error
            assertTrue(error is LoadError.Core && error.error.code == ErrorCode.INDEX)
            controller.refresh()
            settle()
            assertNull(controller.state.value.error)

            val noVault = QuickSwitchController(backgroundScope, { null }, history, initialQuery = "x")
            settle()
            assertEquals(LoadError.NoVault, noVault.state.value.error)
        }
}

@OptIn(ExperimentalCoroutinesApi::class)
class SearchControllerTest {
    private val source = FakeSearchSource()
    private val history = FakeHistoryStore()

    @Test
    fun shortQueryDoesNotSearch() =
        runTest {
            val controller = SearchController(backgroundScope, { source }, history)
            controller.onQueryChange("a")
            settle()
            assertTrue(source.searchQueries.isEmpty())
            assertTrue(controller.state.value.tooShort)
            assertNull(controller.state.value.hits)
        }

    @Test
    fun searchIsDebouncedAndCancelsPrevious() =
        runTest {
            source.searchHits = { query -> listOf(SearchHit("$query.md", query, "[$query]")) }
            val controller = SearchController(backgroundScope, { source }, history)
            controller.onQueryChange("pro")
            advanceTimeBy(100)
            controller.onQueryChange("projekt")
            advanceTimeBy(SearchController.DEBOUNCE_MILLIS - 1)
            assertTrue(source.searchQueries.isEmpty())
            advanceTimeBy(2)
            runCurrent()
            assertEquals(listOf("projekt"), source.searchQueries)
            assertEquals(listOf("projekt.md"), controller.state.value.hits?.map { it.path })
        }

    @Test
    fun submitSearchesImmediatelyAndRemembersQuery() =
        runTest {
            val controller = SearchController(backgroundScope, { source }, history)
            controller.onQueryChange("schůzka")
            controller.onSubmit()
            runCurrent()
            assertEquals(listOf("schůzka"), source.searchQueries)
            assertEquals(listOf("schůzka"), history.queries[source.root])
            assertEquals(listOf("schůzka"), controller.state.value.history)
            controller.removeHistory("schůzka")
            assertTrue(controller.state.value.history.isEmpty())
        }

    @Test
    fun clearedQueryHistoryCanBeRestored() =
        runTest {
            history.queries[source.root] = listOf("první", "druhý")
            val controller = SearchController(backgroundScope, { source }, history)
            val previous = controller.clearHistory()
            assertEquals(listOf("první", "druhý"), previous)
            assertTrue(controller.state.value.history.isEmpty())
            assertTrue(history.queries[source.root].orEmpty().isEmpty())
            controller.restoreHistory(previous)
            assertEquals(listOf("první", "druhý"), controller.state.value.history)
            assertEquals(listOf("první", "druhý"), history.queries[source.root])
        }

    @Test
    fun resumeSearchesAgainOnlyWithQuery() =
        runTest {
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "projekt")
            settle()
            assertEquals(listOf("projekt"), source.searchQueries)
            // První obnovení po otevření obrazovky se přeskočí (hledá se už při startu).
            controller.onResume()
            settle()
            assertEquals(listOf("projekt"), source.searchQueries)
            // Návrat z editoru: hledá se znovu.
            controller.onResume()
            settle()
            assertEquals(listOf("projekt", "projekt"), source.searchQueries)
            // Bez dotazu (historie) se nic nehledá.
            controller.onQueryChange("")
            controller.onResume()
            settle()
            assertEquals(listOf("projekt", "projekt"), source.searchQueries)
        }

    @Test
    fun historyIsShownForEmptyQueryAndCanBeReused() =
        runTest {
            history.queries[source.root] = listOf("starý dotaz")
            val controller = SearchController(backgroundScope, { source }, history)
            assertTrue(controller.state.value.showsHistory)
            assertEquals(listOf("starý dotaz"), controller.state.value.history)
            controller.useHistory("starý dotaz")
            runCurrent()
            assertEquals("starý dotaz", controller.state.value.query)
            assertEquals(listOf("starý dotaz"), source.searchQueries)
        }

    @Test
    fun openingResultFindsLineOfSnippet() =
        runTest {
            source.files["denik.md"] = "# Deník\n\nschůzka k projektu v pátek\n"
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "projekt")
            settle()
            controller.open(SearchHit("denik.md", "denik", "… schůzka k [projektu] v pátek …"))
            settle()
            assertEquals(OpenRequest("denik.md", 2), controller.state.value.open)
            assertEquals(listOf("projekt"), history.queries[source.root])
            controller.onOpened()
            assertNull(controller.state.value.open)
        }

    @Test
    fun hitOfNoteDeletedOutsideAppIsRemovedInsteadOfOpened() =
        runTest {
            // Index ještě vrací poznámku, kterou mezitím smazal jiný program (soubor není).
            source.searchHits = { listOf(SearchHit("smazana.md", "smazana", "[slovo]"), SearchHit("zustala.md", "zustala", "[slovo]")) }
            source.files["zustala.md"] = "slovo"
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "slovo")
            settle()
            controller.open(SearchHit("smazana.md", "smazana", "[slovo]"))
            settle()
            assertNull(controller.state.value.open)
            assertEquals("smazana.md", controller.state.value.removed)
            assertEquals(listOf("zustala.md"), controller.state.value.hits?.map { it.path })
            // Obnovené hledání ji už neukáže, i když ji index pořád vrací.
            controller.refresh()
            settle()
            assertEquals(listOf("zustala.md"), controller.state.value.hits?.map { it.path })
            assertNull(controller.state.value.removed)
        }

    @Test
    fun refreshSyncsIndexBeforeSearching() =
        runTest {
            // Poznámku založil jiný program: index ji zná až po srovnání s diskem.
            var indexed = listOf(SearchHit("stara.md", "stara", "[kvetakvak]"))
            source.searchHits = { indexed }
            source.onSync = {
                source.files["nova.md"] = "kvetakvak"
                indexed = indexed + SearchHit("nova.md", "nova", "[kvetakvak]")
            }
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "kvetakvak")
            settle()
            assertEquals(0, source.syncs)
            assertEquals(listOf("stara.md"), controller.state.value.hits?.map { it.path })
            controller.refresh()
            settle()
            assertEquals(1, source.syncs)
            assertEquals(listOf("stara.md", "nova.md"), controller.state.value.hits?.map { it.path })
            assertFalse(controller.state.value.loading)
        }

    @Test
    fun failedIndexSyncStillSearches() =
        runTest {
            source.searchHits = { listOf(SearchHit("a.md", "a", "[slovo]")) }
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "slovo")
            settle()
            source.failures["syncIndex"] = SamarException(ErrorCode.INDEX, "Chyba indexu.")
            controller.refresh()
            settle()
            assertEquals(listOf("slovo", "slovo"), source.searchQueries)
            assertEquals(listOf("a.md"), controller.state.value.hits?.map { it.path })
            assertNull(controller.state.value.error)
        }

    @Test
    fun noteRecreatedOutsideAppIsShownAgainAfterRefresh() =
        runTest {
            source.searchHits = { listOf(SearchHit("vratila.md", "vratila", "[slovo]")) }
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "slovo")
            settle()
            controller.open(SearchHit("vratila.md", "vratila", "[slovo]"))
            settle()
            assertEquals("vratila.md", controller.state.value.removed)
            // Jiný program poznámku se stejnou cestou založil znovu: Obnovit ji zase ukáže.
            source.files["vratila.md"] = "slovo"
            controller.refresh()
            settle()
            assertEquals(listOf("vratila.md"), controller.state.value.hits?.map { it.path })
        }

    @Test
    fun fullPageOfHitsIsMarkedAsLimited() =
        runTest {
            source.searchHits = { (1..3).map { SearchHit("n$it.md", "n$it", "[omega]") } }
            val limited = SearchController(backgroundScope, { source }, history, initialQuery = "omega", limit = 3)
            settle()
            assertTrue(limited.state.value.limited)
            val full = SearchController(backgroundScope, { source }, history, initialQuery = "omega", limit = 10)
            settle()
            assertFalse(full.state.value.limited)
        }

    @Test
    fun searchErrorIsShown() =
        runTest {
            source.failures["search"] = SamarException(ErrorCode.INDEX, "Chyba indexu.")
            val controller = SearchController(backgroundScope, { source }, history, initialQuery = "slovo")
            settle()
            assertTrue(controller.state.value.error is LoadError.Core)
            assertFalse(controller.state.value.loading)
        }
}

@OptIn(ExperimentalCoroutinesApi::class)
class LinksControllerTest {
    private val source = FakeSearchSource()

    @Test
    fun loadsBacklinksAndOutgoing() =
        runTest {
            source.backlinks = listOf(Backlink("a.md", "wiki", 1, "Viz [[Úvod]]."))
            source.outgoing = listOf(OutgoingLink(kind = "wiki", target = "Nová"))
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            settle()
            val state = controller.state.value
            assertEquals(1, state.backlinkCount)
            assertEquals(1, state.outgoingCount)
            assertEquals(OutgoingType.MISSING_NOTE, state.outgoing.valueOrNull?.missing?.single()?.type)
        }

    @Test
    fun failureOfOneListKeepsTheOther() =
        runTest {
            source.failures["backlinks"] = SamarException(ErrorCode.INDEX, "Chyba.")
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            settle()
            assertTrue(controller.state.value.backlinks is Load.Failed)
            assertTrue(controller.state.value.outgoing is Load.Ready)
        }

    @Test
    fun createsMissingNoteAndOpensIt() =
        runTest {
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            controller.createMissing("Nová")
            settle()
            assertEquals(listOf("Nová.md"), source.created)
            assertEquals(OpenRequest("Nová.md"), controller.state.value.open)
        }

    @Test
    fun missingNoteGetsTemplateOfVault() =
        runTest {
            source.templateFor = { "Šablona" }
            source.renderedTemplate = { name, path -> RenderedTemplate(text = "# $path z $name\n") }
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            controller.createMissing("Nová")
            settle()
            assertEquals("# Nová.md z Šablona\n", source.files["Nová.md"])
            assertEquals(OpenRequest("Nová.md"), controller.state.value.open)
        }

    @Test
    fun missingNoteOpensAtTemplateCursor() =
        runTest {
            source.templateFor = { "Šablona" }
            source.renderedTemplate = { _, _ -> RenderedTemplate(text = "# Nová\n- \n", cursor = 9) }
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            controller.createMissing("Nová")
            settle()
            assertEquals(OpenRequest("Nová.md", cursor = 9), controller.state.value.open)
        }

    @Test
    fun existingNoteIsOnlyOpened() =
        runTest {
            source.files["Nová.md"] = "text"
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            controller.createMissing("Nová")
            settle()
            assertTrue(source.created.isEmpty())
            assertEquals(OpenRequest("Nová.md"), controller.state.value.open)
            assertNull(controller.state.value.createError)
        }

    @Test
    fun noVaultIsReported() =
        runTest {
            val controller = LinksController(backgroundScope, { null }, "Úvod.md")
            settle()
            assertEquals(Load.Failed(LoadError.NoVault), controller.state.value.backlinks)
            assertEquals(Load.Failed(LoadError.NoVault), controller.state.value.mentions)
        }

    @Test
    fun loadsUnlinkedMentionsGroupedByNote() =
        runTest {
            source.mentions =
                listOf(
                    Mention("b.md", 7, "Úvod později"),
                    Mention("a.md", 2, "Viz Úvod."),
                    Mention("b.md", 1, "Úvod dřív"),
                )
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            settle()
            val groups = controller.state.value.mentions.valueOrNull.orEmpty()
            assertEquals(listOf("a.md", "b.md"), groups.map { it.path })
            assertEquals(listOf(1, 7), groups[1].mentions.map { it.line })
            assertEquals(3, controller.state.value.mentionCount)
        }

    @Test
    fun noMentionsIsAnEmptyList() =
        runTest {
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            settle()
            assertEquals(Load.Ready(emptyList<MentionGroup>()), controller.state.value.mentions)
        }

    @Test
    fun mentionsFailureKeepsTheOtherLists() =
        runTest {
            source.failures["unlinkedMentions"] = SamarException(ErrorCode.INDEX, "Chyba.")
            val controller = LinksController(backgroundScope, { source }, "Úvod.md")
            settle()
            assertTrue(controller.state.value.mentions is Load.Failed)
            assertTrue(controller.state.value.backlinks is Load.Ready)
            assertTrue(controller.state.value.outgoing is Load.Ready)
        }
}

@OptIn(ExperimentalCoroutinesApi::class)
class PropertiesControllerTest {
    private val source =
        FakeSearchSource().apply {
            properties = ::fakeProperties
        }

    @Test
    fun loadsProperties() =
        runTest {
            source.files["a.md"] = "---\ntitle: Úvod\n---\nText"
            val controller = PropertiesController(backgroundScope, { source }, "a.md")
            settle()
            val view = controller.state.value.load.valueOrNull
            assertEquals(listOf("title"), view?.result?.entries?.map { it.key })
            assertEquals("title: Úvod", view?.frontmatter)
        }

    @Test
    fun setAppliesEditToFreshTextAndSaves() =
        runTest {
            source.files["a.md"] = "Text"
            source.edit = { _, key, _, input -> TextEdit(0, 0, "---\n$key: $input\n---\n", 0, 0) }
            val controller = PropertiesController(backgroundScope, { source }, "a.md")
            settle()
            // Editor mezitím poznámku změnil: úprava se použije na nový text.
            source.files["a.md"] = "Nový text"
            controller.set("stav", PropertyKind.UNKNOWN, "hotovo")
            settle()
            assertEquals("---\nstav: hotovo\n---\nNový text", source.files["a.md"])
            val state = controller.state.value
            assertEquals(1, state.revision)
            assertFalse(state.saving)
            assertEquals(listOf("stav"), state.load.valueOrNull?.result?.entries?.map { it.key })
        }

    @Test
    fun conflictIsReported() =
        runTest {
            source.files["a.md"] = "Text"
            source.edit = { _, _, _, _ -> TextEdit(0, 0, "x", 0, 0) }
            source.saveResult = SaveResult(saved = false)
            val controller = PropertiesController(backgroundScope, { source }, "a.md")
            settle()
            controller.set("a", PropertyKind.TEXT, "1")
            settle()
            assertEquals(LoadError.Conflict, controller.state.value.saveError)
            assertEquals(0, controller.state.value.revision)
            controller.dismissSaveError()
            assertNull(controller.state.value.saveError)
        }

    @Test
    fun invalidValueErrorIsShown() =
        runTest {
            source.files["a.md"] = "Text"
            source.failures["setProperty"] = SamarException(ErrorCode.INVALID_ARGUMENT, "„abc“ není číslo.")
            val controller = PropertiesController(backgroundScope, { source }, "a.md")
            settle()
            controller.set("n", PropertyKind.NUMBER, "abc")
            settle()
            assertTrue(controller.state.value.saveError is LoadError.Core)
            assertTrue(source.saved.isEmpty())
        }

    @Test
    fun unchangedEditDoesNotSave() =
        runTest {
            source.files["a.md"] = "Text"
            val controller = PropertiesController(backgroundScope, { source }, "a.md")
            settle()
            controller.remove("neexistuje")
            settle()
            assertTrue(source.saved.isEmpty())
            assertEquals(0, controller.state.value.revision)
        }

    @Test
    fun missingNoteFailsLoading() =
        runTest {
            val controller = PropertiesController(backgroundScope, { source }, "chybí.md")
            settle()
            val load = controller.state.value.load
            assertTrue(load is Load.Failed && (load.error as LoadError.Core).error.code == ErrorCode.NOT_FOUND)
        }
}

@OptIn(ExperimentalCoroutinesApi::class)
class TagsControllerTest {
    private val source =
        FakeSearchSource().apply {
            tags = listOf(TagCount("projekt", 2), TagCount("projekt/samar", 1), TagCount("deník", 5))
            notesByTag = mapOf("projekt" to listOf("b.md", "A.md"), "projekt/samar" to listOf("s.md"))
        }

    @Test
    fun loadsTreeAndSelectsTag() =
        runTest {
            val controller = TagsController(backgroundScope, { source })
            settle()
            assertEquals(listOf("deník", "projekt"), controller.state.value.rows.map { it.name })
            controller.toggle("projekt")
            assertEquals(listOf("deník", "projekt", "projekt/samar"), controller.state.value.rows.map { it.name })
            controller.select("projekt")
            settle()
            assertEquals(listOf("A.md", "b.md"), controller.state.value.notes.valueOrNull)
            controller.clearSelection()
            assertNull(controller.state.value.selected)
        }

    @Test
    fun initialTagOpensNotesAndExpandsAncestors() =
        runTest {
            val controller = TagsController(backgroundScope, { source }, initialTag = "#projekt/samar")
            settle()
            val state = controller.state.value
            assertEquals("projekt/samar", state.selected)
            assertTrue("projekt" in state.expanded)
            assertEquals(listOf("s.md"), state.notes.valueOrNull)
            assertTrue(state.rows.any { it.name == "projekt/samar" })
        }

    @Test
    fun filterShowsFlatMatches() =
        runTest {
            val persisted = mutableListOf<TagsState>()
            val controller = TagsController(backgroundScope, { source }, onPersist = { persisted += it })
            settle()
            controller.setFilter("sam")
            assertEquals(listOf("projekt/samar"), controller.state.value.rows.map { it.name })
            assertEquals("sam", persisted.last().filter)
        }

    @Test
    fun selectIfExistsPicksOnlyKnownTags() =
        runTest {
            val controller = TagsController(backgroundScope, { source })
            settle()
            assertFalse(controller.selectIfExists("#neni"))
            assertNull(controller.state.value.selected)
            assertTrue(controller.selectIfExists("#Projekt"))
            settle()
            assertEquals("projekt", controller.state.value.selected)
            assertEquals(listOf("A.md", "b.md"), controller.state.value.notes.valueOrNull)
        }

    @Test
    fun tagErrorsAreReported() =
        runTest {
            source.failures["tags"] = SamarException(ErrorCode.INDEX, "Chyba.")
            val controller = TagsController(backgroundScope, { source })
            settle()
            assertTrue(controller.state.value.tags is Load.Failed)
            controller.refresh()
            settle()
            assertTrue(controller.state.value.tags is Load.Ready)
        }
}
