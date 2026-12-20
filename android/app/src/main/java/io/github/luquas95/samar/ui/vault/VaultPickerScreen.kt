@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.vault

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.R
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Výběr vaultu ([io.github.luquas95.samar.ui.navigation.Route.VaultPicker]). */
@Composable
fun VaultPickerScreen(onOpened: () -> Unit) {
    val app = samarApp()
    val viewModel: VaultPickerViewModel =
        viewModel(
            factory =
                viewModelFactory {
                    initializer {
                        VaultPickerViewModel(ManagerVaultSession(app.vaultManager), PrefsVaultHistory(app), DiskFolders())
                    }
                },
        )
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val permission = rememberStoragePermissionState()
    val snackbar = remember { SnackbarHostState() }

    LaunchedEffect(permission.granted) { viewModel.onPermissionChecked(permission.granted) }
    LaunchedEffect(state.openedRoot) {
        if (state.openedRoot != null) {
            viewModel.navigated()
            onOpened()
        }
    }
    NoticeEffect(state.notices, snackbar, viewModel::noticeShown)

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.vault_title_picker)) },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        val content = Modifier.padding(padding).fillMaxSize()
        when {
            !permission.granted ->
                PermissionRequiredContent(permission, content)
            state.opening != null ->
                LoadingContent(
                    stringResource(R.string.vault_picker_opening, state.opening.orEmpty().substringAfterLast('/')),
                    content,
                )
            else -> PickerContent(state, viewModel, content)
        }
    }

    when (val dialog = state.dialog) {
        is PickerDialog.NewFolder -> NewFolderDialog(dialog, viewModel)
        null -> Unit
    }
}

@Composable
private fun PickerContent(state: VaultPickerUiState, viewModel: VaultPickerViewModel, modifier: Modifier) {
    PickerPanes(state, viewModel, LocalSamarPalette.current, modifier.fillMaxWidth())
}

/** Jedna věta pro nového uživatele, co je vault (VLT-1): pod záložkami, na šířku nad oběma panely. */
@Composable
private fun PickerIntro() {
    Text(
        text = stringResource(R.string.vault_picker_intro),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

@Composable
private fun PickerPanes(
    state: VaultPickerUiState,
    viewModel: VaultPickerViewModel,
    palette: io.github.luquas95.samar.ui.theme.SamarPalette,
    modifier: Modifier,
) {
    BoxWithConstraints(modifier = modifier) {
        if (maxWidth >= WideLayoutMinWidth) {
            Column(Modifier.fillMaxSize()) {
                PickerIntro()
                HorizontalDivider(color = palette.border)
                Row(Modifier.fillMaxWidth().weight(1f)) {
                    Column(Modifier.weight(1f).fillMaxHeight()) {
                        SectionTitle(stringResource(R.string.vault_picker_recent))
                        RecentList(state, viewModel, Modifier.weight(1f))
                    }
                    VerticalDivider(color = palette.border)
                    Column(Modifier.weight(1.4f).fillMaxHeight()) {
                        SectionTitle(stringResource(R.string.vault_picker_browse))
                        FolderBrowser(state, viewModel, Modifier.weight(1f))
                    }
                }
            }
        } else {
            var tab by rememberSaveable { mutableIntStateOf(if (state.recent.isEmpty()) 1 else 0) }
            Column(Modifier.fillMaxSize()) {
                PrimaryTabRow(selectedTabIndex = tab, containerColor = MaterialTheme.colorScheme.background) {
                    Tab(
                        selected = tab == 0,
                        onClick = { tab = 0 },
                        text = { Text(stringResource(R.string.vault_picker_recent)) },
                        modifier = Modifier.heightIn(min = TouchTarget),
                    )
                    Tab(
                        selected = tab == 1,
                        onClick = { tab = 1 },
                        text = { Text(stringResource(R.string.vault_picker_browse)) },
                        modifier = Modifier.heightIn(min = TouchTarget),
                    )
                }
                HorizontalDivider(color = palette.border)
                PickerIntro()
                if (tab == 0) {
                    RecentList(state, viewModel, Modifier.weight(1f), onBrowse = { tab = 1 })
                } else {
                    FolderBrowser(state, viewModel, Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp).semantics { heading() },
    )
}

@Composable
private fun RecentList(
    state: VaultPickerUiState,
    viewModel: VaultPickerViewModel,
    modifier: Modifier,
    onBrowse: (() -> Unit)? = null,
) {
    val palette = LocalSamarPalette.current
    if (state.recent.isEmpty()) {
        MessageContent(
            title = stringResource(R.string.vault_picker_recent_empty),
            text = stringResource(R.string.vault_picker_recent_empty_text),
            icon = VaultIcons.Folder,
            actionLabel = onBrowse?.let { stringResource(R.string.vault_picker_browse) },
            onAction = onBrowse,
            modifier = modifier,
        )
        return
    }
    LazyColumn(modifier = modifier.fillMaxWidth()) {
        items(state.recent, key = { it.path }) { vault ->
            val unavailable = stringResource(R.string.vault_picker_unavailable)
            ListItem(
                headlineContent = { Text(vault.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                supportingContent = {
                    Text(
                        text =
                            VaultPaths.storageDisplayPath(vault.path, state.storageRoot).let { path ->
                                if (vault.available) path else "$unavailable · $path"
                            },
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        color = if (vault.available) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.error,
                    )
                },
                leadingContent = {
                    Icon(
                        VaultIcons.Folder,
                        contentDescription = null,
                        tint = if (vault.available) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                },
                trailingContent = {
                    IconButton(onClick = { viewModel.removeRecent(vault.path) }) {
                        Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.vault_picker_remove_recent, vault.name))
                    }
                },
                colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.background),
                modifier =
                    Modifier
                        .heightIn(min = TouchTarget)
                        .clickable(
                            enabled = vault.available,
                            onClickLabel = stringResource(R.string.vault_picker_open_label),
                        ) { viewModel.openVault(vault.path) },
            )
            HorizontalDivider(color = palette.border)
        }
    }
}

@Composable
private fun FolderBrowser(state: VaultPickerUiState, viewModel: VaultPickerViewModel, modifier: Modifier) {
    val palette = LocalSamarPalette.current
    BackHandler(enabled = !state.atStorageRoot) { viewModel.browseUp() }
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { viewModel.browseUp() }, enabled = !state.atStorageRoot) {
                Icon(Icons.Filled.KeyboardArrowUp, contentDescription = stringResource(R.string.vault_picker_up))
            }
            Text(
                text = displayPath(state),
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 1,
                overflow = TextOverflow.StartEllipsis,
                modifier = Modifier.weight(1f).padding(horizontal = 4.dp),
            )
            IconButton(onClick = viewModel::refreshBrowse) {
                Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.vault_action_refresh))
            }
        }
        HorizontalDivider(color = palette.border)
        Column(Modifier.weight(1f)) {
            val error = state.browseError
            when {
                state.browseLoading && state.folders.isEmpty() ->
                    LoadingContent(stringResource(R.string.vault_loading_folders))
                error != null ->
                    MessageContent(
                        title = error.text(),
                        isError = true,
                        actionLabel = stringResource(R.string.action_retry),
                        onAction = viewModel::refreshBrowse,
                    )
                state.folders.isEmpty() ->
                    MessageContent(title = stringResource(R.string.vault_picker_no_subfolders), icon = VaultIcons.FolderOpen)
                else ->
                    LazyColumn(Modifier.fillMaxSize()) {
                        items(state.folders, key = { it.path }) { folder ->
                            FolderRow(folder) { viewModel.browse(folder.path) }
                            HorizontalDivider(color = palette.border)
                        }
                    }
            }
        }
        HorizontalDivider(color = palette.border)
        // Založení složky jako tlačítko s textem vedle hlavní volby (VLT-1), ne jen ikona v řádku cesty.
        Row(
            modifier = Modifier.fillMaxWidth().padding(16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Obrys v barvě akcentu jako text: s obrysem `muted` (výchozí `outline`) tlačítko vedle
            // plného „Otevřít … jako vault“ vypadalo neaktivní.
            OutlinedButton(
                onClick = viewModel::showNewFolder,
                modifier = Modifier.heightIn(min = TouchTarget),
                border = BorderStroke(1.dp, palette.accent),
                colors = ButtonDefaults.outlinedButtonColors(contentColor = palette.accent),
            ) {
                Icon(VaultIcons.NewFolder, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.vault_action_new_folder), maxLines = 1)
            }
            Button(
                onClick = { viewModel.openVault(state.browsePath) },
                enabled = !state.atStorageRoot,
                modifier = Modifier.weight(1f).heightIn(min = TouchTarget),
            ) {
                Text(
                    text =
                        if (state.atStorageRoot) {
                            stringResource(R.string.vault_picker_choose_folder)
                        } else {
                            stringResource(R.string.vault_picker_open_here, state.browseName)
                        },
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun FolderRow(folder: FolderItem, onClick: () -> Unit) {
    ListItem(
        headlineContent = { Text(folder.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent =
            if (folder.vaultLike) {
                { Text(stringResource(R.string.vault_picker_looks_like_vault), color = MaterialTheme.colorScheme.primary) }
            } else {
                null
            },
        leadingContent = {
            Icon(VaultIcons.Folder, contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(24.dp))
        },
        colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.background),
        modifier =
            Modifier
                .heightIn(min = TouchTarget)
                .clickable(onClickLabel = stringResource(R.string.vault_picker_enter_label), onClick = onClick),
    )
}

@Composable
private fun displayPath(state: VaultPickerUiState): String {
    val storage = stringResource(R.string.vault_picker_storage)
    val relative = state.browsePath.removePrefix(state.storageRoot).trim('/')
    return if (relative.isEmpty()) storage else "$storage / ${relative.replace("/", " / ")}"
}

@Composable
private fun NewFolderDialog(dialog: PickerDialog.NewFolder, viewModel: VaultPickerViewModel) {
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(stringResource(R.string.vault_action_new_folder)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                NameField(
                    value = dialog.name,
                    onValueChange = viewModel::onNewFolderName,
                    label = stringResource(R.string.vault_field_folder_name),
                    error = dialog.error?.text(),
                    onDone = { viewModel.confirmNewFolder(openAsVault = false) },
                )
                StackedButtons(
                    primaryLabel = stringResource(R.string.vault_picker_create_and_open),
                    onPrimary = { viewModel.confirmNewFolder(openAsVault = true) },
                    secondaryLabel = stringResource(R.string.vault_picker_create_only),
                    onSecondary = { viewModel.confirmNewFolder(openAsVault = false) },
                    enabled = true,
                )
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}
