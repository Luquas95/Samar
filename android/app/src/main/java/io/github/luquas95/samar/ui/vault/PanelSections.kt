package io.github.luquas95.samar.ui.vault

import androidx.compose.ui.graphics.vector.ImageVector
import androidx.navigation.NavController
import androidx.navigation.NavDestination
import androidx.navigation.NavDestination.Companion.hasRoute
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.ui.navigation.Route
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.SkinIcon
import io.github.luquas95.samar.ui.common.Tips

/**
 * Sekce v řadě ikon panelu (issue #300): Domů, Hledat, Úkoly, Kalendář, Moduly. Vypnutý modul
 * svou ikonu nemá ([modules] = moduly, bez kterých sekce nedává smysl). Graf na Androidu zatím
 * není, proto tu jeho ikona chybí. [tip] = text bubliny ze společné tabulky s počítačem ([Tips]).
 */
enum class PanelSection(val route: Route, val modules: List<String>, val tip: String) {
    HOME(Route.Files, emptyList(), Tips.SECTION_HOME),
    SEARCH(Route.Search(), emptyList(), Tips.SECTION_SEARCH),
    TASKS(Route.Tasks, listOf(ModuleIds.TASKS, ModuleIds.TASK_VIEWS), Tips.SECTION_TASKS),
    CALENDAR(Route.Calendar, listOf(ModuleIds.CALENDAR), Tips.SECTION_CALENDAR),
    MODULES(Route.Modules, emptyList(), Tips.SECTION_MODULES),
    ;

    val icon: ImageVector
        get() =
            when (this) {
                HOME -> Lucide.House
                SEARCH -> Lucide.Search
                TASKS -> Lucide.CircleCheck
                CALENDAR -> Lucide.Calendar
                MODULES -> Lucide.Blocks
            }

    /** Místo ikony ve skinu tématu (UFO má vlastní sadu, ostatní témata [icon]). */
    val skinIcon: SkinIcon
        get() =
            when (this) {
                HOME -> SkinIcon.HOME
                SEARCH -> SkinIcon.SEARCH
                TASKS -> SkinIcon.TASKS
                CALENDAR -> SkinIcon.CALENDAR
                MODULES -> SkinIcon.MODULES
            }

    companion object {
        /** Sekce se zapnutými moduly ([enabled] `null` = nenačteno = vše zapnuto). */
        fun visible(enabled: Set<String>?): List<PanelSection> = entries.filter { section -> section.modules.all { ModuleIds.on(enabled, it) } }

        /** Sekce, kterou je cíl [destination], nebo `null` (jiná obrazovka). */
        fun of(destination: NavDestination?): PanelSection? =
            when {
                destination == null -> null
                destination.hasRoute<Route.Files>() -> HOME
                destination.hasRoute<Route.Search>() -> SEARCH
                destination.hasRoute<Route.Tasks>() -> TASKS
                destination.hasRoute<Route.Calendar>() -> CALENDAR
                destination.hasRoute<Route.Modules>() -> MODULES
                else -> null
            }
    }
}

/**
 * Otevře cíl z panelu: zásobník se vrátí na Domů ([Route.Files]) a cíl se otevře nad ním, takže
 * Zpět vede vždy na Domů (vzor Material: Zpět z kořenového cíle vede na výchozí).
 */
fun NavController.openFromPanel(route: Route) {
    if (route == Route.Files) {
        popBackStack<Route.Files>(inclusive = false)
        return
    }
    navigate(route) {
        popUpTo<Route.Files> { inclusive = false }
        // Poznámka se otevírá vždy znovu (jiná cesta = jiný editor), ostatní cíle jen jednou.
        launchSingleTop = route !is Route.Editor
    }
}
