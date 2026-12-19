package io.github.luquas95.samar.ui.maintenance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.OrphanHistory
import io.github.luquas95.samar.core.TrashItem
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Koš vaultu a historie smazaných poznámek. [onOpen] otevře obnovenou poznámku v editoru. */
@Composable
internal fun TrashScreen(viewModel: TrashViewModel, onOpen: (String) -> Unit, onBack: () -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }
    val resources by rememberUpdatedState(LocalResources.current)
    val currentOpen by rememberUpdatedState(onOpen)

    // Hláška běží ve vlastní korutině obrazovky: převzetí zprávy ([TrashViewModel.takeMessage])
    // změní `state.message`, a tím klíč tohoto efektu. Kdyby se snackbar ukazoval přímo v efektu,
    // změna klíče by ho hned zrušila (hláška o obnově zmizela dřív, než se vykreslila).
    val messageScope = rememberCoroutineScope()
    LaunchedEffect(state.message) {
        val message = viewModel.takeMessage() ?: return@LaunchedEffect
        messageScope.launch {
            when (message) {
                is TrashMessage.Restored -> {
                    val result =
                        snackbar.showSnackbar(
                            message =
                                message.renamedFrom?.let { original ->
                                    resources.getString(R.string.maintenance_restored_renamed, message.path, original)
                                } ?: resources.getString(R.string.maintenance_restored, message.path),
                            actionLabel = if (message.path.endsWith(".md", ignoreCase = true)) resources.getString(R.string.maintenance_open) else null,
                        )
                    if (result == SnackbarResult.ActionPerformed) currentOpen(message.path)
                }
                is TrashMessage.Failed -> snackbar.showSnackbar(message.text)
            }
        }
    }

    MaintenanceScaffold(
        title = stringResource(R.string.maintenance_trash_title),
        onBack = onBack,
        snackbar = snackbar,
        actions = {
            IconButton(onClick = viewModel::reload) {
                Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.maintenance_refresh))
            }
            if (state.phase == MaintenancePhase.READY && !state.isEmpty) {
                IconButton(onClick = viewModel::askEmpty, enabled = !state.busy) {
                    Icon(Icons.Filled.Delete, contentDescription = stringResource(R.string.maintenance_empty_all))
                }
            }
        },
    ) { padding ->
        val modifier = Modifier.padding(padding)
        when (state.phase) {
            MaintenancePhase.WAITING_VAULT -> CenteredInfo(stringResource(R.string.maintenance_waiting_vault), progress = true, modifier = modifier)
            MaintenancePhase.LOADING -> CenteredInfo(stringResource(R.string.maintenance_loading), progress = true, modifier = modifier)
            MaintenancePhase.FAILED ->
                CenteredInfo(
                    text = stringResource(R.string.maintenance_load_failed, state.loadError.orEmpty()),
                    action = stringResource(R.string.action_retry),
                    onAction = viewModel::reload,
                    modifier = modifier,
                )
            MaintenancePhase.READY ->
                if (state.isEmpty) {
                    CenteredInfo(stringResource(R.string.maintenance_trash_empty), modifier = modifier)
                } else {
                    TrashList(state, viewModel, modifier)
                }
        }
    }

    TrashConfirmDialog(state.confirm, onConfirm = viewModel::confirm, onDismiss = viewModel::dismissConfirm)
}

@Composable
private fun TrashList(state: TrashUiState, viewModel: TrashViewModel, modifier: Modifier) {
    LazyColumn(modifier = modifier.fillMaxWidth()) {
        if (state.trash.isNotEmpty()) {
            item(key = "trash-header") { SectionHeader(stringResource(R.string.maintenance_trash_section)) }
            items(state.trash, key = { "trash:${it.path}:${it.deleted}" }) { item ->
                TrashRow(item, busy = state.busy, onRestore = { viewModel.restore(item) }, onPurge = { viewModel.askPurge(item) })
            }
        }
        val orphans = state.shownOrphans
        if (orphans.isNotEmpty()) {
            item(key = "orphans-header") { SectionHeader(stringResource(R.string.maintenance_orphans_section)) }
            items(orphans, key = { "orphan:${it.path}" }) { history ->
                OrphanRow(history, busy = state.busy, onRestore = { viewModel.restoreOrphan(history) }, onForget = { viewModel.askForget(history) })
            }
        }
    }
}

@Composable
private fun SectionHeader(text: String) {
    val palette = LocalSamarPalette.current
    Column {
        Text(
            text = text,
            style = MaterialTheme.typography.titleSmall,
            color = palette.accent,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
        )
        HorizontalDivider(color = palette.border)
    }
}

@Composable
private fun TrashRow(item: TrashItem, busy: Boolean, onRestore: () -> Unit, onPurge: () -> Unit) {
    val deleted =
        MaintenanceFormat.utcToLocal(item.deleted)?.let { stringResource(R.string.maintenance_trash_deleted, it) }
            ?: stringResource(R.string.maintenance_trash_deleted_unknown)
    EntryRow(
        icon = if (item.isDir) MaintenanceIcons.Folder else MaintenanceIcons.File,
        iconLabel = stringResource(if (item.isDir) R.string.maintenance_a11y_folder else R.string.maintenance_a11y_note),
        title = if (item.isDir) item.path.substringAfterLast('/') else MaintenanceFormat.title(item.path),
        detail = listOf(folderText(item.path), deleted).joinToString(" · "),
        busy = busy,
        primary = stringResource(R.string.maintenance_restore) to onRestore,
        secondary = stringResource(R.string.maintenance_purge) to onPurge,
    )
}

@Composable
private fun OrphanRow(history: OrphanHistory, busy: Boolean, onRestore: () -> Unit, onForget: () -> Unit) {
    EntryRow(
        icon = MaintenanceIcons.History,
        iconLabel = stringResource(R.string.maintenance_a11y_history),
        title = MaintenanceFormat.title(history.path),
        detail =
            listOf(
                folderText(history.path),
                stringResource(R.string.maintenance_orphan_versions, history.versions, MaintenanceFormat.localTime(history.latest)),
            ).joinToString(" · "),
        busy = busy,
        primary = stringResource(R.string.maintenance_restore) to onRestore,
        secondary = stringResource(R.string.maintenance_purge) to onForget,
    )
}

@Composable
private fun folderText(path: String): String {
    val folder = MaintenanceFormat.folder(path)
    return if (folder.isEmpty()) stringResource(R.string.maintenance_trash_in_root) else folder
}

/** Řádek položky: ikona, jméno, podrobnosti a dvě akce (≥ 48 dp). */
@Composable
private fun EntryRow(
    icon: ImageVector,
    iconLabel: String,
    title: String,
    detail: String,
    busy: Boolean,
    primary: Pair<String, () -> Unit>,
    secondary: Pair<String, () -> Unit>,
) {
    val palette = LocalSamarPalette.current
    Column {
        Row(
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 8.dp, top = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(icon, contentDescription = iconLabel, tint = palette.muted)
            Column(modifier = Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.bodyLarge, color = palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(detail, style = MaterialTheme.typography.bodySmall, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth().padding(start = 52.dp, end = 8.dp),
            horizontalArrangement = Arrangement.End,
        ) {
            TextButton(onClick = secondary.second, enabled = !busy, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(secondary.first, color = if (busy) palette.muted else palette.error)
            }
            TextButton(onClick = primary.second, enabled = !busy, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(primary.first)
            }
        }
        HorizontalDivider(color = palette.border)
    }
}

@Composable
private fun TrashConfirmDialog(confirm: TrashConfirm?, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    val (title, text) =
        when (confirm) {
            null -> return
            is TrashConfirm.PurgeItem ->
                stringResource(R.string.maintenance_confirm_purge_title) to
                    stringResource(R.string.maintenance_confirm_purge_text, confirm.path)
            is TrashConfirm.ForgetOrphan ->
                stringResource(R.string.maintenance_confirm_forget_title) to
                    stringResource(R.string.maintenance_confirm_forget_text, confirm.path)
            TrashConfirm.EmptyAll ->
                stringResource(R.string.maintenance_confirm_empty_title) to stringResource(R.string.maintenance_confirm_empty_text)
        }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = {
            TextButton(onClick = onConfirm) { Text(stringResource(R.string.action_delete), color = LocalSamarPalette.current.error) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
