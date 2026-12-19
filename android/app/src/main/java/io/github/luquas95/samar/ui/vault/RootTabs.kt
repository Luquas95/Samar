package io.github.luquas95.samar.ui.vault

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.navigation.NavController
import androidx.navigation.NavDestination
import androidx.navigation.NavDestination.Companion.hasRoute
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/**
 * Kořenové cíle spodní lišty (STR-2): přepínají se jako záložky Material 3 a lišta je vidět na
 * každém z nich, aktivní záložka je zvýrazněná. Ostatní obrazovky (editor, nastavení, tagy…)
 * lištu nemají. [modules] = moduly, bez kterých záložka nedává smysl.
 */
enum class RootTab(val route: Route, val modules: List<String>) {
    FILES(Route.Files, emptyList()),
    SEARCH(Route.Search, emptyList()),
    TASKS(Route.Tasks, listOf(ModuleIds.TASKS, ModuleIds.TASK_VIEWS)),
    CALENDAR(Route.Calendar, listOf(ModuleIds.CALENDAR)),
    ;

    companion object {
        /** Záložky se zapnutými moduly ([enabled] `null` = nenačteno = vše zapnuto). */
        fun visible(enabled: Set<String>?): List<RootTab> = entries.filter { tab -> tab.modules.all { ModuleIds.on(enabled, it) } }

        /** Záložka, kterou je cíl [destination], nebo `null` (obrazovka bez lišty). */
        fun of(destination: NavDestination?): RootTab? =
            when {
                destination == null -> null
                destination.hasRoute<Route.Files>() -> FILES
                destination.hasRoute<Route.Search>() -> SEARCH
                destination.hasRoute<Route.Tasks>() -> TASKS
                destination.hasRoute<Route.Calendar>() -> CALENDAR
                else -> null
            }
    }
}

/**
 * Přepne na záložku [tab]: zásobník se vrátí ke stromu a záložka se otevře nad ním, takže Zpět
 * ze záložky vede vždy na strom (vzor Material: Zpět ze záložky vede na výchozí záložku).
 */
fun NavController.openRootTab(tab: RootTab) {
    if (tab == RootTab.FILES) {
        popBackStack<Route.Files>(inclusive = false)
        return
    }
    navigate(tab.route) {
        popUpTo<Route.Files> { inclusive = false }
        launchSingleTop = true
    }
}

private fun RootTab.icon(): ImageVector =
    when (this) {
        RootTab.FILES -> VaultIcons.Folder
        RootTab.SEARCH -> Icons.Filled.Search
        RootTab.TASKS -> Icons.Filled.CheckCircle
        RootTab.CALENDAR -> Icons.Filled.DateRange
    }

private fun RootTab.label(): Int =
    when (this) {
        RootTab.FILES -> R.string.vault_nav_files
        RootTab.SEARCH -> R.string.vault_nav_search
        RootTab.TASKS -> R.string.vault_nav_tasks
        RootTab.CALENDAR -> R.string.vault_nav_calendar
    }

/**
 * Spodní lišta záložek (telefon). Neaktivní popisky a ikony mají barvu textu `fg`, ne `muted`
 * (GLOB-1: `muted` má na černé jen 3,6:1); aktivní je `accent` na podkladu `selection`.
 */
@Composable
fun RootTabBar(tabs: List<RootTab>, selected: RootTab, onSelect: (RootTab) -> Unit) {
    val palette = LocalSamarPalette.current
    val colors =
        NavigationBarItemDefaults.colors(
            selectedIconColor = palette.accent,
            selectedTextColor = palette.accent,
            indicatorColor = palette.selection,
            unselectedIconColor = palette.fg,
            unselectedTextColor = palette.fg,
        )
    androidx.compose.foundation.layout.Column {
        HorizontalDivider(color = palette.border)
        NavigationBar(containerColor = MaterialTheme.colorScheme.background) {
            tabs.forEach { tab ->
                NavigationBarItem(
                    selected = tab == selected,
                    onClick = { if (tab != selected) onSelect(tab) },
                    icon = { Icon(tab.icon(), contentDescription = null) },
                    label = { Text(stringResource(tab.label()), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    colors = colors,
                )
            }
        }
    }
}

/** Boční lišta záložek (tablet, šířka ≥ 600 dp); stejné záložky a barvy jako [RootTabBar]. */
@Composable
fun RootTabRail(tabs: List<RootTab>, selected: RootTab, onSelect: (RootTab) -> Unit) {
    val palette = LocalSamarPalette.current
    val colors =
        NavigationRailItemDefaults.colors(
            selectedIconColor = palette.accent,
            selectedTextColor = palette.accent,
            indicatorColor = palette.selection,
            unselectedIconColor = palette.fg,
            unselectedTextColor = palette.fg,
        )
    NavigationRail(containerColor = MaterialTheme.colorScheme.background) {
        tabs.forEach { tab ->
            NavigationRailItem(
                selected = tab == selected,
                onClick = { if (tab != selected) onSelect(tab) },
                icon = { Icon(tab.icon(), contentDescription = null) },
                label = { Text(stringResource(tab.label())) },
                colors = colors,
            )
        }
    }
}
