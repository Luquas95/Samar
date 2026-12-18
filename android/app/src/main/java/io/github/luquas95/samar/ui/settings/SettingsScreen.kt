package io.github.luquas95.samar.ui.settings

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
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.sync.RecordKind
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.ThemeMode
import kotlinx.coroutines.flow.map

/** Obrazovka Nastavení s ViewModelem nad otevřeným vaultem. */
@Composable
fun SettingsRoute(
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
                title = { Text(stringResource(R.string.settings_title)) },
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
                item(key = "theme") { Column { ThemeSection(theme, onTheme) } }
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
                if (state.hasVault && !state.loading && state.loadError == null) {
                    SettingSection.entries.forEach { section ->
                        item(key = "section-${section.name}") { SectionHeader(stringResource(section.title)) }
                        rowsOf(state, section).forEach { row ->
                            item(key = row.spec.key) { Column { SettingRowView(row) { value -> onWrite(row.spec, value) } } }
                        }
                    }
                }
                if (state.hasVault) {
                    item(key = "modules") {
                        Column {
                            SectionHeader(stringResource(R.string.settings_modules_title))
                            ClickRow(
                                title = stringResource(R.string.settings_modules_open),
                                subtitle =
                                    enabledModules?.let { stringResource(R.string.settings_modules_enabled_count, it.size) }
                                        ?: stringResource(R.string.settings_modules_desc),
                                onClick = onOpenModules,
                            )
                        }
                    }
                }
                item(key = "sync") {
                    Column {
                        if (ModuleIds.on(enabledModules, ModuleIds.SYNC)) {
                            SyncEntry(onOpenSync)
                        } else {
                            SectionHeader(stringResource(R.string.settings_title_sync))
                            Text(
                                text = stringResource(R.string.settings_sync_module_off),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                            )
                        }
                    }
                }
                item(key = "about") { Column { AboutSection() } }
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
    SectionHeader(stringResource(R.string.settings_section_appearance), divider = false)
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
) {
    SectionHeader(stringResource(R.string.settings_section_vault))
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
        else -> {
            val vault = state.vault
            if (vault != null) {
                InfoRow(title = vault.name, value = vault.root)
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
    ClickRow(
        title = stringResource(R.string.settings_vault_switch),
        subtitle = stringResource(R.string.settings_vault_switch_desc),
        onClick = onSwitchVault,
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
    SectionHeader(stringResource(R.string.settings_title_sync))
    ClickRow(title = stringResource(R.string.settings_sync_open), subtitle = subtitle, onClick = onOpenSync)
}
