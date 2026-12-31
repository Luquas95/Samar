package io.github.luquas95.samar.ui.settings

import android.os.Environment
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.toRoute
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SchemaChoice
import io.github.luquas95.samar.core.SchemaSetting
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.sync.RecordKind
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.reading.ReadingView
import io.github.luquas95.samar.ui.shell.LocalSidePanel
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.SamarAlertDialog
import io.github.luquas95.samar.ui.theme.ThemeId
import io.github.luquas95.samar.ui.theme.diagramTheme
import io.github.luquas95.samar.ui.vault.VaultPaths
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull

/** Šířka obsahu, od které je živý náhled vedle voleb (řádky ~440 dp + náhled 320 dp). */
private val PreviewBeside = 760.dp

/** Šířka živého náhledu vedle voleb. */
private val PreviewWidth = 320.dp

/** Oddíl, se kterým se Nastavení otevřelo z cíle navigace ([entry]). */
internal fun initialSectionOf(entry: NavBackStackEntry): String? {
    val destination = entry.destination
    return when {
        destination.hasRoute<Route.SettingsPage>() -> sectionOfPage(entry.toRoute<Route.SettingsPage>().page)
        destination.hasRoute<Route.Modules>() -> AndroidSettings.ALL_MODULES
        else -> null
    }
}

/** Je [entry] obrazovka Nastavení (s navigací oddílů v panelu na tabletu)? */
fun isSettingsEntry(entry: NavBackStackEntry?): Boolean {
    val destination = entry?.destination ?: return false
    return destination.hasRoute<Route.Settings>() || destination.hasRoute<Route.SettingsPage>() || destination.hasRoute<Route.Modules>()
}

/** ViewModel Nastavení vázaný na cíl [owner]: sdílí ho obsah obrazovky i navigace v panelu. */
@Composable
internal fun settingsViewModel(owner: ViewModelStoreOwner, initialSection: String?): SettingsViewModel {
    val app = samarApp()
    return viewModel(
        viewModelStoreOwner = owner,
        factory =
            viewModelFactory {
                initializer {
                    SettingsViewModel(
                        app.vaultManager.current.map { vault -> vault?.let { VaultSettingsBackend(it, app.vaultManager) } },
                        initialSection,
                        syncConnected = { SyncServices.get(app).config.load().url.isNotBlank() },
                        calDavConnected = {
                            app.vaultManager.current.value?.root?.let { SyncServices.get(app).caldav.config.load(it) } != null
                        },
                    )
                }
            },
    )
}

/**
 * Navigace nastavení v levém panelu (tablet, panel vedle obsahu): stejný ViewModel jako obsah
 * obrazovky [entry]. Volá ji MainActivity místo stromu vaultu, dokud je otevřené Nastavení.
 */
@Composable
fun SettingsPanelNav(entry: NavBackStackEntry, modifier: Modifier = Modifier) {
    val viewModel = settingsViewModel(entry, initialSectionOf(entry))
    val state by viewModel.state.collectAsStateWithLifecycle()
    SettingsNav(
        state = state,
        current = state.section ?: AndroidSettings.GENERAL,
        onSearch = viewModel::search,
        onSection = viewModel::openSection,
        modifier = modifier,
    )
}

/** Obrazovka Nastavení (issue #306). */
@Composable
fun SettingsRoute(entry: NavBackStackEntry, onBack: () -> Unit, onOpenSync: () -> Unit, onSwitchVault: () -> Unit) {
    val app = samarApp()
    val viewModel = settingsViewModel(entry, initialSectionOf(entry))
    val state by viewModel.state.collectAsStateWithLifecycle()
    val theme by app.themeStore.theme.collectAsStateWithLifecycle()
    val reduceMotion by app.themeStore.reduceMotion.collectAsStateWithLifecycle()
    val device = DeviceValues(theme.wire, reduceMotion)
    SettingsScreen(
        state = state,
        device = device,
        actions =
            SettingsActions(
                write = { key, value ->
                    when (key) {
                        AndroidSettings.THEME_KEY ->
                            (value as? JsonPrimitive)?.content?.let(ThemeId::of)?.let(app.themeStore::setTheme)
                        AndroidSettings.REDUCE_MOTION_KEY ->
                            (value as? JsonPrimitive)?.booleanOrNull?.let(app.themeStore::setReduceMotion)
                        else -> viewModel.write(key, value)
                    }
                },
                viewModel = viewModel,
                onBack = onBack,
                onOpenSync = onOpenSync,
                onSwitchVault = onSwitchVault,
            ),
    )
}

/** Akce obrazovky Nastavení. [write] zapíše volbu (volby zařízení do `ThemeStore`). */
internal class SettingsActions(
    val write: (String, JsonElement) -> Unit,
    val viewModel: SettingsViewModel,
    val onBack: () -> Unit,
    val onOpenSync: () -> Unit,
    val onSwitchVault: () -> Unit,
) {
    fun reset(row: OptionRow) {
        if (row.device) write(row.key, row.setting.default) else viewModel.reset(row)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SettingsScreen(state: SettingsUiState, device: DeviceValues, actions: SettingsActions) {
    val viewModel = actions.viewModel
    val panel = LocalSidePanel.current
    // Tablet s panelem vedle obsahu: navigace oddílů je v panelu (SettingsPanelNav), tady jen oddíl.
    val navInPanel = panel != null && panel.docked && panel.open
    val section = state.section ?: if (navInPanel) AndroidSettings.GENERAL else null
    val snackbar = remember { SnackbarHostState() }
    Messages(state, viewModel, snackbar)
    var confirmSwitch by rememberSaveable { mutableStateOf(false) }

    // Telefon: Zpět z oddílu vede na seznam oddílů, z hledání smaže dotaz (gesto i šipka).
    BackHandler(enabled = state.searching) { viewModel.search("") }
    BackHandler(enabled = !navInPanel && !state.searching && state.section != null) { viewModel.openSection(null) }

    val title =
        when {
            state.searching && (navInPanel || section != null) -> stringResource(R.string.settings_search_title)
            section == null -> stringResource(R.string.settings_title)
            else -> sectionLabel(section, state)
        }
    Scaffold(
        topBar = {
            TopAppBar(
                colors = samarTopBarColors(),
                title = { Text(title) },
                navigationIcon = {
                    if (!navInPanel && section != null) {
                        TopBarNavigation(onBack = { viewModel.openSection(null) })
                    } else {
                        TopBarNavigation(onBack = actions.onBack)
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        val motion = LocalMotion.current
        val content = Modifier.fillMaxSize().padding(padding)
        when {
            // Telefon (a tablet se zavřeným panelem): nejdřív seznam oddílů, výsledky hledání pod polem.
            !navInPanel && section == null ->
                SettingsNav(
                    state = state,
                    current = null,
                    onSearch = viewModel::search,
                    onSection = viewModel::openSection,
                    modifier = content.navWidth(),
                    replacement = if (state.searching) ({ SearchResults(state, device, actions, Modifier.weight(1f)) }) else null,
                )
            state.searching && navInPanel -> SearchResults(state, device, actions, content)
            else ->
                AnimatedContent(
                    targetState = section ?: AndroidSettings.GENERAL,
                    transitionSpec = { fadeIn(motion.spec(MotionDurations.MEDIUM)) togetherWith fadeOut(motion.spec(MotionDurations.SHORT)) },
                    label = "oddíl",
                    modifier = content,
                ) { target ->
                    SectionPage(target, state, device, actions, onSwitchVault = { confirmSwitch = true })
                }
        }
    }

    if (confirmSwitch) {
        SamarAlertDialog(
            onDismissRequest = { confirmSwitch = false },
            title = { Text(stringResource(R.string.settings_vault_switch)) },
            text = { Text(stringResource(R.string.settings_vault_switch_confirm)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmSwitch = false
                        actions.onSwitchVault()
                    },
                ) { Text(stringResource(R.string.settings_vault_switch_action)) }
            },
            dismissButton = { TextButton(onClick = { confirmSwitch = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    state.confirm?.let { confirm ->
        SamarAlertDialog(
            onDismissRequest = viewModel::dismissConfirm,
            title = { Text(stringResource(R.string.settings_modules_confirm_title, confirm.name)) },
            text = {
                Text(
                    if (confirm.connected && confirm.id == ModuleIds.CALDAV) {
                        stringResource(R.string.settings_modules_confirm_caldav)
                    } else if (confirm.connected) {
                        stringResource(R.string.settings_modules_confirm_sync)
                    } else {
                        stringResource(R.string.settings_modules_confirm_text, confirm.dependents.joinToString(", "))
                    },
                )
            },
            confirmButton = { TextButton(onClick = viewModel::confirmModuleOff) { Text(stringResource(R.string.settings_modules_confirm_action)) } },
            dismissButton = { TextButton(onClick = viewModel::dismissConfirm) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** Seznam oddílů na celé šířce telefonu, na tabletu (bez panelu) jako sloupec rozumné šířky. */
private fun Modifier.navWidth(): Modifier = this.widthIn(max = ContentMaxWidth)

/** Chyba zápisu a výsledek znovusestavení indexu jako krátká zpráva dole. */
@Composable
private fun Messages(state: SettingsUiState, viewModel: SettingsViewModel, snackbar: SnackbarHostState) {
    val writeError = state.writeError?.let { errorText(it) }
    LaunchedEffect(writeError) {
        if (writeError != null) {
            snackbar.showSnackbar(writeError)
            viewModel.writeErrorShown()
        }
    }
    val rebuildMessage =
        when (val rebuild = state.rebuild) {
            is RebuildState.Done -> {
                val report = rebuild.report
                stringResource(R.string.settings_index_rebuilt, report.added + report.updated + report.unchanged)
            }
            is RebuildState.Failed -> errorText(rebuild.error)
            else -> null
        }
    LaunchedEffect(rebuildMessage) {
        if (rebuildMessage != null) {
            snackbar.showSnackbar(rebuildMessage)
            viewModel.rebuildShown()
        }
    }
}

/** Název oddílu (skupina Samar, modul, Všechny moduly); bez vaultu názvy z aplikace. */
@Composable
internal fun sectionLabel(id: String, state: SettingsUiState): String {
    val all = stringResource(R.string.settings_all_modules)
    val module = state.modules.firstOrNull { it.id == id }
    return when {
        module != null -> moduleName(module)
        state.schema.sections.isEmpty() -> fallbackSections().firstOrNull { it.first == id }?.second ?: all
        else -> sectionTitle(id, state.schema, state.modules, all)
    }
}

/** Oddíly bez otevřeného vaultu (schéma se čte z vaultu): jen vzhled a údaje o aplikaci. */
@Composable
internal fun fallbackSections(): List<Pair<String, String>> =
    listOf(
        AndroidSettings.APPEARANCE to stringResource(R.string.settings_section_appearance),
        AndroidSettings.ABOUT to stringResource(R.string.settings_section_about),
    )

/** Řádky oddílu; Vzhled bez vaultu má téma a animace z aplikace. */
@Composable
private fun sectionRows(section: String, state: SettingsUiState, device: DeviceValues): List<OptionRow> {
    val rows = rowsOf(state.schema, section, device)
    if (section != AndroidSettings.APPEARANCE || rows.isNotEmpty()) return rows
    return listOf(rowOf(fallbackTheme(), device), rowOf(fallbackReduceMotion(), device))
}

@Composable
private fun fallbackTheme(): SchemaSetting =
    SchemaSetting(
        key = AndroidSettings.THEME_KEY,
        section = AndroidSettings.APPEARANCE,
        label = stringResource(R.string.settings_theme_title),
        description = "",
        kind = "choice",
        choices = ThemeId.entries.map { SchemaChoice(it.wire, stringResource(themeTitle(it))) },
        default = JsonPrimitive(ThemeId.DEFAULT.wire),
        value = JsonPrimitive(ThemeId.DEFAULT.wire),
        source = "default",
        globalOnly = false,
    )

@Composable
private fun fallbackReduceMotion(): SchemaSetting =
    SchemaSetting(
        key = AndroidSettings.REDUCE_MOTION_KEY,
        section = AndroidSettings.APPEARANCE,
        label = stringResource(R.string.settings_reduce_motion),
        description = stringResource(R.string.settings_reduce_motion_desc),
        kind = "bool",
        default = JsonPrimitive(false),
        value = JsonPrimitive(false),
        source = "default",
        globalOnly = false,
    )

private fun themeTitle(id: ThemeId): Int =
    when (id) {
        ThemeId.DEFAULT -> R.string.settings_theme_default
        ThemeId.DARK -> R.string.settings_theme_dark
        ThemeId.OCEAN -> R.string.settings_theme_ocean
        ThemeId.X -> R.string.settings_theme_x
        ThemeId.UFO -> R.string.settings_theme_ufo
        ThemeId.AMOLED -> R.string.settings_theme_amoled
        ThemeId.SYSTEM -> R.string.settings_theme_system
    }

/**
 * Oddíl s volbami: záhlaví (rozsah zápisu, „Změny se projeví hned…“), řádky voleb a doplňky
 * oddílu; u Vzhledu a Editoru živý náhled vpravo (je-li místo), jinak sbalitelná karta nahoře.
 */
@Composable
private fun SectionPage(
    section: String,
    state: SettingsUiState,
    device: DeviceValues,
    actions: SettingsActions,
    onSwitchVault: () -> Unit,
) {
    val rows = sectionRows(section, state, device)
    val preview = hasPreview(state.schema, section)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val beside = preview && maxWidth >= PreviewBeside
        Row(Modifier.fillMaxSize()) {
            SectionList(
                section = section,
                rows = rows,
                state = state,
                actions = actions,
                onSwitchVault = onSwitchVault,
                previewCard = preview && !beside,
                modifier = Modifier.weight(1f).fillMaxHeight(),
            )
            if (beside) {
                VerticalDivider(color = LocalSamarPalette.current.border)
                LivePreview(state.schema.previewNote, Modifier.width(PreviewWidth).fillMaxHeight().padding(12.dp))
            }
        }
    }
}

@Composable
private fun SectionList(
    section: String,
    rows: List<OptionRow>,
    state: SettingsUiState,
    actions: SettingsActions,
    onSwitchVault: () -> Unit,
    previewCard: Boolean,
    modifier: Modifier = Modifier,
) {
    val viewModel = actions.viewModel
    val needsVault = section != AndroidSettings.APPEARANCE && section != AndroidSettings.ABOUT
    val status = needsVault && (state.loading || !state.hasVault || state.loadError != null)
    val scoped = !status && rows.any { it.scoped }
    // Položky před řádky voleb (kvůli posunu na volbu z hledání).
    val prefix =
        buildList {
            if (previewCard) add("preview")
            if (status) add("status")
            if (scoped) add("scope")
            add("instant")
            if (!status && section == AndroidSettings.GENERAL) add("vault")
            if (!status && state.modules.any { it.id == section }) add("module")
        }
    val listState = rememberLazyListState()
    LaunchedEffect(state.focus, section) {
        val index = rows.indexOfFirst { it.key == state.focus }
        if (index >= 0) listState.animateScrollToItem(prefix.size + index)
    }
    LazyColumn(modifier, state = listState, contentPadding = PaddingValues(bottom = 24.dp)) {
        prefix.forEach { key ->
            item(key = key) {
                when (key) {
                    "preview" -> PreviewCard(state.schema.previewNote)
                    "status" -> VaultStatus(state, viewModel::reload)
                    "scope" -> ScopeSwitch(state.scope, viewModel::setScope)
                    "instant" -> InstantNote()
                    "vault" -> VaultInfo(state)
                    "module" -> ModuleHeader(section, state, viewModel)
                }
            }
        }
        if (!status) {
            val module = state.modules.firstOrNull { it.id == section }
            if (module == null || module.enabled) {
                items(rows, key = { it.key }) { row ->
                    OptionRowView(
                        row = row,
                        saving = row.key in state.saving,
                        focused = row.key == state.focus,
                        onWrite = { value -> actions.write(row.key, value) },
                        onReset = { actions.reset(row) },
                    )
                }
            }
            sectionExtras(section, rows, state, actions, onSwitchVault)
        }
    }
}

/** Doplňky oddílu pod volbami. */
private fun LazyListScope.sectionExtras(
    section: String,
    rows: List<OptionRow>,
    state: SettingsUiState,
    actions: SettingsActions,
    onSwitchVault: () -> Unit,
) {
    val module = state.modules.firstOrNull { it.id == section }
    when {
        section == AndroidSettings.GENERAL ->
            item(key = "switch") {
                ClickRow(
                    title = stringResource(R.string.settings_vault_switch),
                    subtitle = stringResource(R.string.settings_vault_switch_desc),
                    onClick = onSwitchVault,
                )
            }
        section == AndroidSettings.FILES -> item(key = "rebuild") { RebuildRow(state, actions.viewModel::rebuildIndex) }
        section == AndroidSettings.ABOUT -> item(key = "about") { Column { AboutSection(header = false) } }
        section == AndroidSettings.ALL_MODULES -> allModules(state, actions.viewModel)
        module != null && !module.enabled -> item(key = "after") { Note(stringResource(R.string.settings_module_options_after)) }
        module != null && module.id == ModuleIds.SYNC -> item(key = "sync") { SyncEntry(actions.onOpenSync) }
        module != null && module.id == ModuleIds.CALDAV -> item(key = "caldav") { CalDavEntry(actions.onOpenSync) }
        module != null && rows.isEmpty() -> item(key = "none") { Note(stringResource(R.string.settings_module_no_options)) }
    }
}

@Composable
private fun Note(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = LocalSamarPalette.current.muted,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
    )
}

/** „Změny se projeví hned. Nic se neukládá tlačítkem.“ */
@Composable
private fun InstantNote() {
    Text(
        text = stringResource(R.string.settings_instant),
        style = MaterialTheme.typography.bodySmall,
        color = LocalSamarPalette.current.muted,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

/** Přepínač „tento vault / všechny vaulty“ (kam se zapisují volby s rozsahem). */
@Composable
private fun ScopeSwitch(scope: ConfigScope, onScope: (ConfigScope) -> Unit) {
    val choices =
        listOf(
            SchemaChoice(ConfigScope.VAULT.name, stringResource(R.string.settings_scope_this_vault)),
            SchemaChoice(ConfigScope.GLOBAL.name, stringResource(R.string.settings_scope_all_vaults)),
        )
    val tips = listOf(stringResource(R.string.settings_scope_this_vault_tip), stringResource(R.string.settings_scope_all_vaults_tip))
    Box(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
        Segments(
            label = tips[if (scope == ConfigScope.GLOBAL) 1 else 0],
            choices = choices,
            selected = scope.name,
            enabled = true,
            onSelect = { onScope(ConfigScope.valueOf(it)) },
            tips = tips,
        )
    }
}

/** Načítání, chybějící vault nebo chyba načtení nastavení. */
@Composable
private fun VaultStatus(state: SettingsUiState, onRetry: () -> Unit) {
    when {
        state.loading ->
            Row(
                modifier = Modifier.fillMaxWidth().heightIn(min = RowMinHeight).padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp)
                Text(stringResource(R.string.settings_loading))
            }
        !state.hasVault -> Note(stringResource(R.string.settings_vault_none))
        state.loadError != null ->
            Column(
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(text = errorText(state.loadError), color = MaterialTheme.colorScheme.error)
                OutlinedButton(onClick = onRetry) { Text(stringResource(R.string.action_retry)) }
            }
    }
}

/** Otevřený vault (název a cesta) a varování nastavení. */
@Composable
private fun VaultInfo(state: SettingsUiState) {
    val palette = LocalSamarPalette.current
    Column {
        val vault = state.vault
        if (vault != null) {
            // Cesta bez předpony sdíleného úložiště, např. „Documents/Poznámky“ (NAS-5).
            val storageRoot = remember { Environment.getExternalStorageDirectory().absolutePath }
            InfoRow(title = vault.name, value = VaultPaths.storageDisplayPath(vault.root, storageRoot))
            HorizontalDivider(color = palette.border)
        }
        if (state.warnings.isNotEmpty()) {
            Column(
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Icon(Lucide.TriangleAlert, contentDescription = null, tint = palette.warning)
                    Text(stringResource(R.string.settings_warnings), style = MaterialTheme.typography.titleSmall, color = palette.warning)
                }
                state.warnings.forEach { warning ->
                    Text(text = warning, style = MaterialTheme.typography.bodySmall, color = palette.warning)
                }
            }
        }
    }
}

@Composable
private fun RebuildRow(state: SettingsUiState, onRebuild: () -> Unit) {
    val running = state.rebuild == RebuildState.Running
    ClickRow(
        title = stringResource(R.string.settings_index_rebuild),
        subtitle = stringResource(if (running) R.string.settings_index_rebuilding else R.string.settings_index_rebuild_desc),
        onClick = onRebuild,
        enabled = !running,
        trailing = if (running) ({ CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp) }) else null,
    )
}

/** Oddíl modulu: popis a přepínač „Modul zapnutý“ s tečkou stavu. */
@Composable
private fun ModuleHeader(id: String, state: SettingsUiState, viewModel: SettingsViewModel) {
    val module = state.modules.firstOrNull { it.id == id } ?: return
    Column {
        Text(
            text = moduleDescription(module),
            style = MaterialTheme.typography.bodyMedium,
            color = LocalSamarPalette.current.fg,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        )
        if (module.depends.isNotEmpty()) {
            Note(stringResource(R.string.settings_modules_depends, module.depends.joinToString(", ") { state.nameOf(it) }))
        }
        ToggleLine(
            title = stringResource(R.string.settings_module_enabled),
            description = stringResource(R.string.settings_module_enabled_scope),
            checked = module.enabled,
            enabled = state.saving.none { it.startsWith("module:") },
            onChange = { viewModel.toggleModule(module.id, it) },
            dot = true,
            wholeRow = false,
        )
    }
}

/** Popis modulu: Android má u svých modulů vlastní text, ostatním se odstraní značky Markdownu. */
@Composable
private fun moduleDescription(module: ModuleInfo): String =
    ModuleTexts.description(module.id)?.let { stringResource(it) } ?: ModuleTexts.clean(module.description)

/** „Všechny moduly“: moduly Androidu, pak moduly jen pro počítač. */
private fun LazyListScope.allModules(state: SettingsUiState, viewModel: SettingsViewModel) {
    val android = state.modules.filter { it.id in ModuleIds.ON_ANDROID }
    val desktop = state.modules.filter { it.id !in ModuleIds.ON_ANDROID }
    item(key = "intro") { Note(stringResource(R.string.settings_modules_intro)) }
    item(key = "android") { SectionHeader(stringResource(R.string.settings_modules_android)) }
    items(android, key = { "a-" + it.id }) { module -> ModuleToggle(module, state, viewModel) }
    if (desktop.isNotEmpty()) {
        item(key = "desktop") { SectionHeader(stringResource(R.string.settings_modules_desktop)) }
        item(key = "desktop-note") { Note(stringResource(R.string.settings_modules_desktop_desc)) }
        items(desktop, key = { "d-" + it.id }) { module -> ModuleToggle(module, state, viewModel) }
    }
}

@Composable
private fun ModuleToggle(module: ModuleInfo, state: SettingsUiState, viewModel: SettingsViewModel) {
    val depends =
        module.depends.takeIf { it.isNotEmpty() }?.let { ids ->
            stringResource(R.string.settings_modules_depends, ids.joinToString(", ") { state.nameOf(it) })
        }
    val description = listOfNotNull(moduleDescription(module).takeIf { it.isNotBlank() }, depends).joinToString("\n")
    ToggleLine(
        title = moduleName(module),
        description = description,
        checked = module.enabled,
        enabled = state.saving.none { it.startsWith("module:") },
        onChange = { viewModel.toggleModule(module.id, it) },
        dot = true,
    )
}

/** Výsledky hledání: volby s místem („Oddíl ›“), moduly a oddíly. */
@Composable
private fun SearchResults(state: SettingsUiState, device: DeviceValues, actions: SettingsActions, modifier: Modifier = Modifier) {
    val hits = remember(state.query, state.schema, state.modules) { searchSettings(state.query, state.schema, state.modules) }
    val viewModel = actions.viewModel
    LazyColumn(modifier.fillMaxWidth(), contentPadding = PaddingValues(bottom = 24.dp)) {
        item(key = "desc") { Note(stringResource(R.string.settings_search_desc, state.query.trim())) }
        if (hits.isEmpty) item(key = "none") { Note(stringResource(R.string.settings_search_none)) }
        items(hits.sections, key = { "s-$it" }) { id ->
            ClickRow(title = sectionLabel(id, state), subtitle = null, onClick = { viewModel.openSection(id) })
        }
        items(hits.modules, key = { "m-" + it.id }) { module ->
            ClickRow(title = moduleName(module), subtitle = moduleDescription(module), onClick = { viewModel.openSection(module.id) })
        }
        itemsIndexed(hits.settings, key = { _, it -> "k-" + it.key }) { _, setting ->
            val place = sectionLabel(setting.section, state)
            val tip = stringResource(R.string.settings_search_place_tip, place)
            Column {
                Box(
                    contentAlignment = Alignment.CenterStart,
                    modifier =
                        Modifier
                            .padding(horizontal = 8.dp)
                            .heightIn(min = 48.dp)
                            .clip(MaterialTheme.shapes.extraSmall)
                            .clickable(role = Role.Button, onClickLabel = tip) { viewModel.gotoSetting(setting.key) }
                            .padding(horizontal = 8.dp),
                ) {
                    Text(stringResource(R.string.settings_search_place, place), style = MaterialTheme.typography.labelLarge, color = LocalSamarPalette.current.accent)
                }
                val row = rowOf(setting, device)
                OptionRowView(
                    row = row,
                    saving = row.key in state.saving,
                    focused = false,
                    onWrite = { value -> actions.write(row.key, value) },
                    onReset = { actions.reset(row) },
                )
            }
        }
    }
}

/** Ukázková poznámka ze schématu vykreslená stejně jako režim čtení (reaguje na téma). */
@Composable
private fun PreviewBody(note: String, modifier: Modifier = Modifier) {
    val app = samarApp()
    val vault by app.vaultManager.current.collectAsStateWithLifecycle()
    val palette = LocalSamarPalette.current
    val html by produceState<String?>(null, vault, palette, note) {
        val repository = vault
        value =
            if (repository == null || note.isEmpty()) {
                null
            } else {
                try {
                    repository.readingHtml(PREVIEW_PATH, note, palette.diagramTheme(), palette.fg.toArgb()).html
                } catch (_: SamarException) {
                    null
                }
            }
    }
    Box(modifier) {
        html?.let { ReadingView(html = it, scrollToLine = null, onScrollConsumed = {}, onAction = {}, modifier = Modifier.fillMaxSize()) }
    }
}

/** Cesta ukázkové poznámky (neexistuje, odkazy z ní nikam nevedou). */
private const val PREVIEW_PATH = "Živý náhled.md"

@Composable
private fun PreviewLabel(modifier: Modifier = Modifier) {
    Text(
        text = stringResource(R.string.settings_preview).uppercase(),
        style = MaterialTheme.typography.labelMedium,
        color = LocalSamarPalette.current.muted,
        modifier = modifier.semantics { heading() },
    )
}

/** Živý náhled vedle voleb (tablet). */
@Composable
private fun LivePreview(note: String, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        PreviewLabel()
        PreviewBody(
            note,
            Modifier
                .fillMaxWidth()
                .weight(1f)
                .clip(MaterialTheme.shapes.small)
                .border(1.dp, LocalSamarPalette.current.border, MaterialTheme.shapes.small),
        )
    }
}

/** Živý náhled jako sbalitelná karta nad volbami (telefon, úzké okno). */
@Composable
private fun PreviewCard(note: String) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    var open by rememberSaveable { mutableStateOf(true) }
    val tip = stringResource(if (open) R.string.settings_preview_hide else R.string.settings_preview_show)
    val stateText = stringResource(if (open) R.string.settings_preview_hide else R.string.settings_preview_show)
    Column(
        Modifier
            .padding(horizontal = 12.dp, vertical = 8.dp)
            .clip(MaterialTheme.shapes.small)
            .border(1.dp, palette.border, MaterialTheme.shapes.small),
    ) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button, onClickLabel = tip) { open = !open }
                    .semantics { stateDescription = stateText }
                    .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            PreviewLabel(Modifier.weight(1f))
            Icon(if (open) Lucide.ChevronUp else Lucide.ChevronDown, contentDescription = null, tint = palette.muted, modifier = Modifier.size(18.dp))
        }
        AnimatedVisibility(
            visible = open,
            enter = expandVertically(motion.spec(MotionDurations.PANEL)) + fadeIn(motion.spec(MotionDurations.PANEL)),
            exit = shrinkVertically(motion.spec(MotionDurations.PANEL)) + fadeOut(motion.spec(MotionDurations.SHORT)),
        ) {
            PreviewBody(note, Modifier.fillMaxWidth().height(260.dp))
        }
    }
}

/** Odkaz na oddíl Úkoly v kalendáři (na obrazovce Synchronizace, pod připojením poznámek). */
@Composable
private fun CalDavEntry(onOpenSync: () -> Unit) {
    ClickRow(
        title = stringResource(R.string.caldav_title),
        subtitle = stringResource(R.string.caldav_entry_desc),
        onClick = onOpenSync,
    )
}

/** Odkaz na obrazovku Synchronizace se stavem posledního běhu. */
@Composable
private fun SyncEntry(onOpenSync: () -> Unit) {
    val context = LocalContext.current
    val services = remember(context) { SyncServices.get(context) }
    val syncState by services.runner.state.collectAsStateWithLifecycle()
    val running by services.runner.running.collectAsStateWithLifecycle()
    val last = syncState.last
    val subtitle =
        when {
            running -> stringResource(R.string.settings_sync_status_running)
            last == null -> stringResource(R.string.settings_sync_desc)
            last.kind == RecordKind.FAILED -> stringResource(R.string.settings_sync_status_failed_at, formatStamp(last.finishedAt))
            last.kind == RecordKind.PLAN -> stringResource(R.string.settings_sync_status_plan)
            last.kind == RecordKind.HELD_DELETES -> stringResource(R.string.settings_sync_status_held)
            last.kind == RecordKind.NOT_CONFIGURED -> stringResource(R.string.settings_sync_status_not_configured)
            else -> stringResource(R.string.settings_sync_status_done_at, formatStamp(last.finishedAt))
        }
    ClickRow(title = stringResource(R.string.settings_title_sync), subtitle = subtitle, onClick = onOpenSync)
}
