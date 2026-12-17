package io.github.luquas95.samar.ui.tasks

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.ui.navigation.NavResults
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku D (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.tasksGraph(navController: NavHostController) {
    val openNote: (String, Int?) -> Unit = { path, line -> navController.navigate(Route.Editor(path, line)) }

    composable<Route.Tasks> {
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
        CalendarScreen(
            onBack = { navController.navigateUp() },
            onOpenNote = openNote,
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
        )
    }
}
