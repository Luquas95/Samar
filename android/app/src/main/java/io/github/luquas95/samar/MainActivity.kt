package io.github.luquas95.samar

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.toRoute
import io.github.luquas95.samar.ui.common.openFolderExternally
import io.github.luquas95.samar.ui.editor.editorGraph
import io.github.luquas95.samar.ui.maintenance.maintenanceGraph
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.palette.paletteGraph
import io.github.luquas95.samar.ui.search.searchGraph
import io.github.luquas95.samar.ui.settings.SettingsPanelNav
import io.github.luquas95.samar.ui.settings.isSettingsEntry
import io.github.luquas95.samar.ui.settings.settingsGraph
import io.github.luquas95.samar.ui.shell.LocalSidePanel
import io.github.luquas95.samar.ui.shell.PanelFooter
import io.github.luquas95.samar.ui.shell.PanelIconRow
import io.github.luquas95.samar.ui.shell.PanelLayout
import io.github.luquas95.samar.ui.shell.isWideWindow
import io.github.luquas95.samar.ui.shell.rememberSidePanelState
import io.github.luquas95.samar.ui.tasks.tasksGraph
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.SamarTheme
import io.github.luquas95.samar.ui.theme.isDarkTheme
import io.github.luquas95.samar.ui.vault.PanelSection
import io.github.luquas95.samar.ui.vault.VaultHost
import io.github.luquas95.samar.ui.vault.VaultPanelBody
import io.github.luquas95.samar.ui.vault.filesViewModel
import io.github.luquas95.samar.ui.vault.openFromPanel
import io.github.luquas95.samar.ui.vault.rememberStoragePermissionState
import io.github.luquas95.samar.ui.vault.vaultGraph
import kotlinx.coroutines.launch

/** Záznam Domů ([Route.Files]) v zásobníku, nebo `null` (výběr vaultu, vault zavřený). */
private fun NavHostController.filesEntry(): NavBackStackEntry? =
    try {
        getBackStackEntry<Route.Files>()
    } catch (error: IllegalArgumentException) {
        null
    } catch (error: IllegalStateException) {
        // Graf ještě není nastavený (první složení před NavHost).
        null
    }

/**
 * Jediná aktivita: téma, navigace, levý panel a příchozí intenty. Sdílený soubor (interní plán Androidu):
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
            val theme by app.themeStore.theme.collectAsStateWithLifecycle()
            val reduceMotion by app.themeStore.reduceMotion.collectAsStateWithLifecycle()
            // Ikony stavového řádku a navigační lišty podle tématu aplikace, ne podle systému
            // (jinak by světlé téma v tmavém systému mělo bílé ikony na bílém pozadí).
            val dark = isDarkTheme(theme)
            LaunchedEffect(dark) {
                val bars =
                    if (dark) {
                        SystemBarStyle.dark(Color.TRANSPARENT)
                    } else {
                        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                    }
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            SamarTheme(theme = theme, reduceMotion = reduceMotion) {
                Surface(modifier = Modifier.fillMaxSize(), color = LocalSamarPalette.current.bg) {
                    AppShell(app)
                }
            }
        }
    }

    @Composable
    private fun AppShell(app: SamarApplication) {
        val navController = rememberNavController()
        val context = LocalContext.current
        val motion = LocalMotion.current
        // Příchozí intent zpracovává obsluha vaultu (VaultHost). Je-li nahoře jiná obrazovka,
        // vrátit se na Domů; editor při odchodu (ON_PAUSE, onCleared) uloží.
        val pending by IncomingIntents.pending.collectAsStateWithLifecycle()
        LaunchedEffect(pending) {
            if (pending == null) return@LaunchedEffect
            val destination = navController.currentDestination ?: return@LaunchedEffect
            if (destination.hasRoute<Route.Files>() || destination.hasRoute<Route.VaultPicker>()) {
                return@LaunchedEffect
            }
            navController.popBackStack(Route.Files, inclusive = false)
        }
        val backStack by navController.currentBackStackEntryAsState()
        val modules by app.vaultManager.modules.collectAsStateWithLifecycle()
        val permission = rememberStoragePermissionState()
        // Panel je u všech obrazovek otevřeného vaultu (Domů je na dně zásobníku), ne u výběru vaultu.
        val filesEntry = remember(backStack) { navController.filesEntry() }
        val showPanel = filesEntry != null && permission.granted
        val wide = isWideWindow()
        val panel = rememberSidePanelState(docked = wide)
        val snackbar = remember { SnackbarHostState() }
        val scope = rememberCoroutineScope()
        val folderFailed = stringResource(R.string.panel_open_folder_failed)
        // Telefon: při prvním příchodu na Domů panel vysunout (strom je jen v něm).
        var autoOpened by rememberSaveable { mutableStateOf(false) }
        val onHome = backStack?.destination?.hasRoute<Route.Files>() == true
        LaunchedEffect(onHome, showPanel, wide) {
            if (onHome && showPanel && !wide && !autoOpened) panel.open = true
            if (onHome && showPanel) autoOpened = true
        }
        // Poznámka otevřená v editoru se ve stromu zvýrazní.
        val openPath = backStack?.takeIf { it.destination.hasRoute<Route.Editor>() }?.toRoute<Route.Editor>()?.path

        val navigateFromPanel: (Route) -> Unit = { route ->
            navController.openFromPanel(route)
            panel.closeIfModal()
        }

        CompositionLocalProvider(LocalSidePanel provides if (showPanel) panel else null) {
            // Ctrl+B z hardwarové klávesnice přepne panel (jako na počítači).
            Box(
                Modifier
                    .fillMaxSize()
                    .safeDrawingPadding()
                    .onPreviewKeyEvent { event ->
                        val toggle =
                            showPanel && event.type == KeyEventType.KeyDown && event.key == Key.B &&
                                event.isCtrlPressed && !event.isAltPressed
                        if (toggle) panel.toggle()
                        toggle
                    },
            ) {
                PanelLayout(
                    state = if (showPanel) panel else null,
                    panel = {
                        val owner = filesEntry ?: return@PanelLayout
                        PanelIconRow(
                            state = panel,
                            sections = PanelSection.visible(modules),
                            active = PanelSection.of(backStack?.destination),
                            onSelect = { section -> navigateFromPanel(section.route) },
                        )
                        // Nastavení na tabletu: v panelu navigace oddílů místo stromu (jako na počítači).
                        val settingsEntry = backStack?.takeIf { panel.docked && isSettingsEntry(it) }
                        if (settingsEntry != null) {
                            SettingsPanelNav(settingsEntry, Modifier.weight(1f))
                        } else {
                            VaultPanelBody(owner = owner, onNavigate = navigateFromPanel)
                        }
                        PanelFooter(
                            settingsOpen = isSettingsEntry(backStack),
                            onTrash = { navigateFromPanel(Route.Trash) },
                            onOpenFolder = {
                                val root = app.vaultManager.current.value?.root
                                if (root == null || !openFolderExternally(context, root)) {
                                    scope.launch { snackbar.showSnackbar(folderFailed) }
                                }
                            },
                            onSettings = { navigateFromPanel(Route.Settings) },
                        )
                    },
                ) {
                    // NavHost je vždy na stejném místě stromu složení: při změně šířky (otočení) by
                    // jinak zahodil uložený stav obrazovek (rememberSaveable se váže na pozici).
                    NavHost(
                        navController = navController,
                        startDestination = Route.VaultPicker,
                        modifier = Modifier.fillMaxSize(),
                        enterTransition = { fadeIn(motion.spec(MotionDurations.MEDIUM)) },
                        exitTransition = { fadeOut(motion.spec(MotionDurations.SHORT)) },
                        popEnterTransition = { fadeIn(motion.spec(MotionDurations.MEDIUM)) },
                        popExitTransition = { fadeOut(motion.spec(MotionDurations.SHORT)) },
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
                SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).padding(bottom = 8.dp))
            }
            if (filesEntry != null) {
                if (openPath != null) {
                    val files = filesViewModel(filesEntry)
                    LaunchedEffect(openPath) { files.showActive(openPath) }
                }
                VaultHost(
                    owner = filesEntry,
                    permissionGranted = permission.granted,
                    snackbar = snackbar,
                    onOpenNote = { path ->
                        navController.openFromPanel(Route.Editor(path))
                        panel.closeIfModal()
                    },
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
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        IncomingIntents.offer(intent)
    }
}
