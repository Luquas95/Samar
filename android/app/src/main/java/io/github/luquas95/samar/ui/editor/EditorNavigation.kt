package io.github.luquas95.samar.ui.editor

import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.Route

/** Klíče výsledku z obrazovky Vložit šablonu (balík D zapisuje do `previousBackStackEntry`). */
internal const val TEMPLATE_TEXT_KEY = "template_text"
internal const val TEMPLATE_CURSOR_KEY = "template_cursor"

/**
 * Cíle balíku B (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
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
                )
            }

        // Výsledek obrazovky Vložit šablonu: vložit na kurzor, až je poznámka načtená.
        val results = entry.savedStateHandle
        val templateText by results.getStateFlow<String?>(TEMPLATE_TEXT_KEY, null).collectAsStateWithLifecycle()
        val ui by viewModel.ui.collectAsStateWithLifecycle()
        LaunchedEffect(templateText, ui.phase) {
            val text = templateText ?: return@LaunchedEffect
            if (ui.phase != EditorPhase.READY) return@LaunchedEffect
            val cursor = results.get<Int>(TEMPLATE_CURSOR_KEY)
            results.remove<String>(TEMPLATE_TEXT_KEY)
            results.remove<Int>(TEMPLATE_CURSOR_KEY)
            viewModel.insertTemplate(text, cursor)
        }

        val navigation =
            remember(navController, route.path) {
                EditorNavigationActions(
                    back = { navController.popBackStack() },
                    openNote = { path, line -> navController.navigate(Route.Editor(path, line)) },
                    openTag = { tag -> navController.navigate(Route.Tags(tag)) },
                    openLinks = { path -> navController.navigate(Route.Links(path)) },
                    insertTemplate = { path -> navController.navigate(Route.InsertTemplate(path)) },
                )
            }
        EditorScreen(viewModel = viewModel, navigation = navigation)
    }
}
