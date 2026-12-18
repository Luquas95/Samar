package io.github.luquas95.samar.ui.editor

import android.content.ActivityNotFoundException
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.common.hintOf
import io.github.luquas95.samar.ui.common.openExternally
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Šířka okna, od které je panel informací vedle textu (tablet), ne v listu. */
private val WIDE_LAYOUT = 840.dp

/** Navigace z editoru do ostatních obrazovek (řeší [editorGraph]). */
internal class EditorNavigationActions(
    val back: () -> Unit,
    val openNote: (path: String, line: Int?) -> Unit,
    val openTag: (tag: String) -> Unit,
    val openLinks: (path: String) -> Unit,
    val insertTemplate: (path: String) -> Unit,
)

/** Text chyby jádra s radou ([hintOf]). */
private fun errorText(context: android.content.Context, error: SamarException): String {
    val hint = hintOf(error)?.let { context.getString(it) }
    return if (hint == null) error.message.orEmpty() else "${error.message.orEmpty()} $hint"
}

/**
 * Editor poznámky: horní lišta, hledání, vlastnosti, text se zvýrazněním a náhledy, návrhy
 * doplňování a lišta nástrojů nad klávesnicí. Na širokém displeji je panel informací vpravo.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun EditorScreen(viewModel: EditorViewModel, navigation: EditorNavigationActions) {
    val ui by viewModel.ui.collectAsStateWithLifecycle()
    val context = LocalContext.current
    // Texty zpráv bere sběr událostí níže; po změně konfigurace (jazyk) vezme aktuální zdroje.
    val resources by rememberUpdatedState(LocalResources.current)
    val uriHandler = LocalUriHandler.current
    val snackbar = remember { SnackbarHostState() }
    val focusRequester = remember { FocusRequester() }
    val scrollState = rememberScrollState()
    val heights = remember { mutableStateMapOf<String, Int>() }
    val density = LocalDensity.current
    val defaultPreviewHeight = with(density) { 48.dp.roundToPx() }
    val tableHeader = stringResource(R.string.editor_table_header)
    val currentNavigation by rememberUpdatedState(navigation)
    var menuOpen by remember { mutableStateOf(false) }

    // Plán vykreslení: počítá se ze stavu textu, výběru, zvýraznění, hledání a výšek náhledů.
    val plan =
        remember(viewModel, defaultPreviewHeight) {
            derivedStateOf(structuralEqualityPolicy()) {
                val text = viewModel.textState.text.toString()
                val selection = viewModel.textState.selection
                val find = viewModel.find
                val matches = if (find.open) findMatches(text, find.query, find.options) else emptyList()
                buildRenderPlan(
                    text = text,
                    snapshot = viewModel.highlight,
                    selStart = selection.min,
                    selEnd = selection.max,
                    heights = heights.toMap(),
                    defaultHeightPx = defaultPreviewHeight,
                    matches = matches,
                    currentMatch = if (find.current in matches.indices) find.current else -1,
                )
            }
        }
    // Kotva posunu se čte jednou za složení (po otočení obrazovky je složení nové).
    val restoreAnchor = remember { viewModel.anchor() }

    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { viewModel.flush() }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { viewModel.onResume() }

    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is EditorEvent.OpenNote -> currentNavigation.openNote(event.path, event.line)
                is EditorEvent.OpenTag -> currentNavigation.openTag(event.tag)
                is EditorEvent.OpenAttachment ->
                    if (!openExternally(context, event.absolutePath, resources.getString(R.string.editor_open_with))) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_attachment, event.path))
                    }
                is EditorEvent.OpenUrl ->
                    try {
                        uriHandler.openUri(event.url)
                    } catch (error: ActivityNotFoundException) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_link_failed))
                    } catch (error: IllegalArgumentException) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_link_failed))
                    }
                EditorEvent.Close -> currentNavigation.back()
                is EditorEvent.Message -> snackbar.showSnackbar(resources.getString(event.text, *event.args.toTypedArray()))
                is EditorEvent.Error -> snackbar.showSnackbar(errorText(context, event.error))
            }
        }
    }

    // Nová prázdná poznámka: rovnou psát.
    LaunchedEffect(ui.phase) {
        if (ui.phase == EditorPhase.READY && viewModel.textState.text.isEmpty()) {
            try {
                focusRequester.requestFocus()
            } catch (error: IllegalStateException) {
                // Pole ještě není v kompozici; uživatel klepne sám.
            }
        }
    }

    fun leave() {
        viewModel.flush()
        currentNavigation.back()
    }

    BackHandler(enabled = viewModel.find.open || ui.completion != null) {
        if (ui.completion != null) viewModel.dismissCompletion() else viewModel.closeFind()
    }
    BackHandler(enabled = !viewModel.find.open && ui.completion == null) { leave() }

    val actions =
        remember(viewModel) {
            EditorFieldActions(
                onToggleTask = viewModel::toggleTaskAt,
                onOpenLink = viewModel::openLinkAt,
                onOpenTag = viewModel::openTag,
                onToggleTaskAtCursor = viewModel::toggleTaskAtCursor,
                onOpenLinkAtCursor = viewModel::openLinkAtCursor,
                onJumpConsumed = viewModel::consumeJump,
                onAnchorChanged = viewModel::rememberAnchor,
            )
        }

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val wide = maxWidth >= WIDE_LAYOUT
        Scaffold(
            // Okraje systému a klávesnice řeší MainActivity (safeDrawingPadding).
            contentWindowInsets = WindowInsets(0, 0, 0, 0),
            snackbarHost = { SnackbarHost(snackbar) },
            topBar = {
                EditorTopBar(
                    title = noteTitle(viewModel.path),
                    save = ui.save,
                    conflict = ui.conflict != null,
                    menuOpen = menuOpen,
                    onMenu = { menuOpen = it },
                    onBack = ::leave,
                    onFind = viewModel::openFind,
                    onInfo = { if (ui.infoOpen) viewModel.closeInfo() else viewModel.openInfo() },
                    onLinks = {
                        viewModel.flush()
                        currentNavigation.openLinks(viewModel.path)
                    },
                    onTemplate = {
                        viewModel.flush()
                        currentNavigation.insertTemplate(viewModel.path)
                    },
                    onProperties = viewModel::togglePropertiesExpanded,
                    onReload = viewModel::reloadFromDisk,
                    onSave = viewModel::flush,
                )
            },
        ) { padding ->
            Column(modifier = Modifier.padding(padding).fillMaxSize()) {
                if (viewModel.find.open) {
                    val matchCount = plan.value.matches.size
                    FindReplaceBar(
                        find = viewModel.find,
                        matchCount = matchCount,
                        onQuery = viewModel::setFindQuery,
                        onReplacement = viewModel::setReplacement,
                        onNext = viewModel::findNext,
                        onPrevious = viewModel::findPrevious,
                        onToggleCase = viewModel::toggleCaseSensitive,
                        onToggleWholeWord = viewModel::toggleWholeWord,
                        onToggleReplace = viewModel::toggleReplace,
                        onReplace = viewModel::replaceCurrent,
                        onReplaceAll = viewModel::replaceAll,
                        onClose = viewModel::closeFind,
                    )
                }
                Row(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    Box(modifier = Modifier.weight(1f).fillMaxHeight()) {
                        when (ui.phase) {
                            EditorPhase.WAITING_VAULT -> CenteredMessage(stringResource(R.string.editor_waiting_vault), progress = true)
                            EditorPhase.LOADING -> CenteredMessage(stringResource(R.string.editor_loading), progress = true)
                            EditorPhase.FAILED ->
                                LoadFailed(
                                    message = ui.loadError?.let { errorText(context, it) } ?: stringResource(R.string.editor_error_load),
                                    onRetry = viewModel::retryLoad,
                                    onBack = ::leave,
                                )
                            EditorPhase.READY ->
                                MarkdownEditorField(
                                    state = viewModel.textState,
                                    plan = plan,
                                    heights = heights,
                                    vaultRoot = viewModel.vaultRoot,
                                    scrollState = scrollState,
                                    jumpTo = ui.jump,
                                    restoreAnchor = restoreAnchor,
                                    indentSpaces = { viewModel.indentSpaces },
                                    wrapLines = viewModel.wrapLines,
                                    focusRequester = focusRequester,
                                    actions = actions,
                                    header = {
                                        PropertiesPanel(
                                            properties = ui.properties,
                                            expanded = ui.propertiesExpanded,
                                            onToggle = viewModel::togglePropertiesExpanded,
                                            onSet = viewModel::setProperty,
                                        )
                                    },
                                )
                        }
                    }
                    if (wide && ui.infoOpen) {
                        VerticalDivider(color = LocalSamarPalette.current.border)
                        NoteInfoContent(
                            path = viewModel.path,
                            stats = noteStatsOf(plan.value, viewModel),
                            info = ui.info,
                            onOpenLinks = { currentNavigation.openLinks(viewModel.path) },
                            modifier = Modifier.width(320.dp).fillMaxHeight(),
                        )
                    }
                }
                if (ui.phase == EditorPhase.READY) {
                    ui.completion?.let { completion -> CompletionStrip(completion, onPick = viewModel::applySuggestion) }
                    EditorToolbar(
                        canUndo = viewModel.textState.undoState.canUndo,
                        canRedo = viewModel.textState.undoState.canRedo,
                        onTool = { viewModel.onTool(it, tableHeader) },
                    )
                }
            }
        }

        if (!wide && ui.infoOpen) {
            // Celý panel hned: v polovičním stavu bylo tlačítko „Zobrazit odkazy“ pod navigační lištou.
            val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
            ModalBottomSheet(onDismissRequest = viewModel::closeInfo, sheetState = sheetState) {
                NoteInfoContent(
                    path = viewModel.path,
                    stats = noteStatsOf(plan.value, viewModel),
                    info = ui.info,
                    onOpenLinks = {
                        viewModel.closeInfo()
                        currentNavigation.openLinks(viewModel.path)
                    },
                    modifier = Modifier.fillMaxWidth().navigationBarsPadding(),
                )
            }
        }
    }

    ConflictDialog(
        conflict = ui.conflict,
        onOverwrite = viewModel::overwrite,
        onReload = viewModel::reloadFromDisk,
        onClose = viewModel::closeWithoutSaving,
    )
    ui.pendingCreate?.let { target ->
        AlertDialog(
            onDismissRequest = viewModel::dismissCreate,
            title = { Text(stringResource(R.string.editor_create_title)) },
            text = { Text(stringResource(R.string.editor_create_text, noteTitle(target))) },
            confirmButton = { TextButton(onClick = viewModel::confirmCreate) { Text(stringResource(R.string.editor_create_confirm)) } },
            dismissButton = { TextButton(onClick = viewModel::dismissCreate) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

private fun noteStatsOf(plan: RenderPlan, viewModel: EditorViewModel): NoteStats =
    noteStats(viewModel.textState.text.toString(), plan.headings.size, plan.tasks)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EditorTopBar(
    title: String,
    save: SaveStatus,
    conflict: Boolean,
    menuOpen: Boolean,
    onMenu: (Boolean) -> Unit,
    onBack: () -> Unit,
    onFind: () -> Unit,
    onInfo: () -> Unit,
    onLinks: () -> Unit,
    onTemplate: () -> Unit,
    onProperties: () -> Unit,
    onReload: () -> Unit,
    onSave: () -> Unit,
) {
    val palette = LocalSamarPalette.current
    Column {
        TopAppBar(
            windowInsets = WindowInsets(0, 0, 0, 0),
            colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.bg, titleContentColor = palette.fg),
            navigationIcon = {
                IconButton(onClick = onBack) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.action_back))
                }
            },
            title = {
                Column {
                    Text(text = title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                    val status =
                        when {
                            conflict -> stringResource(R.string.editor_status_conflict)
                            save == SaveStatus.SAVING -> stringResource(R.string.editor_status_saving)
                            save == SaveStatus.UNSAVED -> stringResource(R.string.editor_status_unsaved)
                            else -> stringResource(R.string.editor_status_saved)
                        }
                    Text(
                        text = status,
                        style = MaterialTheme.typography.labelSmall,
                        color = if (conflict) palette.error else palette.muted,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
            },
            actions = {
                IconButton(onClick = onFind) {
                    Icon(Icons.Filled.Search, contentDescription = stringResource(R.string.editor_menu_find))
                }
                IconButton(onClick = onInfo) {
                    Icon(Icons.Filled.Info, contentDescription = stringResource(R.string.editor_menu_info))
                }
                Box {
                    IconButton(onClick = { onMenu(true) }) {
                        Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.editor_menu_more))
                    }
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { onMenu(false) }) {
                        MenuItem(R.string.editor_menu_links) {
                            onMenu(false)
                            onLinks()
                        }
                        MenuItem(R.string.editor_menu_template) {
                            onMenu(false)
                            onTemplate()
                        }
                        MenuItem(R.string.editor_menu_properties) {
                            onMenu(false)
                            onProperties()
                        }
                        MenuItem(R.string.editor_menu_save) {
                            onMenu(false)
                            onSave()
                        }
                        MenuItem(R.string.editor_menu_reload) {
                            onMenu(false)
                            onReload()
                        }
                    }
                }
            },
        )
        HorizontalDivider(color = palette.border)
    }
}

@Composable
private fun MenuItem(text: Int, onClick: () -> Unit) {
    DropdownMenuItem(text = { Text(stringResource(text)) }, onClick = onClick)
}

@Composable
private fun CenteredMessage(text: String, progress: Boolean) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (progress) CircularProgressIndicator(color = LocalSamarPalette.current.accent)
        Text(
            text = text,
            style = MaterialTheme.typography.bodyMedium,
            color = LocalSamarPalette.current.muted,
            modifier = Modifier.padding(top = 16.dp),
        )
    }
}

@Composable
private fun LoadFailed(message: String, onRetry: () -> Unit, onBack: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = stringResource(R.string.editor_error_load),
            style = MaterialTheme.typography.titleMedium,
            color = LocalSamarPalette.current.error,
        )
        Text(text = message, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = onBack) { Text(stringResource(R.string.action_back)) }
            Button(onClick = onRetry) { Text(stringResource(R.string.action_retry)) }
        }
    }
}

/** Konflikt uložení nebo cizí změna: přepsat / načíst znovu, u smazaného souboru uložit znovu / zavřít. */
@Composable
private fun ConflictDialog(
    conflict: ExternalState?,
    onOverwrite: () -> Unit,
    onReload: () -> Unit,
    onClose: () -> Unit,
) {
    when (conflict) {
        null, ExternalState.UNCHANGED, ExternalState.UNKNOWN -> Unit
        ExternalState.MODIFIED ->
            AlertDialog(
                // Rozhodnutí je povinné: bez něj by se mohla ztratit jedna z verzí.
                onDismissRequest = {},
                title = { Text(stringResource(R.string.editor_conflict_modified_title)) },
                text = { Text(stringResource(R.string.editor_conflict_modified_text)) },
                confirmButton = { TextButton(onClick = onOverwrite) { Text(stringResource(R.string.editor_conflict_overwrite)) } },
                dismissButton = { TextButton(onClick = onReload) { Text(stringResource(R.string.editor_conflict_reload)) } },
            )
        ExternalState.DELETED ->
            AlertDialog(
                onDismissRequest = {},
                title = { Text(stringResource(R.string.editor_conflict_deleted_title)) },
                text = { Text(stringResource(R.string.editor_conflict_deleted_text)) },
                confirmButton = { TextButton(onClick = onOverwrite) { Text(stringResource(R.string.editor_conflict_save_again)) } },
                dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.editor_conflict_close)) } },
            )
    }
}
