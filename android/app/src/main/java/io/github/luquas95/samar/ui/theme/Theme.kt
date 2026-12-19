package io.github.luquas95.samar.ui.theme

import android.content.Context
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Paleta aktuálního tématu (pro barvy mimo Material: syntaxe, tagy, čáry). */
val LocalSamarPalette = staticCompositionLocalOf { AmoledPalette }

/** Volba tématu v Nastavení; [wire] se ukládá. */
enum class ThemeMode(val wire: String) {
    SYSTEM("system"),
    DARK("dark"),
    LIGHT("light"),
}

/**
 * Uložená volba tématu (SharedPreferences `ui`, klíč `theme`). Čte ji [io.github.luquas95.samar.MainActivity],
 * mění obrazovka Nastavení (`ui/settings`).
 */
class ThemeModeStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences("ui", Context.MODE_PRIVATE)
    private val state = MutableStateFlow(read())

    val mode: StateFlow<ThemeMode> = state.asStateFlow()

    private fun read(): ThemeMode {
        val stored = prefs.getString(KEY, ThemeMode.SYSTEM.wire)
        return ThemeMode.entries.firstOrNull { it.wire == stored } ?: ThemeMode.SYSTEM
    }

    fun set(mode: ThemeMode) {
        prefs.edit().putString(KEY, mode.wire).apply()
        state.value = mode
    }

    private companion object {
        const val KEY = "theme"
    }
}

private fun schemeOf(palette: SamarPalette): ColorScheme {
    val base = if (palette.isDark) darkColorScheme() else lightColorScheme()
    // Plochy (surface, container) mají barvu pozadí: na OLED zůstanou pixely vypnuté (DESIGN.md).
    return base.copy(
        primary = palette.accent,
        onPrimary = palette.bg,
        primaryContainer = palette.bg,
        onPrimaryContainer = palette.accent,
        secondary = palette.fg,
        onSecondary = palette.bg,
        secondaryContainer = palette.selection,
        onSecondaryContainer = palette.accent,
        tertiary = palette.warning,
        onTertiary = palette.bg,
        background = palette.bg,
        onBackground = palette.fg,
        surface = palette.bg,
        onSurface = palette.fg,
        surfaceVariant = palette.bg,
        onSurfaceVariant = palette.muted,
        surfaceContainerLowest = palette.bg,
        surfaceContainerLow = palette.bg,
        surfaceContainer = palette.bg,
        surfaceContainerHigh = palette.bg,
        surfaceContainerHighest = palette.bg,
        inverseSurface = palette.fg,
        inverseOnSurface = palette.bg,
        // Tlačítko akce hlášky (Snackbar, např. „Otevřít“) na ploše barvy textu: barva pozadí jako
        // text hlášky (výchozí fialová Material na zelené skoro nebyla vidět).
        inversePrimary = palette.bg,
        // Obrys polí a tlačítek musí mít proti pozadí aspoň 3:1 (WCAG 1.4.11, GLOB-2): `muted`
        // (3,6:1 v AMOLED). Tenké oddělovače panelů (`outlineVariant`) zůstávají `border`.
        outline = palette.muted,
        outlineVariant = palette.border,
        // Tónová výška (FAB, nabídky, dialogy, listy) by jinak barvu pozadí míchala s výchozí
        // fialovou Material: šedá plocha proti DESIGN.md (GLOB-3).
        surfaceTint = palette.bg,
        surfaceBright = palette.bg,
        surfaceDim = palette.bg,
        error = palette.error,
        onError = palette.bg,
        errorContainer = palette.bg,
        onErrorContainer = palette.error,
        scrim = palette.bg,
    )
}

/** Je téma podle volby [mode] tmavé (SYSTEM se řídí systémem)? */
@Composable
fun isDarkTheme(mode: ThemeMode): Boolean =
    when (mode) {
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
        ThemeMode.DARK -> true
        ThemeMode.LIGHT -> false
    }

/** Téma aplikace: AMOLED (tmavé) nebo světlé; [mode] SYSTEM se řídí systémem. */
@Composable
fun SamarTheme(
    mode: ThemeMode = ThemeMode.SYSTEM,
    content: @Composable () -> Unit,
) {
    val dark = isDarkTheme(mode)
    val palette = if (dark) AmoledPalette else LightPalette
    val selection = TextSelectionColors(handleColor = palette.accent, backgroundColor = palette.selection)
    CompositionLocalProvider(
        LocalSamarPalette provides palette,
        LocalTextSelectionColors provides selection,
    ) {
        MaterialTheme(
            colorScheme = schemeOf(palette),
            typography = SamarTypography,
            content = content,
        )
    }
}
