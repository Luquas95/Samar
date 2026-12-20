package io.github.luquas95.samar.ui.maintenance

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.DiffKind
import io.github.luquas95.samar.core.DiffLine
import io.github.luquas95.samar.core.NoteVersion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.SamarPalette

/**
 * Historie verzí poznámky: seznam verzí, po klepnutí náhled verze, rozdíl proti aktuálnímu textu
 * a obnova. [historyOn] = modul `history` zapnutý (vypnutý: nové verze se neukládají, upozornění).
 * [onRestore] dostane text verze; vloží ho editor.
 */
@Composable
internal fun HistoryScreen(
    viewModel: HistoryViewModel,
    historyOn: Boolean,
    onRestore: (String) -> Unit,
    onBack: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }
    val currentRestore by rememberUpdatedState(onRestore)
    LaunchedEffect(viewModel) {
        viewModel.restores.collect { currentRestore(it.text) }
    }
    val detail = state.detail
    BackHandler(enabled = detail != null) { viewModel.closeDetail() }

    MaintenanceScaffold(
        title =
            if (detail == null) {
                stringResource(R.string.maintenance_history_title)
            } else {
                stringResource(R.string.maintenance_version_title, MaintenanceFormat.localTime(detail.version.time))
            },
        subtitle = viewModel.path,
        onBack = { if (detail != null) viewModel.closeDetail() else onBack() },
        snackbar = snackbar,
        actions = {
            if (detail == null) {
                IconButton(onClick = viewModel::reload) {
                    Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.maintenance_refresh))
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
                when {
                    detail != null -> VersionDetailView(detail, viewModel, modifier)
                    state.versions.isEmpty() ->
                        CenteredInfo(
                            text =
                                stringResource(R.string.maintenance_history_empty) +
                                    if (historyOn) "" else "\n\n" + stringResource(R.string.maintenance_history_disabled),
                            modifier = modifier,
                        )
                    else -> VersionList(state.versions, historyOn, onSelect = viewModel::select, modifier = modifier)
                }
        }
    }

    if (state.confirmRestore && detail != null) {
        AlertDialog(
            onDismissRequest = viewModel::dismissRestore,
            title = { Text(stringResource(R.string.maintenance_confirm_restore_title)) },
            text = { Text(stringResource(R.string.maintenance_confirm_restore_text, MaintenanceFormat.localTime(detail.version.time))) },
            confirmButton = { TextButton(onClick = viewModel::restore) { Text(stringResource(R.string.maintenance_restore)) } },
            dismissButton = { TextButton(onClick = viewModel::dismissRestore) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

@Composable
private fun VersionList(versions: List<NoteVersion>, historyOn: Boolean, onSelect: (NoteVersion) -> Unit, modifier: Modifier) {
    val palette = LocalSamarPalette.current
    LazyColumn(modifier = modifier.fillMaxSize()) {
        if (!historyOn) {
            item(key = "disabled") {
                Text(
                    stringResource(R.string.maintenance_history_disabled),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.warning,
                    modifier = Modifier.padding(16.dp),
                )
                HorizontalDivider(color = palette.border)
            }
        }
        itemsIndexed(versions, key = { _, v -> v.time }) { _, version ->
            Column(modifier = Modifier.fillMaxWidth().clickable { onSelect(version) }) {
                Row(
                    modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Icon(MaintenanceIcons.History, contentDescription = null, tint = palette.muted)
                    Text(
                        MaintenanceFormat.localTime(version.time),
                        style = MaterialTheme.typography.bodyLarge,
                        color = palette.fg,
                        modifier = Modifier.weight(1f),
                    )
                    Text(MaintenanceFormat.size(version.bytes), style = MaterialTheme.typography.bodySmall, color = palette.muted)
                }
                HorizontalDivider(color = palette.border)
            }
        }
    }
}

@Composable
private fun VersionDetailView(detail: VersionDetail, viewModel: HistoryViewModel, modifier: Modifier) {
    val palette = LocalSamarPalette.current
    Column(modifier = modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            FilterChip(
                selected = !detail.showDiff,
                onClick = { if (detail.showDiff) viewModel.toggleDiff() },
                label = { Text(stringResource(R.string.maintenance_show_text)) },
                modifier = Modifier.heightIn(min = 48.dp),
            )
            FilterChip(
                selected = detail.showDiff,
                onClick = { if (!detail.showDiff) viewModel.toggleDiff() },
                label = { Text(stringResource(R.string.maintenance_show_diff)) },
                modifier = Modifier.heightIn(min = 48.dp),
            )
        }
        HorizontalDivider(color = palette.border)
        detail.error?.let {
            Text(it, color = palette.error, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(16.dp))
        }
        Column(modifier = Modifier.weight(1f).fillMaxWidth()) {
            if (detail.showDiff) {
                val diff = detail.diff
                when {
                    diff == null -> CenteredInfo(stringResource(R.string.maintenance_loading), progress = true)
                    diff.none { it.kind == DiffKind.ADDED || it.kind == DiffKind.REMOVED } ->
                        CenteredInfo(stringResource(R.string.maintenance_diff_same))
                    else -> DiffList(diff)
                }
            } else {
                val lines = detail.lines
                when {
                    lines == null -> CenteredInfo(stringResource(R.string.maintenance_loading), progress = true)
                    lines.isEmpty() && detail.error == null -> CenteredInfo(stringResource(R.string.maintenance_version_empty))
                    else -> TextLines(lines)
                }
            }
        }
        HorizontalDivider(color = palette.border)
        Row(modifier = Modifier.fillMaxWidth().padding(12.dp), horizontalArrangement = Arrangement.End) {
            Button(
                onClick = viewModel::askRestore,
                enabled = detail.lines != null && detail.error == null,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text(stringResource(R.string.maintenance_restore_version)) }
        }
    }
}

/** Text verze po řádcích (líný seznam, velká poznámka nezamrzne); dlouhé řádky jdou posunout do strany. */
@Composable
private fun TextLines(lines: List<String>) {
    val palette = LocalSamarPalette.current
    val horizontal = rememberScrollState()
    LazyColumn(modifier = Modifier.fillMaxSize().horizontalScroll(horizontal).padding(horizontal = 16.dp, vertical = 8.dp)) {
        itemsIndexed(lines) { _, line ->
            Text(
                line.ifEmpty { " " },
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                color = palette.fg,
                softWrap = false,
            )
        }
    }
}

/**
 * Řádky rozdílu: `+` zeleně (jen v aktuálním textu), `−` červeně (jen ve verzi). Dlouhé úseky
 * beze změn jsou sbalené ([foldDiff], kontext 3 řádky); klepnutí na sbalený úsek ho rozbalí.
 */
@Composable
private fun DiffList(diff: List<DiffLine>) {
    val palette = LocalSamarPalette.current
    val addedLabel = stringResource(R.string.maintenance_a11y_added)
    val removedLabel = stringResource(R.string.maintenance_a11y_removed)
    val expandLabel = stringResource(R.string.maintenance_diff_expand)
    val horizontal = rememberScrollState()
    var expanded by remember(diff) { mutableStateOf(emptySet<Int>()) }
    val rows = remember(diff, expanded) { foldDiff(diff, context = DIFF_CONTEXT, expanded = expanded) }
    val mono = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace)
    Column(modifier = Modifier.fillMaxSize()) {
        // Legenda v barvách řádků rozdílu (UDR-1): odebrané `error`, přidané `accent`.
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                stringResource(R.string.maintenance_diff_legend_removed),
                style = MaterialTheme.typography.labelMedium,
                color = palette.error,
            )
            Text(
                stringResource(R.string.maintenance_diff_legend_added),
                style = MaterialTheme.typography.labelMedium,
                color = palette.accent,
            )
        }
        LazyColumn(modifier = Modifier.fillMaxSize().horizontalScroll(horizontal).padding(vertical = 4.dp)) {
            items(rows, key = { it.key }, contentType = { if (it is DiffRow.Folded) 1 else 0 }) { row ->
                when (row) {
                    is DiffRow.Folded ->
                        Text(
                            pluralStringResource(R.plurals.maintenance_diff_folded, row.count, row.count),
                            color = palette.muted,
                            style = mono,
                            softWrap = false,
                            modifier =
                                Modifier
                                    .heightIn(min = 48.dp)
                                    .clickable(onClickLabel = expandLabel) { expanded = expanded + row.start }
                                    .padding(horizontal = 16.dp, vertical = 12.dp),
                        )
                    is DiffRow.Line -> DiffLineRow(row.line, palette, addedLabel, removedLabel, mono)
                }
            }
        }
    }
}

private const val DIFF_CONTEXT = 3

@Composable
private fun DiffLineRow(
    line: DiffLine,
    palette: SamarPalette,
    addedLabel: String,
    removedLabel: String,
    mono: TextStyle,
) {
    val (mark, color, label) =
        when (line.kind) {
            DiffKind.ADDED -> Triple("+", palette.accent, addedLabel)
            DiffKind.REMOVED -> Triple("−", palette.error, removedLabel)
            else -> Triple(" ", palette.muted, null)
        }
    val background = if (label != null) color.copy(alpha = 0.12f) else Color.Transparent
    Row(
        modifier =
            Modifier
                .background(background)
                .padding(horizontal = 16.dp)
                .then(if (label != null) Modifier.semantics { contentDescription = "$label: ${line.text}" } else Modifier),
    ) {
        Text(mark, color = color, style = mono, modifier = Modifier.width(16.dp))
        Text(
            line.text.ifEmpty { " " },
            color = if (label != null) color else palette.fg,
            style = mono,
            softWrap = false,
        )
    }
}
