package io.github.luquas95.samar

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.rememberNavController
import io.github.luquas95.samar.ui.editor.editorGraph
import io.github.luquas95.samar.ui.maintenance.maintenanceGraph
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.palette.paletteGraph
import io.github.luquas95.samar.ui.search.searchGraph
import io.github.luquas95.samar.ui.settings.settingsGraph
import io.github.luquas95.samar.ui.tasks.tasksGraph
import io.github.luquas95.samar.ui.theme.SamarTheme
import io.github.luquas95.samar.ui.theme.isDarkTheme
import io.github.luquas95.samar.ui.vault.vaultGraph

/**
 * Jediná aktivita: téma, navigace a příchozí intenty. Sdílený soubor (android/PLAN.md):
 * cíle obrazovek registrují balíky ve svých `NavGraphBuilder.*Graph`.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) {
            IncomingIntents.offer(intent)
        }
        val app = application as SamarApplication
        setContent {
            val mode by app.themeStore.mode.collectAsStateWithLifecycle()
            // Ikony stavového řádku a navigační lišty podle tématu aplikace, ne podle systému
            // (jinak by světlé téma v tmavém systému mělo bílé ikony na bílém pozadí).
            val dark = isDarkTheme(mode)
            LaunchedEffect(dark) {
                val bars =
                    if (dark) {
                        SystemBarStyle.dark(Color.TRANSPARENT)
                    } else {
                        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                    }
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            SamarTheme(mode = mode) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    val navController = rememberNavController()
                    // Příchozí intent zpracovává strom (ui/vault). Je-li nahoře jiná obrazovka,
                    // vrátit se na strom; editor při odchodu (ON_PAUSE, onCleared) uloží.
                    val pending by IncomingIntents.pending.collectAsStateWithLifecycle()
                    LaunchedEffect(pending) {
                        if (pending == null) return@LaunchedEffect
                        val destination = navController.currentDestination ?: return@LaunchedEffect
                        if (destination.hasRoute<Route.Files>() || destination.hasRoute<Route.VaultPicker>()) {
                            return@LaunchedEffect
                        }
                        navController.popBackStack(Route.Files, inclusive = false)
                    }
                    // Bez otevřeného vaultu začíná výběr vaultu; balík A po otevření přejde na Files.
                    NavHost(
                        navController = navController,
                        startDestination = Route.VaultPicker,
                        modifier = Modifier.fillMaxSize().safeDrawingPadding(),
                    ) {
                        vaultGraph(navController)
                        editorGraph(navController)
                        searchGraph(navController)
                        tasksGraph(navController)
                        settingsGraph(navController)
                        maintenanceGraph(navController)
                        paletteGraph(navController)
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        IncomingIntents.offer(intent)
    }
}
