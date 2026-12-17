package io.github.luquas95.samar.ui.tasks

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.compose.ui.res.stringResource
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.PlaceholderScreen
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku D (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.tasksGraph(navController: NavHostController) {
    composable<Route.Tasks> { PlaceholderScreen(stringResource(R.string.tasks_title)) }
    composable<Route.Calendar> { PlaceholderScreen(stringResource(R.string.tasks_title_calendar)) }
    composable<Route.InsertTemplate> { PlaceholderScreen(stringResource(R.string.tasks_title_template)) }
}
