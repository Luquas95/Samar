package io.github.luquas95.samar.ui.palette

import android.widget.Toast
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.R
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.NavResults
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.navigation.SearchTab

/** Cíl palety příkazů ([Route.Palette]). Registrovaný v MainActivity. */
fun NavGraphBuilder.paletteGraph(navController: NavHostController) {
    composable<Route.Palette> { entry ->
        val route = entry.toRoute<Route.Palette>()
        val app = samarApp()
        val context = LocalContext.current
        val resources = LocalResources.current
        val viewModel =
            viewModel {
                PaletteViewModel(
                    backend = { app.vaultManager.current.value?.let(::VaultPaletteBackend) },
                    enabled = app.vaultManager.modules,
                    hasNote = route.path != null,
                )
            }
        PaletteScreen(
            viewModel = viewModel,
            onCommand = { command -> runCommand(navController, command, route.path) },
            onOpenNote = { path, problem, created, cursor ->
                if (problem != null) {
                    Toast.makeText(context, resources.getString(R.string.palette_template_failed, problem), Toast.LENGTH_LONG).show()
                }
                navController.navigate(Route.Editor(path, write = created, cursor = cursor)) {
                    popUpTo<Route.Palette> { inclusive = true }
                    launchSingleTop = true
                }
            },
            onBack = { navController.popBackStack() },
        )
    }
}

/** Cíl navigace příkazu; `null` = příkaz neotevírá obrazovku. */
internal fun destinationOf(command: PaletteCommand, path: String?): Route? =
    when (command) {
        PaletteCommand.QUICK_SWITCH -> Route.QuickSwitch
        PaletteCommand.SEARCH -> Route.Search()
        PaletteCommand.TAGS -> Route.Search(tab = SearchTab.TAGS)
        PaletteCommand.TASKS -> Route.Tasks
        PaletteCommand.CALENDAR -> Route.Calendar
        PaletteCommand.TRASH -> Route.Trash
        PaletteCommand.MODULES -> Route.Modules
        PaletteCommand.SETTINGS -> Route.Settings
        PaletteCommand.SYNC -> Route.Sync
        PaletteCommand.HISTORY -> path?.let { Route.History(it) }
        PaletteCommand.LINKS -> path?.let { Route.Links(it) }
        PaletteCommand.TEMPLATE -> path?.let { Route.InsertTemplate(it) }
        else -> null
    }

/**
 * Provede příkaz: příkazy editoru předá předchozí obrazovce ([NavResults.PALETTE_ACTION]) a
 * paletu zavře; ostatní otevřou svou obrazovku místo palety.
 */
private fun runCommand(navController: NavHostController, command: PaletteCommand, path: String?) {
    if (command.target == PaletteTarget.EDITOR) {
        navController.previousBackStackEntry?.savedStateHandle?.set(NavResults.PALETTE_ACTION, command.wire)
        navController.popBackStack()
        return
    }
    val destination = destinationOf(command, path) ?: return
    navController.navigate(destination) {
        popUpTo<Route.Palette> { inclusive = true }
        launchSingleTop = true
    }
}
