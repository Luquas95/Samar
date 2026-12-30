package io.github.luquas95.samar.ui.editor

import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.common.PrefsLastNoteStore
import io.github.luquas95.samar.ui.navigation.NavResults
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.navigation.SearchTab
import io.github.luquas95.samar.ui.search.recordRecentNote

/**
 * Cíle balíku B (interní plán Androidu). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.editorGraph(navController: NavHostController) {
    composable<Route.Editor> { entry ->
        val route = entry.toRoute<Route.Editor>()
        val app = samarApp()
        val viewModel =
            viewModel(viewModelStoreOwner = entry, key = "editor:${route.path}") {
                EditorViewModel(
                    vaults = app.vaultManager.current,
                    path = route.path,
                    initialLine = route.line,
                    handle = createSavedStateHandle(),
                    lastNotes = PrefsLastNoteStore(app),
                    startWriting = route.write,
                    initialCursor = route.cursor,
                )
            }

        // Výsledek obrazovky Vložit šablonu: vložit na kurzor, až je poznámka načtená.
        val results = entry.savedStateHandle
        val templateText by results.getStateFlow<String?>(NavResults.TEMPLATE_TEXT, null).collectAsStateWithLifecycle()
        val ui by viewModel.ui.collectAsStateWithLifecycle()
        LaunchedEffect(templateText, ui.phase) {
            val text = templateText ?: return@LaunchedEffect
            if (ui.phase != EditorPhase.READY) return@LaunchedEffect
            val cursor = results.get<Int>(NavResults.TEMPLATE_CURSOR)
            // Null místo remove(): sledovaný StateFlow z getStateFlow se tím vynuluje, remove() by ho nechal se starou hodnotou.
            results.set<String?>(NavResults.TEMPLATE_TEXT, null)
            results.remove<Int>(NavResults.TEMPLATE_CURSOR)
            viewModel.insertTemplate(text, cursor)
        }

        // Obrazovka Odkazy změnila vlastnosti této poznámky: načíst ji znovu, jinak by editor
        // změnu přepsal svým starším textem.
        val changedNote by results.getStateFlow<String?>(NavResults.NOTE_CHANGED, null).collectAsStateWithLifecycle()
        LaunchedEffect(changedNote, ui.phase) {
            val changed = changedNote ?: return@LaunchedEffect
            if (ui.phase != EditorPhase.READY) return@LaunchedEffect
            results.set<String?>(NavResults.NOTE_CHANGED, null)
            if (changed == route.path) viewModel.reloadFromDisk()
        }

        // Historie verzí vrátila text verze k obnovení: jedna úprava (jde vrátit Zpět).
        val restoreText by results.getStateFlow<String?>(NavResults.RESTORE_VERSION, null).collectAsStateWithLifecycle()
        LaunchedEffect(restoreText, ui.phase) {
            val text = restoreText ?: return@LaunchedEffect
            if (ui.phase != EditorPhase.READY) return@LaunchedEffect
            results.set<String?>(NavResults.RESTORE_VERSION, null)
            viewModel.restoreVersion(text)
        }

        // Paleta příkazů vrátila příkaz poznámky (EditorCommand.wire).
        val paletteAction by results.getStateFlow<String?>(NavResults.PALETTE_ACTION, null).collectAsStateWithLifecycle()
        var pendingCommand by remember { mutableStateOf<EditorCommand?>(null) }
        LaunchedEffect(paletteAction, ui.phase) {
            val wire = paletteAction ?: return@LaunchedEffect
            if (ui.phase != EditorPhase.READY) return@LaunchedEffect
            results.set<String?>(NavResults.PALETTE_ACTION, null)
            pendingCommand = EditorCommand.of(wire)
        }

        // Mezi naposledy otevřené poznámky (rychlé přepínání, ui/search).
        val context = LocalContext.current
        val vaultRoot = viewModel.vaultRoot
        LaunchedEffect(vaultRoot, route.path) {
            if (vaultRoot != null) recordRecentNote(context, vaultRoot, route.path)
        }

        val navigation =
            remember(navController, route.path) {
                EditorNavigationActions(
                    back = { navController.popBackStack() },
                    openNote = { path, line, cursor ->
                        // Stejná poznámka už je nahoře (druhá událost téhož klepnutí, odkaz
                        // doručený až po navigaci): podruhé ji do historie Zpět nedávat.
                        val top = navController.currentBackStackEntry
                        val sameOnTop = top != null && top.destination.hasRoute<Route.Editor>() && top.toRoute<Route.Editor>().path == path
                        if (!sameOnTop) navController.navigate(Route.Editor(path, line, cursor = cursor))
                    },
                    openTag = { tag -> navController.navigate(Route.Search(tab = SearchTab.TAGS, tag = tag)) },
                    openLinks = { path -> navController.navigate(Route.Links(path)) },
                    insertTemplate = { path -> navController.navigate(Route.InsertTemplate(path)) },
                    openHistory = { path -> navController.navigate(Route.History(path)) },
                    openPalette = { path -> navController.navigate(Route.Palette(path)) },
                )
            }
        EditorScreen(
            viewModel = viewModel,
            navigation = navigation,
            command = pendingCommand,
            onCommandConsumed = { pendingCommand = null },
        )
    }
}
