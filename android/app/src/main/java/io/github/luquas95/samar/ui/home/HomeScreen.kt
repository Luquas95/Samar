@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.home

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardWidget
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.common.HintIconButton
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.tasks.CalendarDialogs
import io.github.luquas95.samar.ui.tasks.CalendarEvent
import io.github.luquas95.samar.ui.tasks.CalendarViewModel
import io.github.luquas95.samar.ui.tasks.messageText
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.FootBandLayout
import io.github.luquas95.samar.ui.theme.SamarAlertDialog
import io.github.luquas95.samar.ui.theme.SkinSpot
import io.github.luquas95.samar.ui.theme.skinArt
import io.github.luquas95.samar.ui.theme.themeGlow
import kotlin.math.roundToInt
import io.github.luquas95.samar.ui.theme.SamarDropdownMenu
import io.github.luquas95.samar.ui.common.Tips

/** Nejmenší dotykový cíl (Material, 48 dp). */
private val Touch: Dp = 48.dp

/** Okraj plochy. */
private val Margin: Dp = 16.dp

/**
 * Plocha Domů s widgety (ADR 0058, etapa 3 nového vzhledu): na tabletu mřížka se stejnými
 * sloupci a rozpětím jako na počítači, na telefonu dlaždice pod sebou v pořadí čtení. Režim úprav
 * (tlačítko „Upravit plochu“): přidat, odebrat, přesunout (dlouhý stisk a tažení nebo tlačítka),
 * změnit velikost (tablet), vrátit výchozí. Rozložení čte a zapisuje jádro.
 */
@Composable
fun HomeScreen(
    title: String,
    hasVault: Boolean,
    onNavigate: (Route) -> Unit,
    onNewNote: () -> Unit,
) {
    val app = samarApp()
    val viewModel: HomeViewModel = viewModel(factory = HomeViewModel.factory(app))
    val calendar: CalendarViewModel = viewModel(factory = CalendarViewModel.factory(app))
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val calendarState by calendar.uiState.collectAsStateWithLifecycle()
    val navigate by rememberUpdatedState(onNavigate)
    val snackbar = remember { SnackbarHostState() }

    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is HomeEvent.OpenNote -> navigate(Route.Editor(event.path, event.line))
                is HomeEvent.OpenSearch -> navigate(Route.Search(event.query))
                HomeEvent.OpenTasks -> navigate(Route.Tasks)
            }
        }
    }
    LaunchedEffect(calendar) {
        calendar.events.collect { event ->
            when (event) {
                is CalendarEvent.OpenNote -> navigate(Route.Editor(event.path, event.line, write = event.created, cursor = event.cursor))
            }
        }
    }
    LifecycleResumeEffect(viewModel) {
        viewModel.onResume()
        calendar.onResume()
        onPauseOrDispose { }
    }
    BackHandler(enabled = state.editing) { viewModel.setEditing(false) }

    val notice = state.notice
    val noticeText = notice?.let { noticeText(it) }
    LaunchedEffect(notice) {
        if (noticeText != null) {
            snackbar.showSnackbar(noticeText)
            viewModel.noticeShown()
        }
    }
    val calendarMessage = calendarState.message
    val calendarText = calendarMessage?.let { messageText(it) }
    LaunchedEffect(calendarMessage) {
        if (calendarText != null) {
            snackbar.showSnackbar(calendarText)
            calendar.messageShown()
        }
    }

    Scaffold(
        topBar = {
            if (state.editing) {
                EditingTopBar(viewModel)
            } else {
                TopAppBar(
                    title = { Text(text = title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { TopBarNavigation(onBack = null) },
                    actions = {
                        HintIconButton(
                            icon = Lucide.FileSearch,
                            label = stringResource(R.string.vault_nav_quick_switch),
                            enabled = hasVault,
                            onClick = { onNavigate(Route.QuickSwitch) },
                        )
                        HintIconButton(
                            icon = Lucide.Plus,
                            label = Tips.NEW_NOTE,
                            enabled = hasVault,
                            onClick = onNewNote,
                        )
                        HintIconButton(
                            icon = Lucide.Pencil,
                            label = stringResource(R.string.home_edit),
                            enabled = hasVault && state.board != null,
                            onClick = { viewModel.setEditing(true) },
                        )
                    },
                    colors = samarTopBarColors(),
                )
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize()) {
            if (state.loading || state.busy || calendarState.busy) {
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth().align(Alignment.TopCenter))
            }
            val board = state.shown
            if (board != null) {
                HomeBoard(board = board, state = state, calendar = calendar, viewModel = viewModel, onNewNote = onNewNote)
            }
        }
    }

    if (state.catalogOpen) {
        state.board?.let { CatalogSheet(board = it, query = state.catalogQuery, viewModel = viewModel) }
    }
    state.settingsFor?.let { index ->
        state.board?.widgets?.getOrNull(index)?.let { WidgetSettingsSheet(it, viewModel) }
    }
    if (state.confirmReset) {
        SamarAlertDialog(
            onDismissRequest = viewModel::cancelReset,
            title = { Text(stringResource(R.string.home_reset_title)) },
            text = { Text(stringResource(R.string.home_reset_text)) },
            confirmButton = { TextButton(onClick = viewModel::reset) { Text(stringResource(R.string.home_reset)) } },
            dismissButton = { TextButton(onClick = viewModel::cancelReset) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    CalendarDialogs(calendarState, calendar)
}

@Composable
private fun noticeText(notice: HomeNotice): String =
    when (notice) {
        is HomeNotice.Error ->
            if (notice.message.text == HomeViewModel.QUICK_NO_TARGET) {
                stringResource(R.string.home_quick_no_target)
            } else {
                messageText(notice.message)
            }
        is HomeNotice.BackedUp -> stringResource(R.string.home_backed_up, notice.path)
        is HomeNotice.Written -> stringResource(R.string.home_quick_written, notice.path)
        is HomeNotice.Full -> pluralStringResource(R.plurals.home_full, notice.max, notice.max)
    }

@Composable
private fun EditingTopBar(viewModel: HomeViewModel) {
    TopAppBar(
        title = {
            Text(
                text = stringResource(R.string.home_editing_title),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        },
        navigationIcon = {
            HintIconButton(
                icon = Lucide.X,
                label = Tips.HOME_EDIT_DONE,
                onClick = { viewModel.setEditing(false) },
            )
        },
        actions = {
            HintIconButton(
                icon = Lucide.Plus,
                label = stringResource(R.string.home_add_widget),
                onClick = viewModel::openCatalog,
            )
            HintIconButton(
                icon = Lucide.Undo,
                label = Tips.HOME_RESET,
                onClick = viewModel::askReset,
            )
            TextButton(
                onClick = { viewModel.setEditing(false) },
                modifier = Modifier.heightIn(min = Touch),
            ) {
                Text(stringResource(R.string.home_done))
            }
        },
        colors = samarTopBarColors(),
    )
}

/** Hlavička s datem a souhrnem, dlaždice (mřížka nebo pod sebou) a krajina skinu dole. */
@Composable
private fun HomeBoard(
    board: Dashboard,
    state: HomeUiState,
    calendar: CalendarViewModel,
    viewModel: HomeViewModel,
    onNewNote: () -> Unit,
) {
    val palette = LocalSamarPalette.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val width = maxWidth - Margin * 2
        val grid = HomeLayout.isGrid(width.value)
        if (board.widgets.isEmpty() && !state.editing) {
            EmptyHome(state, viewModel, onNewNote)
            return@BoxWithConstraints
        }
        // Krajina skinu (UFO) pod dlaždicemi: celá vidět, nikdy přes dlaždice (FootBandLayout).
        val band = if (state.editing) null else skinArt(if (grid) SkinSpot.HOME_BAND_WIDE else SkinSpot.HOME_BAND_NARROW)
        FootBandLayout(
            band = band,
            viewport = constraints.maxHeight,
            modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        ) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(Margin),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                HomeHeader(state)
                board.error?.let { reason ->
                    Text(
                        text = stringResource(R.string.home_corrupt, reason),
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.warning,
                    )
                }
                if (state.editing) {
                    Text(
                        text = stringResource(if (grid) R.string.home_edit_help_grid else R.string.home_edit_help_stack),
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.muted,
                    )
                }
                val tile: @Composable (DashboardWidget, Modifier, TileControls) -> Unit = { widget, modifier, controls ->
                    WidgetTile(widget, state, calendar, viewModel, controls, modifier)
                }
                if (grid) {
                    DashboardGrid(board, state, viewModel, width, tile)
                } else {
                    DashboardStack(board, state, viewModel, tile)
                }
            }
        }
    }
}

/** Datum („Pondělí 21. prosince“) a souhrn dne jako na počítači. */
@Composable
private fun HomeHeader(state: HomeUiState) {
    val palette = LocalSamarPalette.current
    val weekdays = stringArrayResource(R.array.tasks_weekdays_full)
    val months = stringArrayResource(R.array.tasks_months_genitive)
    val day = state.today
    val weekday = weekdays.getOrElse(day.dayOfWeek.value - 1) { "" }.replaceFirstChar { it.uppercase() }
    val date = stringResource(R.string.home_date, weekday, day.dayOfMonth, months.getOrElse(day.monthValue - 1) { "" })
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            text = date,
            style = MaterialTheme.typography.headlineSmall,
            color = palette.heading,
            modifier = Modifier.semantics { heading() },
        )
        val edited = pluralStringResource(R.plurals.home_summary_edited, state.editedYesterday, state.editedYesterday)
        val tasks = state.tasksToday
        val summary =
            if (tasks != null) {
                stringResource(
                    R.string.home_summary_join,
                    pluralStringResource(R.plurals.home_summary_tasks, tasks, tasks),
                    edited,
                )
            } else {
                edited
            }
        Text(text = summary, style = MaterialTheme.typography.bodyMedium, color = palette.muted)
    }
}

/** Prázdná plocha: talíř skinu (UFO), text a „Upravit plochu“. */
@Composable
private fun EmptyHome(state: HomeUiState, viewModel: HomeViewModel, onNewNote: () -> Unit) {
    val palette = LocalSamarPalette.current
    io.github.luquas95.samar.ui.theme.ArtLayout(
        hero = skinArt(SkinSpot.EMPTY_HOME),
        bandWide = skinArt(SkinSpot.HOME_BAND_WIDE),
        bandNarrow = skinArt(SkinSpot.HOME_BAND_NARROW),
        modifier = Modifier.fillMaxSize(),
    ) {
        Column(
            modifier = Modifier.padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            HomeHeader(state)
            Text(
                text = stringResource(R.string.home_empty),
                style = MaterialTheme.typography.bodyMedium,
                color = palette.muted,
            )
            Button(
                onClick = { viewModel.setEditing(true) },
                shape = MaterialTheme.shapes.small,
                modifier = Modifier.heightIn(min = Touch).themeGlow(cornerRadius = 8.dp),
            ) {
                Text(stringResource(R.string.home_edit))
            }
            TextButton(onClick = onNewNote, modifier = Modifier.heightIn(min = Touch)) {
                Text(stringResource(R.string.vault_action_new_note))
            }
        }
    }
}

/** Ovládání dlaždice v režimu úprav podle rozložení. */
data class TileControls(
    val grid: Boolean,
    val canMoveUp: Boolean,
    val canMoveDown: Boolean,
    val position: Int,
    val count: Int,
    /** Gesto přesunu (dlouhý stisk a tažení) na hlavičce i těle dlaždice. */
    val dragModifier: Modifier = Modifier,
    /** Gesto změny velikosti (roh vpravo dole, jen mřížka). */
    val resizeModifier: Modifier? = null,
    val dragging: Boolean = false,
    /** Výška podle obsahu (seznam pod sebou, [HomeLists.wrapsInStack]), ne pevná. */
    val wrap: Boolean = false,
)

// --- Mřížka (tablet) ---------------------------------------------------------------------------

@Composable
private fun DashboardGrid(
    board: Dashboard,
    state: HomeUiState,
    viewModel: HomeViewModel,
    width: Dp,
    tile: @Composable (DashboardWidget, Modifier, TileControls) -> Unit,
) {
    val density = LocalDensity.current
    val motion = LocalMotion.current
    val gap = HomeLayout.gap(state.editing)
    val cell = HomeLayout.cellWidth(width.value, board.columns, gap)
    val stepX = with(density) { (cell + gap).dp.toPx() }
    val stepY = with(density) { (HomeLayout.ROW_DP + gap).dp.toPx() }
    val saved = state.board ?: board
    Box(Modifier.fillMaxWidth().height(HomeLayout.gridHeight(board.rows, state.editing).dp)) {
        val drag = state.drag
        // Kam dlaždice padne (náhled jádra), pod taženou dlaždicí.
        if (drag != null) {
            board.widgets.getOrNull(drag.index)?.let { target ->
                Surface(
                    shape = MaterialTheme.shapes.medium,
                    color = LocalSamarPalette.current.selection.copy(alpha = 0.35f),
                    border = BorderStroke(1.dp, LocalSamarPalette.current.accent),
                    modifier =
                        Modifier
                            .offset((target.x * (cell + gap)).dp, (target.y * (HomeLayout.ROW_DP + gap)).dp)
                            .size(
                                HomeLayout.span(target.w, cell, gap).dp,
                                HomeLayout.span(target.h, HomeLayout.ROW_DP, gap).dp,
                            ),
                ) {}
            }
        }
        for (widget in board.widgets) {
            key(widget.index) {
                val dragging = drag?.index == widget.index
                // Tažená dlaždice jde za prstem z uložené polohy, ostatní uhýbají podle náhledu.
                val base = if (dragging) saved.widgets.getOrNull(widget.index) ?: widget else widget
                var finger by remember { mutableStateOf(Offset.Zero) }
                val x by animateDpAsState((base.x * (cell + gap)).dp, motion.spec(), label = "x")
                val y by animateDpAsState((base.y * (HomeLayout.ROW_DP + gap)).dp, motion.spec(), label = "y")
                val w by animateDpAsState(HomeLayout.span(base.w, cell, gap).dp, motion.spec(), label = "w")
                val h by animateDpAsState(HomeLayout.span(base.h, HomeLayout.ROW_DP, gap).dp, motion.spec(), label = "h")
                val current by rememberUpdatedState(widget)
                val resizing = dragging && drag.grab == Grab.RESIZE
                val moving = dragging && drag.grab == Grab.MOVE
                val extraW = if (resizing) with(density) { finger.x.toDp() } else 0.dp
                val extraH = if (resizing) with(density) { finger.y.toDp() } else 0.dp
                val dragModifier =
                    if (state.editing) {
                        Modifier.pointerInput(widget.index, stepX, stepY) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = {
                                    finger = Offset.Zero
                                    viewModel.dragStart(current, Grab.MOVE)
                                },
                                onDrag = { change, amount ->
                                    change.consume()
                                    finger += amount
                                    viewModel.dragTo(HomeLayout.cells(finger.x, stepX), HomeLayout.cells(finger.y, stepY))
                                },
                                onDragEnd = {
                                    finger = Offset.Zero
                                    viewModel.dragEnd()
                                },
                                onDragCancel = {
                                    finger = Offset.Zero
                                    viewModel.dragCancel()
                                },
                            )
                        }
                    } else {
                        Modifier
                    }
                val resizeModifier =
                    Modifier.pointerInput(widget.index, stepX, stepY) {
                        detectDragGestures(
                            onDragStart = {
                                finger = Offset.Zero
                                viewModel.dragStart(current, Grab.RESIZE)
                            },
                            onDrag = { change, amount ->
                                change.consume()
                                finger += amount
                                viewModel.dragTo(HomeLayout.cells(finger.x, stepX), HomeLayout.cells(finger.y, stepY))
                            },
                            onDragEnd = {
                                finger = Offset.Zero
                                viewModel.dragEnd()
                            },
                            onDragCancel = {
                                finger = Offset.Zero
                                viewModel.dragCancel()
                            },
                        )
                    }
                val position = HomeEdits.position(saved, widget.index)
                tile(
                    widget,
                    Modifier
                        .offset { IntOffset(x.roundToPx(), y.roundToPx()) }
                        .then(if (moving) Modifier.offset { IntOffset(finger.x.roundToInt(), finger.y.roundToInt()) } else Modifier)
                        .size((w + extraW).coerceAtLeast(Touch), (h + extraH).coerceAtLeast(Touch))
                        .graphicsLayer { if (dragging) shadowElevation = 12f },
                    TileControls(
                        grid = true,
                        canMoveUp = position > 0,
                        canMoveDown = position in 0 until saved.order.size - 1,
                        position = position,
                        count = saved.order.size,
                        dragModifier = dragModifier,
                        resizeModifier = resizeModifier,
                        dragging = dragging,
                    ),
                )
            }
        }
    }
}

// --- Pod sebou (telefon) -----------------------------------------------------------------------

@Composable
private fun DashboardStack(
    board: Dashboard,
    state: HomeUiState,
    viewModel: HomeViewModel,
    tile: @Composable (DashboardWidget, Modifier, TileControls) -> Unit,
) {
    val density = LocalDensity.current
    val motion = LocalMotion.current
    val gap = HomeLayout.gap(state.editing)
    val ordered = board.order.mapNotNull { board.widgets.getOrNull(it) }
    // Dlaždice se seznamem mají výšku podle obsahu; pro přesun tažením se berou změřené výšky.
    val measured = remember { mutableStateMapOf<Int, Int>() }
    val gapPx = with(density) { gap.dp.toPx() }
    val heights =
        ordered.map { widget ->
            measured[widget.index]?.let { it + gapPx }
                ?: with(density) { (HomeLayout.span(HomeLayout.stackedRows(widget.h), HomeLayout.ROW_DP, gap) + gap).dp.toPx() }
        }
    var from by remember { mutableIntStateOf(-1) }
    var offset by remember { mutableFloatStateOf(0f) }
    val target = if (from >= 0) HomeEdits.stackedTarget(heights, from, offset) else -1
    Column(verticalArrangement = Arrangement.spacedBy(gap.dp)) {
        ordered.forEachIndexed { position, widget ->
            key(widget.index) {
                val current by rememberUpdatedState(widget)
                val currentPosition by rememberUpdatedState(position)
                val dragging = from == position
                // Sousedé tažené dlaždice uhnou o její výšku.
                val shift =
                    when {
                        from < 0 || dragging -> 0f
                        from < target && position in (from + 1)..target -> -heights[from]
                        target < from && position in target until from -> heights[from]
                        else -> 0f
                    }
                val animatedShift by androidx.compose.animation.core.animateFloatAsState(shift, motion.spec(), label = "posun")
                val dragModifier =
                    if (state.editing) {
                        Modifier.pointerInput(widget.index) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = {
                                    from = currentPosition
                                    offset = 0f
                                },
                                onDrag = { change, amount ->
                                    change.consume()
                                    offset += amount.y
                                },
                                onDragEnd = {
                                    val drop = HomeEdits.stackedTarget(heights, from, offset)
                                    val moved = from
                                    from = -1
                                    offset = 0f
                                    if (drop != moved) viewModel.reorderTo(current, drop)
                                },
                                onDragCancel = {
                                    from = -1
                                    offset = 0f
                                },
                            )
                        }
                    } else {
                        Modifier
                    }
                val rows = HomeLayout.stackedRows(widget.h)
                val wrap = state.content[widget.index]?.let(HomeLists::wrapsInStack) == true
                val height =
                    if (wrap) {
                        Modifier.heightIn(min = HomeLayout.span(HomeLayout.STACK_MIN_ROWS, HomeLayout.ROW_DP, gap).dp)
                    } else {
                        Modifier.height(HomeLayout.span(rows, HomeLayout.ROW_DP, gap).dp)
                    }
                tile(
                    widget,
                    Modifier
                        .fillMaxWidth()
                        .then(height)
                        .onSizeChanged { measured[widget.index] = it.height }
                        .graphicsLayer {
                            translationY = if (dragging) offset else animatedShift
                            if (dragging) shadowElevation = 12f
                        },
                    TileControls(
                        grid = false,
                        canMoveUp = position > 0,
                        canMoveDown = position < ordered.size - 1,
                        position = position,
                        count = ordered.size,
                        dragModifier = dragModifier,
                        dragging = dragging,
                        wrap = wrap,
                    ),
                )
            }
        }
    }
}

// --- Dlaždice ----------------------------------------------------------------------------------

@Composable
private fun WidgetTile(
    widget: DashboardWidget,
    state: HomeUiState,
    calendar: CalendarViewModel,
    viewModel: HomeViewModel,
    controls: TileControls,
    modifier: Modifier,
) {
    val palette = LocalSamarPalette.current
    val editing = state.editing
    val content = state.content[widget.index] ?: WidgetContent.Loading
    val title = tileTitle(widget, content)
    val moveUp = stringResource(R.string.home_move_up)
    val moveDown = stringResource(R.string.home_move_down)
    val remove = Tips.HOME_WIDGET_REMOVE
    val settings = stringResource(R.string.home_widget_settings)
    val wider = stringResource(R.string.home_wider)
    val narrower = stringResource(R.string.home_narrower)
    val taller = stringResource(R.string.home_taller)
    val shorter = stringResource(R.string.home_shorter)
    val tileState =
        if (controls.grid) {
            stringResource(R.string.home_tile_state, widget.x + 1, widget.y + 1, widget.w, widget.h)
        } else {
            stringResource(R.string.home_tile_position, controls.position + 1, controls.count)
        }
    val hasSettings = widget.known && widget.kind in WidgetKinds.WITH_SETTINGS
    Surface(
        shape = MaterialTheme.shapes.medium,
        color = palette.surface,
        border = BorderStroke(if (controls.dragging) 2.dp else 1.dp, if (controls.dragging || editing) palette.accent else palette.border),
        modifier =
            modifier
                .then(controls.dragModifier)
                .semantics {
                    if (editing) {
                        stateDescription = tileState
                        customActions =
                            buildList {
                                if (controls.canMoveUp) add(CustomAccessibilityAction(moveUp) { viewModel.moveBy(widget, -1); true })
                                if (controls.canMoveDown) add(CustomAccessibilityAction(moveDown) { viewModel.moveBy(widget, 1); true })
                                if (controls.grid) {
                                    add(CustomAccessibilityAction(wider) { viewModel.resizeBy(widget, 1, 0); true })
                                    add(CustomAccessibilityAction(narrower) { viewModel.resizeBy(widget, -1, 0); true })
                                    add(CustomAccessibilityAction(taller) { viewModel.resizeBy(widget, 0, 1); true })
                                    add(CustomAccessibilityAction(shorter) { viewModel.resizeBy(widget, 0, -1); true })
                                }
                                if (hasSettings) add(CustomAccessibilityAction(settings) { viewModel.openSettings(widget.index); true })
                                add(CustomAccessibilityAction(remove) { viewModel.remove(widget); true })
                            }
                    }
                },
    ) {
        val fill = if (controls.wrap) Modifier.fillMaxWidth() else Modifier.fillMaxSize()
        Box(fill) {
            Column(fill) {
                Row(
                    modifier = Modifier.fillMaxWidth().heightIn(min = Touch).padding(start = 12.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (editing) {
                        Icon(
                            Lucide.ArrowUpDown,
                            contentDescription = stringResource(R.string.home_drag_handle),
                            tint = palette.muted,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(Modifier.width(8.dp))
                    }
                    Text(
                        text = title,
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.heading,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f).semantics { heading() },
                    )
                    if (editing) {
                        if (!controls.grid) {
                            HintIconButton(
                                icon = Lucide.ChevronUp,
                                label = moveUp,
                                enabled = controls.canMoveUp,
                                onClick = { viewModel.moveBy(widget, -1) },
                            )
                            HintIconButton(
                                icon = Lucide.ChevronDown,
                                label = moveDown,
                                enabled = controls.canMoveDown,
                                onClick = { viewModel.moveBy(widget, 1) },
                            )
                        }
                        TileMenu(widget, controls, hasSettings, viewModel)
                        HintIconButton(icon = Lucide.X, label = remove, onClick = { viewModel.remove(widget) })
                    }
                }
                Box(
                    modifier =
                        Modifier
                            .then(if (controls.wrap) Modifier else Modifier.weight(1f))
                            .fillMaxWidth()
                            .padding(start = 12.dp, end = 12.dp, bottom = 8.dp)
                            .alpha(if (editing) 0.7f else 1f),
                ) {
                    WidgetBody(widget, content, state, calendar, viewModel, stacked = !controls.grid)
                }
            }
            val resize = controls.resizeModifier
            if (editing && resize != null) {
                val label = Tips.HOME_WIDGET_RESIZE
                Box(
                    modifier =
                        Modifier
                            .align(Alignment.BottomEnd)
                            .size(Touch)
                            .then(resize)
                            .semantics { contentDescription = label },
                    contentAlignment = Alignment.BottomEnd,
                ) {
                    val color = palette.accent
                    Canvas(Modifier.padding(6.dp).size(14.dp)) {
                        val path =
                            Path().apply {
                                moveTo(size.width, 0f)
                                lineTo(size.width, size.height)
                                lineTo(0f, size.height)
                                close()
                            }
                        drawPath(path, color)
                    }
                }
            }
        }
    }
}

/** Nabídka ⋮ dlaždice v režimu úprav: pořadí, velikost (mřížka), nastavení. */
@Composable
private fun TileMenu(widget: DashboardWidget, controls: TileControls, hasSettings: Boolean, viewModel: HomeViewModel) {
    var open by remember { mutableStateOf(false) }
    Box {
        HintIconButton(
            icon = Lucide.EllipsisVertical,
            label = stringResource(R.string.home_widget_menu),
            onClick = { open = true },
        )
        SamarDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            @Composable
            fun item(label: Int, enabled: Boolean = true, action: () -> Unit) {
                DropdownMenuItem(
                    text = { Text(stringResource(label)) },
                    enabled = enabled,
                    onClick = {
                        open = false
                        action()
                    },
                    modifier = Modifier.heightIn(min = Touch),
                )
            }
            if (controls.grid) {
                item(R.string.home_move_up, controls.canMoveUp) { viewModel.moveBy(widget, -1) }
                item(R.string.home_move_down, controls.canMoveDown) { viewModel.moveBy(widget, 1) }
                item(R.string.home_wider) { viewModel.resizeBy(widget, 1, 0) }
                item(R.string.home_narrower, widget.w > widget.minW) { viewModel.resizeBy(widget, -1, 0) }
                item(R.string.home_taller) { viewModel.resizeBy(widget, 0, 1) }
                item(R.string.home_shorter, widget.h > widget.minH) { viewModel.resizeBy(widget, 0, -1) }
            }
            if (hasSettings) item(R.string.home_widget_settings) { viewModel.openSettings(widget.index) }
            item(R.string.home_widget_remove) { viewModel.remove(widget) }
        }
    }
}

/** Titulek dlaždice: z jádra, u bloku s jazykem a u grafu se středem (jádro je bez obsahu nezná). */
@Composable
private fun tileTitle(widget: DashboardWidget, content: WidgetContent): String {
    if (content is WidgetContent.Graph) {
        val title = content.graph.title.ifBlank { null }
        if (content.graph.center != null && title != null) return stringResource(R.string.home_graph_title, title)
    }
    if (content is WidgetContent.Block) {
        val language = content.block?.language?.ifBlank { null }
        if (language != null) return stringResource(R.string.home_block_title, language)
    }
    return widget.title.ifBlank { widget.kind }
}
