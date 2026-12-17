package io.github.luquas95.samar.ui.editor

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.compose.ui.res.stringResource
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.PlaceholderScreen
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku B (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.editorGraph(navController: NavHostController) {
    composable<Route.Editor> { PlaceholderScreen(stringResource(R.string.editor_title)) }
}
