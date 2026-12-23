package io.github.luquas95.samar.ui.theme

import android.content.Context
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.core.DiagramTheme
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Paleta aktuálního tématu (pro barvy mimo Material: syntaxe, tagy, čáry, panel). Při přepnutí
 * tématu se barvy krátce prolínají; drahé věci (zvýraznění editoru, HTML čtení, diagramy) berou
 * ustálenou [LocalThemePalette].
 */
val LocalSamarPalette = staticCompositionLocalOf { DefaultPalette }

/** Cílová paleta tématu bez prolínání (mění se jednou za přepnutí tématu). */
val LocalThemePalette = staticCompositionLocalOf { DefaultPalette }

/** Barvy tématu pro diagramy Mermaid v jádru. */
fun SamarPalette.diagramTheme(): DiagramTheme =
    DiagramTheme(
        dark = isDark,
        background = bg.toArgb(),
        text = fg.toArgb(),
        muted = muted.toArgb(),
        accent = accent.toArgb(),
    )

/**
 * Volba tématu v Nastavení (volba `theme.preset`, hodnoty [wire] stejné jako na desktopu).
 * [SYSTEM] = světlý systém Default, tmavý Dark.
 */
enum class ThemeId(val wire: String) {
    DEFAULT("default"),
    DARK("dark"),
    OCEAN("ocean"),
    X("x"),
    UFO("ufo"),
    AMOLED("amoled"),
    SYSTEM("system"),
    ;

    companion object {
        /**
         * Téma z uložené hodnoty. Dřívější volby Androidu: `light` (světlé) → Default; tmavé
         * téma bylo AMOLED, proto se stará hodnota pod klíčem `theme` čte zvlášť ([ThemeStore]).
         */
        fun of(wire: String?): ThemeId? =
            when (wire) {
                "light" -> DEFAULT
                else -> entries.firstOrNull { it.wire == wire }
            }
    }
}

/** Paleta tématu [id]; [systemDark] rozhoduje u [ThemeId.SYSTEM]. */
fun paletteOf(id: ThemeId, systemDark: Boolean): SamarPalette =
    when (id) {
        ThemeId.DEFAULT -> DefaultPalette
        ThemeId.DARK -> DarkPalette
        ThemeId.OCEAN -> OceanPalette
        ThemeId.X -> XPalette
        ThemeId.UFO -> UfoPalette
        ThemeId.AMOLED -> AmoledPalette
        ThemeId.SYSTEM -> if (systemDark) DarkPalette else DefaultPalette
    }

/**
 * Volby vzhledu zařízení (SharedPreferences `ui`): téma (`theme.preset`) a „Omezit animace“
 * (`appearance.reduce-motion`). Čte je [io.github.luquas95.samar.MainActivity], mění Nastavení.
 */
class ThemeStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences("ui", Context.MODE_PRIVATE)
    private val themeState = MutableStateFlow(readTheme())
    private val reduceState = MutableStateFlow(prefs.getBoolean(KEY_REDUCE_MOTION, false))

    val theme: StateFlow<ThemeId> = themeState.asStateFlow()
    val reduceMotion: StateFlow<Boolean> = reduceState.asStateFlow()

    private fun readTheme(): ThemeId {
        ThemeId.of(prefs.getString(KEY_THEME, null))?.let { return it }
        // Volba z dřívější verze (`theme` = system / dark / light): tmavé bylo AMOLED.
        return when (prefs.getString(LEGACY_KEY, null)) {
            "dark" -> ThemeId.AMOLED
            "light" -> ThemeId.DEFAULT
            "system" -> ThemeId.SYSTEM
            else -> ThemeId.DEFAULT
        }
    }

    fun setTheme(id: ThemeId) {
        prefs.edit().putString(KEY_THEME, id.wire).remove(LEGACY_KEY).apply()
        themeState.value = id
    }

    fun setReduceMotion(reduce: Boolean) {
        prefs.edit().putBoolean(KEY_REDUCE_MOTION, reduce).apply()
        reduceState.value = reduce
    }

    companion object {
        const val KEY_THEME = "theme.preset"
        const val KEY_REDUCE_MOTION = "appearance.reduce-motion"
        private const val LEGACY_KEY = "theme"
    }
}

private fun schemeOf(palette: SamarPalette): ColorScheme {
    val base = if (palette.isDark) darkColorScheme() else lightColorScheme()
    // Obsah má barvu pozadí, plochy nad ním (nabídky, dialogy, listy) barvu `surface`; v AMOLED
    // jsou obě černé, na OLED zůstanou pixely vypnuté (DESIGN.md).
    return base.copy(
        primary = palette.accent,
        onPrimary = palette.onAccent,
        primaryContainer = palette.selection,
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
        surfaceContainerLowest = palette.surface,
        surfaceContainerLow = palette.surface,
        surfaceContainer = palette.surface,
        surfaceContainerHigh = palette.surface,
        surfaceContainerHighest = palette.surface,
        inverseSurface = palette.heading,
        inverseOnSurface = palette.bg,
        // Tlačítko akce hlášky (Snackbar, např. „Otevřít“) na ploše barvy nadpisů: barva pozadí.
        inversePrimary = palette.bg,
        // Obrys polí a tlačítek musí mít proti pozadí aspoň 3:1 (WCAG 1.4.11, GLOB-2): `muted`.
        // Tenké oddělovače panelů (`outlineVariant`) zůstávají `border`.
        outline = palette.muted,
        outlineVariant = palette.border,
        // Tónová výška (FAB, nabídky, dialogy, listy) by jinak barvu míchala s výchozí fialovou
        // Material (GLOB-3).
        surfaceTint = Color.Transparent,
        surfaceBright = palette.surface,
        surfaceDim = palette.bg,
        error = palette.error,
        onError = palette.bg,
        errorContainer = palette.bg,
        onErrorContainer = palette.error,
        scrim = Color.Black,
    )
}

/** Zaoblení podle issue #300: řádky 6, tlačítka a pole 8, dlaždice a dialogy 14. */
private val SamarShapes =
    Shapes(
        extraSmall = RoundedCornerShape(6.dp),
        small = RoundedCornerShape(8.dp),
        medium = RoundedCornerShape(14.dp),
        large = RoundedCornerShape(14.dp),
        extraLarge = RoundedCornerShape(14.dp),
    )

/** Je téma [id] tmavé (SYSTEM se řídí systémem)? */
@Composable
fun isDarkTheme(id: ThemeId): Boolean = paletteOf(id, isSystemInDarkTheme()).isDark

/** Barva, která se při změně tématu prolne ([motion] omezený = hned). */
@Composable
private fun Color.crossfade(motion: Motion): Color {
    val value by animateColorAsState(this, motion.spec(MotionDurations.THEME), label = "téma")
    return value
}

/** Paleta, jejíž barvy se při přepnutí tématu prolnou (jen během přechodu se překresluje). */
@Composable
private fun animated(target: SamarPalette, motion: Motion): SamarPalette =
    target.copy(
        bg = target.bg.crossfade(motion),
        bars = target.bars.crossfade(motion),
        surface = target.surface.crossfade(motion),
        border = target.border.crossfade(motion),
        fg = target.fg.crossfade(motion),
        heading = target.heading.crossfade(motion),
        muted = target.muted.crossfade(motion),
        accent = target.accent.crossfade(motion),
        onAccent = target.onAccent.crossfade(motion),
        selection = target.selection.crossfade(motion),
    )

/**
 * Téma aplikace podle volby [theme]. Material 3 je jen stavebnice: barvy jsou vždy z palety
 * Samaru, dynamické barvy z tapety se nepoužívají. [reduceMotion] = volba „Omezit animace“;
 * omezení pohybu v systému se přidá v [rememberMotion].
 */
@Composable
fun SamarTheme(
    theme: ThemeId = ThemeId.DEFAULT,
    reduceMotion: Boolean = false,
    content: @Composable () -> Unit,
) {
    val target = paletteOf(theme, isSystemInDarkTheme())
    val motion = rememberMotion(reduceMotion)
    val palette = animated(target, motion)
    val scheme = remember(palette) { schemeOf(palette) }
    val selection = TextSelectionColors(handleColor = palette.accent, backgroundColor = palette.selection)
    CompositionLocalProvider(
        LocalSamarPalette provides palette,
        LocalThemePalette provides target,
        LocalMotion provides motion,
        LocalTextSelectionColors provides selection,
    ) {
        MaterialTheme(
            colorScheme = scheme,
            // Komponenty Material (bubliny, nabídky, přepínače) se řídí touž volbou pohybu.
            motionScheme = motion.materialScheme(),
            typography = SamarTypography,
            shapes = SamarShapes,
            content = content,
        )
    }
}
