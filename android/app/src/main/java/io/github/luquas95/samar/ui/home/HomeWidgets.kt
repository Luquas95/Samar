@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardWidget
import io.github.luquas95.samar.core.ExcerptLine
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.Task
import io.github.luquas95.samar.ui.render.MermaidImage
import io.github.luquas95.samar.ui.tasks.CalendarMath
import io.github.luquas95.samar.ui.tasks.CalendarViewModel
import io.github.luquas95.samar.ui.tasks.TaskRow
import io.github.luquas95.samar.ui.tasks.messageText
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.SamarBottomSheet
import java.time.LocalDate
import java.time.YearMonth

private val Touch = 48.dp

/**
 * Obsah dlaždice podle druhu widgetu (data z [HomeViewModel]). [stacked] = dlaždice pod sebou
 * (telefon): obsah se uvnitř neroluje, aby tah prstem posouval stránku ([HomeLists]).
 */
@Composable
internal fun WidgetBody(
    widget: DashboardWidget,
    content: WidgetContent,
    state: HomeUiState,
    calendar: CalendarViewModel,
    viewModel: HomeViewModel,
    stacked: Boolean,
) {
    val showAll: (() -> Unit)? =
        when (HomeLists.showAll(content)) {
            HomeLists.ShowAll.TASKS -> viewModel::openTasks
            HomeLists.ShowAll.SEARCH -> (content as? WidgetContent.Search)?.let { search -> { viewModel.openSearch(search.query) } }
            HomeLists.ShowAll.EXPAND -> null
        }
    when (content) {
        WidgetContent.Loading ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp)
            }
        is WidgetContent.ModuleOff -> ModuleOffBody(content, viewModel)
        WidgetContent.Unknown -> Muted(stringResource(R.string.home_unknown))
        WidgetContent.NotOnAndroid -> Muted(stringResource(R.string.home_not_on_android))
        is WidgetContent.Failed -> Muted(messageText(content.message), error = true)
        is WidgetContent.Recent -> RecentBody(content, state.today, viewModel, stacked)
        is WidgetContent.Tasks -> TaskList(CalendarMath.uniqueTasks(content.result), state, viewModel, stacked, showAll)
        is WidgetContent.Daily -> DailyBody(content, state.today, calendar, viewModel, stacked)
        is WidgetContent.Note -> NoteBody(content, viewModel, stacked)
        is WidgetContent.Block -> BlockBody(content, state, viewModel, stacked)
        is WidgetContent.Search -> SearchBody(content, viewModel, stacked, showAll)
        is WidgetContent.Quick -> QuickBody(widget, content, state, viewModel)
        WidgetContent.Calendar -> CalendarBody(calendar, stacked)
    }
}

/**
 * Obsah, který se v mřížce roluje uvnitř dlaždice (posun po dojetí na konec převezme stránka),
 * pod sebou ([stacked]) se neroluje: má výšku podle obsahu, nebo se ořízne dlaždicí.
 */
private fun Modifier.tileScroll(stacked: Boolean, scroll: ScrollState, fill: Boolean = true): Modifier =
    if (stacked) {
        fillMaxWidth().clipToBounds()
    } else {
        (if (fill) fillMaxSize() else this).verticalScroll(scroll)
    }

/**
 * Seznam v dlaždici: v mřížce celý (roluje se), pod sebou nejvýš [HomeLists.STACK_ROWS] řádků
 * a řádek „Zobrazit všech N“. Ten vede na [showAll], a když cíl není, dlaždici rozbalí.
 */
@Composable
private fun <T> TileList(items: List<T>, stacked: Boolean, showAll: (() -> Unit)?, row: @Composable (T) -> Unit) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    val cut = HomeLists.cut(items.size, stacked, expanded)
    Column(Modifier.tileScroll(stacked, rememberScrollState())) {
        for (item in items.take(cut.shown)) row(item)
        if (cut.more) {
            val label = pluralStringResource(R.plurals.home_show_all, items.size, items.size)
            TapRow(label, { showAll?.invoke() ?: run { expanded = true } }) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelLarge,
                    color = LocalSamarPalette.current.accent,
                    modifier = Modifier.weight(1f),
                )
                Icon(Lucide.ChevronRight, contentDescription = null, tint = LocalSamarPalette.current.accent, modifier = Modifier.size(18.dp))
            }
        }
    }
}

@Composable
private fun Muted(text: String, modifier: Modifier = Modifier, error: Boolean = false) {
    val palette = LocalSamarPalette.current
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = if (error) palette.error else palette.muted,
        modifier = modifier,
    )
}

/** Řádek, na který jde klepnout (nejméně 48 dp). */
@Composable
private fun TapRow(label: String, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(min = Touch)
                .clickable(onClickLabel = label, role = Role.Button, onClick = onClick)
                .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        content()
    }
}

@Composable
private fun ModuleOffBody(content: WidgetContent.ModuleOff, viewModel: HomeViewModel) {
    val hint = stringResource(R.string.home_enable_module_hint, content.name)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Muted(stringResource(R.string.home_module_off, content.name))
        OutlinedButton(
            onClick = { viewModel.enableModule(content.module) },
            modifier = Modifier.heightIn(min = Touch).semantics { contentDescription = hint },
        ) {
            Text(stringResource(R.string.home_enable_module))
        }
    }
}

@Composable
private fun RecentBody(content: WidgetContent.Recent, today: LocalDate, viewModel: HomeViewModel, stacked: Boolean) {
    val palette = LocalSamarPalette.current
    val notes = content.notes.take(content.count)
    if (notes.isEmpty()) {
        Muted(stringResource(R.string.home_recent_empty))
        return
    }
    TileList(notes, stacked, showAll = null) { note ->
        val label = stringResource(R.string.home_open_note_named, note.title)
        val edited =
            when (val time = HomeDates.edited(note.mtimeMs, today)) {
                is EditedWhen.Today -> stringResource(R.string.home_recent_today, time.hour, time.minute)
                EditedWhen.Yesterday -> stringResource(R.string.home_recent_yesterday)
                is EditedWhen.Date -> stringResource(R.string.home_recent_date, time.day, time.month)
            }
        val folder = note.folder.ifEmpty { stringResource(R.string.home_recent_root) }
        TapRow(label, { viewModel.openNote(note.path) }) {
            Column(Modifier.weight(1f)) {
                Text(
                    text = note.title,
                    style = MaterialTheme.typography.bodyLarge,
                    color = palette.fg,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = stringResource(R.string.home_recent_meta, folder, edited),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun TaskList(tasks: List<Task>, state: HomeUiState, viewModel: HomeViewModel, stacked: Boolean, showAll: (() -> Unit)?) {
    if (tasks.isEmpty()) {
        Muted(stringResource(R.string.home_tasks_empty))
        return
    }
    TileList(tasks, stacked, showAll) { task ->
        TaskRow(
            task = task,
            statuses = emptyList(),
            today = state.today,
            toggling = false,
            showPath = true,
            onToggle = { viewModel.toggleTask(task) },
            onOpen = { viewModel.openNote(task.path, task.line) },
        )
    }
}

@Composable
private fun ExcerptLines(lines: List<ExcerptLine>) {
    val palette = LocalSamarPalette.current
    for (line in lines) {
        Text(
            text = line.text,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = if (line.bold) FontWeight.Bold else null,
            color = if (line.bold) palette.heading else palette.fg,
        )
    }
}

@Composable
private fun DailyBody(content: WidgetContent.Daily, today: LocalDate, calendar: CalendarViewModel, viewModel: HomeViewModel, stacked: Boolean) {
    if (content.path.isEmpty()) {
        Muted(stringResource(R.string.home_daily_missing))
        return
    }
    Column(Modifier.fillMaxSize()) {
        Column(
            modifier =
                Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .tileScroll(stacked, rememberScrollState(), fill = false)
                    .clickable(
                        enabled = content.exists,
                        onClickLabel = stringResource(R.string.home_daily_open_hint),
                    ) { viewModel.openNote(content.path) },
        ) {
            val excerpt = content.excerpt
            when {
                !content.exists -> Muted(stringResource(R.string.home_daily_missing))
                excerpt == null || excerpt.empty || excerpt.lines.isEmpty() -> Muted(stringResource(R.string.home_daily_empty))
                else -> ExcerptLines(excerpt.lines)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(
                onClick = { calendar.openPeriod(Period.DAY, today) },
                shape = MaterialTheme.shapes.small,
                modifier = Modifier.heightIn(min = Touch),
            ) {
                Text(stringResource(if (content.exists) R.string.home_daily_open else R.string.home_daily_create))
            }
            val yesterdayHint = stringResource(R.string.home_daily_yesterday_hint)
            TextButton(
                onClick = { calendar.openPeriod(Period.DAY, today.minusDays(1)) },
                modifier = Modifier.heightIn(min = Touch).semantics { contentDescription = yesterdayHint },
            ) {
                Text(stringResource(R.string.home_daily_yesterday))
            }
        }
    }
}

@Composable
private fun NoteBody(content: WidgetContent.Note, viewModel: HomeViewModel, stacked: Boolean) {
    val path = content.path
    if (path == null) {
        Muted(stringResource(R.string.home_note_pick))
        return
    }
    val excerpt = content.excerpt
    if (excerpt == null) {
        Muted(stringResource(R.string.home_note_missing, path))
        return
    }
    Column(
        modifier =
            Modifier
                .tileScroll(stacked, rememberScrollState())
                .clickable(onClickLabel = stringResource(R.string.home_open_note)) { viewModel.openNote(excerpt.path) },
    ) {
        if (excerpt.fragmentMissing) Muted(stringResource(R.string.home_note_section_missing))
        if (excerpt.empty || excerpt.lines.isEmpty()) Muted(stringResource(R.string.home_note_empty)) else ExcerptLines(excerpt.lines)
    }
}

@Composable
private fun BlockBody(content: WidgetContent.Block, state: HomeUiState, viewModel: HomeViewModel, stacked: Boolean) {
    val palette = LocalSamarPalette.current
    val path = content.path
    val block = content.block
    when {
        path == null -> Muted(stringResource(R.string.home_block_pick))
        content.missingNote -> Muted(stringResource(R.string.home_note_missing, path))
        block == null -> Muted(stringResource(R.string.home_block_missing, path, content.number))
        content.tasks != null -> TaskList(CalendarMath.uniqueTasks(content.tasks), state, viewModel, stacked, showAll = null)
        block.language == "mermaid" ->
            Box(
                Modifier
                    .fillMaxSize()
                    .clickable(onClickLabel = stringResource(R.string.home_open_note)) { viewModel.openNote(path) },
            ) {
                MermaidImage(block.source, Modifier.fillMaxSize())
            }
        else ->
            Column(
                Modifier
                    .tileScroll(stacked, rememberScrollState())
                    .clickable(onClickLabel = stringResource(R.string.home_open_note)) { viewModel.openNote(path) },
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (block.language.isNotBlank()) Muted(stringResource(R.string.home_block_source, block.language))
                Text(
                    text = block.source,
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = FontFamily.Monospace,
                    color = palette.fg,
                )
            }
    }
}

@Composable
private fun SearchBody(content: WidgetContent.Search, viewModel: HomeViewModel, stacked: Boolean, showAll: (() -> Unit)?) {
    val palette = LocalSamarPalette.current
    if (content.query.isEmpty()) {
        val hint = stringResource(R.string.home_search_hint)
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = Touch)
                    .clip(MaterialTheme.shapes.small)
                    .border(1.dp, palette.border, MaterialTheme.shapes.small)
                    .clickable(onClickLabel = hint, role = Role.Button) { viewModel.openSearch() }
                    .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Lucide.Search, contentDescription = null, tint = palette.muted, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.home_search_field), color = palette.muted, style = MaterialTheme.typography.bodyMedium)
        }
        return
    }
    if (content.hits.isEmpty()) {
        Muted(stringResource(R.string.home_search_none))
        return
    }
    TileList(content.hits, stacked, showAll) { hit ->
        TapRow(stringResource(R.string.home_open_note_named, hit.title), { viewModel.openNote(hit.path) }) {
            Column(Modifier.weight(1f)) {
                Text(hit.title, style = MaterialTheme.typography.bodyLarge, color = palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (hit.snippet.isNotBlank()) {
                    Text(
                        hit.snippet,
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.muted,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
private fun QuickBody(widget: DashboardWidget, content: WidgetContent.Quick, state: HomeUiState, viewModel: HomeViewModel) {
    val target = content.target
    if (target == null) {
        Muted(stringResource(R.string.home_quick_no_target))
        return
    }
    val draft = state.drafts[widget.index].orEmpty()
    val saveHint = stringResource(R.string.home_quick_save_hint, target)
    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        OutlinedTextField(
            value = draft,
            onValueChange = { viewModel.setDraft(widget.index, it) },
            placeholder = { Text(stringResource(R.string.home_quick_placeholder)) },
            modifier = Modifier.fillMaxWidth().weight(1f),
            enabled = !state.editing,
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = stringResource(R.string.home_quick_target, target.removeSuffix(".md")),
                style = MaterialTheme.typography.bodySmall,
                color = LocalSamarPalette.current.muted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Button(
                onClick = { viewModel.saveQuick(widget) },
                enabled = draft.isNotBlank() && !state.editing,
                shape = MaterialTheme.shapes.small,
                modifier = Modifier.heightIn(min = Touch).semantics { contentDescription = saveHint },
            ) {
                Text(stringResource(R.string.home_quick_save))
            }
        }
    }
}

/** Malý měsíční kalendář; den s denní poznámkou má tečku, klepnutí ji otevře (nebo založí). */
@Composable
private fun CalendarBody(calendar: CalendarViewModel, stacked: Boolean) {
    val palette = LocalSamarPalette.current
    val state by calendar.uiState.collectAsStateWithLifecycle()
    val months = stringArrayResource(R.array.tasks_months)
    val genitive = stringArrayResource(R.array.tasks_months_genitive)
    val weekdays = stringArrayResource(R.array.tasks_weekdays_short)
    val hasNote = stringResource(R.string.home_calendar_has_note)
    val todayLabel = stringResource(R.string.home_calendar_today)
    val month: YearMonth = state.month
    Column(Modifier.tileScroll(stacked, rememberScrollState())) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            io.github.luquas95.samar.ui.common.HintIconButton(
                icon = Lucide.ChevronLeft,
                label = stringResource(R.string.home_calendar_prev),
                onClick = calendar::previousMonth,
            )
            Text(
                text = "${months.getOrElse(month.monthValue - 1) { "" }} ${month.year}",
                style = MaterialTheme.typography.titleSmall,
                color = palette.heading,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            io.github.luquas95.samar.ui.common.HintIconButton(
                icon = Lucide.ChevronRight,
                label = stringResource(R.string.home_calendar_next),
                onClick = calendar::nextMonth,
            )
        }
        Row(Modifier.fillMaxWidth()) {
            for (name in weekdays.take(7)) {
                Text(
                    text = name,
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.muted,
                    modifier = Modifier.weight(1f),
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                )
            }
        }
        for (week in state.weeks) {
            Row(Modifier.fillMaxWidth()) {
                for (day in week.days) {
                    val inMonth = YearMonth.from(day) == month
                    val marked = day in state.marks.days
                    val isToday = day == state.today
                    val description =
                        buildString {
                            append(stringResource(R.string.home_calendar_day, day.dayOfMonth, genitive.getOrElse(day.monthValue - 1) { "" }))
                            if (isToday) append(", ").append(todayLabel)
                            if (marked) append(", ").append(hasNote)
                        }
                    Box(
                        modifier =
                            Modifier
                                .weight(1f)
                                .heightIn(min = 36.dp)
                                .aspectRatio(1f, matchHeightConstraintsFirst = false)
                                .clip(CircleShape)
                                .background(if (isToday) palette.accent else androidx.compose.ui.graphics.Color.Transparent)
                                .clickable(onClickLabel = description) { calendar.openPeriod(Period.DAY, day) }
                                .semantics { contentDescription = description },
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = day.dayOfMonth.toString(),
                            style = MaterialTheme.typography.bodySmall,
                            color =
                                when {
                                    isToday -> palette.onAccent
                                    inMonth -> palette.fg
                                    else -> palette.muted
                                },
                        )
                        if (marked) {
                            Box(
                                Modifier
                                    .align(Alignment.BottomCenter)
                                    .padding(bottom = 3.dp)
                                    .size(4.dp)
                                    .clip(CircleShape)
                                    .background(if (isToday) palette.onAccent else palette.accent),
                            )
                        }
                    }
                }
            }
        }
    }
}

// --- Nabídka „Přidat widget“ -------------------------------------------------------------------

@Composable
internal fun CatalogSheet(board: Dashboard, query: String, viewModel: HomeViewModel) {
    val palette = LocalSamarPalette.current
    SamarBottomSheet(onDismissRequest = viewModel::closeCatalog) {
        Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 16.dp)) {
            Text(
                text = stringResource(R.string.home_add_widget),
                style = MaterialTheme.typography.titleMedium,
                color = palette.heading,
                modifier = Modifier.semantics { heading() },
            )
            Spacer(Modifier.size(8.dp))
            OutlinedTextField(
                value = query,
                onValueChange = viewModel::setCatalogQuery,
                placeholder = { Text(stringResource(R.string.home_catalog_search)) },
                leadingIcon = { Icon(Lucide.Search, contentDescription = null) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            if (board.full) {
                Muted(pluralStringResource(R.plurals.home_full, board.maxWidgets, board.maxWidgets), modifier = Modifier.padding(top = 8.dp))
            }
            val kinds = HomeEdits.filterKinds(board.kinds, query)
            // Seznam dostane jen zbylou výšku listu, jinak by přetekl pod navigační lištu.
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(vertical = 8.dp)) {
                if (kinds.isEmpty()) Muted(stringResource(R.string.home_catalog_none))
                for (kind in kinds) {
                    Row(
                        modifier = Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(kind.name, style = MaterialTheme.typography.bodyLarge, color = palette.fg)
                            Text(kind.description, style = MaterialTheme.typography.bodySmall, color = palette.muted)
                            if (!kind.enabled) {
                                Text(
                                    stringResource(R.string.home_catalog_module_off),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = palette.warning,
                                )
                            }
                        }
                        Spacer(Modifier.width(8.dp))
                        val module = kind.module
                        if (!kind.enabled && module != null) {
                            val hint = stringResource(R.string.home_enable_module_hint, kind.name)
                            OutlinedButton(
                                onClick = { viewModel.enableModule(module) },
                                modifier = Modifier.heightIn(min = Touch).semantics { contentDescription = hint },
                            ) {
                                Text(stringResource(R.string.home_enable_module))
                            }
                        } else {
                            val hint = stringResource(R.string.home_catalog_add_hint, kind.name)
                            Button(
                                onClick = { viewModel.add(kind.id) },
                                enabled = !board.full,
                                shape = MaterialTheme.shapes.small,
                                modifier = Modifier.heightIn(min = Touch).semantics { contentDescription = hint },
                            ) {
                                Text(stringResource(R.string.home_catalog_add))
                            }
                        }
                    }
                    HorizontalDivider(color = palette.border)
                }
            }
        }
    }
}

// --- Nastavení widgetu -------------------------------------------------------------------------

@Composable
internal fun WidgetSettingsSheet(widget: DashboardWidget, viewModel: HomeViewModel) {
    val palette = LocalSamarPalette.current
    SamarBottomSheet(onDismissRequest = viewModel::closeSettings) {
        Column(
            Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 16.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = stringResource(R.string.home_settings_title, widget.title),
                style = MaterialTheme.typography.titleMedium,
                color = palette.heading,
                modifier = Modifier.semantics { heading() },
            )
            when (widget.kind) {
                WidgetKinds.TASKS -> {
                    val filter = widget.text("filter").ifEmpty { "today" }
                    Choice(
                        label = R.string.home_filter_label,
                        selected = filter,
                        options =
                            listOf(
                                "today" to R.string.home_filter_today,
                                "week" to R.string.home_filter_week,
                                "custom" to R.string.home_filter_custom,
                            ),
                    ) { viewModel.setOption(widget, "filter", it) }
                    if (filter == "custom") TextOption(widget, "query", R.string.home_query_label, "not done; due before tomorrow", viewModel)
                }
                WidgetKinds.GRAPH -> {
                    TextOption(widget, "note", R.string.home_graph_note_label, "Projekty/Samar", viewModel)
                    Choice(
                        label = R.string.home_graph_depth,
                        selected = (widget.int("depth") ?: 1L).toString(),
                        options = listOf("1" to R.string.home_depth_1, "2" to R.string.home_depth_2, "3" to R.string.home_depth_3),
                    ) { viewModel.setOption(widget, "depth", it) }
                }
                WidgetKinds.NOTE -> {
                    TextOption(widget, "note", R.string.home_note_label, "Projekty/Samar", viewModel)
                    TextOption(widget, "heading", R.string.home_heading_label, "", viewModel)
                }
                WidgetKinds.BLOCK -> {
                    TextOption(widget, "note", R.string.home_block_note_label, "Projekty/_stav", viewModel)
                    val number = (widget.int("index") ?: 1L).coerceAtLeast(1L)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            stringResource(R.string.home_block_index_label, number.toInt()),
                            color = palette.fg,
                            modifier = Modifier.weight(1f),
                        )
                        io.github.luquas95.samar.ui.common.HintIconButton(
                            icon = Lucide.ChevronLeft,
                            label = stringResource(R.string.home_block_prev),
                            enabled = number > 1,
                            onClick = { viewModel.setOption(widget, "index", (number - 1).coerceAtLeast(1).toString()) },
                        )
                        io.github.luquas95.samar.ui.common.HintIconButton(
                            icon = Lucide.ChevronRight,
                            label = stringResource(R.string.home_block_next),
                            onClick = { viewModel.setOption(widget, "index", (number + 1).toString()) },
                        )
                    }
                }
                WidgetKinds.SEARCH -> TextOption(widget, "query", R.string.home_search_query_label, "samar", viewModel)
                WidgetKinds.QUICK_NOTE -> {
                    val target = if (widget.text("target") == "note") "note" else "daily"
                    Choice(
                        label = R.string.home_target_label,
                        selected = target,
                        options = listOf("daily" to R.string.home_target_daily, "note" to R.string.home_target_note),
                    ) { viewModel.setOption(widget, "target", it) }
                    if (target == "note") TextOption(widget, "note", R.string.home_note_label, "Inbox", viewModel)
                }
                WidgetKinds.RECENT ->
                    Choice(
                        label = R.string.home_count_label,
                        selected = (widget.int("count") ?: 8L).toString(),
                        options = listOf("5", "8", "12", "20").map { it to null },
                    ) { viewModel.setOption(widget, "count", it) }
                else -> Muted(stringResource(R.string.home_settings_none))
            }
            TextButton(onClick = viewModel::closeSettings, modifier = Modifier.align(Alignment.End).heightIn(min = Touch)) {
                Text(stringResource(R.string.home_done))
            }
        }
    }
}

/** Výběr jedné z hodnot; volba se uloží hned. [options] = hodnota a text (`null` = hodnota). */
@Composable
private fun Choice(label: Int, selected: String, options: List<Pair<String, Int?>>, onSelect: (String) -> Unit) {
    val palette = LocalSamarPalette.current
    Column(Modifier.selectableGroup()) {
        Text(stringResource(label), style = MaterialTheme.typography.labelLarge, color = palette.muted)
        for ((value, text) in options) {
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = Touch)
                        .selectable(selected = value == selected, role = Role.RadioButton, onClick = { onSelect(value) }),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = value == selected, onClick = null)
                Spacer(Modifier.width(12.dp))
                Text(text?.let { stringResource(it) } ?: value, color = palette.fg)
            }
        }
    }
}

/** Textová volba; uloží se tlačítkem „Použít“ nebo klávesou Hotovo. */
@Composable
private fun TextOption(widget: DashboardWidget, key: String, label: Int, example: String, viewModel: HomeViewModel) {
    var value by remember(widget.index, key, widget.text(key)) { mutableStateOf(widget.text(key)) }
    val apply = { viewModel.setOption(widget, key, value.trim()) }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        OutlinedTextField(
            value = value,
            onValueChange = { value = it },
            label = { Text(stringResource(label)) },
            placeholder = { if (example.isNotEmpty()) Text(example) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { apply() }),
            modifier = Modifier.fillMaxWidth(),
        )
        if (value.trim() != widget.text(key)) {
            TextButton(onClick = apply, modifier = Modifier.align(Alignment.End).heightIn(min = Touch)) {
                Text(stringResource(R.string.home_settings_apply))
            }
        }
    }
}
