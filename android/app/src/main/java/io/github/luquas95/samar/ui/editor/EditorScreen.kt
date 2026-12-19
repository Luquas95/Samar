package io.github.luquas95.samar.ui.editor

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Create
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.NoteHeading
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.common.hintOf
import io.github.luquas95.samar.ui.common.openExternally
import io.github.luquas95.samar.ui.common.shareFile
import io.github.luquas95.samar.ui.common.sharedCacheDir
import io.github.luquas95.samar.ui.reading.ReadingView
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Šířka okna, od které je panel informací vedle textu (tablet), ne v listu. */
private val WIDE_LAYOUT = 840.dp

/** Navigace z editoru do ostatních obrazovek (řeší [editorGraph]). */
internal class EditorNavigationActions(
    val back: () -> Unit,
    val openNote: (path: String, line: Int?) -> Unit,
    val openTag: (tag: String) -> Unit,
    val openLinks: (path: String) -> Unit,
    val insertTemplate: (path: String) -> Unit,
    val openHistory: (path: String) -> Unit = {},
    val openPalette: (path: String) -> Unit = {},
)

/** Zapnuté funkce editoru podle modulů vaultu (ADR 0009); vypnutý modul se nevykresluje. */
internal data class EditorFeatures(
    val tasks: Boolean = true,
    val math: Boolean = true,
    val mermaid: Boolean = true,
    val outline: Boolean = true,
    val properties: Boolean = true,
    val tables: Boolean = true,
    val highlight: Boolean = true,
    val toolbar: Boolean = true,
    val wordCount: Boolean = true,
    val templates: Boolean = true,
    val history: Boolean = true,
    val export: Boolean = true,
) {
    /** Nástroje lišty, které patří vypnutým modulům. */
    val hiddenTools: Set<EditorTool>
        get() =
            buildSet {
                if (!tasks) add(EditorTool.TASK)
                if (!tables) add(EditorTool.TABLE)
                if (!math) add(EditorTool.MATH)
                if (!highlight) add(EditorTool.HIGHLIGHT)
            }

    /** Je příkaz palety dostupný? */
    fun allows(command: EditorCommand): Boolean =
        when (command) {
            EditorCommand.OUTLINE -> outline
            EditorCommand.HISTORY -> history
            EditorCommand.TEMPLATE -> templates
            EditorCommand.PROPERTIES -> properties
            EditorCommand.EXPORT_HTML, EditorCommand.EXPORT_PDF -> export
            else -> true
        }

    companion object {
        fun of(enabled: Set<String>?): EditorFeatures {
            fun on(id: String) = ModuleIds.on(enabled, id)
            return EditorFeatures(
                tasks = on(ModuleIds.TASKS),
                math = on(ModuleIds.MATH),
                mermaid = on(ModuleIds.MERMAID),
                outline = on(ModuleIds.OUTLINE),
                properties = on(ModuleIds.PROPERTIES),
                tables = on(ModuleIds.TABLES),
                highlight = on(ModuleIds.HIGHLIGHTR),
                toolbar = on(ModuleIds.EDIT_TOOLBAR),
                wordCount = on(ModuleIds.WORD_COUNT),
                templates = on(ModuleIds.TEMPLATES),
                history = on(ModuleIds.HISTORY),
                export = on(ModuleIds.EXPORT),
            )
        }
    }
}

/** Jméno souboru z výběru dokumentu ([OpenableColumns.DISPLAY_NAME]), jinak poslední část adresy. */
private fun displayName(context: android.content.Context, uri: Uri): String {
    val fromProvider =
        try {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
        } catch (error: SecurityException) {
            null
        } catch (error: IllegalArgumentException) {
            null
        }
    return fromProvider?.takeIf { it.isNotBlank() } ?: uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() } ?: "priloha"
}

/** Zkopíruje vybraný dokument do dočasného souboru (jádro čte jen cesty). `null` = nejde číst. */
private fun copyToCache(context: android.content.Context, uri: Uri): File? =
    try {
        val dir = File(context.cacheDir, "attachments").apply { mkdirs() }
        val target = File.createTempFile("import", ".bin", dir)
        val input = context.contentResolver.openInputStream(uri)
        if (input == null) {
            target.delete()
            null
        } else {
            input.use { source -> target.outputStream().use { source.copyTo(it) } }
            target
        }
    } catch (error: IOException) {
        null
    } catch (error: SecurityException) {
        null
    }

/** Text chyby jádra s radou ([hintOf]); chybějící soubor česky, ne syrovou hláškou systému. */
private fun errorText(context: android.content.Context, error: SamarException): String {
    if (isMissingFile(error)) return context.getString(R.string.editor_error_missing)
    val hint = hintOf(error)?.let { context.getString(it) }
    return if (hint == null) error.message.orEmpty() else "${error.message.orEmpty()} $hint"
}

/**
 * Editor poznámky: horní lišta, hledání, vlastnosti, text se zvýrazněním a náhledy, návrhy
 * doplňování a lišta nástrojů nad klávesnicí. Na širokém displeji je panel informací vpravo.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun EditorScreen(
    viewModel: EditorViewModel,
    navigation: EditorNavigationActions,
    command: EditorCommand? = null,
    onCommandConsumed: () -> Unit = {},
) {
    val ui by viewModel.ui.collectAsStateWithLifecycle()
    val enabledModules by samarApp().vaultManager.modules.collectAsStateWithLifecycle()
    val features = remember(enabledModules) { EditorFeatures.of(enabledModules) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    // Texty zpráv bere sběr událostí níže; po změně konfigurace (jazyk) vezme aktuální zdroje.
    val resources by rememberUpdatedState(LocalResources.current)
    val uriHandler = LocalUriHandler.current
    val snackbar = remember { SnackbarHostState() }
    val tableHeader = stringResource(R.string.editor_table_header)
    val currentNavigation by rememberUpdatedState(navigation)
    var menuOpen by remember { mutableStateOf(false) }

    // Téma HTML čtení podle palety (AMOLED černá = tmavé).
    val palette = LocalSamarPalette.current
    LaunchedEffect(palette) { viewModel.setReadingTheme(palette.isDark, palette.fg.toArgb()) }

    // Výběr přílohy: kopie do mezipaměti mimo hlavní vlákno, pak jádro uloží do složky příloh.
    val attachmentPicker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            if (uri == null) return@rememberLauncherForActivityResult
            scope.launch {
                val picked =
                    withContext(Dispatchers.IO) {
                        copyToCache(context, uri)?.let { it to displayName(context, uri) }
                    }
                if (picked == null) viewModel.attachmentFailed() else viewModel.insertAttachment(picked.first, picked.second)
            }
        }

    fun runCommand(cmd: EditorCommand) {
        if (!features.allows(cmd)) return
        when (cmd) {
            EditorCommand.OUTLINE -> viewModel.openOutline()
            EditorCommand.READING -> viewModel.toggleReading()
            EditorCommand.HISTORY -> {
                viewModel.flush()
                currentNavigation.openHistory(viewModel.path)
            }
            EditorCommand.LINKS -> {
                viewModel.flush()
                currentNavigation.openLinks(viewModel.path)
            }
            EditorCommand.TEMPLATE -> {
                viewModel.flush()
                currentNavigation.insertTemplate(viewModel.path)
            }
            EditorCommand.FIND -> if (!ui.reading) viewModel.openFind()
            EditorCommand.PROPERTIES -> viewModel.togglePropertiesExpanded()
            EditorCommand.INFO -> viewModel.openInfo()
            EditorCommand.EXPORT_HTML, EditorCommand.EXPORT_PDF -> viewModel.export(cmd, sharedCacheDir(context))
            EditorCommand.SHARE_TEXT -> viewModel.shareText()
            EditorCommand.ATTACHMENT -> viewModel.pickAttachment()
        }
    }
    LaunchedEffect(command) {
        val cmd = command ?: return@LaunchedEffect
        onCommandConsumed()
        runCommand(cmd)
    }

    // Kotva posunu se čte jednou za složení (po otočení obrazovky je složení nové), ale až po
    // načtení poznámky: kotvu poslední poznámky (po ukončení procesu) zapíše teprve `load()`.
    val ready = ui.phase == EditorPhase.READY
    val restoreAnchor = remember(ready) { if (ready) viewModel.anchor() else null }

    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { viewModel.flush() }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { viewModel.onResume() }

    LaunchedEffect(viewModel) {
        viewModel.events.collect { event ->
            when (event) {
                is EditorEvent.OpenNote -> currentNavigation.openNote(event.path, event.line)
                is EditorEvent.OpenTag -> currentNavigation.openTag(event.tag)
                is EditorEvent.OpenAttachment ->
                    if (!openExternally(context, event.absolutePath, resources.getString(R.string.editor_open_with))) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_attachment, event.path))
                    }
                is EditorEvent.OpenUrl ->
                    try {
                        uriHandler.openUri(event.url)
                    } catch (error: ActivityNotFoundException) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_link_failed))
                    } catch (error: IllegalArgumentException) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_link_failed))
                    }
                EditorEvent.Close -> currentNavigation.back()
                is EditorEvent.ShareText -> {
                    val send =
                        Intent(Intent.ACTION_SEND).apply {
                            type = "text/plain"
                            putExtra(Intent.EXTRA_TEXT, event.text)
                            putExtra(Intent.EXTRA_SUBJECT, event.subject)
                        }
                    try {
                        context.startActivity(Intent.createChooser(send, resources.getString(R.string.editor_share_title)))
                    } catch (error: ActivityNotFoundException) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_share_failed))
                    }
                }
                is EditorEvent.ShareFile ->
                    if (!shareFile(context, event.file, event.mime, resources.getString(R.string.editor_share_title))) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_share_failed))
                    }
                EditorEvent.PickAttachment ->
                    try {
                        attachmentPicker.launch(arrayOf("*/*"))
                    } catch (error: ActivityNotFoundException) {
                        snackbar.showSnackbar(resources.getString(R.string.editor_attachment_failed))
                    }
                is EditorEvent.Message -> snackbar.showSnackbar(resources.getString(event.text, *event.args.toTypedArray()))
                is EditorEvent.Error -> snackbar.showSnackbar(errorText(context, event.error))
            }
        }
    }

    fun leave() {
        viewModel.flush()
        currentNavigation.back()
    }

    val backAction =
        editorBackAction(
            reading = ui.reading,
            findOpen = viewModel.find.open,
            completionShown = ui.completion != null,
            outlineOpen = ui.outlineOpen,
        )
    BackHandler(enabled = backAction != EditorBackAction.NONE) {
        when (backAction) {
            EditorBackAction.DISMISS_COMPLETION -> viewModel.dismissCompletion()
            EditorBackAction.CLOSE_FIND -> viewModel.closeFind()
            EditorBackAction.LEAVE_READING -> viewModel.toggleReading()
            EditorBackAction.LEAVE -> leave()
            EditorBackAction.NONE -> Unit
        }
    }

    val actions =
        remember(viewModel) {
            EditorFieldActions(
                onJumpConsumed = viewModel::consumeJump,
                onAnchorChanged = viewModel::rememberAnchor,
                onToggleTaskLine = viewModel::toggleTaskInLine,
                onOpenLinkInLine = viewModel::openLinkInLine,
                onOpenUrl = viewModel::openUrl,
                onOpenTag = viewModel::openTag,
                onToggleTaskAtCursor = viewModel::toggleTaskAtCursor,
                onOpenLinkAtCursor = viewModel::openLinkAtCursor,
                onFocusChanged = viewModel::setFieldFocused,
            )
        }

    // Informace o poznámce: počty se počítají mimo hlavní vlákno z jedné kopie textu (při
    // otevření panelu).
    val infoStats by produceState<NoteStats?>(null, ui.infoOpen) {
        value = null
        if (!ui.infoOpen) return@produceState
        val text = viewModel.source.snapshot()
        value = withContext(Dispatchers.Default) { noteStats(text, headingsIn(text).size, plainTaskRuns(text)) }
    }
    val stats = infoStats ?: NoteStats(0, 0, 0, 0, 0, 0, 0, 0)

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val wide = maxWidth >= WIDE_LAYOUT
        Scaffold(
            // Okraje systému a klávesnice řeší MainActivity (safeDrawingPadding).
            contentWindowInsets = WindowInsets(0, 0, 0, 0),
            snackbarHost = { SnackbarHost(snackbar) },
            topBar = {
                EditorTopBar(
                    title = noteTitle(viewModel.path),
                    ready = ui.phase == EditorPhase.READY,
                    failed = ui.phase == EditorPhase.FAILED,
                    save = ui.save,
                    conflict = ui.conflict != null,
                    reading = ui.reading,
                    features = features,
                    onReading = viewModel::toggleReading,
                    onCommand = ::runCommand,
                    onPalette = {
                        viewModel.flush()
                        currentNavigation.openPalette(viewModel.path)
                    },
                    menuOpen = menuOpen,
                    onMenu = { menuOpen = it },
                    onBack = ::leave,
                    onFind = viewModel::openFind,
                    onInfo = { if (ui.infoOpen) viewModel.closeInfo() else viewModel.openInfo() },
                    onLinks = {
                        viewModel.flush()
                        currentNavigation.openLinks(viewModel.path)
                    },
                    onTemplate = {
                        viewModel.flush()
                        currentNavigation.insertTemplate(viewModel.path)
                    },
                    onProperties = viewModel::togglePropertiesExpanded,
                    onReload = viewModel::reloadFromDisk,
                    onSave = viewModel::flush,
                )
            },
        ) { padding ->
            Column(modifier = Modifier.padding(padding).fillMaxSize()) {
                if (viewModel.find.open && !ui.reading) {
                    FindReplaceBar(
                        find = viewModel.find,
                        matchCount = viewModel.findCount,
                        onQuery = viewModel::setFindQuery,
                        onReplacement = viewModel::setReplacement,
                        onNext = viewModel::findNext,
                        onPrevious = viewModel::findPrevious,
                        onToggleCase = viewModel::toggleCaseSensitive,
                        onToggleWholeWord = viewModel::toggleWholeWord,
                        onToggleReplace = viewModel::toggleReplace,
                        onReplace = viewModel::replaceCurrent,
                        onReplaceAll = viewModel::replaceAll,
                        onClose = viewModel::closeFind,
                    )
                }
                Row(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    Box(modifier = Modifier.weight(1f).fillMaxHeight()) {
                        val readingContent: @Composable () -> Unit = {
                            val html = ui.readingHtml
                            if (html == null) {
                                CenteredMessage(stringResource(R.string.editor_reading_loading), progress = true)
                            } else {
                                ReadingView(
                                    html = html,
                                    scrollToLine = ui.readingLine,
                                    onScrollConsumed = viewModel::consumeReadingScroll,
                                    onAction = viewModel::onReadingAction,
                                    modifier = Modifier.fillMaxSize(),
                                )
                            }
                        }
                        when (ui.phase) {
                            EditorPhase.WAITING_VAULT -> CenteredMessage(stringResource(R.string.editor_waiting_vault), progress = true)
                            EditorPhase.LOADING -> CenteredMessage(stringResource(R.string.editor_loading), progress = true)
                            EditorPhase.FAILED ->
                                LoadFailed(
                                    message = ui.loadError?.let { errorText(context, it) } ?: stringResource(R.string.editor_error_load),
                                    onRetry = viewModel::retryLoad,
                                    onBack = ::leave,
                                )
                            EditorPhase.READY -> {
                                // Pole zůstává i při čtení (skryté pod ním): návrat do úprav ho znovu
                                // nesází a pozice zůstane, kde byla.
                                EditorField(
                                    source = viewModel.source,
                                    decor = { viewModel.decor },
                                    find = { viewModel.findDecor },
                                    jumpTo = if (ui.reading) null else ui.jump,
                                    restoreAnchor = restoreAnchor,
                                    wrapLines = viewModel.wrapLines,
                                    vaultRoot = viewModel.vaultRoot,
                                    actions = actions,
                                    tasksEnabled = features.tasks,
                                    diagrams = features.mermaid,
                                    formulas = features.math,
                                    hidden = ui.reading,
                                    focusOnStart = true,
                                    header = {
                                        if (features.properties) {
                                            PropertiesPanel(
                                                properties = ui.properties,
                                                expanded = ui.propertiesExpanded,
                                                onToggle = viewModel::togglePropertiesExpanded,
                                                onSet = viewModel::setProperty,
                                            )
                                        }
                                    },
                                )
                                if (ui.reading) readingContent()
                            }
                        }
                    }
                    if (wide && ui.infoOpen) {
                        VerticalDivider(color = LocalSamarPalette.current.border)
                        NoteInfoContent(
                            path = viewModel.path,
                            stats = stats,
                            info = ui.info,
                            showCounts = features.wordCount,
                            onOpenLinks = { currentNavigation.openLinks(viewModel.path) },
                            modifier = Modifier.width(320.dp).fillMaxHeight(),
                        )
                    }
                }
                if (ui.phase == EditorPhase.READY && !ui.reading) {
                    ui.completion?.let { completion -> CompletionStrip(completion, onPick = viewModel::applySuggestion) }
                    if (features.toolbar) {
                        EditorToolbar(
                            canUndo = viewModel.source.canUndo,
                            canRedo = viewModel.source.canRedo,
                            onTool = { viewModel.onTool(it, tableHeader) },
                            hidden = features.hiddenTools,
                        )
                    }
                }
            }
        }

        if (!wide && ui.infoOpen) {
            // Celý panel hned: v polovičním stavu bylo tlačítko „Zobrazit odkazy“ pod navigační lištou.
            val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
            ModalBottomSheet(onDismissRequest = viewModel::closeInfo, sheetState = sheetState) {
                NoteInfoContent(
                    path = viewModel.path,
                    stats = stats,
                    info = ui.info,
                    showCounts = features.wordCount,
                    onOpenLinks = {
                        viewModel.closeInfo()
                        currentNavigation.openLinks(viewModel.path)
                    },
                    modifier = Modifier.fillMaxWidth().navigationBarsPadding(),
                )
            }
        }
    }

    if (ui.outlineOpen) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(onDismissRequest = viewModel::closeOutline, sheetState = sheetState) {
            OutlineContent(
                headings = ui.outline,
                onPick = { viewModel.goToLine(it.line) },
                modifier = Modifier.fillMaxWidth().navigationBarsPadding(),
            )
        }
    }

    ConflictDialog(
        conflict = ui.conflict,
        onOverwrite = viewModel::overwrite,
        onReload = viewModel::reloadFromDisk,
        onClose = viewModel::closeWithoutSaving,
    )
    ui.pendingCreate?.let { target ->
        AlertDialog(
            onDismissRequest = viewModel::dismissCreate,
            title = { Text(stringResource(R.string.editor_create_title)) },
            text = { Text(stringResource(R.string.editor_create_text, noteTitle(target))) },
            confirmButton = { TextButton(onClick = viewModel::confirmCreate) { Text(stringResource(R.string.editor_create_confirm)) } },
            dismissButton = { TextButton(onClick = viewModel::dismissCreate) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** Co udělá systémové Zpět v editoru ([editorBackAction]). */
internal enum class EditorBackAction {
    /** Zavřít lištu návrhů doplňování (jen když pole má fokus, [completionAllowed]). */
    DISMISS_COMPLETION,
    CLOSE_FIND,

    /** Z režimu čtení zpět do úprav. */
    LEAVE_READING,

    /** Odejít z editoru (uložit a vrátit se na předchozí obrazovku). */
    LEAVE,

    /** Zpět obslouží jiný prvek (osnova ve čtení má vlastní spodní panel). */
    NONE,
}

/**
 * Co udělá Zpět: nejdřív zavře návrhy nebo hledání, pak opustí čtení, jinak opustí editor.
 * Odchod z poznámky tak nikdy nespotřebuje skrytý stav: lišta návrhů je vidět, jen když pole má
 * fokus, jinak by Zpět jen zavřel návrhy a poznámka by vypadala, jako by byla v historii dvakrát.
 */
internal fun editorBackAction(reading: Boolean, findOpen: Boolean, completionShown: Boolean, outlineOpen: Boolean): EditorBackAction =
    when {
        completionShown -> EditorBackAction.DISMISS_COMPLETION
        findOpen -> EditorBackAction.CLOSE_FIND
        reading -> if (outlineOpen) EditorBackAction.NONE else EditorBackAction.LEAVE_READING
        else -> EditorBackAction.LEAVE
    }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EditorTopBar(
    title: String,
    ready: Boolean,
    failed: Boolean,
    save: SaveStatus,
    conflict: Boolean,
    reading: Boolean,
    features: EditorFeatures,
    onReading: () -> Unit,
    onCommand: (EditorCommand) -> Unit,
    onPalette: () -> Unit,
    menuOpen: Boolean,
    onMenu: (Boolean) -> Unit,
    onBack: () -> Unit,
    onFind: () -> Unit,
    onInfo: () -> Unit,
    onLinks: () -> Unit,
    onTemplate: () -> Unit,
    onProperties: () -> Unit,
    onReload: () -> Unit,
    onSave: () -> Unit,
) {
    val palette = LocalSamarPalette.current
    Column {
        TopAppBar(
            windowInsets = WindowInsets(0, 0, 0, 0),
            colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.bg, titleContentColor = palette.fg),
            navigationIcon = {
                IconButton(onClick = onBack) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.action_back))
                }
            },
            title = {
                Column {
                    Text(text = title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                    // Poznámka, která se neotevřela (jiné kódování, smazaná), není „Uložená“.
                    val status =
                        when {
                            failed -> stringResource(R.string.editor_status_not_open)
                            !ready -> stringResource(R.string.editor_loading)
                            conflict -> stringResource(R.string.editor_status_conflict)
                            save == SaveStatus.SAVING -> stringResource(R.string.editor_status_saving)
                            save == SaveStatus.UNSAVED -> stringResource(R.string.editor_status_unsaved)
                            else -> stringResource(R.string.editor_status_saved)
                        }
                    Text(
                        text = status,
                        style = MaterialTheme.typography.labelMedium,
                        // Stav uložení nese informaci: barva textu `fg`, ne `muted` (audit ED-4).
                        color = if (conflict || failed) palette.error else palette.fg,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
            },
            actions = {
                // Bez načtené poznámky nemají čtení, hledání, informace ani nabídka smysl.
                if (!ready) return@TopAppBar
                // Přepínač úpravy ↔ čtení: ve čtení tužka (zpět k úpravám), v úpravách oko (číst).
                IconButton(onClick = onReading) {
                    if (reading) {
                        Icon(Icons.Filled.Create, contentDescription = stringResource(R.string.editor_menu_edit))
                    } else {
                        Icon(EditorIcons.Visibility, contentDescription = stringResource(R.string.editor_menu_reading))
                    }
                }
                if (!reading) {
                    IconButton(onClick = onFind) {
                        Icon(Icons.Filled.Search, contentDescription = stringResource(R.string.editor_menu_find))
                    }
                }
                // Osnova je denní akce, proto v liště; Informace o poznámce jsou v nabídce.
                if (features.outline) {
                    IconButton(onClick = { onCommand(EditorCommand.OUTLINE) }) {
                        Icon(EditorIcons.Toc, contentDescription = stringResource(R.string.editor_menu_outline))
                    }
                }
                Box {
                    IconButton(onClick = { onMenu(true) }) {
                        Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.editor_menu_more))
                    }
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { onMenu(false) }) {
                        editorMenuGroups(features, reading).forEachIndexed { index, group ->
                            if (index > 0) HorizontalDivider(color = palette.border)
                            group.forEach { entry ->
                                MenuItem(entry.label) {
                                    onMenu(false)
                                    when (entry) {
                                        EditorMenuEntry.PALETTE -> onPalette()
                                        EditorMenuEntry.TEMPLATE -> onTemplate()
                                        EditorMenuEntry.ATTACHMENT -> onCommand(EditorCommand.ATTACHMENT)
                                        EditorMenuEntry.INFO -> onInfo()
                                        EditorMenuEntry.LINKS -> onLinks()
                                        EditorMenuEntry.HISTORY -> onCommand(EditorCommand.HISTORY)
                                        EditorMenuEntry.PROPERTIES -> onProperties()
                                        EditorMenuEntry.SHARE_TEXT -> onCommand(EditorCommand.SHARE_TEXT)
                                        EditorMenuEntry.EXPORT_HTML -> onCommand(EditorCommand.EXPORT_HTML)
                                        EditorMenuEntry.EXPORT_PDF -> onCommand(EditorCommand.EXPORT_PDF)
                                        EditorMenuEntry.SAVE -> onSave()
                                        EditorMenuEntry.RELOAD -> onReload()
                                    }
                                }
                            }
                        }
                    }
                }
            },
        )
        HorizontalDivider(color = palette.border)
    }
}

/** Položka nabídky ⋮ editoru. */
internal enum class EditorMenuEntry(@StringRes val label: Int) {
    PALETTE(R.string.editor_menu_palette),
    TEMPLATE(R.string.editor_menu_template),
    ATTACHMENT(R.string.editor_menu_attachment),
    INFO(R.string.editor_menu_info),
    LINKS(R.string.editor_menu_links),
    HISTORY(R.string.editor_menu_history),
    PROPERTIES(R.string.editor_menu_properties),
    SHARE_TEXT(R.string.editor_menu_share_text),
    EXPORT_HTML(R.string.editor_menu_export_html),
    EXPORT_PDF(R.string.editor_menu_export_pdf),
    SAVE(R.string.editor_menu_save),
    RELOAD(R.string.editor_menu_reload),
}

/**
 * Nabídka ⋮ editoru po skupinách (mezi skupinami čára): paleta, vložit…, poznámka, sdílet
 * a export, soubor. Prázdné skupiny (vypnuté moduly, režim čtení) vynechá. Osnova je v liště.
 */
internal fun editorMenuGroups(features: EditorFeatures, reading: Boolean): List<List<EditorMenuEntry>> =
    listOf(
        listOf(EditorMenuEntry.PALETTE),
        listOfNotNull(
            EditorMenuEntry.TEMPLATE.takeIf { features.templates && !reading },
            EditorMenuEntry.ATTACHMENT.takeIf { !reading },
        ),
        listOfNotNull(
            EditorMenuEntry.INFO,
            EditorMenuEntry.LINKS,
            EditorMenuEntry.HISTORY.takeIf { features.history },
            EditorMenuEntry.PROPERTIES.takeIf { features.properties && !reading },
        ),
        listOfNotNull(
            EditorMenuEntry.SHARE_TEXT,
            EditorMenuEntry.EXPORT_HTML.takeIf { features.export },
            EditorMenuEntry.EXPORT_PDF.takeIf { features.export },
        ),
        listOf(EditorMenuEntry.SAVE, EditorMenuEntry.RELOAD),
    ).filter { it.isNotEmpty() }

@Composable
private fun MenuItem(text: Int, onClick: () -> Unit) {
    DropdownMenuItem(text = { Text(stringResource(text)) }, onClick = onClick)
}

@Composable
private fun CenteredMessage(text: String, progress: Boolean) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (progress) CircularProgressIndicator(color = LocalSamarPalette.current.accent)
        Text(
            text = text,
            style = MaterialTheme.typography.bodyMedium,
            color = LocalSamarPalette.current.muted,
            modifier = Modifier.padding(top = 16.dp),
        )
    }
}

@Composable
private fun LoadFailed(message: String, onRetry: () -> Unit, onBack: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = stringResource(R.string.editor_error_load),
            style = MaterialTheme.typography.titleMedium,
            color = LocalSamarPalette.current.error,
        )
        Text(text = message, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = onBack) { Text(stringResource(R.string.action_back)) }
            Button(onClick = onRetry) { Text(stringResource(R.string.action_retry)) }
        }
    }
}

/** Konflikt uložení nebo cizí změna: načíst z disku (hlavní) / přepsat, u smazaného souboru uložit znovu / zavřít. */
@Composable
private fun ConflictDialog(
    conflict: ExternalState?,
    onOverwrite: () -> Unit,
    onReload: () -> Unit,
    onClose: () -> Unit,
) {
    when (conflict) {
        null, ExternalState.UNCHANGED, ExternalState.UNKNOWN -> Unit
        ExternalState.MODIFIED ->
            AlertDialog(
                // Rozhodnutí je povinné: bez něj by se mohla ztratit jedna z verzí.
                onDismissRequest = {},
                title = { Text(stringResource(R.string.editor_conflict_modified_title)) },
                text = { Text(stringResource(R.string.editor_conflict_modified_text)) },
                // Hlavní akce je bezpečnější: načíst verzi z disku (vrátit jde přes Vrátit úpravu).
                // Přepsání zahodí cizí změnu, ta se do historie verzí nezapisuje.
                confirmButton = { TextButton(onClick = onReload) { Text(stringResource(R.string.editor_conflict_reload)) } },
                dismissButton = { TextButton(onClick = onOverwrite) { Text(stringResource(R.string.editor_conflict_overwrite)) } },
            )
        ExternalState.DELETED ->
            AlertDialog(
                onDismissRequest = {},
                title = { Text(stringResource(R.string.editor_conflict_deleted_title)) },
                text = { Text(stringResource(R.string.editor_conflict_deleted_text)) },
                confirmButton = { TextButton(onClick = onOverwrite) { Text(stringResource(R.string.editor_conflict_save_again)) } },
                dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.editor_conflict_close)) } },
            )
    }
}

/** Osnova poznámky: nadpisy odsazené podle úrovně, klepnutí skočí na řádek. */
@Composable
private fun OutlineContent(headings: List<NoteHeading>?, onPick: (NoteHeading) -> Unit, modifier: Modifier = Modifier) {
    val palette = LocalSamarPalette.current
    Column(modifier = modifier.padding(bottom = 16.dp)) {
        Text(
            text = stringResource(R.string.editor_outline_title),
            style = MaterialTheme.typography.titleMedium,
            color = palette.accent,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).semantics { heading() },
        )
        when {
            headings == null -> CircularProgressIndicator(color = palette.accent, modifier = Modifier.padding(16.dp))
            headings.isEmpty() ->
                Text(
                    text = stringResource(R.string.editor_outline_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.muted,
                    modifier = Modifier.padding(16.dp),
                )
            else ->
                LazyColumn {
                    items(headings, key = { it.line }) { heading ->
                        val description = stringResource(R.string.editor_outline_item, heading.level, heading.text)
                        Text(
                            text = heading.text,
                            style = if (heading.level <= 1) MaterialTheme.typography.titleSmall else MaterialTheme.typography.bodyLarge,
                            color = palette.fg,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier =
                                Modifier
                                    .fillMaxWidth()
                                    .sizeIn(minHeight = 48.dp)
                                    .clickable(role = Role.Button, onClick = { onPick(heading) })
                                    .semantics { contentDescription = description }
                                    .padding(start = (16 + 16 * (heading.level - 1).coerceIn(0, 5)).dp, end = 16.dp, top = 12.dp, bottom = 12.dp),
                        )
                    }
                }
        }
    }
}
