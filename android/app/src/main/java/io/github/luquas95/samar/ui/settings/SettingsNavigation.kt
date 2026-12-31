package io.github.luquas95.samar.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.samarApp
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.vault.forgetLastVault
import kotlinx.coroutines.launch

/**
 * Cíle Nastavení. `Route.Settings` otevře Nastavení, `Route.SettingsPage` rovnou oddíl
 * ([sectionOfPage]), `Route.Modules` přehled „Všechny moduly“; vše je jedna obrazovka.
 */
fun NavGraphBuilder.settingsGraph(navController: NavHostController) {
    composable<Route.Settings> { entry -> SettingsDestination(navController, entry) }
    composable<Route.SettingsPage> { entry -> SettingsDestination(navController, entry) }
    composable<Route.Modules> { entry -> SettingsDestination(navController, entry) }
    composable<Route.Sync> {
        val modules by samarApp().vaultManager.modules.collectAsStateWithLifecycle()
        val calDavOn = ModuleIds.on(modules, ModuleIds.CALDAV)
        if (ModuleIds.on(modules, ModuleIds.SYNC)) {
            SyncRoute(onBack = { navController.popBackStack() }, calDavOn = calDavOn)
        } else if (calDavOn) {
            // Synchronizace souborů je vypnutá, úkoly v kalendáři ne: jen jejich oddíl.
            CalDavOnlyScreen(onBack = { navController.popBackStack() })
        } else {
            ModuleOffScreen(
                title = stringResource(R.string.settings_title_sync),
                moduleName = stringResource(R.string.settings_title_sync),
                onBack = { navController.popBackStack() },
            )
        }
    }
}

@Composable
private fun SettingsDestination(navController: NavHostController, entry: NavBackStackEntry) {
    val app = samarApp()
    val scope = rememberCoroutineScope()
    SettingsRoute(
        entry = entry,
        onBack = { navController.popBackStack() },
        onOpenSync = { navController.navigate(Route.Sync) { launchSingleTop = true } },
        onSwitchVault = {
            // Zavřít vault a vrátit se na výběr vaultu (zásobník se vyprázdní). Stejně jako
            // „Zavřít vault“ ve stromu se zapomene poslední vault, jinak by ho výběr vaultu
            // hned znovu otevřel.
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
