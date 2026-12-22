package io.github.luquas95.samar.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import androidx.navigation.toRoute
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.vault.forgetLastVault
import kotlinx.coroutines.launch

/**
 * Cíle balíku E (interní plán Androidu). Registrované v MainActivity; balík mění jen tělo
 * této funkce a soubory ve svém adresáři. Parametry cíle: `entry.toRoute<Route.X>()`.
 */
fun NavGraphBuilder.settingsGraph(navController: NavHostController) {
    composable<Route.Settings> { SettingsDestination(navController, page = null) }
    composable<Route.SettingsPage> { entry ->
        val page = SettingsPage.fromWire(entry.toRoute<Route.SettingsPage>().page)
        SettingsDestination(navController, page)
    }
    composable<Route.Sync> {
        val modules by samarApp().vaultManager.modules.collectAsStateWithLifecycle()
        if (ModuleIds.on(modules, ModuleIds.SYNC)) {
            SyncRoute(onBack = { navController.popBackStack() })
        } else {
            ModuleOffScreen(
                title = stringResource(R.string.settings_title_sync),
                moduleName = stringResource(R.string.settings_title_sync),
                onBack = { navController.popBackStack() },
            )
        }
    }
    composable<Route.Modules> {
        ModulesRoute(onBack = { navController.popBackStack() })
    }
}

@Composable
private fun SettingsDestination(navController: NavHostController, page: SettingsPage?) {
    val app = samarApp()
    val scope = rememberCoroutineScope()
    SettingsRoute(
        page = page,
        onOpenPage = { target -> navController.navigate(Route.SettingsPage(target.wire)) { launchSingleTop = true } },
        onBack = { navController.popBackStack() },
        onOpenSync = { navController.navigate(Route.Sync) { launchSingleTop = true } },
        onOpenModules = { navController.navigate(Route.Modules) { launchSingleTop = true } },
        onSwitchVault = {
            // Zavřít vault a vrátit se na výběr vaultu (zásobník se vyprázdní). Stejně jako
            // „Zavřít vault“ ve stromu (balík A) se zapomene poslední vault, jinak by ho výběr
            // vaultu hned znovu otevřel.
            scope.launch {
                forgetLastVault(app)
                app.vaultManager.close()
                navController.navigate(Route.VaultPicker) {
                    popUpTo(navController.graph.id) { inclusive = true }
                    launchSingleTop = true
                }
            }
        },
    )
}
