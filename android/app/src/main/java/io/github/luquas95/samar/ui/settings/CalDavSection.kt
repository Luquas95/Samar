package io.github.luquas95.samar.ui.settings

import androidx.annotation.StringRes
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.CalDavCheck
import io.github.luquas95.samar.core.CalDavCollection
import io.github.luquas95.samar.core.CalDavEarlier
import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavLogin
import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.sync.CalDavProblem
import io.github.luquas95.samar.sync.CalDavRecord
import io.github.luquas95.samar.sync.CalDavServices
import io.github.luquas95.samar.sync.CalDavStatus
import io.github.luquas95.samar.sync.INTERVAL_CHOICES
import io.github.luquas95.samar.sync.Strings
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.sync.deleteConfirmLabel
import io.github.luquas95.samar.sync.deleteLines
import io.github.luquas95.samar.sync.deleteTitle
import io.github.luquas95.samar.sync.planLines
import io.github.luquas95.samar.sync.statusOf
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.SamarAlertDialog
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/** [CalDavControl] nad službami procesu a jádrem. */
private class ServicesCalDavControl(private val services: CalDavServices) : CalDavControl {
    override val running: Flow<String?> = services.runner.running

    override val last: Flow<Map<String, CalDavRecord>> = services.runner.last

    override suspend fun run(root: String, approveFirst: Boolean, confirmedDeletes: List<String>): CalDavRecord? =
        services.runManual(root, approveFirst, confirmedDeletes)

    override suspend fun check(login: CalDavLogin): CalDavCheck = CoreTools.caldavCheck(login)

    override suspend fun discover(login: CalDavLogin): List<CalDavCollection> = CoreTools.caldavDiscover(login)

    override suspend fun earlier(root: String): CalDavEarlier? = CoreTools.caldavEarlier(root)

    override fun reschedule(root: String) = services.reschedule(root)

    override fun disconnect(root: String) = services.disconnect(root)
}

/**
 * Obrazovka jen s oddílem Úkoly v kalendáři: pro vault, který má modul Synchronizace vypnutý
 * a modul Úkoly v kalendáři zapnutý.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun CalDavOnlyScreen(onBack: () -> Unit) {
    val leaving = remember { CalDavLeave() }
    val leave: () -> Unit = { if (leaving.request()) onBack() }
    BackHandler(enabled = leaving.dirty && !leaving.asking, onBack = leave)
    CalDavLeaveDialog(leaving, onBack)
    Scaffold(
        topBar = {
            TopAppBar(
                colors = samarTopBarColors(),
                title = { Text(stringResource(R.string.caldav_title)) },
                navigationIcon = { TopBarNavigation(onBack = leave) },
            )
        },
    ) { padding ->
        CenteredContent(modifier = Modifier.fillMaxSize().padding(padding)) { content ->
            Column(modifier = content.verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
                CalDavSection(moduleOn = true, header = false, leaving = leaving)
            }
        }
    }
}

/** Hlídá odchod z obrazovky s rozepsaným připojením kalendáře. */
internal class CalDavLeave {
    /** Liší se formulář kalendáře od uloženého připojení? */
    var dirty by mutableStateOf(false)

    /** Je otevřený dotaz „Zahodit neuložené změny?“. */
    var asking by mutableStateOf(false)

    /** `true` = odejít hned; s rozepsaným formulářem se nejdřív zeptá a vrátí `false`. */
    fun request(): Boolean {
        if (!dirty) return true
        asking = true
        return false
    }
}

/** Dotaz před odchodem s rozepsaným připojením kalendáře; výchozí odpověď je zůstat. */
@Composable
internal fun CalDavLeaveDialog(leaving: CalDavLeave, onBack: () -> Unit) {
    if (!leaving.asking) return
    SamarAlertDialog(
        onDismissRequest = { leaving.asking = false },
        title = { Text(stringResource(R.string.settings_sync_discard_title)) },
        text = { Text(stringResource(R.string.caldav_discard_text)) },
        confirmButton = {
            TextButton(
                onClick = {
                    leaving.asking = false
                    leaving.dirty = false
                    onBack()
                },
            ) { Text(stringResource(R.string.settings_sync_discard_action)) }
        },
        dismissButton = {
            TextButton(onClick = { leaving.asking = false }) { Text(stringResource(R.string.settings_sync_discard_stay)) }
        },
    )
}

/**
 * Oddíl „Úkoly v kalendáři“ na obrazovce Synchronizace, pod připojením poznámek: stav, ruční běh,
 * připojení kalendáře otevřeného vaultu a dotazy běhu. S vypnutým modulem [moduleOn] ukáže jen
 * totéž co obrazovka vypnutého modulu.
 */
@Composable
internal fun CalDavSection(moduleOn: Boolean, header: Boolean = true, leaving: CalDavLeave? = null) {
    if (header) SectionHeader(stringResource(R.string.caldav_title))
    if (!moduleOn) {
        ModuleOffNote(moduleName = stringResource(R.string.caldav_title))
        return
    }
    val app = samarApp()
    val viewModel: CalDavViewModel =
        viewModel(
            key = "caldav",
            factory =
                viewModelFactory {
                    initializer {
                        val services = SyncServices.get(app).caldav
                        CalDavViewModel(
                            configStore = services.config,
                            secrets = services.secrets,
                            control = ServicesCalDavControl(services),
                            vaults = app.vaultManager.current.map { it?.root },
                        )
                    }
                },
        )
    val state by viewModel.state.collectAsStateWithLifecycle()
    SideEffect { leaving?.dirty = state.dirty }
    val resources = LocalResources.current
    val strings = remember(resources) { Strings { id, args -> resources.getString(id, *args) } }

    Text(
        text = stringResource(R.string.caldav_desc),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 8.dp),
    )
    if (state.vaultRoot == null) {
        Text(
            text = stringResource(R.string.caldav_no_vault),
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        )
        return
    }
    val status = statusOf(strings, connected = state.connected, running = state.running, last = state.last, earlier = state.earlier)
    CalDavStatusBlock(state, status, viewModel)
    CalDavFormBlock(state, viewModel)

    state.plan?.let { plan -> PlanDialog(strings, plan, onApprove = viewModel::approvePlan, onDismiss = viewModel::dismissPlan) }
    state.deletes?.let { held ->
        DeletesDialog(strings, held, onConfirm = viewModel::confirmDeletes, onLater = viewModel::dismissDeletes)
    }
    state.calendars?.let { found ->
        CalendarsDialog(found, selected = state.form.url, onPick = viewModel::pickCalendar, onDismiss = viewModel::dismissCalendars)
    }
    if (state.confirmDisconnect) {
        SamarAlertDialog(
            onDismissRequest = viewModel::dismissDisconnect,
            title = { Text(stringResource(R.string.caldav_disconnect_title)) },
            text = { Text(stringResource(R.string.caldav_disconnect_text)) },
            confirmButton = { TextButton(onClick = viewModel::disconnect) { Text(stringResource(R.string.caldav_disconnect)) } },
            dismissButton = { TextButton(onClick = viewModel::dismissDisconnect) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** Stav posledního běhu, čekající dotaz, konflikty, chyby a tlačítko ručního běhu. */
@Composable
private fun CalDavStatusBlock(state: CalDavUiState, status: CalDavStatus, viewModel: CalDavViewModel) {
    val palette = LocalSamarPalette.current
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).semantics { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = status.headline,
            style = MaterialTheme.typography.bodyLarge,
            color = if (status.bad) palette.error else MaterialTheme.colorScheme.onSurface,
        )
        if (state.running) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        status.asks?.let { asks ->
            // Čekající dotaz se otevře jen klepnutím, sám z běhu na pozadí nikdy.
            OutlinedButton(onClick = viewModel::openQuestion, enabled = !state.locked, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(asks)
            }
        }
        status.summary.forEach { line ->
            Text(text = line, style = MaterialTheme.typography.bodyMedium)
        }
        status.conflicts?.let { count ->
            Text(text = count, style = MaterialTheme.typography.titleSmall, color = palette.warning)
        }
        status.conflictLines.forEach { line ->
            Text(text = line, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        status.errors.forEach { line ->
            Text(text = line, style = MaterialTheme.typography.bodySmall, color = palette.error)
        }
        state.last?.problems?.forEach { problem ->
            Text(text = stringResource(calDavProblemLabel(problem)), style = MaterialTheme.typography.bodySmall, color = palette.warning)
        }
        Button(
            onClick = viewModel::syncNow,
            enabled = !state.locked,
            modifier = Modifier.heightIn(min = 48.dp),
        ) { Text(stringResource(R.string.caldav_sync_now)) }
        val saved = state.saved
        Text(
            text =
                when {
                    saved == null || saved.intervalMinutes <= 0 -> stringResource(R.string.caldav_background_off)
                    !saved.firstApproved -> stringResource(R.string.caldav_background_unapproved)
                    else -> stringResource(R.string.caldav_background_on, intervalLabel(saved.intervalMinutes))
                },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@StringRes
internal fun calDavProblemLabel(problem: CalDavProblem): Int =
    when (problem) {
        CalDavProblem.NO_VAULT -> R.string.caldav_problem_no_vault
        CalDavProblem.NO_URL -> R.string.caldav_problem_no_url
        CalDavProblem.BAD_URL -> R.string.caldav_problem_bad_url
        CalDavProblem.HTTP_NOT_ALLOWED -> R.string.caldav_problem_http
        CalDavProblem.NO_USER -> R.string.caldav_problem_no_user
        CalDavProblem.NO_PASSWORD -> R.string.caldav_problem_no_password
        CalDavProblem.PASSWORD_AGAIN -> R.string.caldav_problem_password_again
    }

/** Formulář připojení: adresa, uživatel, heslo, http, interval a tlačítka. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CalDavFormBlock(state: CalDavUiState, viewModel: CalDavViewModel) {
    val palette = LocalSamarPalette.current
    val form = state.form
    val enabled = !state.locked
    val problems = state.formProblems
    val passwordFocus = remember { FocusRequester() }
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        OutlinedTextField(
            value = form.url,
            onValueChange = { value -> viewModel.onForm { it.copy(url = value) } },
            label = { Text(stringResource(R.string.caldav_url)) },
            placeholder = { Text(stringResource(R.string.caldav_url_hint)) },
            supportingText = { Text(stringResource(R.string.caldav_url_desc)) },
            singleLine = true,
            enabled = enabled,
            isError = problems.any { it == CalDavProblem.NO_URL || it == CalDavProblem.BAD_URL || it == CalDavProblem.HTTP_NOT_ALLOWED },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = form.user,
            onValueChange = { value -> viewModel.onForm { it.copy(user = value) } },
            label = { Text(stringResource(R.string.settings_sync_user)) },
            placeholder = { Text(stringResource(R.string.settings_sync_user_hint)) },
            singleLine = true,
            enabled = enabled,
            isError = CalDavProblem.NO_USER in problems,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        SecretField(
            value = state.passwordDraft,
            onValueChange = viewModel::onPasswordDraft,
            label = stringResource(R.string.settings_sync_password),
            stored = state.hasPassword,
            enabled = enabled,
            isError = problems.any { it == CalDavProblem.NO_PASSWORD || it == CalDavProblem.PASSWORD_AGAIN },
            onForget = null,
            focus = passwordFocus,
        )
        Text(
            text = stringResource(R.string.settings_sync_password_desc),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    SwitchRow(
        title = stringResource(R.string.settings_sync_allow_http),
        description = stringResource(R.string.caldav_allow_http_desc),
        checked = form.allowHttp,
        onCheckedChange = { value -> viewModel.onForm { it.copy(allowHttp = value) } },
        enabled = enabled,
    )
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
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Column(modifier = Modifier.semantics { liveRegion = LiveRegionMode.Assertive }) {
            problems.forEach { problem ->
                Text(
                    text = stringResource(calDavProblemLabel(problem)),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }
            when (state.busy) {
                CalDavBusy.CHECKING -> Text(stringResource(R.string.caldav_checking), style = MaterialTheme.typography.bodyMedium)
                CalDavBusy.FINDING -> Text(stringResource(R.string.caldav_finding), style = MaterialTheme.typography.bodyMedium)
                null -> Unit
            }
            state.notice?.let { notice ->
                val bad = notice is CalDavNotice.SaveFailed || notice is CalDavNotice.NoneFound || (notice is CalDavNotice.Text && notice.bad)
                Text(
                    text =
                        when (notice) {
                            CalDavNotice.Saved -> stringResource(R.string.caldav_saved)
                            CalDavNotice.Disconnected -> stringResource(R.string.caldav_disconnected)
                            CalDavNotice.AlreadyRunning -> stringResource(R.string.caldav_status_busy)
                            CalDavNotice.NoneFound -> stringResource(R.string.caldav_none_found)
                            is CalDavNotice.SaveFailed -> stringResource(R.string.caldav_save_failed, notice.message)
                            is CalDavNotice.Text -> notice.message
                        },
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (bad) palette.error else MaterialTheme.colorScheme.onSurface,
                )
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = viewModel::find, enabled = enabled, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.caldav_find))
            }
            OutlinedButton(onClick = viewModel::check, enabled = enabled, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.caldav_check))
            }
            Button(onClick = { viewModel.save() }, enabled = enabled && state.dirty, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.action_save))
            }
            if (state.connected) {
                TextButton(onClick = viewModel::askDisconnect, enabled = enabled, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.caldav_disconnect))
                }
            }
        }
    }
}

/** Řádky dotazu pod sebou, s posuvem u dlouhého seznamu. */
@Composable
private fun DialogLines(lines: List<String>) {
    Column(modifier = Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        lines.forEach { line -> Text(text = line, style = MaterialTheme.typography.bodyMedium) }
    }
}

/** Plán první synchronizace: co se stane, „Synchronizovat úkoly“ nebo „Zrušit“. */
@Composable
private fun PlanDialog(strings: Strings, plan: CalDavReport, onApprove: () -> Unit, onDismiss: () -> Unit) {
    SamarAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.caldav_plan_title)) },
        text = { DialogLines(planLines(strings, plan)) },
        confirmButton = { Button(onClick = onApprove) { Text(stringResource(R.string.caldav_plan_approve)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/**
 * Mazání, které čeká na potvrzení. Výchozí a první tlačítko je „Teď ne“ (stejně dopadne Zpět
 * i klepnutí mimo dialog); potvrzení je vedlejší tlačítko.
 */
@Composable
private fun DeletesDialog(strings: Strings, held: List<CalDavHeld>, onConfirm: () -> Unit, onLater: () -> Unit) {
    SamarAlertDialog(
        onDismissRequest = onLater,
        title = { Text(deleteTitle(strings, held)) },
        text = { DialogLines(deleteLines(strings, held)) },
        dismissButton = { Button(onClick = onLater) { Text(stringResource(R.string.caldav_deletes_later)) } },
        confirmButton = { TextButton(onClick = onConfirm) { Text(deleteConfirmLabel(strings, held)) } },
    )
}

/** Výběr jednoho z nalezených kalendářů pro úkoly; vybraný vyplní adresu. */
@Composable
private fun CalendarsDialog(
    found: List<CalDavCollection>,
    selected: String,
    onPick: (CalDavCollection) -> Unit,
    onDismiss: () -> Unit,
) {
    SamarAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.caldav_pick_title)) },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                found.forEach { calendar ->
                    Column(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = 48.dp)
                                .clickable(role = Role.Button) { onPick(calendar) }
                                .padding(vertical = 8.dp),
                    ) {
                        Text(
                            text = calendar.name.ifBlank { calendar.url },
                            style = MaterialTheme.typography.bodyLarge,
                            color = if (calendar.url == selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            text = calendar.url,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
