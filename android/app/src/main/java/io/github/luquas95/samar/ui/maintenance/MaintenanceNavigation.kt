package io.github.luquas95.samar.ui.maintenance

import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.NavResults
import io.github.luquas95.samar.ui.navigation.Route
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/** Cíle údržby: Koš ([Route.Trash]) a Historie verzí ([Route.History]). Registrované v MainActivity. */
fun NavGraphBuilder.maintenanceGraph(navController: NavHostController) {
    composable<Route.Trash> {
        val app = samarApp()
        val viewModel = viewModel { TrashViewModel(backends(app), app.vaultManager.modules) }
        TrashScreen(
            viewModel = viewModel,
            onOpen = { path -> navController.navigate(Route.Editor(path)) { launchSingleTop = true } },
            onBack = { navController.popBackStack() },
        )
    }

    composable<Route.History> { entry ->
        val route = entry.toRoute<Route.History>()
        val app = samarApp()
        val viewModel = viewModel { HistoryViewModel(backends(app), route.path) }
        val modules by app.vaultManager.modules.collectAsStateWithLifecycle()
        HistoryScreen(
            viewModel = viewModel,
            historyOn = ModuleIds.on(modules, ModuleIds.HISTORY),
            onRestore = { text -> restoreInEditor(navController, route.path, text) },
            onBack = { navController.popBackStack() },
        )
    }
}

private fun backends(app: SamarApplication): Flow<MaintenanceBackend?> =
    app.vaultManager.current.map { vault -> vault?.let(::VaultMaintenanceBackend) }

/**
 * Předá text verze editoru ([NavResults.RESTORE_VERSION]). Otevřela-li historii obrazovka editoru,
 * vrátí se do ní; jinak otevře editor poznámky a výsledek mu předá do jeho záznamu.
 */
private fun restoreInEditor(navController: NavHostController, path: String, text: String) {
    val previous = navController.previousBackStackEntry
    val editorPath =
        previous
            ?.takeIf { it.destination.hasRoute<Route.Editor>() }
            ?.let { entry -> runCatching { entry.toRoute<Route.Editor>().path }.getOrNull() }
    if (previous != null && editorPath == path) {
        previous.savedStateHandle[NavResults.RESTORE_VERSION] = text
        navController.popBackStack()
    } else {
        navController.navigate(Route.Editor(path)) {
            popUpTo<Route.History> { inclusive = true }
            launchSingleTop = true
        }
        navController.currentBackStackEntry?.savedStateHandle?.set(NavResults.RESTORE_VERSION, text)
    }
}
