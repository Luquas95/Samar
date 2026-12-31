package io.github.luquas95.samar.ui.settings

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.R
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.sync.INTERVAL_CHOICES
import io.github.luquas95.samar.sync.ManualWorkState
import io.github.luquas95.samar.sync.PlanGroup
import io.github.luquas95.samar.sync.RecordKind
import io.github.luquas95.samar.sync.SecretKind
import io.github.luquas95.samar.sync.SummaryPart
import io.github.luquas95.samar.sync.SyncConfig
import io.github.luquas95.samar.sync.SyncProblem
import io.github.luquas95.samar.sync.SyncRecord
import io.github.luquas95.samar.sync.SyncScheduler
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.sync.planGroups
import io.github.luquas95.samar.sync.summaryOf
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.SamarAlertDialog
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/** Čas běhu z [SyncRecord.finishedAt] pro zobrazení (krátký formát podle jazyka). */
internal fun formatStamp(iso: String): String =
    runCatching {
        LocalDateTime.parse(iso).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT))
    }.getOrDefault(iso)

/** Kolik cest ze skupiny plánu nebo seznamu ukázat, zbytek jako „a dalších N“. */
private const val SHOWN_PATHS = 20

/** [SyncControl] nad WorkManagerem. */
private class WorkManagerSyncControl(private val context: Context, private val services: SyncServices) : SyncControl {
    override val manualState: Flow<ManualWorkState> = SyncScheduler.manualState(context)

    override fun runNow() = SyncScheduler.runNow(context)

    override fun cancelManual() = SyncScheduler.cancelManual(context)

    override fun reschedule(config: SyncConfig, configured: Boolean) = services.module.reschedule(config, configured)
}

/** Obrazovka Synchronizace s ViewModelem. */
@Composable
fun SyncRoute(onBack: () -> Unit, calDavOn: Boolean = true) {
    val app = samarApp()
    val viewModel: SyncViewModel =
        viewModel(
            factory =
                viewModelFactory {
                    initializer {
                        val services = SyncServices.get(app)
                        SyncViewModel(
                            configStore = services.config,
                            secrets = services.secrets,
                            runner = services.runner,
                            control = WorkManagerSyncControl(app, services),
                            vaults =
                                app.vaultManager.current.map { vault ->
                                    vault?.let { SyncVault(it.root, VaultSettingsBackend(it)) }
                                },
                        )
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    SyncScreen(state = state, viewModel = viewModel, onBack = onBack, calDavOn = calDavOn)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SyncScreen(state: SyncUiState, viewModel: SyncViewModel, onBack: () -> Unit, calDavOn: Boolean) {
    val snackbar = remember { SnackbarHostState() }
    val outcome =
        when (val saved = state.saveOutcome) {
            SaveOutcome.Saved -> stringResource(R.string.settings_sync_saved)
            is SaveOutcome.SavedWithWarnings ->
                stringResource(R.string.settings_sync_saved_warnings, saved.warnings.joinToString("\n"))
            is SaveOutcome.Failed -> stringResource(R.string.settings_sync_save_failed, saved.message)
            null -> null
        }
    LaunchedEffect(outcome) {
        if (outcome != null) {
            snackbar.showSnackbar(outcome)
            viewModel.saveOutcomeShown()
        }
    }
    val list = rememberLazyListState()
    val plan = state.sync.pendingPlan.takeIf { !state.busy }
    val deletes = state.sync.pendingDeletes.takeIf { it.isNotEmpty() && !state.busy }
    // Pořadí položek seznamu: stav, případně plán a mazání, formulář, úkoly v kalendáři.
    val formIndex = 1 + (if (plan != null) 1 else 0) + (if (deletes != null) 1 else 0)
    val fields = remember { SyncField.entries.associateWith { FocusRequester() } }
    // Synchronizace se nespustila: ukázat první chybné pole a dát mu klávesnici.
    LaunchedEffect(state.refusal) {
        val field = state.refusal?.let { fieldOf(it.problem) } ?: return@LaunchedEffect
        // Mimo obrazovku formulář složený není a fokus by neměl kam přijít.
        list.scrollToItem(formIndex)
        withFrameNanos { }
        try {
            fields.getValue(field).requestFocus()
        } catch (ignored: IllegalStateException) {
            // Pole šifrování ve formuláři být nemusí; hláška u tlačítka zůstane.
        }
    }
    // Odchod s rozepsaným formulářem se nejdřív zeptá (systémové Zpět i šipka v liště).
    // Totéž hlídá rozepsané připojení kalendáře; zahození formuláře synchronizace odchází rovnou.
    val calDavLeaving = remember { CalDavLeave() }
    val leave: () -> Unit = { if (viewModel.requestLeave() && calDavLeaving.request()) onBack() }
    BackHandler(
        enabled = (state.unsavedEdits || calDavLeaving.dirty) && !state.confirmLeave && !calDavLeaving.asking,
        onBack = leave,
    )
    CalDavLeaveDialog(calDavLeaving, onBack)
    if (state.confirmLeave) {
        SamarAlertDialog(
            onDismissRequest = viewModel::stay,
            title = { Text(stringResource(R.string.settings_sync_discard_title)) },
            text = { Text(stringResource(R.string.settings_sync_discard_text)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.discardEdits()
                        onBack()
                    },
                ) { Text(stringResource(R.string.settings_sync_discard_action)) }
            },
            dismissButton = { TextButton(onClick = viewModel::stay) { Text(stringResource(R.string.settings_sync_discard_stay)) } },
        )
    }
    Scaffold(
        topBar = {
            TopAppBar(
                colors = samarTopBarColors(),
                title = { Text(stringResource(R.string.settings_title_sync)) },
                navigationIcon = { TopBarNavigation(onBack = leave) },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        CenteredContent(modifier = Modifier.fillMaxSize().padding(padding)) { content ->
            LazyColumn(modifier = content, state = list, contentPadding = PaddingValues(bottom = 24.dp)) {
                item(key = "status") { Column { StatusSection(state, viewModel) } }
                if (plan != null) {
                    item(key = "plan") { Column { PlanSection(plan, onApprove = viewModel::approvePlan) } }
                }
                if (deletes != null) {
                    item(key = "deletes") {
                        Column {
                            DeletesSection(deletes, onConfirm = viewModel::confirmDeletes, onDecline = viewModel::declineDeletes)
                        }
                    }
                }
                item(key = "form") { Column { FormSection(state, viewModel, fields) } }
                // Úkoly v kalendáři (CalDAV): samostatné připojení pod připojením poznámek.
                item(key = "caldav") { Column { CalDavSection(moduleOn = calDavOn, leaving = calDavLeaving) } }
            }
        }
    }
}

/** Stav: průběh, poslední běh, souhrn, konflikty a chyby, tlačítko „Synchronizovat teď“. */
@Composable
private fun StatusSection(state: SyncUiState, viewModel: SyncViewModel) {
    SectionHeader(stringResource(R.string.settings_sync_section_status), divider = false)
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).semantics { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        when {
            state.running -> {
                Text(stringResource(R.string.settings_sync_status_running), style = MaterialTheme.typography.bodyLarge)
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            state.manual == ManualWorkState.WAITING -> {
                Text(stringResource(R.string.settings_sync_status_waiting), style = MaterialTheme.typography.bodyLarge)
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            else -> LastRecord(state.sync.last)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(
                onClick = viewModel::syncNow,
                enabled = !state.busy && !state.saving,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text(stringResource(R.string.settings_sync_now)) }
            if (state.manual == ManualWorkState.WAITING && !state.running) {
                TextButton(onClick = viewModel::cancelWaiting, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        }
        state.refusal?.let { refusal ->
            val problem = stringResource(problemLabel(refusal.problem))
            Text(
                text =
                    when {
                        refusal.problem == SyncProblem.NO_PASSWORD -> stringResource(R.string.settings_sync_now_no_password)
                        fieldOf(refusal.problem) != null -> stringResource(R.string.settings_sync_now_refused, problem)
                        else -> problem
                    },
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.error,
            )
        }
        val interval = state.saved.intervalMinutes
        Text(
            text =
                if (interval > 0 && state.savedProblems.isEmpty()) {
                    stringResource(
                        if (state.saved.wifiOnly) R.string.settings_sync_background_on_wifi else R.string.settings_sync_background_on,
                        intervalLabel(interval),
                    )
                } else {
                    stringResource(R.string.settings_sync_background_off)
                },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@StringRes
private fun summaryLabel(part: SummaryPart): Int =
    when (part) {
        SummaryPart.UPLOADED -> R.string.settings_sync_summary_uploaded
        SummaryPart.DOWNLOADED -> R.string.settings_sync_summary_downloaded
        SummaryPart.MERGED -> R.string.settings_sync_summary_merged
        SummaryPart.DELETED -> R.string.settings_sync_summary_deleted
        SummaryPart.CONFLICTS -> R.string.settings_sync_summary_conflicts
        SummaryPart.ERRORS -> R.string.settings_sync_summary_errors
        SummaryPart.TRASH_REMOVED -> R.string.settings_sync_summary_trash
    }

@StringRes
internal fun problemLabel(problem: SyncProblem): Int =
    when (problem) {
        SyncProblem.NO_VAULT -> R.string.settings_sync_problem_no_vault
        SyncProblem.NO_URL -> R.string.settings_sync_problem_no_url
        SyncProblem.BAD_URL -> R.string.settings_sync_problem_bad_url
        SyncProblem.HTTP_NOT_ALLOWED -> R.string.settings_sync_problem_http
        SyncProblem.NO_USER -> R.string.settings_sync_problem_no_user
        SyncProblem.NO_PASSWORD -> R.string.settings_sync_problem_no_password
        SyncProblem.NO_PASSPHRASE -> R.string.settings_sync_problem_no_passphrase
        SyncProblem.SHORT_PASSPHRASE -> R.string.settings_sync_problem_short_passphrase
    }

@StringRes
private fun planLabel(group: PlanGroup): Int =
    when (group) {
        PlanGroup.UPLOAD -> R.string.settings_sync_plan_upload
        PlanGroup.DOWNLOAD -> R.string.settings_sync_plan_download
        PlanGroup.MERGE -> R.string.settings_sync_plan_merge
        PlanGroup.DELETE_REMOTE -> R.string.settings_sync_plan_delete_remote
        PlanGroup.DELETE_LOCAL -> R.string.settings_sync_plan_delete_local
        PlanGroup.OTHER -> R.string.settings_sync_plan_other
    }

@Composable
internal fun intervalLabel(minutes: Int): String =
    when {
        minutes <= 0 -> stringResource(R.string.settings_sync_interval_off)
        minutes % 60 == 0 -> stringResource(R.string.settings_sync_interval_hours, minutes / 60)
        else -> stringResource(R.string.settings_sync_interval_minutes, minutes)
    }

/** Seznam cest, nejvýš [SHOWN_PATHS], zbytek jako počet. */
@Composable
private fun PathList(paths: List<String>, color: androidx.compose.ui.graphics.Color = MaterialTheme.colorScheme.onSurfaceVariant) {
    paths.take(SHOWN_PATHS).forEach { path ->
        Text(text = path, style = MaterialTheme.typography.bodySmall, color = color)
    }
    if (paths.size > SHOWN_PATHS) {
        Text(
            text = stringResource(R.string.settings_sync_more, paths.size - SHOWN_PATHS),
            style = MaterialTheme.typography.bodySmall,
            color = color,
        )
    }
}

/** Poslední běh: čas, výsledek, počty, konflikty, chyby. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LastRecord(record: SyncRecord?) {
    val palette = LocalSamarPalette.current
    if (record == null) {
        Text(stringResource(R.string.settings_sync_status_never), style = MaterialTheme.typography.bodyLarge)
        return
    }
    val at = formatStamp(record.finishedAt)
    when (record.kind) {
        RecordKind.DONE, RecordKind.HELD_DELETES -> {
            Text(stringResource(R.string.settings_sync_status_done_at, at), style = MaterialTheme.typography.bodyLarge)
            val report = record.report
            if (report != null) {
                val parts = summaryOf(report)
                if (parts.isEmpty()) {
                    Text(
                        text = stringResource(R.string.settings_sync_summary_none),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        parts.forEach { (part, count) ->
                            Text(
                                text = stringResource(summaryLabel(part), count),
                                style = MaterialTheme.typography.bodyMedium,
                                color =
                                    when (part) {
                                        SummaryPart.CONFLICTS -> palette.warning
                                        SummaryPart.ERRORS -> palette.error
                                        else -> MaterialTheme.colorScheme.onSurface
                                    },
                            )
                        }
                    }
                }
                if (report.conflicts.isNotEmpty()) {
                    Text(
                        text = stringResource(R.string.settings_sync_conflicts_title),
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.warning,
                    )
                    Text(
                        text = stringResource(R.string.settings_sync_conflicts_desc),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    PathList(report.conflicts, palette.warning)
                }
                if (report.errors.isNotEmpty()) {
                    Text(
                        text = stringResource(R.string.settings_sync_errors_title),
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.error,
                    )
                    PathList(report.errors, palette.error)
                }
            }
        }
        RecordKind.PLAN ->
            Text(stringResource(R.string.settings_sync_status_plan), style = MaterialTheme.typography.bodyLarge)
        RecordKind.FAILED -> {
            Text(stringResource(R.string.settings_sync_status_failed_at, at), style = MaterialTheme.typography.bodyLarge, color = palette.error)
            val code = record.errorCode
            val message = record.error.orEmpty()
            Text(
                text = if (code != null) errorText(UiError(message, code)) else message,
                style = MaterialTheme.typography.bodySmall,
                color = palette.error,
            )
        }
        RecordKind.NOT_CONFIGURED -> {
            Text(stringResource(R.string.settings_sync_status_not_configured), style = MaterialTheme.typography.bodyLarge, color = palette.warning)
            record.problems.forEach { problem ->
                Text(stringResource(problemLabel(problem)), style = MaterialTheme.typography.bodySmall, color = palette.warning)
            }
        }
    }
}

/** Plán první synchronizace: co se stane, potvrzení. */
@Composable
private fun PlanSection(plan: io.github.luquas95.samar.core.SyncReport, onApprove: () -> Unit) {
    SectionHeader(stringResource(R.string.settings_sync_plan_title))
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(stringResource(R.string.settings_sync_plan_desc), style = MaterialTheme.typography.bodyMedium)
        val groups = planGroups(plan)
        if (groups.isEmpty()) {
            Text(stringResource(R.string.settings_sync_plan_empty), style = MaterialTheme.typography.bodyMedium)
        }
        groups.forEach { (group, paths) ->
            Text(
                text = stringResource(planLabel(group), paths.size),
                style = MaterialTheme.typography.titleSmall,
                color =
                    if (group == PlanGroup.DELETE_LOCAL || group == PlanGroup.DELETE_REMOTE) {
                        LocalSamarPalette.current.warning
                    } else {
                        MaterialTheme.colorScheme.onSurface
                    },
            )
            PathList(paths)
        }
        Button(onClick = onApprove, modifier = Modifier.heightIn(min = 48.dp)) {
            Text(stringResource(R.string.settings_sync_plan_approve))
        }
    }
}

/** Zadržené hromadné mazání: smazat, nebo ponechat. */
@Composable
private fun DeletesSection(paths: List<String>, onConfirm: () -> Unit, onDecline: () -> Unit) {
    SectionHeader(stringResource(R.string.settings_sync_deletes_title))
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = stringResource(R.string.settings_sync_deletes_desc, paths.size),
            style = MaterialTheme.typography.bodyMedium,
            color = LocalSamarPalette.current.warning,
        )
        PathList(paths)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = onConfirm, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.settings_sync_deletes_confirm))
            }
            Button(onClick = onDecline, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.settings_sync_deletes_keep))
            }
        }
    }
}

/** Formulář: vault, server, přihlášení, šifrování, běh na pozadí. */
@Composable
private fun FormSection(state: SyncUiState, viewModel: SyncViewModel, fields: Map<SyncField, FocusRequester>) {
    val palette = LocalSamarPalette.current
    val form = state.form
    val enabled = !state.saving

    SectionHeader(stringResource(R.string.settings_sync_section_vault))
    val root = state.vaultRoot ?: state.saved.vaultRoot
    InfoRow(
        title = stringResource(R.string.settings_sync_vault),
        value = root.ifEmpty { stringResource(R.string.settings_sync_vault_none) },
    )
    if (state.otherVault) {
        Text(
            text = stringResource(R.string.settings_sync_vault_other, state.saved.vaultRoot),
            style = MaterialTheme.typography.bodySmall,
            color = palette.warning,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
        )
    }

    SectionHeader(stringResource(R.string.settings_sync_section_server))
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        OutlinedTextField(
            value = form.url,
            onValueChange = { value -> viewModel.onForm { it.copy(url = value) } },
            label = { Text(stringResource(R.string.settings_sync_url)) },
            placeholder = { Text(stringResource(R.string.settings_sync_url_hint)) },
            supportingText = { Text(stringResource(R.string.settings_sync_url_desc)) },
            singleLine = true,
            enabled = enabled,
            isError = state.formProblems.any { it == SyncProblem.NO_URL || it == SyncProblem.BAD_URL || it == SyncProblem.HTTP_NOT_ALLOWED },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth().focusRequester(fields.getValue(SyncField.URL)),
        )
        OutlinedTextField(
            value = form.user,
            onValueChange = { value -> viewModel.onForm { it.copy(user = value) } },
            label = { Text(stringResource(R.string.settings_sync_user)) },
            placeholder = { Text(stringResource(R.string.settings_sync_user_hint)) },
            singleLine = true,
            enabled = enabled,
            isError = SyncProblem.NO_USER in state.formProblems,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth().focusRequester(fields.getValue(SyncField.USER)),
        )
        SecretField(
            value = state.passwordDraft,
            onValueChange = viewModel::onPasswordDraft,
            label = stringResource(R.string.settings_sync_password),
            stored = state.hasPassword,
            enabled = enabled,
            isError = SyncProblem.NO_PASSWORD in state.formProblems,
            onForget = { viewModel.forgetSecret(SecretKind.PASSWORD) },
            focus = fields.getValue(SyncField.PASSWORD),
        )
        Text(
            text = stringResource(R.string.settings_sync_password_desc),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    SwitchRow(
        title = stringResource(R.string.settings_sync_allow_http),
        description = stringResource(R.string.settings_sync_allow_http_desc),
        checked = form.allowHttp,
        onCheckedChange = { value -> viewModel.onForm { it.copy(allowHttp = value) } },
        enabled = enabled,
    )
    SwitchRow(
        title = stringResource(R.string.settings_sync_settings),
        description = stringResource(R.string.settings_sync_settings_desc),
        checked = form.settings,
        onCheckedChange = { value -> viewModel.onForm { it.copy(settings = value) } },
        enabled = enabled,
    )

    SectionHeader(stringResource(R.string.settings_sync_section_encryption))
    SwitchRow(
        title = stringResource(R.string.settings_sync_encrypt),
        description = stringResource(R.string.settings_sync_encrypt_desc),
        checked = form.encrypt,
        onCheckedChange = { value -> viewModel.onForm { it.copy(encrypt = value) } },
        enabled = enabled,
    )
    if (form.encrypt) {
        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
            SecretField(
                value = state.passphraseDraft,
                onValueChange = viewModel::onPassphraseDraft,
                label = stringResource(R.string.settings_sync_passphrase),
                stored = state.hasPassphrase,
                enabled = enabled,
                isError = state.formProblems.any { it == SyncProblem.NO_PASSPHRASE || it == SyncProblem.SHORT_PASSPHRASE },
                onForget = { viewModel.forgetSecret(SecretKind.PASSPHRASE) },
                focus = fields.getValue(SyncField.PASSPHRASE),
            )
        }
    }

    SectionHeader(stringResource(R.string.settings_sync_section_background))
    var intervalOpen by rememberSaveable { mutableStateOf(false) }
    ClickRow(
        title = stringResource(R.string.settings_sync_interval),
        subtitle = intervalLabel(form.intervalMinutes),
        onClick = { intervalOpen = true },
        enabled = enabled,
    )
    if (intervalOpen) {
        ChoiceDialog(
            title = stringResource(R.string.settings_sync_interval),
            options = INTERVAL_CHOICES.map { it.toString() to intervalLabel(it) },
            selected = form.intervalMinutes.toString(),
            onSelect = { wire ->
                intervalOpen = false
                val minutes = wire.toIntOrNull() ?: 0
                viewModel.onForm { it.copy(intervalMinutes = minutes) }
            },
            onDismiss = { intervalOpen = false },
        )
    }
    SwitchRow(
        title = stringResource(R.string.settings_sync_wifi_only),
        description = stringResource(R.string.settings_sync_wifi_only_desc),
        checked = form.wifiOnly,
        onCheckedChange = { value -> viewModel.onForm { it.copy(wifiOnly = value) } },
        enabled = enabled && form.intervalMinutes > 0,
    )

    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (state.formProblems.isNotEmpty()) {
            Column(modifier = Modifier.semantics { liveRegion = LiveRegionMode.Assertive }) {
                state.formProblems.forEach { problem ->
                    Text(
                        text = stringResource(problemLabel(problem)),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
        }
        Button(
            onClick = { viewModel.save() },
            enabled = enabled && state.dirty,
            modifier = Modifier.heightIn(min = 48.dp),
        ) { Text(stringResource(R.string.action_save)) }
    }
}

/**
 * Pole hesla: text skrytý tečkami (jde ukázat), uložené heslo se nikdy nenačítá zpět do pole,
 * jen se ukáže, že je uložené, a jde ho odebrat ([onForget]; `null` = bez tlačítka).
 */
@Composable
internal fun SecretField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    stored: Boolean,
    enabled: Boolean,
    isError: Boolean,
    onForget: (() -> Unit)?,
    focus: FocusRequester,
) {
    var visible by remember { mutableStateOf(false) }
    Column(modifier = Modifier.fillMaxWidth()) {
        OutlinedTextField(
            value = value,
            onValueChange = onValueChange,
            label = { Text(label) },
            placeholder = {
                Text(stringResource(if (stored) R.string.settings_sync_secret_stored else R.string.settings_sync_secret_empty))
            },
            singleLine = true,
            enabled = enabled,
            isError = isError,
            visualTransformation = if (visible) VisualTransformation.None else PasswordVisualTransformation(),
            keyboardOptions =
                KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done, autoCorrectEnabled = false),
            trailingIcon = {
                TextButton(onClick = { visible = !visible }) {
                    Text(stringResource(if (visible) R.string.settings_sync_secret_hide else R.string.settings_sync_secret_show))
                }
            },
            modifier = Modifier.fillMaxWidth().focusRequester(focus),
        )
        if (stored && onForget != null) {
            TextButton(onClick = onForget, enabled = enabled, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.settings_sync_secret_forget))
            }
        }
    }
}
