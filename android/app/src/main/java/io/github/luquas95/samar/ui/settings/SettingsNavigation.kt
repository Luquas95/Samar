package io.github.luquas95.samar.ui.settings

import androidx.compose.runtime.rememberCoroutineScope
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.vault.PrefsVaultHistory
import kotlinx.coroutines.launch

/**
 * Cíle balíku E (android/PLAN.md). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.settingsGraph(navController: NavHostController) {
    composable<Route.Settings> {
        val app = samarApp()
        val scope = rememberCoroutineScope()
        SettingsRoute(
            onBack = { navController.popBackStack() },
            onOpenSync = { navController.navigate(Route.Sync) { launchSingleTop = true } },
            onSwitchVault = {
                // Zavřít vault a vrátit se na výběr vaultu (zásobník se vyprázdní). Stejně jako
                // „Zavřít vault“ ve stromu (balík A) se zapomene poslední vault, jinak by ho výběr
                // vaultu hned znovu otevřel.
                scope.launch {
                    PrefsVaultHistory(app).last = null
                    app.vaultManager.close()
                    navController.navigate(Route.VaultPicker) {
                        popUpTo(navController.graph.id) { inclusive = true }
                        launchSingleTop = true
                    }
                }
            },
        )
    }
    composable<Route.Sync> {
        SyncRoute(onBack = { navController.popBackStack() })
    }
}
