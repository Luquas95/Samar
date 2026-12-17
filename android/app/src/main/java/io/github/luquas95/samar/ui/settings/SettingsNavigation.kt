package io.github.luquas95.samar.ui.settings

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.compose.ui.res.stringResource
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.PlaceholderScreen
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku E (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.settingsGraph(navController: NavHostController) {
    composable<Route.Settings> { PlaceholderScreen(stringResource(R.string.settings_title)) }
    composable<Route.Sync> { PlaceholderScreen(stringResource(R.string.settings_title_sync)) }
}
