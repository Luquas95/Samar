@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.tasks

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.samarApp

/** Šířka, od které se obrazovka dělí na panel voleb a seznam (tablet, telefon na šířku). */
internal val WIDE_LAYOUT = 600.dp

/**
 * Obrazovka Úkoly: úkoly z celého vaultu podle přednastaveného pohledu nebo vlastního dotazu,
 * hledání, seskupení, zaškrtnutí v souboru a skok do poznámky.
 */
@Composable
fun TasksScreen(
    onBack: () -> Unit,
    onOpenNote: (path: String, line: Int?) -> Unit,
    onOpenCalendar: () -> Unit,
) {
    val app = samarApp()
    val viewModel: TasksViewModel = viewModel(factory = TasksViewModel.factory(app))
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val openNote by rememberUpdatedState(onOpenNote)
    val snackbar = remember { SnackbarHostState() }
    // Stálé instance: odkazy `viewModel::toggle` vytvořené v obsahu LazyColumn by byly při každé
    // změně stavu nové a všechny viditelné řádky by se překreslily.
    val onToggle = remember(viewModel) { { task: Task -> viewModel.toggle(task) } }
    val onOpen = remember(viewModel) { { task: Task -> viewModel.open(task) } }
    val onRetry = remember(viewModel) { { viewModel.refresh() } }
    // Ruční obnova tahem dolů (UKL-1); ukazatel tahu jen u obnovy, kterou spustil tah, ne při psaní.
    var pulled by remember { mutableStateOf(false) }
    LaunchedEffect(state.loading) { if (!state.loading) pulled = false }
    val onPull = {
        pulled = true
        viewModel.refresh()
    }

    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is TasksEvent.OpenNote -> openNote(event.path, event.line)
            }
        }
    }
    // Návrat z editoru: úkoly se mohly změnit.
    LifecycleResumeEffect(viewModel) {
        viewModel.onResume()
        onPauseOrDispose { }
    }
    val message = state.message
    val snackText = message?.let { messageText(it) }
    LaunchedEffect(message) {
        if (snackText != null) {
            snackbar.showSnackbar(snackText)
            viewModel.messageShown()
        }
    }

    Scaffold(
        topBar = {
            TasksTopBar(
                title = stringResource(R.string.tasks_title),
                onBack = onBack,
                actions = {
                    IconButton(onClick = onOpenCalendar) {
                        Icon(Icons.Filled.DateRange, contentDescription = stringResource(R.string.tasks_title_calendar))
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        if (!state.hasVault) {
            CenteredText(stringResource(R.string.tasks_no_vault), Modifier.padding(padding))
            return@Scaffold
        }
        BoxWithConstraints(modifier = Modifier.fillMaxSize().padding(padding)) {
            if (maxWidth >= WIDE_LAYOUT) {
                Row(modifier = Modifier.fillMaxSize()) {
                    Column(
                        modifier =
                            Modifier
                                .width(320.dp)
                                .fillMaxHeight()
                                .verticalScroll(rememberScrollState())
                                .padding(vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        SearchField(state.search, viewModel::setSearch)
                        SectionLabel(stringResource(R.string.tasks_view_label))
                        TaskPreset.entries.forEach { preset ->
                            FilterChip(
                                selected = state.preset == preset,
                                onClick = { viewModel.selectPreset(preset) },
                                label = { Text(presetLabel(preset)) },
                                modifier = Modifier.padding(horizontal = 16.dp),
                            )
                        }
                        if (state.preset == TaskPreset.CUSTOM) {
                            CustomQueryEditor(state, viewModel::setCustomDraft, viewModel::applyCustomQuery)
                        }
                        SectionLabel(stringResource(R.string.tasks_group_label))
                        TaskGrouping.entries.forEach { grouping ->
                            FilterChip(
                                selected = state.grouping == grouping,
                                onClick = { viewModel.selectGrouping(grouping) },
                                label = { Text(groupingLabel(grouping)) },
                                modifier = Modifier.padding(horizontal = 16.dp),
                            )
                        }
                    }
                    VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    Column(modifier = Modifier.weight(1f).fillMaxHeight()) {
                        ProgressLine(state.loading)
                        PullToRefreshBox(isRefreshing = pulled && state.loading, onRefresh = onPull, modifier = Modifier.fillMaxSize()) {
                            LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                                results(state, onToggle, onOpen, onRetry)
                            }
                        }
                    }
                }
            } else {
                Column(modifier = Modifier.fillMaxSize()) {
                    SearchField(state.search, viewModel::setSearch, Modifier.padding(top = 8.dp))
                    ChipRow {
                        TaskPreset.entries.forEach { preset ->
                            FilterChip(
                                selected = state.preset == preset,
                                onClick = { viewModel.selectPreset(preset) },
                                label = { Text(presetLabel(preset)) },
                            )
                        }
                    }
                    ProgressLine(state.loading)
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    PullToRefreshBox(isRefreshing = pulled && state.loading, onRefresh = onPull, modifier = Modifier.fillMaxSize()) {
                        LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                            if (state.preset == TaskPreset.CUSTOM) {
                                item(key = "custom") {
                                    CustomQueryEditor(state, viewModel::setCustomDraft, viewModel::applyCustomQuery)
                                }
                            }
                            item(key = "grouping") {
                                ChipRow {
                                    Text(
                                        stringResource(R.string.tasks_group_label),
                                        style = MaterialTheme.typography.labelLarge,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    TaskGrouping.entries.forEach { grouping ->
                                        FilterChip(
                                            selected = state.grouping == grouping,
                                            onClick = { viewModel.selectGrouping(grouping) },
                                            label = { Text(groupingLabel(grouping)) },
                                        )
                                    }
                                }
                            }
                            results(state, onToggle, onOpen, onRetry)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ProgressLine(loading: Boolean) {
    if (loading) {
        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
    }
}

@Composable
private fun ChipRow(content: @Composable () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        content()
    }
}

@Composable
private fun SectionLabel(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp).semantics { heading() },
    )
}

@Composable
private fun SearchField(value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp),
        singleLine = true,
        label = { Text(stringResource(R.string.tasks_search_label)) },
        placeholder = { Text(stringResource(R.string.tasks_search_placeholder)) },
        leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
        trailingIcon = {
            if (value.isNotEmpty()) {
                IconButton(onClick = { onChange("") }) {
                    Icon(Icons.Filled.Clear, contentDescription = stringResource(R.string.tasks_search_clear))
                }
            }
        },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
    )
}

@Composable
private fun CustomQueryEditor(state: TasksUiState, onChange: (String) -> Unit, onApply: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        OutlinedTextField(
            value = state.customDraft,
            onValueChange = onChange,
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.tasks_custom_label)) },
            supportingText = { Text(stringResource(R.string.tasks_custom_help)) },
            textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
            minLines = 3,
        )
        Button(
            onClick = onApply,
            enabled = state.customDirty || state.result == null,
            modifier = Modifier.align(Alignment.End),
        ) {
            Text(stringResource(R.string.tasks_custom_run))
        }
    }
}

@Composable
private fun presetLabel(preset: TaskPreset): String =
    stringResource(
        when (preset) {
            TaskPreset.TODAY -> R.string.tasks_preset_today
            TaskPreset.UPCOMING -> R.string.tasks_preset_upcoming
            TaskPreset.NO_DATE -> R.string.tasks_preset_no_date
            TaskPreset.ALL_OPEN -> R.string.tasks_preset_all_open
            TaskPreset.CUSTOM -> R.string.tasks_preset_custom
        },
    )

@Composable
private fun groupingLabel(grouping: TaskGrouping): String =
    stringResource(
        when (grouping) {
            TaskGrouping.NONE -> R.string.tasks_group_none
            TaskGrouping.FILENAME -> R.string.tasks_group_filename
            TaskGrouping.FOLDER -> R.string.tasks_group_folder
            TaskGrouping.DUE -> R.string.tasks_group_due
            TaskGrouping.PRIORITY -> R.string.tasks_group_priority
            TaskGrouping.STATUS -> R.string.tasks_group_status
        },
    )

@Composable
private fun emptyText(preset: TaskPreset, searching: Boolean): String =
    stringResource(
        when {
            searching -> R.string.tasks_empty_search
            preset == TaskPreset.TODAY -> R.string.tasks_empty_today
            preset == TaskPreset.UPCOMING -> R.string.tasks_empty_upcoming
            preset == TaskPreset.NO_DATE -> R.string.tasks_empty_no_date
            else -> R.string.tasks_empty
        },
    )

/** Výsledek dotazu jako položky seznamu: chyby, vysvětlení, skupiny s úkoly, souhrn. */
private fun LazyListScope.results(
    state: TasksUiState,
    onToggle: (Task) -> Unit,
    onOpen: (Task) -> Unit,
    onRetry: () -> Unit,
) {
    val error = state.error
    if (error != null) {
        item(key = "error") {
            MessageCard(error, modifier = Modifier.padding(16.dp), onRetry = onRetry)
        }
        return
    }
    val result = state.result
    if (result == null) {
        if (state.loading) item(key = "loading") { CenteredProgress() }
        return
    }
    if (result.errors.isNotEmpty()) {
        item(key = "query-errors") {
            LinesCard(stringResource(R.string.tasks_query_errors), result.errors, isError = true, modifier = Modifier.padding(16.dp))
        }
    }
    if (result.explain.isNotEmpty()) {
        item(key = "explain") {
            LinesCard(stringResource(R.string.tasks_query_explain), result.explain, isError = false, modifier = Modifier.padding(16.dp))
        }
    }
    if (result.total == 0 && result.groups.all { it.tasks.isEmpty() }) {
        if (result.errors.isEmpty()) {
            item(key = "empty") {
                CenteredText(emptyText(state.preset, state.search.isNotBlank()), Modifier.padding(top = 32.dp))
            }
        }
        return
    }
    val today = state.today
    result.groups.forEachIndexed { groupIndex, group ->
        if (group.names.isNotEmpty()) {
            item(key = "group-$groupIndex", contentType = "group") {
                GroupHeader(group.names, group.tasks.size, showCount = !result.hideCount)
            }
        }
        // Jeden typ obsahu pro úkoly: rolování znovu použije kompozice řádků místo nových.
        items(group.tasks, key = { task -> "task-$groupIndex-${task.path}-${task.line}" }, contentType = { "task" }) { task ->
            TaskRow(
                task = task,
                statuses = state.statuses,
                today = today,
                toggling = task.key in state.toggling,
                showPath = !result.hideBacklink,
                onToggle = { onToggle(task) },
                onOpen = { onOpen(task) },
            )
        }
    }
    if (!result.hideCount) {
        item(key = "total") {
            Text(
                pluralStringResource(R.plurals.tasks_total, result.total, result.total),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(16.dp),
            )
        }
    }
}
