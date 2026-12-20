package io.github.luquas95.samar.ui.search

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.SwitchHit

/** Rychlé otevření: fuzzy hledání poznámky podle cesty, prázdný dotaz = nedávné poznámky. */
@Composable
internal fun QuickSwitchScreen(
    viewModel: QuickSwitchViewModel,
    onOpen: (String) -> Unit,
    onBack: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    // Text pole drží Compose (synchronně), ViewModel dostává změny; po otočení se obnoví.
    var text by rememberSaveable { mutableStateOf(state.query) }
    val focusRequester = remember { FocusRequester() }
    var focused by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!focused) {
            focusRequester.requestFocus()
            focused = true
        }
    }

    val open: (String) -> Unit = { path ->
        viewModel.onOpen(path)
        onOpen(path)
    }

    val snackbar = remember { SnackbarHostState() }
    val clearRecent = rememberClearWithUndo(snackbar, viewModel::clearRecent, viewModel::restoreRecent)

    SearchScaffold(
        title = stringResource(R.string.search_title_quick_switch),
        onBack = onBack,
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        CenteredColumn(modifier = Modifier.screenContent(padding)) {
            Column(modifier = Modifier.fillMaxSize()) {
                QueryField(
                    value = text,
                    onValueChange = {
                        text = it
                        viewModel.onQueryChange(it)
                    },
                    placeholder = stringResource(R.string.search_quick_switch_placeholder),
                    onSubmit = { state.firstTarget?.let(open) },
                    focusRequester = focusRequester,
                    imeAction = ImeAction.Go,
                )
                LoadingBar(loading = state.loading)
                QuickSwitchBody(
                    state = state,
                    onOpen = open,
                    onRemoveRecent = viewModel::removeRecent,
                    onClearRecent = clearRecent,
                    onRetry = viewModel::refresh,
                )
            }
        }
    }
}

@Composable
private fun QuickSwitchBody(
    state: QuickSwitchState,
    onOpen: (String) -> Unit,
    onRemoveRecent: (String) -> Unit,
    onClearRecent: () -> Unit,
    onRetry: () -> Unit,
) {
    val error = state.error
    when {
        error != null -> ErrorState(error = error, onRetry = onRetry)
        state.showsRecent && state.recent.isEmpty() ->
            MessageState(
                text = stringResource(R.string.search_quick_switch_no_recent),
                detail = stringResource(R.string.search_quick_switch_no_recent_detail),
            )
        state.showsRecent -> RecentNotesList(state.recent, onOpen, onRemoveRecent, onClearRecent)
        state.hits.isEmpty() && !state.loading ->
            MessageState(text = stringResource(R.string.search_quick_switch_no_results, state.query.trim()))
        else -> HitList(state.hits, onOpen)
    }
}

@Composable
private fun RecentNotesList(
    recent: List<String>,
    onOpen: (String) -> Unit,
    onRemove: (String) -> Unit,
    onClear: () -> Unit,
) {
    val listState = rememberLazyListState()
    LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
        item(key = "header") {
            ListItem(
                headlineContent = {
                    Text(
                        stringResource(R.string.search_quick_switch_recent),
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.primary,
                    )
                },
                trailingContent = {
                    TextButton(onClick = onClear) { Text(stringResource(R.string.search_action_clear_recent)) }
                },
            )
        }
        items(recent, key = { "recent:$it" }) { path ->
            NoteRow(
                path = path,
                onClick = { onOpen(path) },
                trailing = {
                    IconButton(onClick = { onRemove(path) }) {
                        Icon(
                            Icons.Filled.Close,
                            contentDescription = stringResource(R.string.search_action_remove_recent, titleOf(path)),
                        )
                    }
                },
            )
            RowDivider()
        }
    }
}

@Composable
private fun HitList(hits: List<SwitchHit>, onOpen: (String) -> Unit) {
    val style = matchStyle()
    val listState = rememberLazyListState()
    LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
        item(key = "count") {
            Text(
                text = pluralStringResource(R.plurals.search_result_count, hits.size, hits.size),
                modifier = Modifier.screenCount(),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        items(hits, key = { "hit:${it.path}" }) { hit ->
            val openLabel = stringResource(R.string.search_action_open_note)
            ListItem(
                headlineContent = { Text(hit.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                supportingContent = {
                    Text(
                        text = highlighted(hit.path, rangesOf(hit.path, hit.positions), style),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                    )
                },
                modifier = Modifier.clickable(onClickLabel = openLabel, role = Role.Button) { onOpen(hit.path) },
            )
            RowDivider()
        }
    }
}

/** Řádek poznámky: název a složka. */
@Composable
internal fun NoteRow(
    path: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    val folder = folderOf(path)
    val openLabel = stringResource(R.string.search_action_open_note)
    ListItem(
        headlineContent = { Text(titleOf(path), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent =
            if (folder.isNotEmpty()) {
                { Text(folder, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall) }
            } else {
                null
            },
        trailingContent = trailing,
        modifier = modifier.clickable(onClickLabel = openLabel, role = Role.Button, onClick = onClick),
    )
}
