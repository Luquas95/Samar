package io.github.luquas95.samar.ui.search

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/**
 * Tagy: strom tagů s počty poznámek, klepnutí ukáže poznámky s tagem (včetně vnořených).
 * [initialTag] = tag z cíle navigace; zpět z jeho seznamu poznámek opustí obrazovku.
 */
@Composable
internal fun TagsScreen(
    viewModel: TagsViewModel,
    initialTag: String?,
    onOpen: (String) -> Unit,
    onBack: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    var filter by rememberSaveable { mutableStateOf(state.filter) }
    val direct = initialTag?.let(::normalizeTag)

    SearchScaffold(
        title = stringResource(R.string.search_title_tags),
        onBack = onBack,
        actions = {
            IconButton(onClick = viewModel::refresh) {
                Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.search_action_refresh))
            }
        },
    ) { padding ->
        WidthAware(modifier = Modifier.screenContent(padding)) { maxWidth ->
            val wide = maxWidth >= TwoPaneWidth
            val selected = state.selected
            // Na telefonu vrátí zpět ze seznamu poznámek do stromu (kromě tagu z cíle navigace).
            BackHandler(enabled = !wide && selected != null && selected != direct) { viewModel.clearSelection() }

            val tree: @Composable (Modifier) -> Unit = { modifier ->
                TagTreePane(
                    state = state,
                    filter = filter,
                    onFilterChange = {
                        filter = it
                        viewModel.setFilter(it)
                    },
                    onToggle = viewModel::toggle,
                    onSelect = viewModel::select,
                    onRetry = viewModel::refresh,
                    modifier = modifier,
                )
            }
            if (wide) {
                Row(modifier = Modifier.fillMaxSize()) {
                    tree(Modifier.weight(0.4f).fillMaxHeight())
                    VerticalDivider(color = LocalSamarPalette.current.border)
                    Box(modifier = Modifier.weight(0.6f).fillMaxHeight()) {
                        if (selected == null) {
                            MessageState(text = stringResource(R.string.search_tags_pick))
                        } else {
                            TagNotesPane(state, selected, showAllTags = null, onOpen = onOpen, onRetry = viewModel::refresh)
                        }
                    }
                }
            } else if (selected == null) {
                CenteredColumn { tree(Modifier.fillMaxSize()) }
            } else {
                CenteredColumn {
                    TagNotesPane(
                        state = state,
                        tag = selected,
                        showAllTags = viewModel::clearSelection,
                        onOpen = onOpen,
                        onRetry = viewModel::refresh,
                    )
                }
            }
        }
    }
}

@Composable
private fun TagTreePane(
    state: TagsState,
    filter: String,
    onFilterChange: (String) -> Unit,
    onToggle: (String) -> Unit,
    onSelect: (String) -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier,
) {
    val keyboard = LocalSoftwareKeyboardController.current
    Column(modifier = modifier) {
        QueryField(
            value = filter,
            onValueChange = onFilterChange,
            placeholder = stringResource(R.string.search_tags_filter),
            onSubmit = { keyboard?.hide() },
            imeAction = ImeAction.Done,
        )
        LoadingBar(loading = state.tags is Load.Loading && state.rows.isNotEmpty())
        when (val load = state.tags) {
            is Load.Failed -> ErrorState(load.error, onRetry, Modifier.weight(1f))
            Load.Loading ->
                if (state.rows.isEmpty()) {
                    LoadingState(Modifier.weight(1f))
                } else {
                    TagRows(state, onToggle, onSelect, Modifier.weight(1f))
                }
            is Load.Ready ->
                when {
                    load.value.isEmpty() ->
                        MessageState(
                            text = stringResource(R.string.search_tags_none),
                            detail = stringResource(R.string.search_tags_none_detail),
                            modifier = Modifier.weight(1f),
                        )
                    state.rows.isEmpty() ->
                        MessageState(
                            text = stringResource(R.string.search_tags_no_match, filter.trim()),
                            modifier = Modifier.weight(1f),
                        )
                    else -> TagRows(state, onToggle, onSelect, Modifier.weight(1f))
                }
        }
    }
}

@Composable
private fun TagRows(
    state: TagsState,
    onToggle: (String) -> Unit,
    onSelect: (String) -> Unit,
    modifier: Modifier,
) {
    val listState = rememberLazyListState()
    LazyColumn(state = listState, modifier = modifier.fillMaxWidth()) {
        items(state.rows, key = { "tag:${it.name}" }) { row ->
            TagRowItem(row, selected = row.name == state.selected, onToggle = { onToggle(row.name) }, onSelect = { onSelect(row.name) })
            RowDivider()
        }
    }
}

@Composable
private fun TagRowItem(row: TagRow, selected: Boolean, onToggle: () -> Unit, onSelect: () -> Unit) {
    val palette = LocalSamarPalette.current
    val showLabel = stringResource(R.string.search_action_show_tag, row.name)
    val expandLabel =
        stringResource(if (row.expanded) R.string.search_action_collapse_tag else R.string.search_action_expand_tag, row.name)
    val expandedState = stringResource(if (row.expanded) R.string.search_tags_expanded else R.string.search_tags_collapsed)
    ListItem(
        leadingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (row.depth > 0) Box(modifier = Modifier.size(width = (row.depth * 16).dp, height = 1.dp))
                if (row.hasChildren) {
                    IconButton(
                        onClick = onToggle,
                        modifier = Modifier.semantics { stateDescription = expandedState },
                    ) {
                        Icon(
                            if (row.expanded) Icons.Filled.KeyboardArrowDown else Icons.AutoMirrored.Filled.KeyboardArrowRight,
                            contentDescription = expandLabel,
                        )
                    }
                } else {
                    Box(modifier = Modifier.size(48.dp))
                }
            }
        },
        headlineContent = { Text("#${row.label}", maxLines = 1, overflow = TextOverflow.Ellipsis) },
        trailingContent = {
            val count = row.count
            if (count != null) {
                Text(
                    text = count.toString(),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        },
        colors =
            if (selected) {
                ListItemDefaults.colors(containerColor = palette.selection)
            } else {
                ListItemDefaults.colors()
            },
        modifier =
            Modifier
                .clickable(onClickLabel = showLabel, role = Role.Button, onClick = onSelect)
                .semantics { this.selected = selected },
    )
}

@Composable
private fun TagNotesPane(
    state: TagsState,
    tag: String,
    showAllTags: (() -> Unit)?,
    onOpen: (String) -> Unit,
    onRetry: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(end = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SectionHeader(stringResource(R.string.search_tags_notes_with, tag), modifier = Modifier.weight(1f))
            if (showAllTags != null) {
                TextButton(onClick = showAllTags) { Text(stringResource(R.string.search_tags_all)) }
            }
        }
        when (val load = state.notes) {
            Load.Loading -> LoadingState(Modifier.weight(1f))
            is Load.Failed -> ErrorState(load.error, onRetry, Modifier.weight(1f))
            is Load.Ready ->
                if (load.value.isEmpty()) {
                    MessageState(text = stringResource(R.string.search_tags_no_notes, tag), modifier = Modifier.weight(1f))
                } else {
                    val listState = rememberLazyListState()
                    LazyColumn(state = listState, modifier = Modifier.weight(1f).fillMaxWidth()) {
                        item(key = "count") {
                            Text(
                                text = pluralStringResource(R.plurals.search_note_count, load.value.size, load.value.size),
                                modifier = Modifier.screenCount(),
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        items(load.value, key = { "note:$it" }) { path ->
                            NoteRow(path = path, onClick = { onOpen(path) })
                            RowDivider()
                        }
                    }
                }
        }
    }
}
