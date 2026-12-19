package io.github.luquas95.samar.ui.vault

import io.github.luquas95.samar.R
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
class VaultPickerViewModelTest {
    private val storage = "/storage/emulated/0"
    private val vaultRoot = "$storage/projekty"
    private lateinit var session: FakeSession
    private lateinit var history: FakeHistory
    private lateinit var folders: FakeFolders

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        session = FakeSession()
        history = FakeHistory()
        folders = FakeFolders(storage)
        folders.dirs += vaultRoot
        folders.dirs += "$storage/Download"
        session.openable[vaultRoot] = FakeVault(vaultRoot)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun viewModel() = VaultPickerViewModel(session, history, folders)

    @Test
    fun autoOpensLastVaultOnceAfterPermission() =
        runTest {
            history.last = vaultRoot
            val model = viewModel()
            assertTrue(session.opened.isEmpty())
            model.onPermissionChecked(true)
            assertEquals(listOf(vaultRoot), session.opened)
            assertEquals(vaultRoot, model.uiState.value.openedRoot)
            assertEquals(listOf(vaultRoot), history.recent())

            model.navigated()
            model.onPermissionChecked(true)
            assertEquals(1, session.opened.size)
            assertNull(model.uiState.value.openedRoot)
        }

    @Test
    fun openUsesRealPathAndReplacesStaleRecent() =
        runTest {
            val stale = "$storage/PROJEKTY"
            folders.dirs += stale
            folders.real[stale] = vaultRoot
            history.addRecent(stale)
            history.last = stale
            val model = viewModel()
            model.onPermissionChecked(true)
            assertEquals(listOf(vaultRoot), session.opened)
            assertEquals(listOf(vaultRoot), history.recent())
            assertEquals(vaultRoot, history.last)
        }

    @Test
    fun storedRecentPathsGetRealCase() =
        runTest {
            val stale = "$storage/documents/Stary"
            val real = "$storage/Documents/Stary"
            folders.real[stale] = real
            history.addRecent(stale)
            history.addRecent(vaultRoot)
            history.setExpanded(stale, setOf("a"))
            val model = viewModel()
            model.onPermissionChecked(true)
            assertEquals(listOf(vaultRoot, real), history.recent())
            assertEquals(setOf("a"), history.expanded(real))
            assertEquals(listOf(vaultRoot, real), model.uiState.value.recent.map { it.path })
        }

    @Test
    fun noAutoOpenWithoutPermission() =
        runTest {
            history.last = vaultRoot
            val model = viewModel()
            model.onPermissionChecked(false)
            assertEquals(PermissionStatus.DENIED, model.uiState.value.permission)
            assertTrue(session.opened.isEmpty())
        }

    @Test
    fun alreadyOpenVaultNavigatesImmediately() =
        runTest {
            session.state.value = FakeVault(vaultRoot)
            val model = viewModel()
            assertEquals(vaultRoot, model.uiState.value.openedRoot)
        }

    @Test
    fun browsingStaysInsideStorage() =
        runTest {
            val model = viewModel()
            model.onPermissionChecked(true)
            assertTrue(model.uiState.value.atStorageRoot)
            assertEquals(listOf("Download", "projekty"), model.uiState.value.folders.map { it.name })

            model.browse(vaultRoot)
            assertEquals(vaultRoot, model.uiState.value.browsePath)
            assertEquals(vaultRoot, history.lastBrowse)
            assertTrue(model.browseUp())
            assertEquals(storage, model.uiState.value.browsePath)
            assertFalse(model.browseUp())

            model.browse("/data/data")
            assertEquals(storage, model.uiState.value.browsePath)
        }

    @Test
    fun startsInLastBrowsedFolder() =
        runTest {
            history.lastBrowse = "$storage/Download"
            val model = viewModel()
            assertEquals("$storage/Download", model.uiState.value.browsePath)
        }

    @Test
    fun storageRootCannotBeVault() =
        runTest {
            val model = viewModel()
            model.openVault(storage)
            assertTrue(session.opened.isEmpty())
            assertEquals(UiMessage.Res(R.string.vault_picker_root_not_allowed), model.uiState.value.notices.single().message)
        }

    @Test
    fun openFailureIsReported() =
        runTest {
            history.addRecent("$storage/Download")
            history.last = "$storage/Download"
            val model = viewModel()
            model.openVault("$storage/Download")
            assertNull(model.uiState.value.opening)
            assertNull(model.uiState.value.openedRoot)
            assertTrue(model.uiState.value.notices.single().message is UiMessage.Core)
            assertNull(history.last)
        }

    @Test
    fun newFolderValidatesThenOpensAsVault() =
        runTest {
            val model = viewModel()
            model.onPermissionChecked(true)
            model.showNewFolder()
            model.onNewFolderName(".skryta")
            model.confirmNewFolder(openAsVault = true)
            val dialog = model.uiState.value.dialog as PickerDialog.NewFolder
            assertEquals(UiMessage.Res(R.string.vault_name_hidden), dialog.error)

            model.onNewFolderName("poznamky")
            session.openable["$storage/poznamky"] = FakeVault("$storage/poznamky")
            model.confirmNewFolder(openAsVault = true)
            assertNull(model.uiState.value.dialog)
            assertEquals("$storage/poznamky", model.uiState.value.openedRoot)
        }

    @Test
    fun newFolderExistingShowsError() =
        runTest {
            val model = viewModel()
            model.showNewFolder()
            model.onNewFolderName("projekty")
            model.confirmNewFolder(openAsVault = false)
            val dialog = model.uiState.value.dialog as PickerDialog.NewFolder
            assertEquals(UiMessage.Res(R.string.vault_folder_exists), dialog.error)
        }

    @Test
    fun recentListMarksMissingAndCanBeEdited() =
        runTest {
            history.addRecent("$storage/smazany")
            history.addRecent(vaultRoot)
            val model = viewModel()
            assertEquals(listOf(true, false), model.uiState.value.recent.map { it.available })
            model.removeRecent("$storage/smazany")
            assertEquals(listOf(vaultRoot), model.uiState.value.recent.map { it.path })
        }
}
