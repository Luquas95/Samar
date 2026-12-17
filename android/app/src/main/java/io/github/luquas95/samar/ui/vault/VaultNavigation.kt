package io.github.luquas95.samar.ui.vault

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.compose.ui.res.stringResource
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.PlaceholderScreen
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku A (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.vaultGraph(navController: NavHostController) {
    composable<Route.VaultPicker> { PlaceholderScreen(stringResource(R.string.vault_title_picker)) }
    composable<Route.Files> { PlaceholderScreen(stringResource(R.string.vault_title_files)) }
}
