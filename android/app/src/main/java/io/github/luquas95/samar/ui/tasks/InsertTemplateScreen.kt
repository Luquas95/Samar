@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.tasks

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Create
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.luquas95.samar.R
import io.github.luquas95.samar.samarApp

/**
 * Obrazovka Vložit šablonu do poznámky [notePath]: výběr šablony, otázky šablony a vyplnění.
 * Vyplněný text dostane [onDeliver] (navigace ho vrátí editoru přes `savedStateHandle`).
 */
@Composable
fun InsertTemplateScreen(
    notePath: String,
    onBack: () -> Unit,
    onDeliver: (text: String, cursor: Int?) -> Unit,
    onOpenSettings: () -> Unit = {},
) {
    val app = samarApp()
    val viewModel: InsertTemplateViewModel = viewModel(factory = InsertTemplateViewModel.factory(app, notePath))
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val deliver by rememberUpdatedState(onDeliver)

    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is InsertTemplateEvent.Deliver -> deliver(event.text, event.cursor)
            }
        }
    }

    // Návrat z Nastavení (složka šablon): prázdný seznam se načte znovu.
    LifecycleResumeEffect(viewModel) {
        if (viewModel.uiState.value.templates?.isEmpty() == true) viewModel.reload()
        onPauseOrDispose { }
    }

    Scaffold(
        topBar = {
            TasksTopBar(
                title = stringResource(R.string.tasks_title_template),
                subtitle = notePath,
                onBack = onBack,
            )
        },
    ) { padding ->
        Box(modifier = Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.TopCenter) {
            Column(modifier = Modifier.fillMaxSize().widthIn(max = 720.dp)) {
                if (state.loading || state.busy) {
                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                }
                TemplateList(state, viewModel, onOpenSettings)
            }
        }
    }

    state.form?.let { form ->
        TemplateQuestionsDialog(
            form = form,
            title = stringResource(R.string.tasks_template_questions_title, form.template),
            confirmLabel = stringResource(R.string.tasks_template_insert),
            onAnswer = viewModel::answer,
            onConfirm = viewModel::confirmForm,
            onDismiss = viewModel::cancelForm,
        )
    }
    state.warnings?.let { warnings ->
        TemplateWarningsDialog(
            warnings = warnings,
            confirmLabel = stringResource(R.string.tasks_template_insert_anyway),
            onConfirm = { viewModel.resolveWarnings(insert = true) },
            onDismiss = { viewModel.resolveWarnings(insert = false) },
        )
    }
    state.failure?.let { failure ->
        FailureDialog(message = failure, onDismiss = viewModel::dismissFailure)
    }
}

@Composable
private fun TemplateList(state: InsertTemplateUiState, viewModel: InsertTemplateViewModel, onOpenSettings: () -> Unit) {
    if (!state.hasVault) {
        CenteredText(stringResource(R.string.tasks_no_vault))
        return
    }
    val error = state.error
    if (error != null) {
        MessageCard(error, modifier = Modifier.padding(16.dp), onRetry = viewModel::reload)
        return
    }
    val templates = state.templates
    if (templates == null) {
        if (state.loading) CenteredProgress()
        return
    }
    if (templates.isEmpty()) {
        // Prázdný stav s cestou v aplikaci místo klíče konfigurace (SAB-1) a tlačítkem do Nastavení.
        Column(
            modifier = Modifier.fillMaxSize().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        ) {
            Text(
                stringResource(R.string.tasks_template_empty),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
            OutlinedButton(onClick = onOpenSettings, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.tasks_template_open_settings))
            }
        }
        return
    }
    // Hledání má smysl až u delšího seznamu; u krátkého by jen zabíralo místo.
    if (templates.size > FILTER_THRESHOLD || state.filter.isNotEmpty()) {
        OutlinedTextField(
            value = state.filter,
            onValueChange = viewModel::setFilter,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            singleLine = true,
            label = { Text(stringResource(R.string.tasks_template_filter)) },
            leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
            trailingIcon = {
                if (state.filter.isNotEmpty()) {
                    IconButton(onClick = { viewModel.setFilter("") }) {
                        Icon(Icons.Filled.Clear, contentDescription = stringResource(R.string.tasks_search_clear))
                    }
                }
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        )
    }
    val visible = state.visibleTemplates
    if (visible.isEmpty()) {
        CenteredText(stringResource(R.string.tasks_template_no_match))
        return
    }
    val chooseLabel = stringResource(R.string.tasks_template_choose)
    LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
        items(visible, key = { it }) { name ->
            ListItem(
                headlineContent = { Text(name) },
                leadingContent = { Icon(Icons.Filled.Create, contentDescription = null) },
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .clickable(
                            enabled = !state.busy,
                            onClickLabel = chooseLabel,
                            role = Role.Button,
                            onClick = { viewModel.choose(name) },
                        ),
            )
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        }
    }
}

private const val FILTER_THRESHOLD = 7
