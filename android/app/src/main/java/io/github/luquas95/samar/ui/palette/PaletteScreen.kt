package io.github.luquas95.samar.ui.palette

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.maintenance.MaintenanceScaffold
import io.github.luquas95.samar.ui.search.QueryField
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/**
 * Paleta příkazů: pole hledání (bez ohledu na diakritiku) a seznam příkazů ve skupinách.
 * [onCommand] provede vybraný příkaz, [onOpenNote] otevře denní poznámku.
 */
@Composable
internal fun PaletteScreen(
    viewModel: PaletteViewModel,
    onCommand: (PaletteCommand) -> Unit,
    onOpenNote: (path: String, templateProblem: String?, created: Boolean, cursor: Int?) -> Unit,
    onBack: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val resources = LocalResources.current
    val snackbar = remember { SnackbarHostState() }
    var text by rememberSaveable { mutableStateOf(state.query) }
    val focusRequester = remember { FocusRequester() }
    var focused by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!focused) {
            focusRequester.requestFocus()
            focused = true
        }
    }
    val currentOpen by rememberUpdatedState(onOpenNote)
    val currentResources by rememberUpdatedState(resources)
    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is PaletteEvent.OpenNote -> currentOpen(event.path, event.templateProblem, event.created, event.cursor)
                is PaletteEvent.Failed -> snackbar.showSnackbar(currentResources.getString(R.string.palette_daily_failed, event.text))
                PaletteEvent.NoVault -> snackbar.showSnackbar(currentResources.getString(R.string.palette_no_vault))
            }
        }
    }

    val shown =
        remember(state.commands, state.query, resources) {
            PaletteCommands.filter(state.commands, state.query) { resources.getString(it.label) }
        }
    val run: (PaletteCommand) -> Unit = { command ->
        if (command.target == PaletteTarget.DAILY) viewModel.openDaily() else onCommand(command)
    }

    MaintenanceScaffold(title = stringResource(R.string.palette_title), onBack = onBack, snackbar = snackbar) { padding ->
        Column(modifier = Modifier.padding(padding).fillMaxSize()) {
            QueryField(
                value = text,
                onValueChange = {
                    text = it
                    viewModel.setQuery(it)
                },
                placeholder = stringResource(R.string.palette_filter),
                onSubmit = { shown.firstOrNull()?.let(run) },
                focusRequester = focusRequester,
                imeAction = ImeAction.Go,
            )
            if (state.busy) LinearProgressIndicator(modifier = Modifier.fillMaxWidth(), color = LocalSamarPalette.current.accent)
            if (shown.isEmpty()) {
                Text(
                    stringResource(R.string.palette_empty),
                    color = LocalSamarPalette.current.muted,
                    modifier = Modifier.padding(24.dp).align(Alignment.CenterHorizontally),
                )
            } else {
                CommandList(shown, grouped = state.query.isBlank(), enabled = !state.busy, onRun = run)
            }
        }
    }
}

@Composable
private fun CommandList(commands: List<PaletteCommand>, grouped: Boolean, enabled: Boolean, onRun: (PaletteCommand) -> Unit) {
    val palette = LocalSamarPalette.current
    // Bez dotazu po skupinách; s dotazem jeden seznam podle shody.
    val sections: List<Pair<PaletteGroup?, List<PaletteCommand>>> =
        if (grouped) {
            PaletteGroup.entries.mapNotNull { group -> commands.filter { it.group == group }.takeIf { it.isNotEmpty() }?.let { group to it } }
        } else {
            listOf(null to commands)
        }
    LazyColumn(modifier = Modifier.fillMaxSize()) {
        sections.forEach { (group, items) ->
            if (group != null) {
                item(key = "group:${group.name}") {
                    Text(
                        stringResource(group.title),
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.accent,
                        modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
                    )
                }
            }
            items(items, key = { it.wire }) { command ->
                Column {
                    Text(
                        stringResource(command.label),
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (enabled) palette.fg else palette.muted,
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .clickable(enabled = enabled, role = Role.Button) { onRun(command) }
                                .heightIn(min = 48.dp)
                                .padding(horizontal = 16.dp, vertical = 14.dp),
                    )
                    HorizontalDivider(color = palette.border)
                }
            }
        }
    }
}
