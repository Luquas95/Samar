package io.github.luquas95.samar.ui.vault

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import io.github.luquas95.samar.ui.navigation.Route

/**
 * Cíle balíku A (interní plán Androidu). Registrované v MainActivity; balík mění jen tělo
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
        // Domů. Strom, dialogy a příchozí intenty obsluhuje panel a VaultHost v MainActivity.
        FilesScreen(onNavigate = { route -> navController.navigate(route) { launchSingleTop = true } })
    }
}
