package io.github.luquas95.samar.ui.tasks

import androidx.compose.runtime.getValue
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.NavResults
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.settings.ModuleOffScreen

/**
 * Cíle balíku D (interní plán Androidu). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.tasksGraph(navController: NavHostController) {
    val openNote: (String, Int?) -> Unit = { path, line -> navController.navigate(Route.Editor(path, line)) }

    composable<Route.Tasks> {
        val modules by samarApp().vaultManager.modules.collectAsStateWithLifecycle()
        val off =
            when {
                !ModuleIds.on(modules, ModuleIds.TASKS) -> R.string.tasks_module_tasks
                !ModuleIds.on(modules, ModuleIds.TASK_VIEWS) -> R.string.tasks_module_task_views
                else -> null
            }
        if (off != null) {
            ModuleOffScreen(
                title = stringResource(R.string.tasks_module_tasks),
                moduleName = stringResource(off),
                onBack = { navController.navigateUp() },
            )
            return@composable
        }
        TasksScreen(
            onBack = { navController.navigateUp() },
            onOpenNote = openNote,
            onOpenCalendar = {
                // Z Úkolů do Kalendáře a zpět bez hromadění obrazovek v zásobníku.
                if (!navController.popBackStack(Route.Calendar, inclusive = false)) {
                    navController.navigate(Route.Calendar) { launchSingleTop = true }
                }
            },
        )
    }
    composable<Route.Calendar> {
        val modules by samarApp().vaultManager.modules.collectAsStateWithLifecycle()
        if (!ModuleIds.on(modules, ModuleIds.CALENDAR)) {
            ModuleOffScreen(
                title = stringResource(R.string.tasks_module_calendar),
                moduleName = stringResource(R.string.tasks_module_calendar),
                onBack = { navController.navigateUp() },
            )
            return@composable
        }
        CalendarScreen(
            onBack = { navController.navigateUp() },
            onOpenNote = { path, line, created, cursor ->
                navController.navigate(Route.Editor(path, line, write = created, cursor = cursor))
            },
            onOpenTasks = {
                if (!navController.popBackStack(Route.Tasks, inclusive = false)) {
                    navController.navigate(Route.Tasks) { launchSingleTop = true }
                }
            },
        )
    }
    composable<Route.InsertTemplate> { entry ->
        val route = entry.toRoute<Route.InsertTemplate>()
        InsertTemplateScreen(
            notePath = route.path,
            onBack = { navController.navigateUp() },
            onDeliver = { text, cursor ->
                // Dohoda s balíkem B: editor si text vyzvedne ze svého savedStateHandle.
                navController.previousBackStackEntry?.savedStateHandle?.let { handle ->
                    handle[NavResults.TEMPLATE_TEXT] = text
                    if (cursor != null) {
                        handle[NavResults.TEMPLATE_CURSOR] = cursor
                    } else {
                        handle.remove<Int>(NavResults.TEMPLATE_CURSOR)
                    }
                }
                navController.popBackStack()
            },
            onOpenSettings = { navController.navigate(Route.SettingsPage("templates")) { launchSingleTop = true } },
        )
    }
}
