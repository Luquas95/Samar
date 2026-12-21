@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)

package io.github.luquas95.samar.ui.vault

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.IncomingIntents
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.EntryKind
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SwitchHit
import io.github.luquas95.samar.core.TreeEntry
import io.github.luquas95.samar.core.TreeSort
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.common.Hint
import io.github.luquas95.samar.ui.common.HintIconButton
import io.github.luquas95.samar.ui.common.PrefsLastNoteStore
import io.github.luquas95.samar.ui.common.openExternally
import io.github.luquas95.samar.ui.maintenance.MaintenanceIcons
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.search.PrefsHistoryStore
import io.github.luquas95.samar.ui.shell.LocalSidePanel
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.ArtLayout
import io.github.luquas95.samar.ui.theme.ListFootArt
import io.github.luquas95.samar.ui.theme.SkinSpot
import io.github.luquas95.samar.ui.theme.Starfield
import io.github.luquas95.samar.ui.theme.skinArt
import io.github.luquas95.samar.ui.theme.themeGlow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/** Nejhlubší odsazení stromu (hlubší složky se už neodsazují, aby se jméno vešlo). */
private const val MAX_INDENT = 8

/** Kolik výsledků filtru panel ukáže. */
private const val FILTER_LIMIT = 60

/** Čekání po posledním znaku filtru, než se hledá (ms). */
private const val FILTER_DEBOUNCE_MS = 150L

/**
 * ViewModel stromu vaultu, vázaný na cíl [Route.Files] ([owner] = jeho záznam v zásobníku).
 * Sdílí ho panel ([VaultPanelBody]), obsluha vaultu ([VaultHost]) i Domů ([FilesScreen]): žije,
 * dokud je vault otevřený (Domů je vždy na dně zásobníku).
 */
@Composable
internal fun filesViewModel(owner: ViewModelStoreOwner): FilesViewModel {
    val app = samarApp()
    return viewModel(
        viewModelStoreOwner = owner,
        factory =
            viewModelFactory {
                initializer {
                    FilesViewModel(
                        session = ManagerVaultSession(app.vaultManager),
                        history = PrefsVaultHistory(app),
                        importer = ResolverImporter(app),
                        // Aktivní poznámka = naposledy otevřená v editoru (ui/search, rychlé přepínání).
                        activeNote = { root -> PrefsHistoryStore(app).recentNotes(root).firstOrNull() },
                        hasIncoming = { IncomingIntents.pending.value != null },
                        saved = createSavedStateHandle(),
                        lastNotes = PrefsLastNoteStore(app),
                        realPath = DiskFolders()::realPath,
                    )
                }
            },
    )
}

/**
 * Obsluha otevřeného vaultu mimo obrazovky: příchozí intenty, otevírání poznámek a souborů,
 * hlášky a dialogy stromu (nový soubor, přejmenování, přesun, koš…). Kreslí ji MainActivity,
 * dokud je ve zásobníku Domů ([owner]); dialogy tak fungují i při skrytém panelu.
 */
@Composable
fun VaultHost(
    owner: ViewModelStoreOwner,
    permissionGranted: Boolean,
    snackbar: SnackbarHostState,
    onOpenNote: (String) -> Unit,
    onNavigate: (Route) -> Unit,
    onVaultClosed: () -> Unit,
) {
    val context = LocalContext.current
    val viewModel = filesViewModel(owner)
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val pending by IncomingIntents.pending.collectAsStateWithLifecycle()
    val chooserTitle = stringResource(R.string.vault_open_with)
    val storageRoot = remember { DiskFolders().storageRoot }

    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { viewModel.onResume() }
    NoticeEffect(state.notices, snackbar, viewModel::noticeShown, viewModel::onNoticeAction)

    // Příchozí intent se zpracuje, až je vault otevřený a načtený.
    LaunchedEffect(pending, state.hasVault, state.loading, permissionGranted) {
        val incoming = pending ?: return@LaunchedEffect
        if (!state.hasVault || state.loading || !permissionGranted) return@LaunchedEffect
        IncomingIntents.consume()
        viewModel.handleIncoming(incoming.toRequest(storageRoot))
    }

    LaunchedEffect(state.target) {
        val target = state.target ?: return@LaunchedEffect
        viewModel.navigated()
        when (target) {
            is FilesTarget.OpenNote -> onOpenNote(target.path)
            is FilesTarget.OpenExternal ->
                if (!openExternally(context, target.absolutePath, chooserTitle)) viewModel.onExternalOpenFailed()
            FilesTarget.VaultPicker -> onVaultClosed()
        }
    }

    FilesDialogs(state, viewModel, onNavigate)
}

/**
 * Domů ([Route.Files]): zatím jednoduchá domovská obrazovka (plocha s widgety je etapa 3,
 * #297). Strom souborů je v panelu; tady je nová poznámka, rychlé otevření a otevření panelu.
 */
@Composable
fun FilesScreen(onNavigate: (Route) -> Unit) {
    val owner = checkNotNull(LocalViewModelStoreOwner.current) { "Domů bez záznamu v zásobníku" }
    val viewModel = filesViewModel(owner)
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val permission = rememberStoragePermissionState()
    val panel = LocalSidePanel.current
    val palette = LocalSamarPalette.current

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Text(
                        text = state.vaultName.ifEmpty { stringResource(R.string.panel_home) },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
                navigationIcon = { TopBarNavigation(onBack = null) },
                actions = {
                    HintIconButton(
                        icon = VaultIcons.FileOpen,
                        label = stringResource(R.string.vault_nav_quick_switch),
                        enabled = state.hasVault,
                        onClick = { onNavigate(Route.QuickSwitch) },
                    )
                    HintIconButton(
                        icon = Lucide.Plus,
                        label = stringResource(R.string.vault_action_new_note),
                        enabled = state.hasVault,
                        onClick = { viewModel.showNewNote() },
                    )
                },
                colors = samarTopBarColors(),
            )
        },
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize()) {
            Starfield(Modifier.fillMaxSize())
            if (!permission.granted) {
                PermissionRequiredContent(permission)
            } else {
                // Skin tématu (UFO): talíř nad textem a krajina dole, jen když se vejdou vedle obsahu.
                val hero = skinArt(SkinSpot.EMPTY_HOME)
                ArtLayout(
                    hero = hero,
                    bandWide = skinArt(SkinSpot.HOME_BAND_WIDE),
                    bandNarrow = skinArt(SkinSpot.HOME_BAND_NARROW),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    Column(
                        modifier = Modifier.padding(24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
                    ) {
                        if (hero == null) Icon(Lucide.House, contentDescription = null, tint = palette.muted, modifier = Modifier.size(40.dp))
                        Text(
                            text = stringResource(R.string.panel_home_title),
                            style = MaterialTheme.typography.titleLarge,
                            color = palette.heading,
                            modifier = Modifier.semantics { heading() },
                        )
                        Text(
                            text = stringResource(R.string.panel_home_text),
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.muted,
                        )
                        Spacer(Modifier.size(4.dp))
                        Button(
                            onClick = { viewModel.showNewNote() },
                            enabled = state.hasVault,
                            shape = MaterialTheme.shapes.small,
                            modifier = Modifier.heightIn(min = TouchTarget).themeGlow(cornerRadius = 8.dp),
                        ) {
                            Icon(VaultIcons.NoteAdd, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(Modifier.width(8.dp))
                            Text(stringResource(R.string.vault_action_new_note))
                        }
                        OutlinedButton(
                            onClick = { onNavigate(Route.QuickSwitch) },
                            enabled = state.hasVault,
                            shape = MaterialTheme.shapes.small,
                            modifier = Modifier.heightIn(min = TouchTarget),
                        ) {
                            Text(stringResource(R.string.vault_nav_quick_switch))
                        }
                        if (panel != null && !panel.open) {
                            TextButton(onClick = { panel.open = true }, modifier = Modifier.heightIn(min = TouchTarget)) {
                                Text(stringResource(R.string.panel_show))
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Obsah panelu pod řadou ikon: hlavička vaultu (název s nabídkou, nová poznámka, nová složka),
 * pole „Filtrovat soubory…“ a strom `.md` s počty poznámek ve složkách. [owner] = záznam Domů.
 */
@Composable
fun ColumnScope.VaultPanelBody(owner: ViewModelStoreOwner, onNavigate: (Route) -> Unit) {
    val app = samarApp()
    val viewModel = filesViewModel(owner)
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val modules by app.vaultManager.modules.collectAsStateWithLifecycle()
    var filter by rememberSaveable { mutableStateOf("") }

    VaultHeader(state, viewModel, modules, onNavigate)
    FilterField(filter, onChange = { filter = it }, enabled = state.hasVault)
    if (state.busy || state.refreshing) {
        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
    }
    Box(Modifier.weight(1f).fillMaxWidth()) {
        if (filter.isBlank()) {
            FilesContent(state, viewModel)
        } else {
            FilterResults(filter.trim(), onOpen = { path -> viewModel.openEntry(TreeEntry(path, path.substringAfterLast('/'), 0, EntryKind.NOTE)) })
        }
    }
}

@Composable
private fun VaultHeader(state: FilesUiState, viewModel: FilesViewModel, modules: Set<String>?, onNavigate: (Route) -> Unit) {
    val palette = LocalSamarPalette.current
    var menuOpen by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier.fillMaxWidth().padding(start = 8.dp, end = 4.dp, top = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Název vaultu otevře nabídku vaultu (přepnutí, řazení, obnovení…, STR-8).
        Box(Modifier.weight(1f)) {
            Hint(label = stringResource(R.string.panel_vault_menu)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier =
                        Modifier
                            .heightIn(min = TouchTarget)
                            .clip(MaterialTheme.shapes.small)
                            .clickable(
                                enabled = state.hasVault,
                                onClickLabel = stringResource(R.string.panel_vault_menu),
                                role = Role.Button,
                            ) { menuOpen = true }
                            .padding(horizontal = 8.dp),
                ) {
                    Text(
                        text = state.vaultName.ifEmpty { stringResource(R.string.vault_title_files) },
                        style = MaterialTheme.typography.titleMedium,
                        color = palette.heading,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (state.hasVault) Icon(Lucide.ChevronDown, contentDescription = null, tint = palette.muted, modifier = Modifier.padding(start = 4.dp).size(18.dp))
                }
            }
            VaultMenu(menuOpen, onDismiss = { menuOpen = false }, state, viewModel, modules, onNavigate)
        }
        HintIconButton(
            icon = VaultIcons.NoteAdd,
            label = stringResource(R.string.vault_action_new_note),
            enabled = state.hasVault,
            onClick = { viewModel.showNewNote() },
        )
        HintIconButton(
            icon = VaultIcons.NewFolder,
            label = stringResource(R.string.vault_action_new_folder),
            enabled = state.hasVault,
            onClick = { viewModel.showNewFolder() },
        )
    }
}

@Composable
private fun VaultMenu(
    expanded: Boolean,
    onDismiss: () -> Unit,
    state: FilesUiState,
    viewModel: FilesViewModel,
    modules: Set<String>?,
    onNavigate: (Route) -> Unit,
) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss, shape = MaterialTheme.shapes.small) {
        MenuItem(R.string.vault_switch_vault, VaultIcons.Storage, state.hasVault) {
            onDismiss()
            viewModel.closeVault()
        }
        HorizontalDivider(color = LocalSamarPalette.current.border)
        MenuItem(R.string.vault_action_sort, VaultIcons.Sort, state.hasVault) {
            onDismiss()
            viewModel.showSort()
        }
        MenuItem(R.string.vault_action_collapse_all, Lucide.ChevronUp, state.expanded.isNotEmpty()) {
            onDismiss()
            viewModel.collapseAll()
        }
        MenuItem(R.string.vault_action_refresh, Lucide.RefreshCw, state.hasVault) {
            onDismiss()
            viewModel.refresh()
        }
        MenuItem(R.string.vault_action_rebuild_index, Lucide.Wrench, state.hasVault) {
            onDismiss()
            viewModel.showRebuild()
        }
        HorizontalDivider(color = LocalSamarPalette.current.border)
        MenuItem(R.string.vault_action_palette, VaultIcons.Terminal, state.hasVault) {
            onDismiss()
            onNavigate(Route.Palette())
        }
        if (ModuleIds.on(modules, ModuleIds.TAGS)) {
            MenuItem(R.string.vault_nav_tags, VaultIcons.Tag, state.hasVault) {
                onDismiss()
                onNavigate(Route.Tags())
            }
        }
        HorizontalDivider(color = LocalSamarPalette.current.border)
        MenuItem(R.string.vault_action_close_vault, VaultIcons.Storage, state.hasVault) {
            onDismiss()
            viewModel.closeVault()
        }
    }
}

@Composable
private fun MenuItem(label: Int, icon: ImageVector, enabled: Boolean, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(stringResource(label)) },
        leadingIcon = { Icon(icon, contentDescription = null) },
        enabled = enabled,
        onClick = onClick,
    )
}

/** Pole „Filtrovat soubory…“: hledá poznámky podle názvu (rychlé otevření jádra). */
@Composable
private fun FilterField(value: String, onChange: (String) -> Unit, enabled: Boolean) {
    val palette = LocalSamarPalette.current
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        enabled = enabled,
        singleLine = true,
        placeholder = { Text(stringResource(R.string.panel_filter), color = palette.muted) },
        leadingIcon = { Icon(Lucide.Search, contentDescription = null, tint = palette.muted, modifier = Modifier.size(18.dp)) },
        trailingIcon = {
            if (value.isNotEmpty()) {
                HintIconButton(icon = Lucide.X, label = stringResource(R.string.panel_filter_clear), onClick = { onChange("") })
            }
        },
        shape = MaterialTheme.shapes.small,
        textStyle = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
    )
}

/** Výsledky filtru: poznámky, jejichž název odpovídá [query]. */
@Composable
private fun FilterResults(query: String, onOpen: (String) -> Unit) {
    val app = samarApp()
    val palette = LocalSamarPalette.current
    val repository by app.vaultManager.current.collectAsStateWithLifecycle()
    val hits by produceState<List<SwitchHit>?>(null, query, repository) {
        val current = repository ?: return@produceState
        delay(FILTER_DEBOUNCE_MS)
        value =
            try {
                current.quickSwitch(query, FILTER_LIMIT)
            } catch (error: SamarException) {
                emptyList()
            }
    }
    val list = hits
    when {
        list == null -> LoadingContent(stringResource(R.string.vault_loading_tree))
        list.isEmpty() -> MessageContent(title = stringResource(R.string.panel_filter_empty))
        else ->
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 4.dp)) {
                items(list, key = { it.path }) { hit ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = TouchTarget)
                                .padding(horizontal = 8.dp)
                                .clip(MaterialTheme.shapes.extraSmall)
                                .clickable(onClickLabel = stringResource(R.string.vault_click_open)) { onOpen(hit.path) }
                                .padding(horizontal = 8.dp),
                    ) {
                        Icon(VaultIcons.Note, contentDescription = null, tint = palette.muted, modifier = Modifier.size(18.dp))
                        Column(Modifier.padding(start = 12.dp).weight(1f)) {
                            Text(hit.title, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            if (hit.path.contains('/')) {
                                Text(
                                    hit.path.substringBeforeLast('/'),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = palette.muted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }
    }
}

@Composable
private fun FilesContent(state: FilesUiState, viewModel: FilesViewModel) {
    val error = state.loadError
    when {
        state.loading && state.entries.isEmpty() -> LoadingContent(stringResource(R.string.vault_loading_tree))
        error != null && state.entries.isEmpty() ->
            MessageContent(
                title = stringResource(R.string.vault_tree_error),
                text = error.text(),
                icon = Lucide.TriangleAlert,
                isError = true,
                actionLabel = stringResource(R.string.action_retry),
                onAction = { viewModel.refresh() },
            )
        else ->
            PullToRefreshBox(
                isRefreshing = state.refreshing,
                onRefresh = { viewModel.refresh() },
                modifier = Modifier.fillMaxSize(),
            ) {
                if (state.entries.isEmpty()) {
                    EmptyVault(viewModel)
                } else {
                    TreeList(state, viewModel)
                }
            }
    }
}

@Composable
private fun EmptyVault(viewModel: FilesViewModel) {
    // V LazyColumn, aby šlo i prázdný vault obnovit tažením dolů.
    LazyColumn(Modifier.fillMaxSize()) {
        item(key = "empty") {
            Box(Modifier.fillParentMaxSize()) {
                MessageContent(
                    title = stringResource(R.string.vault_tree_empty),
                    text = stringResource(R.string.vault_tree_empty_text),
                    icon = VaultIcons.FolderOpen,
                    actionLabel = stringResource(R.string.vault_action_new_note),
                    onAction = { viewModel.showNewNote() },
                )
            }
        }
    }
}

/** Počet poznámek ve vaultu z řádků nejvyšší úrovně (složky nesou počty, poznámky se sečtou). */
internal fun totalNotes(entries: List<TreeEntry>): Int =
    entries.filter { it.depth == 0 }.sumOf { entry ->
        when (entry.kind) {
            EntryKind.FOLDER -> entry.count ?: 0
            EntryKind.NOTE -> 1
            else -> 0
        }
    }

@Composable
private fun TreeList(state: FilesUiState, viewModel: FilesViewModel) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val labels = treeLabels()
    val listState = rememberLazyListState()
    // Po návratu z editoru odrolovat na naposledy otevřenou poznámku, je-li mimo obrazovku (STR-3).
    LaunchedEffect(state.activeNote) {
        val index = activeRowIndex(state.entries.map { it.path }, state.activeNote, state.warnings.isNotEmpty()) ?: return@LaunchedEffect
        // Počkat na první rozvržení seznamu: před ním je seznam viditelných řádků prázdný a strom
        // by odroloval i tehdy, když je poznámka po obnovení posunu vidět.
        val layout = snapshotFlow { listState.layoutInfo }.first { it.totalItemsCount > index + 1 }
        val visible = layout.visibleItemsInfo
        val end = layout.viewportEndOffset - layout.afterContentPadding
        // +1: první položka seznamu je nadpis „Soubory“.
        if (visible.none { it.index == index + 1 && it.offset >= 0 && it.offset + it.size <= end }) listState.scrollToItem(index + 1)
    }
    val total = remember(state.entries) { totalNotes(state.entries) }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(modifier = Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(bottom = 8.dp)) {
            item(key = "files-header") {
                Text(
                    text = stringResource(R.string.panel_files_header, total),
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.muted,
                    modifier = Modifier.padding(start = 16.dp, top = 8.dp, bottom = 4.dp).semantics { heading() },
                )
            }
            if (state.warnings.isNotEmpty()) {
                item(key = "warnings") {
                    ListItem(
                        headlineContent = {
                            Text(pluralStringResource(R.plurals.vault_warnings_banner, state.warnings.size, state.warnings.size))
                        },
                        leadingContent = { Icon(Lucide.TriangleAlert, contentDescription = null, tint = palette.warning) },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier =
                            Modifier
                                .heightIn(min = TouchTarget)
                                .clickable(onClickLabel = stringResource(R.string.vault_warnings_show)) { viewModel.showWarnings() },
                    )
                    HorizontalDivider(color = palette.border)
                }
            }
            // Stabilní klíč a jeden typ obsahu: při rolování se kompozice řádků znovu použijí.
            items(state.entries, key = { it.path }, contentType = { TREE_ROW }) { entry ->
                TreeRow(
                    entry = entry,
                    expanded = entry.path in state.expanded,
                    active = entry.path == state.activeNote,
                    labels = labels,
                    onClick = { viewModel.openEntry(entry) },
                    onLongClick = { viewModel.showEntryMenu(entry) },
                    // Rozbalení složky: řádky plynule naběhnou a posunou se (bez animace při omezení).
                    modifier =
                        if (motion.reduced) {
                            Modifier
                        } else {
                            Modifier.animateItem(
                                fadeInSpec = motion.spec(MotionDurations.MEDIUM),
                                placementSpec = motion.spec(MotionDurations.MEDIUM),
                                fadeOutSpec = motion.spec(MotionDurations.SHORT),
                            )
                        },
                )
            }
        }
        // Skin tématu: krajina se zaparkovaným talířem, jen když je pod stromem volné místo.
        ListFootArt(listState, SkinSpot.PANEL_FOOT)
    }
}

private const val TREE_ROW = "entry"

/**
 * Index řádku naposledy otevřené poznámky [active] v seznamu (s řádkem varování nahoře, je-li
 * [hasWarnings]); `null`, když poznámka ve stromu není vidět (sbalená složka, jiný vault).
 */
internal fun activeRowIndex(paths: List<String>, active: String?, hasWarnings: Boolean): Int? {
    if (active == null) return null
    val index = paths.indexOf(active)
    if (index < 0) return null
    return index + if (hasWarnings) 1 else 0
}

/** Texty řádků stromu načtené jednou pro celý seznam (ne v každém řádku zvlášť). */
private data class TreeLabels(
    val expanded: String,
    val collapsed: String,
    val clickCollapse: String,
    val clickExpand: String,
    val clickOpen: String,
    val clickOpenExternal: String,
    val longClick: String,
    val kindFolder: String,
    val kindNote: String,
    val kindDocument: String,
    val kindAttachment: String,
)

/** Řetězce se čtou jednou za seznam; [TreeLabels] je stabilní, řádky se tak dál přeskakují. */
@Composable
private fun treeLabels(): TreeLabels =
    TreeLabels(
        expanded = stringResource(R.string.vault_state_expanded),
        collapsed = stringResource(R.string.vault_state_collapsed),
        clickCollapse = stringResource(R.string.vault_click_collapse),
        clickExpand = stringResource(R.string.vault_click_expand),
        clickOpen = stringResource(R.string.vault_click_open),
        clickOpenExternal = stringResource(R.string.vault_click_open_external),
        longClick = stringResource(R.string.vault_long_click_menu),
        kindFolder = stringResource(R.string.vault_kind_folder),
        kindNote = stringResource(R.string.vault_kind_note),
        kindDocument = stringResource(R.string.vault_kind_document),
        kindAttachment = stringResource(R.string.vault_kind_attachment),
    )

@Composable
private fun TreeRow(
    entry: TreeEntry,
    expanded: Boolean,
    active: Boolean,
    labels: TreeLabels,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val isFolder = entry.kind == EntryKind.FOLDER
    val stateText = if (isFolder) (if (expanded) labels.expanded else labels.collapsed) else null
    val clickLabel =
        when {
            isFolder && expanded -> labels.clickCollapse
            isFolder -> labels.clickExpand
            entry.kind == EntryKind.NOTE -> labels.clickOpen
            else -> labels.clickOpenExternal
        }
    val kindText =
        when (entry.kind) {
            EntryKind.FOLDER -> labels.kindFolder
            EntryKind.NOTE -> labels.kindNote
            EntryKind.DOCUMENT -> labels.kindDocument
            EntryKind.ATTACHMENT, EntryKind.UNKNOWN -> labels.kindAttachment
        }
    val name = remember(entry.name, entry.kind) { VaultPaths.displayName(entry.name, entry.kind) }
    val indent = (entry.depth.coerceIn(0, MAX_INDENT) * 16).dp
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .heightIn(min = TouchTarget)
                .padding(horizontal = 8.dp)
                .clip(MaterialTheme.shapes.extraSmall)
                .then(if (active) Modifier.background(palette.selection) else Modifier)
                .combinedClickable(
                    onClickLabel = clickLabel,
                    onLongClickLabel = labels.longClick,
                    onLongClick = onLongClick,
                    onClick = onClick,
                ).semantics(mergeDescendants = true) {
                    if (stateText != null) stateDescription = stateText
                    if (active) selected = true
                }.padding(start = 4.dp + indent, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (isFolder) {
            Icon(
                imageVector = if (expanded) Lucide.ChevronDown else Lucide.ChevronRight,
                contentDescription = null,
                tint = palette.muted,
                modifier = Modifier.size(18.dp),
            )
        } else {
            Spacer(Modifier.width(18.dp))
        }
        Icon(
            imageVector = VaultIcons.of(entry.kind, entry.name, expanded),
            contentDescription = kindText,
            tint = if (active) palette.accent else palette.muted,
            modifier = Modifier.padding(horizontal = 8.dp).size(18.dp),
        )
        Text(
            text = name,
            style = MaterialTheme.typography.bodyMedium,
            color =
                when {
                    active -> palette.accent
                    entry.kind == EntryKind.NOTE || isFolder -> palette.fg
                    else -> palette.muted
                },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        val count = entry.count
        if (isFolder && count != null) {
            Text(
                text = count.toString(),
                style = MaterialTheme.typography.labelSmall,
                color = palette.muted,
                modifier = Modifier.padding(start = 8.dp),
            )
        }
    }
}

// --- Dialogy ------------------------------------------------------------------------------------

@Composable
private fun FilesDialogs(state: FilesUiState, viewModel: FilesViewModel, onNavigate: (Route) -> Unit) {
    when (val dialog = state.dialog) {
        null -> Unit
        is FilesDialog.EntryMenu -> EntryMenuSheet(dialog.entry, viewModel, onNavigate)
        is FilesDialog.Name -> NameDialog(dialog, state.busy, viewModel)
        is FilesDialog.Move -> MoveDialog(dialog, state.busy, viewModel)
        is FilesDialog.ConfirmRename -> ConfirmRenameDialog(dialog, state.busy, viewModel)
        is FilesDialog.ConfirmTrash -> ConfirmTrashDialog(dialog, state.busy, viewModel)
        is FilesDialog.Sort -> SortDialog(dialog, viewModel)
        is FilesDialog.Warnings -> WarningsDialog(dialog, viewModel)
        FilesDialog.ConfirmRebuild -> RebuildDialog(viewModel)
        is FilesDialog.Import -> ImportDialog(dialog, state.busy, viewModel)
        is FilesDialog.ShareText -> ShareTextDialog(dialog, state.busy, viewModel)
    }
}

@Composable
private fun EntryMenuSheet(entry: TreeEntry, viewModel: FilesViewModel, onNavigate: (Route) -> Unit) {
    val modules by samarApp().vaultManager.modules.collectAsStateWithLifecycle()
    val historyOn = ModuleIds.on(modules, ModuleIds.HISTORY)
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val isFolder = entry.kind == EntryKind.FOLDER
    ModalBottomSheet(onDismissRequest = viewModel::dismissDialog, sheetState = sheetState) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp)) {
            Text(
                text = VaultPaths.displayName(entry.name, entry.kind),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp).semantics { heading() },
            )
            HorizontalDivider(color = LocalSamarPalette.current.border)
            if (isFolder) {
                SheetAction(R.string.vault_action_new_note_here, VaultIcons.NoteAdd) { viewModel.showNewNote(entry.path) }
                SheetAction(R.string.vault_action_new_folder_here, VaultIcons.NewFolder) { viewModel.showNewFolder(entry.path) }
            } else if (entry.kind == EntryKind.NOTE) {
                SheetAction(R.string.vault_action_open, VaultIcons.Note) {
                    viewModel.dismissDialog()
                    viewModel.openEntry(entry)
                }
                SheetAction(R.string.vault_action_links, Lucide.ChevronRight) {
                    viewModel.dismissDialog()
                    onNavigate(Route.Links(entry.path))
                }
                if (historyOn) {
                    SheetAction(R.string.vault_action_history, MaintenanceIcons.History) {
                        viewModel.dismissDialog()
                        onNavigate(Route.History(entry.path))
                    }
                }
            } else {
                SheetAction(R.string.vault_action_open_external, VaultIcons.File) {
                    viewModel.dismissDialog()
                    viewModel.openEntry(entry)
                }
            }
            SheetAction(R.string.vault_action_rename, Lucide.Pencil) { viewModel.showRename(entry) }
            SheetAction(R.string.vault_action_move, VaultIcons.Move) { viewModel.showMove(entry) }
            SheetAction(R.string.vault_action_trash, Lucide.Trash, destructive = true) { viewModel.showTrash(entry) }
        }
    }
}

@Composable
private fun SheetAction(label: Int, icon: ImageVector, destructive: Boolean = false, onClick: () -> Unit) {
    val color = if (destructive) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
    ListItem(
        headlineContent = { Text(stringResource(label), color = color) },
        leadingContent = {
            Icon(icon, contentDescription = null, tint = if (destructive) color else MaterialTheme.colorScheme.primary)
        },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.heightIn(min = TouchTarget).clickable(onClick = onClick),
    )
}

@Composable
private fun NameDialog(dialog: FilesDialog.Name, busy: Boolean, viewModel: FilesViewModel) {
    val isNote = dialog.action == NameAction.NEW_NOTE || dialog.entry?.kind == EntryKind.NOTE
    val title =
        when (dialog.action) {
            NameAction.NEW_NOTE -> stringResource(R.string.vault_action_new_note)
            NameAction.NEW_FOLDER -> stringResource(R.string.vault_action_new_folder)
            NameAction.RENAME -> stringResource(R.string.vault_action_rename)
        }
    val confirm =
        stringResource(if (dialog.action == NameAction.RENAME) R.string.vault_action_rename else R.string.vault_action_create)
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (dialog.action != NameAction.RENAME) {
                    Text(
                        text = stringResource(R.string.vault_dialog_in_folder, folderLabel(dialog.parent)),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                NameField(
                    value = dialog.name,
                    onValueChange = viewModel::onNameChange,
                    label = stringResource(if (isNote) R.string.vault_field_note_name else R.string.vault_field_name),
                    error = dialog.error?.text(),
                    onDone = viewModel::confirmName,
                    suffix = if (isNote) ".md" else null,
                    enabled = !busy,
                )
            }
        },
        confirmButton = {
            TextButton(onClick = viewModel::confirmName, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(confirm)
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun MoveDialog(dialog: FilesDialog.Move, busy: Boolean, viewModel: FilesViewModel) {
    var selected by rememberSaveable(dialog.entry.path) { mutableStateOf<String?>(null) }
    val targets = dialog.targets
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = {
            Text(stringResource(R.string.vault_move_title, VaultPaths.displayName(dialog.entry.name, dialog.entry.kind)))
        },
        text = {
            when {
                targets == null -> InlineProgress()
                targets.isEmpty() -> Text(stringResource(R.string.vault_move_no_targets))
                else -> FolderChoiceList(folders = targets, selected = selected, onSelect = { selected = it })
            }
        },
        confirmButton = {
            TextButton(
                onClick = { selected?.let(viewModel::confirmMove) },
                enabled = !busy && selected != null,
                modifier = Modifier.heightIn(min = TouchTarget),
            ) {
                Text(stringResource(R.string.vault_action_move))
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun ConfirmRenameDialog(dialog: FilesDialog.ConfirmRename, busy: Boolean, viewModel: FilesViewModel) {
    val plan = dialog.plan
    val moving = VaultPaths.parentOf(plan.from) != VaultPaths.parentOf(plan.to)
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(stringResource(if (moving) R.string.vault_confirm_move_title else R.string.vault_confirm_rename_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.vault_confirm_rename_paths, plan.from, plan.to), style = MaterialTheme.typography.bodyMedium)
                if (plan.changedNotes.isNotEmpty()) {
                    Text(
                        pluralStringResource(R.plurals.vault_confirm_rename_changes, plan.changedNotes.size, plan.changedNotes.size),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    PathList(plan.changedNotes)
                }
                if (plan.ambiguous.isNotEmpty()) {
                    Text(
                        stringResource(R.string.vault_confirm_rename_ambiguous),
                        style = MaterialTheme.typography.bodyMedium,
                        color = LocalSamarPalette.current.warning,
                    )
                    PathList(plan.ambiguous)
                }
                Row(
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = TouchTarget)
                            .toggleable(value = dialog.updateLinks, role = Role.Checkbox, onValueChange = viewModel::setUpdateLinks),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = dialog.updateLinks, onCheckedChange = null)
                    Text(stringResource(R.string.vault_confirm_rename_update_links), modifier = Modifier.padding(start = 12.dp))
                }
            }
        },
        confirmButton = {
            TextButton(onClick = viewModel::confirmRename, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(if (moving) R.string.vault_action_move else R.string.vault_action_rename))
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

/** Krátký seznam cest v dialogu (nejvýš [limit], zbytek jako počet). */
@Composable
private fun PathList(paths: List<String>, limit: Int = 8) {
    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 200.dp)) {
        items(paths.take(limit)) { path ->
            Text(
                text = "• $path",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (paths.size > limit) {
            item {
                Text(
                    text = pluralStringResource(R.plurals.vault_more_items, paths.size - limit, paths.size - limit),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun ConfirmTrashDialog(dialog: FilesDialog.ConfirmTrash, busy: Boolean, viewModel: FilesViewModel) {
    val name = VaultPaths.displayName(dialog.entry.name, dialog.entry.kind)
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        icon = { Icon(Lucide.Trash, contentDescription = null, tint = MaterialTheme.colorScheme.error) },
        title = { Text(stringResource(R.string.vault_trash_title)) },
        text = {
            Text(
                stringResource(
                    if (dialog.entry.kind == EntryKind.FOLDER) R.string.vault_trash_folder_text else R.string.vault_trash_text,
                    name,
                ),
            )
        },
        confirmButton = {
            TextButton(onClick = viewModel::confirmTrash, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_delete), color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun SortDialog(dialog: FilesDialog.Sort, viewModel: FilesViewModel) {
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(stringResource(R.string.vault_action_sort)) },
        text = {
            Column(Modifier.selectableGroup()) {
                TreeSort.entries.forEach { sort ->
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = TouchTarget)
                                .selectable(selected = sort == dialog.current, role = Role.RadioButton) { viewModel.setSort(sort) },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = sort == dialog.current, onClick = null)
                        Text(
                            text =
                                stringResource(
                                    when (sort) {
                                        TreeSort.NAME_ASC -> R.string.vault_sort_name_asc
                                        TreeSort.NAME_DESC -> R.string.vault_sort_name_desc
                                        TreeSort.MODIFIED -> R.string.vault_sort_modified
                                    },
                                ),
                            modifier = Modifier.padding(start = 12.dp),
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = viewModel::dismissDialog, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_close))
            }
        },
    )
}

@Composable
private fun WarningsDialog(dialog: FilesDialog.Warnings, viewModel: FilesViewModel) {
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        icon = { Icon(Lucide.TriangleAlert, contentDescription = null, tint = LocalSamarPalette.current.warning) },
        title = { Text(stringResource(R.string.vault_warnings_title)) },
        text = { PathList(dialog.warnings, limit = 50) },
        confirmButton = {
            TextButton(onClick = viewModel::dismissDialog, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_close))
            }
        },
    )
}

@Composable
private fun RebuildDialog(viewModel: FilesViewModel) {
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(stringResource(R.string.vault_action_rebuild_index)) },
        text = { Text(stringResource(R.string.vault_rebuild_text)) },
        confirmButton = {
            TextButton(onClick = { viewModel.refresh(rebuild = true) }, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.vault_rebuild_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun ImportDialog(dialog: FilesDialog.Import, busy: Boolean, viewModel: FilesViewModel) {
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(stringResource(R.string.vault_import_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                NameField(
                    value = dialog.name,
                    onValueChange = viewModel::onImportName,
                    label = stringResource(R.string.vault_field_note_name),
                    error = dialog.error?.text(),
                    onDone = viewModel::confirmImportAsNote,
                    suffix = ".md",
                    enabled = !busy,
                )
                Text(stringResource(R.string.vault_import_folder), style = MaterialTheme.typography.titleSmall)
                if (dialog.folders.isEmpty()) {
                    InlineProgress()
                } else {
                    FolderChoiceList(dialog.folders, dialog.folder, viewModel::onImportFolder, maxHeight = 240.dp)
                }
            }
        },
        confirmButton = {
            TextButton(onClick = viewModel::confirmImportAsNote, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.vault_import_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun ShareTextDialog(dialog: FilesDialog.ShareText, busy: Boolean, viewModel: FilesViewModel) {
    AlertDialog(
        onDismissRequest = viewModel::dismissDialog,
        title = { Text(stringResource(R.string.vault_share_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = dialog.text,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
                HorizontalDivider(color = LocalSamarPalette.current.border)
                NameField(
                    value = dialog.name,
                    onValueChange = viewModel::onImportName,
                    label = stringResource(R.string.vault_field_note_name),
                    error = dialog.error?.text(),
                    onDone = viewModel::confirmImportAsNote,
                    suffix = ".md",
                    enabled = !busy,
                )
                Text(stringResource(R.string.vault_import_folder), style = MaterialTheme.typography.titleSmall)
                if (dialog.folders.isEmpty()) {
                    InlineProgress()
                } else {
                    FolderChoiceList(dialog.folders, dialog.folder, viewModel::onImportFolder, maxHeight = 200.dp)
                }
                StackedButtons(
                    primaryLabel = stringResource(R.string.vault_share_new_note),
                    onPrimary = viewModel::confirmImportAsNote,
                    secondaryLabel = stringResource(R.string.vault_share_append_daily),
                    onSecondary = viewModel::appendToDaily,
                    enabled = !busy,
                )
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = viewModel::dismissDialog, enabled = !busy, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

/** Výška tlačítka Nová poznámka (56 dp) s okrajem Scaffoldu (16 dp) a mezerou nad ním (16 dp). */
