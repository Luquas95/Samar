package io.github.luquas95.samar.ui.vault

import androidx.lifecycle.SavedStateHandle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.EntryKind
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.TreeEntry
import io.github.luquas95.samar.core.TreeSort
import java.time.LocalDateTime
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class FilesViewModelTest {
    private lateinit var vault: FakeVault
    private lateinit var session: FakeSession
    private lateinit var history: FakeHistory
    private lateinit var importer: FakeImporter
    private val now = LocalDateTime.of(2026, 12, 17, 8, 30)

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        vault = FakeVault()
        vault.addNote("denik.md", "# Deník\n")
        vault.addNote("Projekty/Úvod.md", "# Úvod\n")
        vault.addFolder("Prázdná")
        session = FakeSession(vault)
        history = FakeHistory()
        importer = FakeImporter()
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private var activeNote: String? = null
    private var incoming = false
    private val lastNotes = FakeLastNotes()

    private fun viewModel(saved: SavedStateHandle = SavedStateHandle()) =
        FilesViewModel(
            session,
            history,
            importer,
            activeNote = { activeNote },
            hasIncoming = { incoming },
            saved = saved,
            lastNotes = lastNotes,
            fileExists = { root, path ->
                val current = session.currentNow() as? FakeVault
                current != null && current.root == root && current.files.containsKey(path)
            },
        ) { now }

    private fun FilesViewModel.entry(path: String): TreeEntry = uiState.value.entries.first { it.path == path }

    @Test
    fun loadsTreeWithStoredExpandedFolders() =
        runTest {
            history.expandedByRoot[vault.root] = setOf("Projekty")
            val model = viewModel()
            val state = model.uiState.value
            assertFalse(state.loading)
            assertEquals("projekty", state.vaultName)
            assertEquals(listOf("Projekty", "Projekty/Úvod.md", "Prázdná", "denik.md"), state.entries.map { it.path })
        }

    @Test
    fun toggleFolderStoresExpandedAndReloads() =
        runTest {
            val model = viewModel()
            model.toggleFolder("Projekty")
            assertEquals(setOf("Projekty"), history.expandedByRoot[vault.root])
            assertTrue(model.uiState.value.entries.any { it.path == "Projekty/Úvod.md" })
            model.toggleFolder("Projekty")
            assertEquals(emptySet<String>(), history.expandedByRoot[vault.root])
            assertFalse(model.uiState.value.entries.any { it.path == "Projekty/Úvod.md" })
        }

    @Test
    fun sortIsStored() =
        runTest {
            val model = viewModel()
            model.setSort(TreeSort.NAME_DESC)
            assertEquals(TreeSort.NAME_DESC, history.sort)
            // Fake řadí podle kódu znaků: „Prázdná“ > „Projekty“.
            assertEquals("Prázdná", model.uiState.value.entries.first().path)
            assertEquals("denik.md", model.uiState.value.entries.last().path)
        }

    @Test
    fun openNoteAndAttachment() =
        runTest {
            vault.addNote("obr.png")
            val model = viewModel()
            model.openEntry(model.entry("denik.md"))
            assertEquals(FilesTarget.OpenNote("denik.md"), model.uiState.value.target)
            model.navigated()
            model.openEntry(model.entry("obr.png"))
            assertEquals(FilesTarget.OpenExternal("${vault.root}/obr.png"), model.uiState.value.target)
        }

    @Test
    fun createNoteInFolderOpensItAndExpandsParent() =
        runTest {
            val model = viewModel()
            model.showNewNote("Prázdná")
            model.onNameChange("Plán")
            model.confirmName()
            assertTrue("Prázdná/Plán.md" in vault.files)
            assertEquals(FilesTarget.OpenNote("Prázdná/Plán.md"), model.uiState.value.target)
            assertNull(model.uiState.value.dialog)
            assertTrue("Prázdná" in model.uiState.value.expanded)
        }

    @Test
    fun createNoteAppliesTemplate() =
        runTest {
            vault.noteTemplate = "Projekt"
            vault.templates = mapOf("Projekt" to "# Projekt\n")
            val model = viewModel()
            model.showNewNote()
            model.onNameChange("Nový")
            model.confirmName()
            assertEquals("# Projekt\n", vault.files["Nový.md"])
        }

    @Test
    fun createNoteOpensAtTemplateCursor() =
        runTest {
            vault.noteTemplate = "Projekt"
            vault.templates = mapOf("Projekt" to "# Projekt\n- \n")
            vault.templateCursor = 12
            val model = viewModel()
            model.showNewNote()
            model.onNameChange("Nový")
            model.confirmName()
            assertEquals(FilesTarget.OpenNote("Nový.md", cursor = 12), model.uiState.value.target)
        }

    @Test
    fun templateNotImplementedIsSilent() =
        runTest {
            vault.noteTemplate = "Projekt"
            vault.failures["renderTemplate"] = SamarException(ErrorCode.NOT_IMPLEMENTED, "Zatím není hotové.")
            val model = viewModel()
            model.showNewNote()
            model.onNameChange("Nový")
            model.confirmName()
            assertEquals("", vault.files["Nový.md"])
            assertTrue(model.uiState.value.notices.isEmpty())
        }

    @Test
    fun existingNameSuggestsAnother() =
        runTest {
            val model = viewModel()
            model.showNewNote()
            model.onNameChange("denik")
            model.confirmName()
            val dialog = model.uiState.value.dialog as FilesDialog.Name
            assertEquals("denik 2", dialog.name)
            assertEquals(UiMessage.Res(R.string.vault_name_exists), dialog.error)
        }

    @Test
    fun newNoteFromButtonGoesWhereSettingsSay() =
        runTest {
            vault.newNotesLocation = "folder"
            vault.newNotesFolder = "Projekty"
            val model = viewModel()
            model.showNewNote()
            assertEquals(FilesDialog.Name(NameAction.NEW_NOTE, "Projekty"), model.uiState.value.dialog)
            model.onNameChange("Plán")
            model.confirmName()
            assertTrue("Projekty/Plán.md" in vault.files)
            // Nová složka z nabídky jde na stejné místo (jako desktop).
            model.showNewFolder()
            assertEquals(FilesDialog.Name(NameAction.NEW_FOLDER, "Projekty"), model.uiState.value.dialog)
        }

    @Test
    fun newNoteUsesTheFolderOfTheActiveNote() =
        runTest {
            vault.newNotesLocation = "current"
            activeNote = "Projekty/Úvod.md"
            val model = viewModel()
            model.showNewNote()
            assertEquals(listOf<String?>("Projekty/Úvod.md"), vault.newNoteCurrents)
            assertEquals(FilesDialog.Name(NameAction.NEW_NOTE, "Projekty"), model.uiState.value.dialog)
        }

    @Test
    fun folderMenuIgnoresNewNoteLocation() =
        runTest {
            vault.newNotesLocation = "folder"
            vault.newNotesFolder = "Projekty"
            val model = viewModel()
            model.showNewNote("Prázdná")
            assertEquals(FilesDialog.Name(NameAction.NEW_NOTE, "Prázdná"), model.uiState.value.dialog)
            assertFalse("newNoteFolder" in vault.calls)
        }

    @Test
    fun newNoteFallsBackToRootWhenCoreFails() =
        runTest {
            vault.failures["newNoteFolder"] = SamarException(ErrorCode.CONFIG, "Rozbité nastavení.")
            val model = viewModel()
            model.showNewNote()
            assertEquals(FilesDialog.Name(NameAction.NEW_NOTE, ""), model.uiState.value.dialog)
        }

    @Test
    fun homepageOpensOnceAfterTheVaultOpens() =
        runTest {
            vault.homepagePath = "Projekty/Úvod.md"
            val model = viewModel()
            assertEquals(FilesTarget.OpenNote("Projekty/Úvod.md"), model.uiState.value.target)
            model.navigated()
            // Nová obrazovka stromu nad stejným otevřeným vaultem domovskou poznámku znovu neotevře.
            val again = viewModel()
            assertNull(again.uiState.value.target)
        }

    @Test
    fun restoredProcessDoesNotOpenTheHomepageAgain() =
        runTest {
            vault.homepagePath = "Projekty/Úvod.md"
            val saved = SavedStateHandle()
            val model = viewModel(saved)
            assertEquals(FilesTarget.OpenNote("Projekty/Úvod.md"), model.uiState.value.target)
            model.navigated()
            // Konec procesu: Android vrátí zásobník s editorem nahoře a uložený stav stromu. Vault
            // se v novém procesu otevře znovu (nový objekt, brána začíná nanovo), strom vznikne
            // až po návratu z editoru a domovskou poznámku otevřít nesmí.
            val restored = SavedStateHandle(saved.keys().associateWith { saved.get<Any>(it) })
            val reopened = FakeVault(vault.root)
            reopened.addNote("Projekty/Úvod.md", "# Úvod\n")
            reopened.homepagePath = "Projekty/Úvod.md"
            session = FakeSession(reopened)
            val again = viewModel(restored)
            assertFalse(again.uiState.value.loading)
            assertNull(again.uiState.value.target)
            // Jiný vault otevřený na téže obrazovce domovskou poznámku otevře.
            val other = FakeVault("/storage/emulated/0/jiny")
            other.homepagePath = "denik.md"
            other.addNote("denik.md", "# Deník\n")
            session = FakeSession(other)
            assertEquals(FilesTarget.OpenNote("denik.md"), viewModel(restored).uiState.value.target)
        }

    @Test
    fun noHomepageKeepsTheTree() =
        runTest {
            val model = viewModel()
            assertNull(model.uiState.value.target)
            assertTrue("startup" in vault.calls)
        }

    @Test
    fun withoutHomepageTheLastNoteOpens() =
        runTest {
            vault.startupChoice = "last"
            lastNotes.put(vault.root, io.github.luquas95.samar.ui.common.LastNote("Projekty/Úvod.md", 3, 3, 0))
            val model = viewModel()
            assertEquals(FilesTarget.OpenNote("Projekty/Úvod.md"), model.uiState.value.target)
        }

    @Test
    fun homepageWinsOverTheLastNote() =
        runTest {
            vault.homepagePath = "denik.md"
            lastNotes.put(vault.root, io.github.luquas95.samar.ui.common.LastNote("Projekty/Úvod.md"))
            val model = viewModel()
            assertEquals(FilesTarget.OpenNote("denik.md"), model.uiState.value.target)
        }

    @Test
    fun missingLastNoteIsForgotten() =
        runTest {
            vault.startupChoice = "last"
            lastNotes.put(vault.root, io.github.luquas95.samar.ui.common.LastNote("Smazaná.md"))
            val model = viewModel()
            assertNull(model.uiState.value.target)
            assertNull(lastNotes.get(vault.root))
        }

    @Test
    fun restoredProcessDoesNotOpenTheLastNote() =
        runTest {
            vault.startupChoice = "last"
            lastNotes.put(vault.root, io.github.luquas95.samar.ui.common.LastNote("denik.md"))
            val saved = SavedStateHandle()
            viewModel(saved).navigated()
            val restored = SavedStateHandle(saved.keys().associateWith { saved.get<Any>(it) })
            val reopened = FakeVault(vault.root)
            reopened.addNote("denik.md", "# Deník\n")
            session = FakeSession(reopened)
            assertNull(viewModel(restored).uiState.value.target)
        }

    @Test
    fun incomingIntentWinsOverHomepage() =
        runTest {
            vault.homepagePath = "denik.md"
            incoming = true
            val model = viewModel()
            assertNull(model.uiState.value.target)
            assertFalse("homepage" in vault.calls)
        }

    @Test
    fun invalidNameDoesNotCallCore() =
        runTest {
            val model = viewModel()
            vault.calls.clear()
            model.showNewFolder()
            model.onNameChange("a/b")
            model.confirmName()
            val dialog = model.uiState.value.dialog as FilesDialog.Name
            assertEquals(UiMessage.Res(R.string.vault_name_forbidden), dialog.error)
            assertFalse("createFolder" in vault.calls)
        }

    @Test
    fun renameWithoutLinksRenamesDirectly() =
        runTest {
            history.expandedByRoot[vault.root] = setOf("Projekty")
            val model = viewModel()
            model.showRename(model.entry("Projekty"))
            assertEquals("Projekty", (model.uiState.value.dialog as FilesDialog.Name).name)
            model.onNameChange("Práce")
            model.confirmName()
            assertEquals(listOf(Triple("Projekty", "Práce", true)), vault.renameCalls)
            assertTrue("Práce/Úvod.md" in vault.files)
            assertEquals(setOf("Práce"), model.uiState.value.expanded)
            assertNull(model.uiState.value.dialog)
        }

    @Test
    fun renameNoteKeepsExtension() =
        runTest {
            val model = viewModel()
            model.showRename(model.entry("denik.md"))
            assertEquals("denik", (model.uiState.value.dialog as FilesDialog.Name).name)
            model.onNameChange("Deník 2026")
            model.confirmName()
            assertTrue("Deník 2026.md" in vault.files)
        }

    @Test
    fun renameWithLinksAsksAndReportsUpdatedNotes() =
        runTest {
            vault.linkedFrom["denik.md"] = listOf("Projekty/Úvod.md", "Prázdná/x.md")
            val model = viewModel()
            model.showRename(model.entry("denik.md"))
            model.onNameChange("Deník")
            model.confirmName()
            val confirm = model.uiState.value.dialog as FilesDialog.ConfirmRename
            assertEquals(2, confirm.plan.changedNotes.size)
            assertTrue(vault.renameCalls.isEmpty())

            model.setUpdateLinks(false)
            model.setUpdateLinks(true)
            model.confirmRename()
            assertEquals(listOf(Triple("denik.md", "Deník.md", true)), vault.renameCalls)
            assertEquals(UiMessage.Plural(R.plurals.vault_links_updated, 2), model.uiState.value.notices.single().message)
        }

    @Test
    fun moveListsTargetsAndMoves() =
        runTest {
            val model = viewModel()
            model.showMove(model.entry("denik.md"))
            val move = model.uiState.value.dialog as FilesDialog.Move
            assertEquals(listOf("Projekty", "Prázdná"), move.targets)
            model.confirmMove("Prázdná")
            assertTrue("Prázdná/denik.md" in vault.files)
            assertTrue("Prázdná" in model.uiState.value.expanded)
        }

    @Test
    fun moveKeepsTheExtensionWhenTheTreeShowsTheStem() =
        runTest {
            val model = viewModel()
            // Jádro dává poznámkám ve stromu jméno bez `.md` (jen k zobrazení).
            model.showMove(TreeEntry("denik.md", "denik", 0, EntryKind.NOTE))
            model.confirmMove("Prázdná")
            assertTrue("Prázdná/denik.md" in vault.files)
            assertFalse("Prázdná/denik" in vault.files)
        }

    @Test
    fun trashAsksThenRemovesAndPrunesExpanded() =
        runTest {
            history.expandedByRoot[vault.root] = setOf("Projekty")
            val model = viewModel()
            model.showTrash(model.entry("Projekty"))
            assertTrue(model.uiState.value.dialog is FilesDialog.ConfirmTrash)
            assertTrue("Projekty/Úvod.md" in vault.files)
            model.confirmTrash()
            assertFalse("Projekty/Úvod.md" in vault.files)
            assertEquals(emptySet<String>(), model.uiState.value.expanded)
            assertEquals(UiMessage.Res(R.string.vault_trashed, listOf("Projekty")), model.uiState.value.notices.single().message)
        }

    @Test
    fun directDeleteWarnsAndOffersNoUndo() =
        runTest {
            vault.direct = true
            val model = viewModel()
            assertTrue(model.uiState.value.deletesDirectly)
            model.showTrash(model.entry("denik.md"))
            assertEquals(true, (model.uiState.value.dialog as FilesDialog.ConfirmTrash).direct)
            model.confirmTrash()
            assertFalse("denik.md" in vault.files)
            assertTrue(vault.trashed.isEmpty())
            val notice = model.uiState.value.notices.single()
            assertEquals(UiMessage.Res(R.string.vault_deleted, listOf("denik")), notice.message)
            assertEquals(null, notice.action)
        }

    @Test
    fun entryMenuPicksUpDeleteModeChangedInSettings() =
        runTest {
            val model = viewModel()
            assertFalse(model.uiState.value.deletesDirectly)
            vault.direct = true
            model.showEntryMenu(model.entry("denik.md"))
            assertTrue(model.uiState.value.deletesDirectly)
            model.showTrash(model.entry("denik.md"))
            assertEquals(true, (model.uiState.value.dialog as FilesDialog.ConfirmTrash).direct)
        }

    @Test
    fun deleteModeChangedWhileAskingIsShownBeforeAnythingIsDeleted() =
        runTest {
            val model = viewModel()
            model.showTrash(model.entry("denik.md"))
            vault.direct = true
            model.confirmTrash()
            assertTrue("denik.md" in vault.files)
            assertEquals(true, (model.uiState.value.dialog as FilesDialog.ConfirmTrash).direct)
            model.confirmTrash()
            assertFalse("denik.md" in vault.files)
        }

    @Test
    fun trashOffersUndoThatRestoresFromTrash() =
        runTest {
            val model = viewModel()
            model.showTrash(model.entry("Projekty"))
            model.confirmTrash()
            val notice = model.uiState.value.notices.single()
            assertEquals(NoticeAction.UndoTrash("Projekty"), notice.action)
            model.noticeShown(notice.id)

            model.onNoticeAction(NoticeAction.UndoTrash("Projekty"))
            assertTrue("Projekty/Úvod.md" in vault.files)
            assertEquals("# Úvod\n", vault.files["Projekty/Úvod.md"])
            assertTrue(model.uiState.value.entries.any { it.path == "Projekty" })
        }

    @Test
    fun undoTrashOfFolderNeverOverwritesWhatAppearedMeanwhile() =
        runTest {
            val model = viewModel()
            model.showTrash(model.entry("Projekty"))
            model.confirmTrash()
            model.noticeShown(model.uiState.value.notices.single().id)
            vault.folders += "Projekty"
            vault.files["Projekty/Úvod.md"] = "nová\n"

            model.onNoticeAction(NoticeAction.UndoTrash("Projekty"))
            assertEquals("nová\n", vault.files["Projekty/Úvod.md"])
            assertEquals("# Úvod\n", vault.files["Projekty 1/Úvod.md"])
            assertEquals(
                UiMessage.Res(R.string.vault_restored_elsewhere, listOf("Projekty", "Projekty 1")),
                model.uiState.value.notices.single().message,
            )
        }

    @Test
    fun undoTrashSyncsIndexForRestoredFolderContent() =
        runTest {
            val model = viewModel()
            model.showTrash(model.entry("Projekty"))
            model.confirmTrash()
            vault.calls.clear()
            model.onNoticeAction(NoticeAction.UndoTrash("Projekty"))
            // Poznámky uvnitř obnovené složky musí být zase v indexu (hledání, tagy, úkoly).
            assertEquals(listOf("restoreTrashed", "syncIndex"), vault.calls.filter { it == "restoreTrashed" || it == "syncIndex" })
        }

    @Test
    fun undoTrashSurvivesIndexError() =
        runTest {
            val model = viewModel()
            model.showTrash(model.entry("denik.md"))
            model.confirmTrash()
            model.noticeShown(model.uiState.value.notices.single().id)
            vault.failures["syncIndex"] = SamarException(ErrorCode.INDEX, "index")
            model.onNoticeAction(NoticeAction.UndoTrash("denik.md"))
            assertTrue("denik.md" in vault.files)
            assertTrue(model.uiState.value.entries.any { it.path == "denik.md" })
            assertTrue(model.uiState.value.notices.isEmpty())
        }

    @Test
    fun undoTrashErrorIsReported() =
        runTest {
            val model = viewModel()
            model.onNoticeAction(NoticeAction.UndoTrash("nic.md"))
            assertEquals(UiMessage.Core("„nic.md“ v koši není.", null), model.uiState.value.notices.single().message)
        }

    @Test
    fun moveOffersUndoThatMovesBack() =
        runTest {
            val model = viewModel()
            model.showMove(model.entry("denik.md"))
            model.confirmMove("Prázdná")
            val notice = model.uiState.value.notices.single()
            assertEquals(UiMessage.Res(R.string.vault_moved, listOf("denik.md", "Prázdná")), notice.message)
            assertEquals(NoticeAction.UndoMove(from = "denik.md", to = "Prázdná/denik.md", updateLinks = true), notice.action)

            model.onNoticeAction(notice.action!!)
            assertTrue("denik.md" in vault.files)
            assertFalse("Prázdná/denik.md" in vault.files)
            assertEquals(Triple("Prázdná/denik.md", "denik.md", true), vault.renameCalls.last())
        }

    @Test
    fun moveWithLinksShowsOnlyTheUndoNotice() =
        runTest {
            vault.linkedFrom["denik.md"] = listOf("Projekty/Úvod.md")
            val model = viewModel()
            model.showMove(model.entry("denik.md"))
            model.confirmMove("Prázdná")
            model.confirmRename()
            // Hláška o přepsaných odkazech by „Vrátit“ odsunula (oznámení jdou po jednom).
            val notice = model.uiState.value.notices.single()
            assertEquals(UiMessage.Res(R.string.vault_moved, listOf("denik.md", "Prázdná")), notice.message)
            assertEquals(NoticeAction.UndoMove(from = "denik.md", to = "Prázdná/denik.md", updateLinks = true), notice.action)
        }

    @Test
    fun renameInPlaceHasNoUndoNotice() =
        runTest {
            val model = viewModel()
            model.showRename(model.entry("denik.md"))
            model.onNameChange("Deník 2026")
            model.confirmName()
            assertTrue(model.uiState.value.notices.isEmpty())
        }

    @Test
    fun activeNoteIsMarkedAfterLoad() =
        runTest {
            activeNote = "denik.md"
            val model = viewModel()
            assertEquals("denik.md", model.uiState.value.activeNote)
            activeNote = "Projekty/Úvod.md"
            model.onResume()
            assertEquals("Projekty/Úvod.md", model.uiState.value.activeNote)
        }

    @Test
    fun activeRowIndexCountsTheWarningRow() {
        val paths = listOf("a", "b.md", "c.md")
        assertEquals(1, activeRowIndex(paths, "b.md", hasWarnings = false))
        assertEquals(2, activeRowIndex(paths, "b.md", hasWarnings = true))
        assertNull(activeRowIndex(paths, "x.md", hasWarnings = false))
        assertNull(activeRowIndex(paths, null, hasWarnings = false))
    }

    @Test
    fun panelSectionsFollowModules() {
        assertEquals(PanelSection.entries.toList(), PanelSection.visible(null))
        assertEquals(
            listOf(PanelSection.HOME, PanelSection.SEARCH, PanelSection.CALENDAR, PanelSection.MODULES),
            PanelSection.visible(setOf("tasks", "calendar", "daily-notes")),
        )
        assertEquals(
            listOf(PanelSection.HOME, PanelSection.SEARCH, PanelSection.TASKS, PanelSection.MODULES),
            PanelSection.visible(setOf("tasks", "task-views")),
        )
    }

    @Test
    fun trashErrorIsReported() =
        runTest {
            val model = viewModel()
            vault.failures["trash"] = SamarException(ErrorCode.IO, "Disk je plný.")
            model.showTrash(model.entry("denik.md"))
            model.confirmTrash()
            assertNull(model.uiState.value.dialog)
            assertEquals(UiMessage.Core("Disk je plný.", null), model.uiState.value.notices.single().message)
        }

    @Test
    fun firstLoadErrorShowsRetry() =
        runTest {
            vault.failures["tree"] = SamarException(ErrorCode.IO, "Chyba disku.")
            val model = viewModel()
            assertEquals(UiMessage.Core("Chyba disku.", null), model.uiState.value.loadError)
            model.refresh()
            assertNull(model.uiState.value.loadError)
            assertTrue(model.uiState.value.entries.isNotEmpty())
        }

    @Test
    fun indexErrorOffersRebuild() =
        runTest {
            val model = viewModel()
            vault.failures["syncIndex"] = SamarException(ErrorCode.INDEX, "Index je poškozený.")
            model.onResume()
            val notice = model.uiState.value.notices.single()
            assertEquals(NoticeAction.REBUILD_INDEX, notice.action)
            assertFalse(model.uiState.value.refreshing)
            model.noticeShown(notice.id)
            model.onNoticeAction(NoticeAction.REBUILD_INDEX)
            assertEquals(UiMessage.Res(R.string.vault_index_rebuilt), model.uiState.value.notices.single().message)
        }

    @Test
    fun reopensLastVaultWhenNoneIsOpen() =
        runTest {
            session.state.value = null
            session.openable[vault.root] = vault
            history.last = vault.root
            val model = viewModel()
            assertEquals(listOf(vault.root), session.opened)
            assertTrue(model.uiState.value.hasVault)
            assertNull(model.uiState.value.target)
        }

    @Test
    fun reopensLastVaultUnderRealCasePath() =
        runTest {
            val stored = vault.root.replace("emulated", "Emulated")
            session.state.value = null
            session.openable[vault.root] = vault
            history.last = stored
            history.addRecent(stored)
            history.setExpanded(stored, setOf("Projekty"))
            val model =
                FilesViewModel(
                    session,
                    history,
                    importer,
                    saved = SavedStateHandle(),
                    realPath = { path -> if (path == stored) vault.root else path },
                ) { now }
            assertEquals(listOf(vault.root), session.opened)
            assertTrue(model.uiState.value.hasVault)
            assertEquals(vault.root, history.last)
            assertEquals(listOf(vault.root), history.recent())
            assertEquals(setOf("Projekty"), history.expanded(vault.root))
        }

    @Test
    fun goesToPickerWhenReopenFails() =
        runTest {
            session.state.value = null
            history.last = "/storage/emulated/0/chybí"
            val model = viewModel()
            assertEquals(FilesTarget.VaultPicker, model.uiState.value.target)
            assertEquals(1, model.uiState.value.notices.size)
        }

    @Test
    fun closeVaultForgetsLastAndGoesToPicker() =
        runTest {
            history.last = vault.root
            val model = viewModel()
            model.closeVault()
            assertEquals(1, session.closed)
            assertNull(history.last)
            assertEquals(FilesTarget.VaultPicker, model.uiState.value.target)
            assertTrue(session.opened.isEmpty())
        }

    @Test
    fun incomingPathInsideVaultOpensNote() =
        runTest {
            val model = viewModel()
            model.handleIncoming(IncomingRequest.OpenPath("${vault.root}/Projekty/Úvod.md"))
            assertEquals(FilesTarget.OpenNote("Projekty/Úvod.md"), model.uiState.value.target)
        }

    @Test
    fun incomingPathInsideVaultWithOtherCaseOpensNote() =
        runTest {
            val model = viewModel()
            val file = vault.root.replace("/projekty", "/PROJEKTY") + "/Projekty/Úvod.md"
            model.handleIncoming(IncomingRequest.OpenPath(file))
            assertEquals(FilesTarget.OpenNote("Projekty/Úvod.md"), model.uiState.value.target)
        }

    @Test
    fun incomingPathOutsideVaultIsImported() =
        runTest {
            val outside = "/storage/emulated/0/Download/nákup.md"
            importer.sources[ImportSource.LocalFile(outside)] = ImportedFile("nákup.md", "- mléko\n")
            val model = viewModel()
            model.handleIncoming(IncomingRequest.OpenPath(outside))
            val dialog = model.uiState.value.dialog as FilesDialog.Import
            assertEquals("nákup", dialog.name)
            assertEquals(listOf("", "Projekty", "Prázdná"), dialog.folders)

            model.onImportFolder("Projekty")
            model.confirmImportAsNote()
            assertEquals("- mléko\n", vault.files["Projekty/nákup.md"])
            assertEquals(FilesTarget.OpenNote("Projekty/nákup.md"), model.uiState.value.target)
        }

    @Test
    fun unreadableContentIsReported() =
        runTest {
            val model = viewModel()
            model.handleIncoming(IncomingRequest.ImportContent("content://cz.example/1"))
            assertNull(model.uiState.value.dialog)
            assertEquals(UiMessage.Res(R.string.vault_import_unreadable), model.uiState.value.notices.single().message)
            assertFalse(model.uiState.value.busy)
        }

    @Test
    fun sharedTextAsNewNote() =
        runTest {
            val model = viewModel()
            model.handleIncoming(IncomingRequest.ShareText("Koupit chleba\r\na mléko", subject = null))
            val dialog = model.uiState.value.dialog as FilesDialog.ShareText
            assertEquals("Koupit chleba", dialog.name)
            model.confirmImportAsNote()
            assertEquals("Koupit chleba\na mléko", vault.files["Koupit chleba.md"])
        }

    @Test
    fun sharedTextDefaultsToTheNewNotesFolder() =
        runTest {
            vault.newNotesLocation = "folder"
            vault.newNotesFolder = "Inbox"
            val model = viewModel()
            model.handleIncoming(IncomingRequest.ShareText("Nápad", subject = null))
            val dialog = model.uiState.value.dialog as FilesDialog.ShareText
            assertEquals("Inbox", dialog.folder)
            assertTrue("Inbox" in dialog.folders)
            model.confirmImportAsNote()
            assertEquals("Nápad", vault.files["Inbox/Nápad.md"])
            assertTrue("Inbox" in vault.folders)
        }

    @Test
    fun sharedTextAppendsToExistingDailyNote() =
        runTest {
            vault.addNote(vault.dailyPath, "# 17. 12.\n")
            val model = viewModel()
            model.handleIncoming(IncomingRequest.ShareText("odkaz", subject = "Článek"))
            model.appendToDaily()
            assertEquals("# 17. 12.\n\nodkaz\n", vault.files[vault.dailyPath])
            assertEquals(FilesTarget.OpenNote(vault.dailyPath), model.uiState.value.target)
        }

    @Test
    fun sharedTextCreatesDailyNoteWithTemplate() =
        runTest {
            vault.dailyTemplate = "Den"
            vault.templates = mapOf("Den" to "# Den\n")
            val model = viewModel()
            model.handleIncoming(IncomingRequest.ShareText("odkaz", subject = null))
            model.appendToDaily()
            assertEquals("# Den\n\nodkaz\n", vault.files[vault.dailyPath])
            assertTrue("Deník" in vault.folders)
        }

    @Test
    fun dailyNoteNotImplementedKeepsDialog() =
        runTest {
            vault.failures["dailyNote"] = SamarException(ErrorCode.NOT_IMPLEMENTED, "Zatím není hotové.")
            val model = viewModel()
            model.handleIncoming(IncomingRequest.ShareText("odkaz", subject = null))
            model.appendToDaily()
            val dialog = model.uiState.value.dialog as FilesDialog.ShareText
            assertEquals(UiMessage.Core("Zatím není hotové.", R.string.error_hint_not_implemented), dialog.error)
        }

    @Test
    fun entryMenuAndDismiss() =
        runTest {
            val model = viewModel()
            val entry = model.entry("denik.md")
            assertEquals(EntryKind.NOTE, entry.kind)
            model.showEntryMenu(entry)
            assertEquals(FilesDialog.EntryMenu(entry), model.uiState.value.dialog)
            model.dismissDialog()
            assertNull(model.uiState.value.dialog)
        }
}
