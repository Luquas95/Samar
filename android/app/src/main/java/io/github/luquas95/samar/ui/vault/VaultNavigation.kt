package io.github.luquas95.samar.ui.vault

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku A (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.vaultGraph(navController: NavHostController) {
    composable<Route.VaultPicker> {
        VaultPickerScreen(
            onOpened = {
                navController.navigate(Route.Files) {
                    popUpTo(Route.VaultPicker) { inclusive = true }
                    launchSingleTop = true
                }
            },
        )
    }
    composable<Route.Files> {
        FilesScreen(
            onOpenNote = { path -> navController.navigate(Route.Editor(path)) },
            onNavigate = { route -> navController.navigate(route) { launchSingleTop = true } },
            onVaultClosed = {
                navController.navigate(Route.VaultPicker) {
                    popUpTo(Route.Files) { inclusive = true }
                    launchSingleTop = true
                }
            },
        )
    }
}
