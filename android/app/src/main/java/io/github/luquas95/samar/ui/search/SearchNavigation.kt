package io.github.luquas95.samar.ui.search

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.compose.ui.res.stringResource
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.PlaceholderScreen
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku C (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.searchGraph(navController: NavHostController) {
    composable<Route.QuickSwitch> { PlaceholderScreen(stringResource(R.string.search_title_quick_switch)) }
    composable<Route.Search> { PlaceholderScreen(stringResource(R.string.search_title_search)) }
    composable<Route.Links> { PlaceholderScreen(stringResource(R.string.search_title_links)) }
    composable<Route.Tags> { PlaceholderScreen(stringResource(R.string.search_title_tags)) }
}
