package io.github.luquas95.samar.ui.search

import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.NavResults
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku C (interní plán Androidu). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.searchGraph(navController: NavHostController) {
    composable<Route.QuickSwitch> {
        val app = samarApp()
        val viewModel =
            viewModel {
                QuickSwitchViewModel(app.vaultManager.searchSource(), PrefsHistoryStore(app), createSavedStateHandle())
            }
        QuickSwitchScreen(
            viewModel = viewModel,
            onOpen = { path ->
                navController.navigate(Route.Editor(path)) {
                    popUpTo<Route.QuickSwitch> { inclusive = true }
                    launchSingleTop = true
                }
            },
            onBack = { navController.popBackStack() },
        )
    }

    composable<Route.Search> { entry ->
        val route = entry.toRoute<Route.Search>()
        val app = samarApp()
        val modules by app.vaultManager.modules.collectAsStateWithLifecycle()
        val viewModel =
            viewModel {
                SearchViewModel(app.vaultManager.searchSource(), PrefsHistoryStore(app), createSavedStateHandle())
            }
        // Vypnutý modul Tagy: záložka chybí a strom tagů se nenačítá (ADR 0009).
        val tags =
            if (ModuleIds.on(modules, ModuleIds.TAGS)) {
                viewModel { TagsViewModel(app.vaultManager.searchSource(), route.tag, createSavedStateHandle()) }
            } else {
                null
            }
        SearchScreen(
            viewModel = viewModel,
            tags = tags,
            initialTab = route.tab,
            initialTag = route.tag,
            onOpen = { request -> openEditor(app, navController, request) },
            onBack = { navController.popBackStack() },
        )
    }

    composable<Route.Links> { entry ->
        val route = entry.toRoute<Route.Links>()
        val app = samarApp()
        val links = viewModel { LinksViewModel(app.vaultManager.searchSource(), route.path) }
        val properties = viewModel { PropertiesViewModel(app.vaultManager.searchSource(), route.path) }
        LinksScreen(
            links = links,
            properties = properties,
            onOpen = { request -> openEditor(app, navController, request) },
            onPropertiesChanged = { path ->
                navController.previousBackStackEntry?.savedStateHandle?.set(NavResults.NOTE_CHANGED, path)
            },
            onBack = { navController.popBackStack() },
        )
    }
}

/** Otevře poznámku v editoru a zapíše ji mezi nedávné (rychlé otevření). */
private fun openEditor(app: SamarApplication, navController: NavHostController, request: OpenRequest) {
    app.vaultManager.current.value?.root?.let { root -> recordRecentNote(app, root, request.path) }
    navController.navigate(Route.Editor(request.path, request.line, cursor = request.cursor))
}
