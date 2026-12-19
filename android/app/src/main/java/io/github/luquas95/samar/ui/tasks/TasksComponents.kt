@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.tasks

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TriStateCheckbox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.QuestionType
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.StatusKind
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.core.TaskStatus
import io.github.luquas95.samar.ui.common.hintOf
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import java.time.LocalDate
import java.time.format.DateTimeFormatter

// Společné prvky obrazovek balíku D: horní lišta, řádek úkolu, stavy načítání a chyb,
// dialogy šablon.

/** Horní lišta s tlačítkem Zpět. */
@Composable
internal fun TasksTopBar(
    title: String,
    onBack: () -> Unit,
    subtitle: String? = null,
    actions: @Composable () -> Unit = {},
) {
    TopAppBar(
        title = {
            Column {
                Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (subtitle != null) {
                    Text(
                        subtitle,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        navigationIcon = {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.action_back))
            }
        },
        actions = { actions() },
    )
}

/** Celý text chyby: zpráva jádra a případná rada (oprávnění, nedokončená funkce, změna souboru). */
@Composable
internal fun messageText(message: UiMessage): String {
    val hint = hintOf(SamarException(message.code, message.text))
    return if (hint == null) message.text else message.text + "\n" + stringResource(hint)
}

/** Karta s chybou (čára místo plochy, DESIGN.md); [onRetry] přidá tlačítko Zkusit znovu. */
@Composable
internal fun MessageCard(
    message: UiMessage,
    modifier: Modifier = Modifier,
    title: String? = null,
    onRetry: (() -> Unit)? = null,
) {
    val palette = LocalSamarPalette.current
    val color = if (message.isNotImplemented) palette.warning else palette.error
    OutlinedCard(modifier = modifier.fillMaxWidth(), border = BorderStroke(1.dp, color)) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                text = title ?: stringResource(if (message.isNotImplemented) R.string.tasks_not_ready else R.string.error_title),
                style = MaterialTheme.typography.titleSmall,
                color = color,
                modifier = Modifier.semantics { heading() },
            )
            Text(messageText(message), style = MaterialTheme.typography.bodyMedium)
            if (onRetry != null) {
                TextButton(onClick = onRetry, modifier = Modifier.align(Alignment.End)) {
                    Text(stringResource(R.string.action_retry))
                }
            }
        }
    }
}

/** Seznam textů (chyby dotazu, vysvětlení) v kartě s nadpisem. */
@Composable
internal fun LinesCard(title: String, lines: List<String>, isError: Boolean, modifier: Modifier = Modifier) {
    val palette = LocalSamarPalette.current
    val color = if (isError) palette.error else palette.border
    OutlinedCard(modifier = modifier.fillMaxWidth(), border = BorderStroke(1.dp, color)) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                title,
                style = MaterialTheme.typography.titleSmall,
                color = if (isError) palette.error else MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.semantics { heading() },
            )
            lines.forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}

/** Prostřední text prázdného nebo nedostupného stavu. */
@Composable
internal fun CenteredText(text: String, modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        Text(text, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
internal fun CenteredProgress(modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        CircularProgressIndicator()
    }
}

// --- Úkol ---------------------------------------------------------------------------------------

private val SHORT_DATE: DateTimeFormatter = DateTimeFormatter.ofPattern("d. M.")
private val FULL_DATE: DateTimeFormatter = DateTimeFormatter.ofPattern("d. M. yyyy")

/** Datum úkolu pro člověka: dnes, zítra, včera, jinak `17. 12.` (s rokem mimo letošek). */
@Composable
internal fun friendlyDate(text: String, today: LocalDate): String {
    val date = CoreDates.parseDate(text) ?: return text
    return when (date) {
        today -> stringResource(R.string.tasks_date_today)
        today.plusDays(1) -> stringResource(R.string.tasks_date_tomorrow)
        today.minusDays(1) -> stringResource(R.string.tasks_date_yesterday)
        else -> date.format(if (date.year == today.year) SHORT_DATE else FULL_DATE)
    }
}

@Composable
private fun priorityName(priority: Int?): String? =
    when (priority) {
        4 -> stringResource(R.string.tasks_priority_highest)
        3 -> stringResource(R.string.tasks_priority_high)
        2 -> stringResource(R.string.tasks_priority_medium)
        1 -> stringResource(R.string.tasks_priority_low)
        0 -> stringResource(R.string.tasks_priority_lowest)
        else -> null
    }

@Composable
private fun statusName(task: Task, statuses: List<TaskStatus>): String =
    statuses.firstOrNull { it.symbol == task.status }?.name
        ?: stringResource(
            when (task.statusKind) {
                StatusKind.DONE -> R.string.tasks_status_done
                StatusKind.IN_PROGRESS -> R.string.tasks_status_in_progress
                StatusKind.CANCELLED -> R.string.tasks_status_cancelled
                StatusKind.NON_TASK -> R.string.tasks_status_non_task
                StatusKind.TODO, StatusKind.UNKNOWN -> R.string.tasks_status_todo
            },
        )

/**
 * Řádek úkolu: zaškrtávátko (přepne stav v souboru), název, termíny, priorita a poznámka.
 * Klepnutí na řádek otevře poznámku na řádku úkolu.
 */
@Composable
internal fun TaskRow(
    task: Task,
    statuses: List<TaskStatus>,
    today: LocalDate,
    toggling: Boolean,
    showPath: Boolean,
    onToggle: () -> Unit,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val closed = task.statusKind == StatusKind.DONE || task.statusKind == StatusKind.CANCELLED
    val checkState =
        when (task.statusKind) {
            StatusKind.DONE -> ToggleableState.On
            StatusKind.IN_PROGRESS -> ToggleableState.Indeterminate
            else -> ToggleableState.Off
        }
    val status = statusName(task, statuses)
    // Odkazy v textu bez závorek (`[[README|vault]]` → „vault“); počítá se jednou za úkol.
    val title = remember(task.title, task.display) { TaskText.readable(task.title.ifBlank { task.display }) }
    val toggleLabel =
        if (title.isBlank()) {
            stringResource(R.string.tasks_toggle_description_empty)
        } else {
            stringResource(R.string.tasks_toggle_description, title)
        }
    // Vlastní stav (`[?]`, `[-]`…) zaškrtávátko neukáže: symbol a jméno stavu jdou do popisu.
    val statusBadge =
        if (TaskText.isCustomStatus(task.status)) stringResource(R.string.tasks_meta_status, task.status, status) else null
    val openLabel = stringResource(R.string.tasks_open_note)
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .heightIn(min = 56.dp)
                .clickable(onClickLabel = openLabel, onClick = onOpen)
                .padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(modifier = Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (toggling) {
                CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp)
            } else {
                TriStateCheckbox(
                    state = checkState,
                    onClick = onToggle,
                    modifier =
                        Modifier.semantics {
                            contentDescription = toggleLabel
                            stateDescription = status
                        },
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title.ifBlank { stringResource(R.string.tasks_empty_title) },
                style = MaterialTheme.typography.bodyLarge,
                color = if (closed) palette.muted else MaterialTheme.colorScheme.onSurface,
                textDecoration = if (task.statusKind == StatusKind.CANCELLED) TextDecoration.LineThrough else null,
            )
            TaskMeta(task = task, today = today, closed = closed, showPath = showPath, statusBadge = statusBadge)
        }
    }
}

@Composable
private fun TaskMeta(task: Task, today: LocalDate, closed: Boolean, showPath: Boolean, statusBadge: String? = null) {
    val palette = LocalSamarPalette.current
    val parts = mutableListOf<Pair<String, Boolean>>()
    statusBadge?.let { parts += it to false }
    task.due?.let { due ->
        val overdue = !closed && CoreDates.parseDate(due)?.isBefore(today) == true
        parts += stringResource(R.string.tasks_meta_due, friendlyDate(due, today)) to overdue
    }
    task.scheduled?.let { parts += stringResource(R.string.tasks_meta_scheduled, friendlyDate(it, today)) to false }
    task.start?.let { parts += stringResource(R.string.tasks_meta_start, friendlyDate(it, today)) to false }
    task.done?.let { parts += stringResource(R.string.tasks_meta_done, friendlyDate(it, today)) to false }
    priorityName(task.priority)?.let { parts += stringResource(R.string.tasks_meta_priority, it) to false }
    // Opakování: český popis z jádra (`recurrenceText`), jinak surové pravidlo.
    val recurrence = task.recurrenceText ?: task.recurrence
    if (recurrence != null) parts += stringResource(R.string.tasks_meta_recurring, recurrence) to false
    if (parts.isNotEmpty()) {
        // Jeden text místo řady prvků: na úzkém displeji se zalomí a čtečka ho přečte najednou.
        val alertColor = palette.error
        val meta =
            buildAnnotatedString {
                parts.forEachIndexed { index, (text, alert) ->
                    if (index > 0) append("  ·  ")
                    if (alert) {
                        withStyle(SpanStyle(color = alertColor, fontWeight = FontWeight.Bold)) { append(text) }
                    } else {
                        append(text)
                    }
                }
            }
        Text(text = meta, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    if (showPath) {
        val location = if (task.heading.isNullOrBlank()) task.path else task.path + " › " + task.heading
        Text(
            text = location,
            style = MaterialTheme.typography.bodySmall,
            color = palette.muted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Nadpis skupiny výsledku s počtem úkolů. */
@Composable
internal fun GroupHeader(names: List<String>, count: Int, showCount: Boolean, modifier: Modifier = Modifier) {
    val title = names.joinToString(" › ").ifBlank { stringResource(R.string.tasks_group_unnamed) }
    Row(
        modifier = modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            title,
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        if (showCount) {
            Text(
                pluralStringResource(R.plurals.tasks_count, count, count),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

// --- Šablony ------------------------------------------------------------------------------------

/**
 * Otázky šablony (`tp.system.prompt` = textové pole, `tp.system.suggester` = výběr).
 * Odpovědi drží ViewModel ([TemplateForm]), takže dialog přežije otočení.
 */
@Composable
internal fun TemplateQuestionsDialog(
    form: TemplateForm,
    title: String,
    confirmLabel: String,
    onAnswer: (String, String) -> Unit,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                form.questions.forEachIndexed { index, question ->
                    val last = index == form.questions.lastIndex
                    when (question.type) {
                        QuestionType.SELECT -> SelectQuestion(question.label, question.options, form.answerOf(question)) {
                            onAnswer(question.key, it)
                        }
                        QuestionType.PROMPT, QuestionType.UNKNOWN ->
                            OutlinedTextField(
                                value = form.answerOf(question),
                                onValueChange = { onAnswer(question.key, it) },
                                label = { Text(question.label) },
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(imeAction = if (last) ImeAction.Done else ImeAction.Next),
                                modifier = Modifier.fillMaxWidth(),
                            )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onConfirm) { Text(confirmLabel) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

@Composable
private fun SelectQuestion(label: String, options: List<String>, selected: String, onSelect: (String) -> Unit) {
    Column {
        Text(label, style = MaterialTheme.typography.labelLarge, modifier = Modifier.semantics { heading() })
        if (options.isEmpty()) {
            Text(
                stringResource(R.string.tasks_template_no_options),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Column(modifier = Modifier.selectableGroup()) {
            options.forEach { option ->
                Row(
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .selectable(selected = option == selected, role = Role.RadioButton, onClick = { onSelect(option) }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = option == selected, onClick = null)
                    Spacer(Modifier.width(8.dp))
                    Text(option, style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
    }
}

/** Šablona se vyplnila, ale některé výrazy selhaly: pokračovat, nebo zrušit. */
@Composable
internal fun TemplateWarningsDialog(
    warnings: TemplateWarnings,
    confirmLabel: String,
    onConfirm: () -> Unit,
    onDismiss: (() -> Unit)?,
) {
    AlertDialog(
        onDismissRequest = { (onDismiss ?: onConfirm)() },
        title = { Text(stringResource(R.string.tasks_template_warnings_title, warnings.template)) },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(stringResource(R.string.tasks_template_warnings_text))
                warnings.errors.forEach { Text("• $it", style = MaterialTheme.typography.bodySmall) }
            }
        },
        confirmButton = { TextButton(onClick = onConfirm) { Text(confirmLabel) } },
        dismissButton =
            if (onDismiss != null) {
                { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
            } else {
                null
            },
    )
}

/** Dialog s chybou jádra; [extraLabel] přidá druhou akci (např. otevřít prázdnou poznámku). */
@Composable
internal fun FailureDialog(
    message: UiMessage,
    onDismiss: () -> Unit,
    extraLabel: String? = null,
    onExtra: (() -> Unit)? = null,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(stringResource(if (message.isNotImplemented) R.string.tasks_not_ready else R.string.error_title))
        },
        text = { Text(messageText(message)) },
        confirmButton = {
            if (extraLabel != null && onExtra != null) {
                TextButton(onClick = onExtra) { Text(extraLabel) }
            } else {
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_ok)) }
            }
        },
        dismissButton =
            if (extraLabel != null && onExtra != null) {
                { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) } }
            } else {
                null
            },
    )
}
