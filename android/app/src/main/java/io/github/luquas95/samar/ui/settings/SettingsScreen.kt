package io.github.luquas95.samar.ui.settings

import android.os.Environment
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.sync.RecordKind
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.ThemeMode
import io.github.luquas95.samar.ui.vault.VaultPaths
import kotlinx.coroutines.flow.map

/**
 * Podstránka Nastavení (NAS-1): kořen Nastavení je rozcestník oddílů, každý oddíl má vlastní
 * obrazovku ([io.github.luquas95.samar.ui.navigation.Route.SettingsPage]). [wire] je parametr cíle,
 * [section] oddíl schématu voleb, [module] modul, bez kterého oddíl nedává smysl.
 */
enum class SettingsPage(
    val wire: String,
    @param:StringRes val title: Int,
    @param:StringRes val summary: Int,
    val section: SettingSection? = null,
    val module: String? = null,
) {
    APPEARANCE("appearance", R.string.settings_section_appearance, R.string.settings_page_appearance_desc),
    VAULT("vault", R.string.settings_section_vault, R.string.settings_page_vault_desc),
    EDITOR("editor", R.string.settings_section_editor, R.string.settings_page_editor_desc, SettingSection.EDITOR),
    FILES("files", R.string.settings_section_files, R.string.settings_page_files_desc, SettingSection.FILES),
    TASKS("tasks", R.string.settings_section_tasks, R.string.settings_page_tasks_desc, SettingSection.TASKS, ModuleIds.TASKS),
    PERIODIC(
        "periodic", R.string.settings_section_periodic, R.string.settings_page_periodic_desc, SettingSection.PERIODIC,
        ModuleIds.DAILY_NOTES,
    ),
    TEMPLATES(
        "templates", R.string.settings_section_templates, R.string.settings_page_templates_desc, SettingSection.TEMPLATES,
        ModuleIds.TEMPLATES,
    ),
    ABOUT("about", R.string.settings_section_about, R.string.settings_page_about_desc),
    ;

    /** Oddíl s volbami vaultu (bez otevřeného vaultu ho rozcestník nenabízí). */
    val needsVault: Boolean get() = section != null

    companion object {
        fun fromWire(wire: String?): SettingsPage? = entries.firstOrNull { it.wire == wire }

        /** Podstránky rozcestníku: bez vaultu jen ty, které ho nepotřebují; vypnutý modul oddíl skryje. */
        fun visible(hasVault: Boolean, modules: Set<String>?): List<SettingsPage> =
            entries.filter { page ->
                (hasVault || !page.needsVault) && (page.module == null || ModuleIds.on(modules, page.module))
            }
    }
}

/** Obrazovka Nastavení s ViewModelem nad otevřeným vaultem; [page] `null` = rozcestník. */
@Composable
fun SettingsRoute(
    page: SettingsPage? = null,
    onOpenPage: (SettingsPage) -> Unit = {},
    onBack: () -> Unit,
    onOpenSync: () -> Unit,
    onOpenModules: () -> Unit,
    onSwitchVault: () -> Unit,
) {
    val app = samarApp()
    val viewModel: SettingsViewModel =
        viewModel(
            factory =
                viewModelFactory {
                    initializer {
                        SettingsViewModel(app.vaultManager.current.map { vault -> vault?.let(::VaultSettingsBackend) })
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    val theme by app.themeStore.mode.collectAsStateWithLifecycle()
    val modules by app.vaultManager.modules.collectAsStateWithLifecycle()
    SettingsScreen(
        page = page,
        onOpenPage = onOpenPage,
        state = state,
        theme = theme,
        onTheme = app.themeStore::set,
        onWrite = viewModel::write,
        onRetry = viewModel::reload,
        onRebuildIndex = viewModel::rebuildIndex,
        onRebuildShown = viewModel::rebuildShown,
        onWriteErrorShown = viewModel::writeErrorShown,
        onBack = onBack,
        onOpenSync = onOpenSync,
        onSwitchVault = onSwitchVault,
        onOpenModules = onOpenModules,
        enabledModules = modules,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    page: SettingsPage? = null,
    onOpenPage: (SettingsPage) -> Unit = {},
    state: SettingsUiState,
    theme: ThemeMode,
    onTheme: (ThemeMode) -> Unit,
    onWrite: (SettingSpec, kotlinx.serialization.json.JsonElement?) -> Unit,
    onRetry: () -> Unit,
    onRebuildIndex: () -> Unit,
    onRebuildShown: () -> Unit,
    onWriteErrorShown: () -> Unit,
    onBack: () -> Unit,
    onOpenSync: () -> Unit,
    onSwitchVault: () -> Unit,
    onOpenModules: () -> Unit = {},
    /** Zapnuté moduly vaultu ([io.github.luquas95.samar.core.VaultManager.modules]), `null` = nenačteno. */
    enabledModules: Set<String>? = null,
) {
    val snackbar = remember { SnackbarHostState() }
    val writeError = state.writeError?.let { errorText(it) }
    LaunchedEffect(writeError) {
        if (writeError != null) {
            snackbar.showSnackbar(writeError)
            onWriteErrorShown()
        }
    }
    val rebuildMessage =
        when (val rebuild = state.rebuild) {
            is RebuildState.Done -> {
                val report = rebuild.report
                stringResource(
                    R.string.settings_index_rebuilt,
                    report.added + report.updated + report.unchanged,
                )
            }
            is RebuildState.Failed -> errorText(rebuild.error)
            else -> null
        }
    LaunchedEffect(rebuildMessage) {
        if (rebuildMessage != null) {
            snackbar.showSnackbar(rebuildMessage)
            onRebuildShown()
        }
    }
    var confirmSwitch by rememberSaveable { mutableStateOf(false) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(page?.title ?: R.string.settings_title)) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.action_back))
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        CenteredContent(modifier = Modifier.fillMaxSize().padding(padding)) { content ->
            LazyColumn(modifier = content, contentPadding = PaddingValues(bottom = 24.dp)) {
                when (page) {
                    null -> {
                        // Rozcestník (NAS-1): oddíly, Moduly a Synchronizace jako samostatné obrazovky.
                        val pages = SettingsPage.visible(state.hasVault, enabledModules)
                        pages.filter { it != SettingsPage.ABOUT }.forEach { entry ->
                            item(key = "page-${entry.wire}") {
                                ClickRow(title = stringResource(entry.title), subtitle = stringResource(entry.summary), onClick = { onOpenPage(entry) })
                            }
                        }
                        if (state.hasVault) {
                            item(key = "modules") {
                                ClickRow(
                                    title = stringResource(R.string.settings_modules_title),
                                    subtitle =
                                        enabledModules?.let { enabled ->
                                            val on = ModuleIds.ON_ANDROID.count { it in enabled }
                                            stringResource(R.string.settings_modules_enabled_count, on, ModuleIds.ON_ANDROID.size)
                                        } ?: stringResource(R.string.settings_modules_desc),
                                    onClick = onOpenModules,
                                )
                            }
                        }
                        item(key = "sync") {
                            if (ModuleIds.on(enabledModules, ModuleIds.SYNC)) {
                                SyncEntry(onOpenSync)
                            } else {
                                ClickRow(
                                    title = stringResource(R.string.settings_title_sync),
                                    subtitle = stringResource(R.string.settings_sync_module_off),
                                    onClick = onOpenModules,
                                )
                            }
                        }
                        item(key = "page-about") {
                            ClickRow(
                                title = stringResource(SettingsPage.ABOUT.title),
                                subtitle = stringResource(SettingsPage.ABOUT.summary),
                                onClick = { onOpenPage(SettingsPage.ABOUT) },
                            )
                        }
                    }
                    SettingsPage.APPEARANCE -> item(key = "theme") { Column { ThemeSection(theme, onTheme) } }
                    SettingsPage.VAULT ->
                        item(key = "vault") {
                            Column {
                                VaultSection(
                                    state = state,
                                    onRetry = onRetry,
                                    onRebuildIndex = onRebuildIndex,
                                    onSwitchVault = { confirmSwitch = true },
                                )
                            }
                        }
                    SettingsPage.ABOUT -> item(key = "about") { Column { AboutSection(header = false) } }
                    else -> {
                        val section = page.section ?: return@LazyColumn
                        when {
                            state.loading || !state.hasVault || state.loadError != null ->
                                item(key = "status") {
                                    Column { VaultSection(state, onRetry, onRebuildIndex, onSwitchVault = { confirmSwitch = true }, statusOnly = true) }
                                }
                            else -> {
                                val sectionScope = sectionScope(section)
                                if (sectionScope != null) {
                                    item(key = "scope") { ScopeNote(sectionScope) }
                                }
                                rowsOf(state, section).forEach { row ->
                                    item(key = row.spec.key) {
                                        Column {
                                            SettingRowView(row, showScope = sectionScope == null) { value -> onWrite(row.spec, value) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if (confirmSwitch) {
        AlertDialog(
            onDismissRequest = { confirmSwitch = false },
            title = { Text(stringResource(R.string.settings_vault_switch)) },
            text = { Text(stringResource(R.string.settings_vault_switch_confirm)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmSwitch = false
                        onSwitchVault()
                    },
                ) { Text(stringResource(R.string.settings_vault_switch_action)) }
            },
            dismissButton = {
                TextButton(onClick = { confirmSwitch = false }) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
}

/** Téma: AMOLED, světlé nebo podle systému (ukládá `ThemeModeStore`, ne `config.toml`). */
@Composable
private fun ThemeSection(theme: ThemeMode, onTheme: (ThemeMode) -> Unit) {
    Column(modifier = Modifier.selectableGroup()) {
        listOf(
            ThemeMode.SYSTEM to R.string.settings_theme_system,
            ThemeMode.DARK to R.string.settings_theme_dark,
            ThemeMode.LIGHT to R.string.settings_theme_light,
        ).forEach { (mode, label) ->
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = RowMinHeight)
                        .selectable(selected = theme == mode, role = Role.RadioButton) { onTheme(mode) }
                        .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                RadioButton(selected = theme == mode, onClick = null)
                Text(text = stringResource(label), style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
}

/** Vault: název, cesta, varování nastavení, znovusestavení indexu, přepnutí. */
@Composable
private fun VaultSection(
    state: SettingsUiState,
    onRetry: () -> Unit,
    onRebuildIndex: () -> Unit,
    onSwitchVault: () -> Unit,
    /** Jen stav načtení (podstránka s volbami vaultu, který se ještě načítá nebo chybí). */
    statusOnly: Boolean = false,
) {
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
        !state.hasVault ->
            Text(
                text = stringResource(R.string.settings_vault_none),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            )
        state.loadError != null ->
            Column(
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(text = errorText(state.loadError), color = MaterialTheme.colorScheme.error)
                OutlinedButton(onClick = onRetry) { Text(stringResource(R.string.action_retry)) }
            }
        statusOnly -> Unit
        else -> {
            val vault = state.vault
            if (vault != null) {
                // Cesta bez předpony sdíleného úložiště, např. „Documents/Poznámky“ (NAS-5).
                val storageRoot = remember { Environment.getExternalStorageDirectory().absolutePath }
                InfoRow(title = vault.name, value = VaultPaths.storageDisplayPath(vault.root, storageRoot))
            }
            if (state.warnings.isNotEmpty()) {
                Column(
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(Icons.Filled.Warning, contentDescription = null, tint = LocalSamarPalette.current.warning)
                        Text(
                            text = stringResource(R.string.settings_warnings),
                            style = MaterialTheme.typography.titleSmall,
                            color = LocalSamarPalette.current.warning,
                        )
                    }
                    state.warnings.forEach { warning ->
                        Text(text = warning, style = MaterialTheme.typography.bodySmall, color = LocalSamarPalette.current.warning)
                    }
                }
            }
            val running = state.rebuild == RebuildState.Running
            ClickRow(
                title = stringResource(R.string.settings_index_rebuild),
                subtitle =
                    stringResource(
                        if (running) R.string.settings_index_rebuilding else R.string.settings_index_rebuild_desc,
                    ),
                onClick = onRebuildIndex,
                enabled = !running,
                trailing =
                    if (running) {
                        { CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp) }
                    } else {
                        null
                    },
            )
        }
    }
    if (statusOnly) return
    ClickRow(
        title = stringResource(R.string.settings_vault_switch),
        subtitle = stringResource(R.string.settings_vault_switch_desc),
        onClick = onSwitchVault,
    )
}

/** Kam se ukládají všechny volby oddílu, jednou v záhlaví místo pod každou volbou (NAS-2). */
@Composable
private fun ScopeNote(scope: ConfigScope) {
    Text(
        text = stringResource(if (scope == ConfigScope.GLOBAL) R.string.settings_scope_device_all else R.string.settings_scope_vault_all),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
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
