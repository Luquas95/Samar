package io.github.luquas95.samar.ui.search

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.SearchHit
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.SkinSpot

/** Fulltextové hledání: výsledky s úryvkem, klepnutí otevře poznámku na řádku shody. */
@Composable
internal fun SearchScreen(
    viewModel: SearchViewModel,
    onOpen: (OpenRequest) -> Unit,
    onBack: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    var text by rememberSaveable { mutableStateOf(state.query) }
    val focusRequester = remember { FocusRequester() }
    var focused by rememberSaveable { mutableStateOf(false) }
    val keyboard = LocalSoftwareKeyboardController.current
    val focusManager = LocalFocusManager.current
    LaunchedEffect(Unit) {
        if (!focused && state.query.isBlank()) focusRequester.requestFocus()
        focused = true
    }
    LaunchedEffect(state.open) {
        val request = state.open ?: return@LaunchedEffect
        viewModel.onOpened()
        onOpen(request)
    }

    // Návrat z editoru: výsledky zadaného dotazu se načtou znovu (UKL-1), ruční obnova je tah dolů.
    LifecycleResumeEffect(viewModel) {
        viewModel.onResume()
        onPauseOrDispose { }
    }
    val snackbar = remember { SnackbarHostState() }
    val clearHistory = rememberClearWithUndo(snackbar, viewModel::clearHistory, viewModel::restoreHistory)

    SearchScaffold(
        title = stringResource(R.string.search_title_search),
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
                    placeholder = stringResource(R.string.search_search_placeholder),
                    onSubmit = {
                        viewModel.onSubmit()
                        keyboard?.hide()
                        focusManager.clearFocus()
                    },
                    focusRequester = focusRequester,
                )
                LoadingBar(loading = state.loading || state.opening)
                SearchBody(
                    state = state,
                    onOpen = { hit ->
                        keyboard?.hide()
                        viewModel.open(hit)
                    },
                    onUseHistory = { query ->
                        text = query
                        viewModel.useHistory(query)
                        keyboard?.hide()
                        focusManager.clearFocus()
                    },
                    onRemoveHistory = viewModel::removeHistory,
                    onClearHistory = clearHistory,
                    onRetry = viewModel::refresh,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SearchBody(
    state: SearchState,
    onOpen: (SearchHit) -> Unit,
    onUseHistory: (String) -> Unit,
    onRemoveHistory: (String) -> Unit,
    onClearHistory: () -> Unit,
    onRetry: () -> Unit,
) {
    val error = state.error
    val hits = state.hits
    when {
        error != null -> ErrorState(error = error, onRetry = onRetry)
        state.showsHistory && state.history.isEmpty() ->
            MessageState(
                text = stringResource(R.string.search_search_empty),
                detail = stringResource(R.string.search_search_empty_detail),
            )
        state.showsHistory -> HistoryList(state.history, onUseHistory, onRemoveHistory, onClearHistory)
        state.tooShort -> MessageState(text = stringResource(R.string.search_search_too_short, SearchController.MIN_LENGTH))
        hits == null -> LoadingState()
        hits.isEmpty() && !state.loading ->
            MessageState(
                text = stringResource(R.string.search_search_no_results, state.query.trim()),
                detail = stringResource(R.string.search_search_no_results_detail),
                art = SkinSpot.EMPTY_SEARCH,
            )
        else -> {
            // Ruční obnova tahem dolů: srovná index s diskem a hledá znovu (dřív tlačítko v liště).
            var pulled by remember { mutableStateOf(false) }
            LaunchedEffect(state.loading) { if (!state.loading) pulled = false }
            PullToRefreshBox(
                isRefreshing = pulled && state.loading,
                onRefresh = {
                    pulled = true
                    onRetry()
                },
                modifier = Modifier.fillMaxSize(),
            ) {
                HitList(hits, state.limited, state.removed, onOpen)
            }
        }
    }
}

@Composable
private fun HistoryList(
    history: List<String>,
    onUse: (String) -> Unit,
    onRemove: (String) -> Unit,
    onClear: () -> Unit,
) {
    val listState = rememberLazyListState()
    LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
        item(key = "header") {
            ListItem(
                headlineContent = {
                    Text(
                        stringResource(R.string.search_search_history),
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.primary,
                    )
                },
                trailingContent = {
                    TextButton(onClick = onClear) { Text(stringResource(R.string.search_action_clear_history)) }
                },
            )
        }
        items(history, key = { "query:$it" }) { query ->
            val label = stringResource(R.string.search_action_use_query)
            ListItem(
                headlineContent = { Text(query, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                trailingContent = {
                    IconButton(onClick = { onRemove(query) }) {
                        Icon(Lucide.X, contentDescription = stringResource(R.string.search_action_remove_query, query))
                    }
                },
                modifier = Modifier.clickable(onClickLabel = label, role = Role.Button) { onUse(query) },
            )
            RowDivider()
        }
    }
}

@Composable
private fun HitList(hits: List<SearchHit>, limited: Boolean, removed: String?, onOpen: (SearchHit) -> Unit) {
    val style = matchStyle()
    val listState = rememberLazyListState()
    LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
        if (removed != null) {
            item(key = "removed") {
                Text(
                    text = stringResource(R.string.search_result_removed, titleOf(removed)),
                    modifier = Modifier.screenCount(),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.error,
                )
            }
        }
        item(key = "count") {
            Text(
                // Na limitu jádro vrátí jen prvních N výsledků; skutečných shod může být víc.
                text =
                    if (limited) {
                        stringResource(R.string.search_result_count_limited, hits.size)
                    } else {
                        pluralStringResource(R.plurals.search_result_count, hits.size, hits.size)
                    },
                modifier = Modifier.screenCount(),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        items(hits, key = { "hit:${it.path}" }) { hit ->
            val snippet = remember(hit.snippet) { parseSnippet(hit.snippet) }
            val folder = folderOf(hit.path)
            val openLabel = stringResource(R.string.search_action_open_note)
            ListItem(
                overlineContent =
                    if (folder.isNotEmpty()) {
                        { Text(folder, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    } else {
                        null
                    },
                headlineContent = {
                    // Jméno souboru: titulek z indexu je první nadpis („Nadpis 1“) a poznámku
                    // by podle něj nešlo poznat.
                    Text(titleOf(hit.path), maxLines = 1, overflow = TextOverflow.Ellipsis)
                },
                supportingContent = {
                    Text(
                        text = highlighted(snippet.text.trim(), shift(snippet), style),
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                    )
                },
                modifier = Modifier.clickable(onClickLabel = openLabel, role = Role.Button) { onOpen(hit) },
            )
            RowDivider()
        }
    }
}

/** Posune označení podle oříznutí úvodních mezer ([String.trim]). */
private fun shift(snippet: MarkedText): List<IntRange> {
    val offset = snippet.text.length - snippet.text.trimStart().length
    if (offset == 0) return snippet.marks
    return snippet.marks.map { (it.first - offset)..(it.last - offset) }.filter { it.last >= 0 }
}
