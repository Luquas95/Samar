@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.tasks

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.luquas95.samar.R
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import java.time.LocalDate
import java.time.YearMonth

/**
 * Obrazovka Kalendář: měsíc s vyznačenými denními, týdenními a měsíční poznámkou a dny
 * s úkoly; otevření nebo založení periodické poznámky (se šablonou a jejími otázkami).
 */
@Composable
fun CalendarScreen(
    onBack: () -> Unit,
    onOpenNote: (path: String, line: Int?) -> Unit,
    onOpenTasks: () -> Unit,
) {
    val app = samarApp()
    val viewModel: CalendarViewModel = viewModel(factory = CalendarViewModel.factory(app))
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val openNote by rememberUpdatedState(onOpenNote)
    val snackbar = remember { SnackbarHostState() }

    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is CalendarEvent.OpenNote -> openNote(event.path, event.line)
            }
        }
    }
    LifecycleResumeEffect(viewModel) {
        viewModel.onResume()
        onPauseOrDispose { }
    }
    val message = state.message
    val snackText = message?.let { messageText(it) }
    LaunchedEffect(message) {
        if (snackText != null) {
            snackbar.showSnackbar(snackText)
            viewModel.messageShown()
        }
    }

    Scaffold(
        topBar = {
            TasksTopBar(
                title = stringResource(R.string.tasks_title_calendar),
                onBack = onBack,
                actions = {
                    TextButton(onClick = viewModel::goToToday, enabled = state.hasVault) {
                        Text(stringResource(R.string.tasks_calendar_go_today))
                    }
                    IconButton(onClick = onOpenTasks) {
                        Icon(Icons.AutoMirrored.Filled.List, contentDescription = stringResource(R.string.tasks_title))
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        if (!state.hasVault) {
            CenteredText(stringResource(R.string.tasks_no_vault), Modifier.padding(padding))
            return@Scaffold
        }
        Column(modifier = Modifier.fillMaxSize().padding(padding)) {
            if (state.loading || state.busy) {
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            // Ruční obnova tahem dolů (UKL-1); po návratu na obrazovku se obnoví samo (onResume).
            var pulled by remember { mutableStateOf(false) }
            LaunchedEffect(state.loading) { if (!state.loading) pulled = false }
            PullToRefreshBox(
                isRefreshing = pulled && state.loading,
                onRefresh = {
                    pulled = true
                    viewModel.refresh()
                },
                modifier = Modifier.fillMaxSize(),
            ) {
                BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                    if (maxWidth >= WIDE_LAYOUT) {
                        Row(modifier = Modifier.fillMaxSize()) {
                            Column(
                                modifier = Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()),
                            ) {
                                CalendarPart(state, viewModel)
                            }
                            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            Column(
                                modifier = Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()),
                            ) {
                                DayPanel(state, viewModel)
                            }
                        }
                    } else {
                        Column(modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                            CalendarPart(state, viewModel)
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            DayPanel(state, viewModel)
                        }
                    }
                }
            }
        }
    }

    CalendarDialogs(state, viewModel)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CalendarPart(state: CalendarUiState, viewModel: CalendarViewModel) {
    Column(
        modifier = Modifier.fillMaxWidth().widthIn(max = 640.dp).padding(vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // Na úzkém displeji se tlačítka zalomí na další řádek (posuvná řada skrývala poslední).
        FlowRow(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedButton(onClick = viewModel::openToday, enabled = !state.busy) {
                Text(stringResource(R.string.tasks_calendar_today_note))
            }
            OutlinedButton(onClick = viewModel::openThisWeek, enabled = !state.busy) {
                Text(stringResource(R.string.tasks_calendar_this_week))
            }
            OutlinedButton(onClick = viewModel::openThisMonth, enabled = !state.busy) {
                Text(stringResource(R.string.tasks_calendar_this_month))
            }
        }
        MonthHeader(state, viewModel)
        state.marksError?.let { error ->
            MessageCard(
                error,
                title = stringResource(R.string.tasks_calendar_marks_error),
                modifier = Modifier.padding(horizontal = 16.dp),
            )
        }
        MonthGrid(state, onSelect = viewModel::select, onOpenWeek = viewModel::openWeek, busy = state.busy)
        Legend()
    }
}

@Composable
private fun MonthHeader(state: CalendarUiState, viewModel: CalendarViewModel) {
    val months = stringArrayResource(R.array.tasks_months)
    val title = monthTitle(months, state.month)
    val palette = LocalSamarPalette.current
    val noteState =
        stringResource(if (state.marks.month) R.string.tasks_calendar_note_exists else R.string.tasks_calendar_note_missing)
    val openLabel = stringResource(R.string.tasks_calendar_open_month_note)
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = viewModel::previousMonth) {
            Icon(
                Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                contentDescription = stringResource(R.string.tasks_calendar_previous_month),
            )
        }
        Row(
            modifier =
                Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp)
                    .clickable(enabled = !state.busy, onClickLabel = openLabel, onClick = viewModel::openShownMonth)
                    .semantics(mergeDescendants = true) {
                        heading()
                        contentDescription = "$title, $noteState"
                    },
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(title, style = MaterialTheme.typography.titleLarge)
            if (state.marks.month) {
                Spacer(Modifier.width(8.dp))
                Dot(palette.accent)
            }
        }
        IconButton(onClick = viewModel::nextMonth) {
            Icon(
                Icons.AutoMirrored.Filled.KeyboardArrowRight,
                contentDescription = stringResource(R.string.tasks_calendar_next_month),
            )
        }
    }
}

/** „prosinec 2026“ z pole jmen měsíců (1. pád). */
private fun monthTitle(months: Array<String>, month: YearMonth): String =
    "${months.getOrElse(month.monthValue - 1) { month.monthValue.toString() }} ${month.year}"

@Composable
private fun MonthGrid(
    state: CalendarUiState,
    onSelect: (LocalDate) -> Unit,
    onOpenWeek: (LocalDate) -> Unit,
    busy: Boolean,
) {
    val palette = LocalSamarPalette.current
    val weekdays = stringArrayResource(R.array.tasks_weekdays_short)
    val weekdaysFull = stringArrayResource(R.array.tasks_weekdays_full)
    val monthsGenitive = stringArrayResource(R.array.tasks_months_genitive)
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
        // Záhlaví: číslo týdne a dny od pondělí (čtečka ho přeskočí, dny mají vlastní popis).
        Row(modifier = Modifier.fillMaxWidth().clearAndSetSemantics { }) {
            Text(
                stringResource(R.string.tasks_calendar_week_short),
                modifier = Modifier.width(WEEK_COLUMN),
                textAlign = TextAlign.Center,
                style = MaterialTheme.typography.labelSmall,
                color = palette.muted,
            )
            weekdays.forEach { name ->
                Text(
                    name,
                    modifier = Modifier.weight(1f),
                    textAlign = TextAlign.Center,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        state.weeks.forEach { week ->
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                WeekCell(
                    week = week,
                    hasNote = week.monday in state.marks.weeks,
                    enabled = !busy,
                    onClick = { onOpenWeek(week.monday) },
                )
                week.days.forEach { day ->
                    DayCell(
                        day = day,
                        inMonth = YearMonth.from(day) == state.month,
                        isToday = day == state.today,
                        isSelected = day == state.selected,
                        hasNote = day in state.marks.days,
                        tasks = state.tasksByDay[day],
                        description =
                            dayDescription(
                                day = day,
                                weekdaysFull = weekdaysFull,
                                monthsGenitive = monthsGenitive,
                                isToday = day == state.today,
                                hasNote = day in state.marks.days,
                                tasks = state.tasksByDay[day],
                            ),
                        onClick = { onSelect(day) },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

/** Sloupec čísla týdne je klikací (týdenní poznámka): aspoň 48 dp na šířku (KAL-1, ADR 0039). */
private val WEEK_COLUMN = 48.dp

@Composable
private fun WeekCell(week: CalendarWeek, hasNote: Boolean, enabled: Boolean, onClick: () -> Unit) {
    val palette = LocalSamarPalette.current
    val description =
        stringResource(
            if (hasNote) R.string.tasks_calendar_week_with_note else R.string.tasks_calendar_week_without_note,
            week.isoWeek,
        )
    val openLabel = stringResource(R.string.tasks_calendar_open_week_note)
    Column(
        modifier =
            Modifier
                .width(WEEK_COLUMN)
                .height(CELL_HEIGHT)
                .clickable(enabled = enabled, onClickLabel = openLabel, role = Role.Button, onClick = onClick)
                .clearAndSetSemantics {
                    contentDescription = description
                    role = Role.Button
                },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            week.isoWeek.toString(),
            style = MaterialTheme.typography.labelSmall,
            color = if (hasNote) palette.accent else palette.muted,
            fontWeight = if (hasNote) FontWeight.Bold else null,
        )
        Spacer(Modifier.height(2.dp))
        Dot(if (hasNote) palette.accent else Color.Transparent)
    }
}

private val CELL_HEIGHT = 52.dp

@Composable
private fun DayCell(
    day: LocalDate,
    inMonth: Boolean,
    isToday: Boolean,
    isSelected: Boolean,
    hasNote: Boolean,
    tasks: DayTasks?,
    description: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val textColor =
        when {
            isToday -> palette.accent
            inMonth -> MaterialTheme.colorScheme.onSurface
            else -> palette.muted
        }
    Box(
        modifier =
            modifier
                .height(CELL_HEIGHT)
                .padding(2.dp)
                .clickable(role = Role.Button, onClick = onClick)
                .clearAndSetSemantics {
                    contentDescription = description
                    selected = isSelected
                    role = Role.Button
                },
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Box(
                modifier =
                    Modifier
                        .size(32.dp)
                        .then(
                            if (isSelected) {
                                Modifier.background(palette.selection, CircleShape).border(BorderStroke(1.dp, palette.accent), CircleShape)
                            } else if (isToday) {
                                Modifier.border(BorderStroke(1.dp, palette.border), CircleShape)
                            } else {
                                Modifier
                            },
                        ),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    day.dayOfMonth.toString(),
                    style = MaterialTheme.typography.bodyMedium,
                    color = textColor,
                    fontWeight = if (isToday || isSelected) FontWeight.Bold else null,
                )
            }
            Spacer(Modifier.height(2.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                if (hasNote) Dot(palette.accent)
                if (tasks != null && tasks.open > 0) {
                    Dot(palette.warning)
                } else if (tasks != null && tasks.closed > 0) {
                    Dot(palette.muted)
                }
                if (!hasNote && tasks == null) Dot(Color.Transparent)
            }
        }
    }
}

@Composable
private fun Dot(color: Color) {
    Box(modifier = Modifier.size(6.dp).background(color, CircleShape))
}

@Composable
private fun dayDescription(
    day: LocalDate,
    weekdaysFull: Array<String>,
    monthsGenitive: Array<String>,
    isToday: Boolean,
    hasNote: Boolean,
    tasks: DayTasks?,
): String {
    val parts = mutableListOf(dayTitle(day, weekdaysFull, monthsGenitive))
    if (isToday) parts += stringResource(R.string.tasks_date_today)
    parts += stringResource(if (hasNote) R.string.tasks_calendar_note_exists else R.string.tasks_calendar_note_missing)
    if (tasks != null) {
        if (tasks.open > 0) parts += pluralStringResource(R.plurals.tasks_open_count, tasks.open, tasks.open)
        if (tasks.closed > 0) parts += pluralStringResource(R.plurals.tasks_closed_count, tasks.closed, tasks.closed)
    }
    return parts.joinToString(", ")
}

/** „středa 17. prosince 2026“. */
private fun dayTitle(day: LocalDate, weekdaysFull: Array<String>, monthsGenitive: Array<String>): String {
    val weekday = weekdaysFull.getOrElse(day.dayOfWeek.value - 1) { "" }
    val month = monthsGenitive.getOrElse(day.monthValue - 1) { day.monthValue.toString() }
    return "$weekday ${day.dayOfMonth}. $month ${day.year}".trim()
}

@Composable
private fun Legend() {
    val palette = LocalSamarPalette.current
    Row(
        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LegendItem(palette.accent, stringResource(R.string.tasks_calendar_legend_note))
        LegendItem(palette.warning, stringResource(R.string.tasks_calendar_legend_open))
        LegendItem(palette.muted, stringResource(R.string.tasks_calendar_legend_closed))
    }
}

@Composable
private fun LegendItem(color: Color, label: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Dot(color)
        Spacer(Modifier.width(6.dp))
        Text(label, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Vybraný den: otevření nebo založení denní poznámky a úkoly s datem toho dne. */
@Composable
private fun DayPanel(state: CalendarUiState, viewModel: CalendarViewModel) {
    val weekdaysFull = stringArrayResource(R.array.tasks_weekdays_full)
    val monthsGenitive = stringArrayResource(R.array.tasks_months_genitive)
    Column(
        modifier = Modifier.fillMaxWidth().padding(vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            dayTitle(state.selected, weekdaysFull, monthsGenitive).replaceFirstChar { it.uppercase() },
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(horizontal = 16.dp).semantics { heading() },
        )
        // Bez značek (chyba `periodicMonth`) se neví, zda poznámka existuje: nabídne se otevření.
        val label =
            when {
                state.marksError != null -> R.string.tasks_calendar_open_day_note
                state.selectedHasNote -> R.string.tasks_calendar_open_day_note
                else -> R.string.tasks_calendar_create_day_note
            }
        Button(
            onClick = viewModel::openSelectedDay,
            enabled = !state.busy,
            modifier = Modifier.padding(horizontal = 16.dp),
        ) {
            Text(stringResource(label))
        }
        state.tasksError?.let { error ->
            MessageCard(
                error,
                title = stringResource(R.string.tasks_calendar_tasks_error),
                modifier = Modifier.padding(horizontal = 16.dp),
                onRetry = viewModel::refresh,
            )
        }
        val tasks = state.selectedTasks
        if (state.tasks != null && tasks.isEmpty()) {
            Text(
                stringResource(R.string.tasks_calendar_no_tasks),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp),
            )
        }
        if (tasks.isNotEmpty()) {
            Text(
                pluralStringResource(R.plurals.tasks_count, tasks.size, tasks.size),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(horizontal = 16.dp).semantics { heading() },
            )
            tasks.forEach { task ->
                TaskRow(
                    task = task,
                    statuses = state.statuses,
                    today = state.today,
                    toggling = task.key in state.toggling,
                    showPath = true,
                    onToggle = { viewModel.toggle(task) },
                    onOpen = { viewModel.openTask(task) },
                )
            }
        }
    }
}

@Composable
private fun CalendarDialogs(state: CalendarUiState, viewModel: CalendarViewModel) {
    state.pending?.let { pending ->
        TemplateQuestionsDialog(
            form = pending.form,
            title = stringResource(R.string.tasks_template_questions_title, pending.form.template),
            confirmLabel = stringResource(R.string.tasks_calendar_create),
            onAnswer = viewModel::answer,
            onConfirm = viewModel::confirmPending,
            onDismiss = viewModel::cancelPending,
        )
    }
    state.filled?.let { filled ->
        TemplateWarningsDialog(
            warnings = filled.warnings,
            confirmLabel = stringResource(R.string.tasks_calendar_open_note),
            onConfirm = viewModel::acknowledgeFilled,
            onDismiss = null,
        )
    }
    state.failure?.let { failure ->
        FailureDialog(
            message = failure.message,
            onDismiss = { viewModel.dismissFailure(openFallback = false) },
            extraLabel = failure.fallbackPath?.let { stringResource(R.string.tasks_calendar_open_empty) },
            onExtra = { viewModel.dismissFailure(openFallback = true) },
        )
    }
}
