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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import kotlinx.coroutines.flow.map

/** Obrazovka Moduly ([io.github.luquas95.samar.ui.navigation.Route.Modules]). */
@Composable
fun ModulesRoute(onBack: () -> Unit) {
    val app = samarApp()
    val viewModel: ModulesViewModel =
        viewModel(
            factory =
                viewModelFactory {
                    initializer {
                        ModulesViewModel(
                            app.vaultManager.current.map { vault -> vault?.let { VaultModulesBackend(it, app.vaultManager) } },
                        )
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    ModulesScreen(state, viewModel, onBack)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ModulesScreen(state: ModulesUiState, viewModel: ModulesViewModel, onBack: () -> Unit) {
    val snackbar = remember { SnackbarHostState() }
    val error = state.error?.let { errorText(it) }
    LaunchedEffect(error) {
        if (error != null) {
            snackbar.showSnackbar(error)
            viewModel.errorShown()
        }
    }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.settings_modules_title)) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.action_back))
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        // Stav posunu mimo `when`: přežije i krátké znovunačtení seznamu po přepnutí modulu.
        val listState = rememberLazyListState()
        CenteredContent(modifier = Modifier.fillMaxSize().padding(padding)) { content ->
            when {
                state.loading ->
                    Row(
                        modifier = content.heightIn(min = RowMinHeight).padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp)
                        Text(stringResource(R.string.settings_loading))
                    }
                !state.hasVault ->
                    Text(
                        text = stringResource(R.string.settings_vault_none),
                        modifier = content.padding(16.dp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                state.loadError != null ->
                    Column(modifier = content.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(text = errorText(state.loadError), color = MaterialTheme.colorScheme.error)
                        OutlinedButton(onClick = viewModel::reload) { Text(stringResource(R.string.action_retry)) }
                    }
                else ->
                    LazyColumn(modifier = content, state = listState, contentPadding = PaddingValues(bottom = 24.dp)) {
                        item(key = "intro") {
                            Text(
                                text = stringResource(R.string.settings_modules_intro),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                            )
                        }
                        if (state.warnings.isNotEmpty()) {
                            items(state.warnings, key = { "warning-$it" }) { warning ->
                                Text(
                                    text = warning,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = LocalSamarPalette.current.warning,
                                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                                )
                            }
                        }
                        item(key = "android") { SectionHeader(stringResource(R.string.settings_modules_android)) }
                        items(state.android, key = { it.id }) { module -> ModuleRow(module, state, viewModel) }
                        if (state.desktopOnly.isNotEmpty()) {
                            item(key = "desktop") { SectionHeader(stringResource(R.string.settings_modules_desktop)) }
                            item(key = "desktop-note") {
                                Text(
                                    text = stringResource(R.string.settings_modules_desktop_desc),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                                )
                            }
                            items(state.desktopOnly, key = { it.id }) { module -> ModuleRow(module, state, viewModel) }
                        }
                    }
            }
        }
    }

    state.confirm?.let { confirm ->
        AlertDialog(
            onDismissRequest = viewModel::dismissConfirm,
            title = { Text(stringResource(R.string.settings_modules_confirm_title, confirm.name)) },
            text = { Text(stringResource(R.string.settings_modules_confirm_text, confirm.dependents.joinToString(", "))) },
            confirmButton = { TextButton(onClick = viewModel::confirmOff) { Text(stringResource(R.string.settings_modules_confirm_action)) } },
            dismissButton = { TextButton(onClick = viewModel::dismissConfirm) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

@Composable
private fun ModuleRow(module: ModuleInfo, state: ModulesUiState, viewModel: ModulesViewModel) {
    val depends =
        if (module.depends.isEmpty()) {
            null
        } else {
            stringResource(R.string.settings_modules_depends, module.depends.joinToString(", ") { state.nameOf(it) })
        }
    val description = listOfNotNull(module.description.takeIf { it.isNotBlank() }, depends).joinToString("\n").ifEmpty { null }
    SwitchRow(
        title = module.name,
        description = description,
        checked = module.enabled,
        onCheckedChange = { viewModel.toggle(module.id, it) },
        modifier = Modifier.fillMaxWidth(),
        enabled = state.saving == null,
    )
}
