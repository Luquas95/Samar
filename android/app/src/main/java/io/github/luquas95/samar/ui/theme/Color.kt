package io.github.luquas95.samar.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance

/**
 * Barvy tématu (issue #300, interní dokument Design). Role: [bg] pozadí obsahu, [bars] horní lišty,
 * [surface] plochy (panel, nabídky, dialogy), [border] linky, [fg] text, [heading] nadpisy,
 * [muted] tlumený text, [accent] zvýraznění, [onAccent] text na zvýraznění, [selection] výběr.
 * Varování a chyba jsou dopočítané tak, aby měly na [bg] kontrast aspoň 4,5 : 1 ([readableOn]).
 * Další barvy ([highlight]) jen pro zvýraznění, barevné tagy a zvýrazněný kód. [effects] jsou
 * efekty tématu, [skin] volitelná sada ikon a ilustrací (`Skin.kt`, jen UFO).
 */
@Immutable
data class SamarPalette(
    val bg: Color,
    val bars: Color,
    val surface: Color,
    val border: Color,
    val fg: Color,
    val heading: Color,
    val muted: Color,
    val accent: Color,
    val onAccent: Color,
    val selection: Color,
    val warning: Color,
    val error: Color,
    val highlight: HighlightColors,
    val isDark: Boolean,
    val effects: ThemeEffects = ThemeEffects.None,
    val skin: ThemeSkin? = null,
)

/**
 * Volitelné efekty tématu (UFO): záře aktivních prvků ([glow]), tažný paprsek pod ikonou sekce
 * ([beam]) a hvězdné pozadí prázdných ploch ([stars]). Pohyb (dýchání záře, poblikávání hvězd,
 * paprsek) vypíná „Omezit animace“; statická záře zůstává.
 */
@Immutable
data class ThemeEffects(
    val glow: Color? = null,
    val beam: Boolean = false,
    val stars: Boolean = false,
) {
    companion object {
        val None = ThemeEffects()
    }
}

/** Barvy `[highlight]` z `theme.toml` (Highlightr), s průhledností. */
@Immutable
data class HighlightColors(
    val pink: Color,
    val red: Color,
    val orange: Color,
    val yellow: Color,
    val green: Color,
    val cyan: Color,
    val blue: Color,
    val purple: Color,
    val grey: Color,
)

/** `#RRGGBBAA` z `theme.toml` (alfa na konci) → Color. */
private fun rgba(value: Long): Color {
    val r = (value shr 24) and 0xFF
    val g = (value shr 16) and 0xFF
    val b = (value shr 8) and 0xFF
    val a = value and 0xFF
    return Color(red = r.toInt(), green = g.toInt(), blue = b.toInt(), alpha = a.toInt())
}

val DefaultHighlight =
    HighlightColors(
        pink = rgba(0xFFB8EBA6),
        red = rgba(0xFF5582A6),
        orange = rgba(0xFFB86CA6),
        yellow = rgba(0xFFF3A3A6),
        green = rgba(0xBBFABBA6),
        cyan = rgba(0xABF7F7A6),
        blue = rgba(0xADCCFFA6),
        purple = rgba(0xD2B3FFA6),
        grey = rgba(0xCACFD9A6),
    )

/** Kontrast dvou barev podle WCAG 2.x (1–21). */
fun contrast(a: Color, b: Color): Float {
    val la = a.compositeOver(b).luminance()
    val lb = b.luminance()
    return (maxOf(la, lb) + 0.05f) / (minOf(la, lb) + 0.05f)
}

/**
 * [base] posunutá k bílé (tmavé pozadí) nebo k černé (světlé pozadí) jen tolik, aby měla na [bg]
 * kontrast aspoň [ratio]. Barva, která požadavek splňuje, zůstane beze změny.
 */
fun readableOn(base: Color, bg: Color, ratio: Float = 4.5f): Color {
    if (contrast(base, bg) >= ratio) return base
    val target = if (bg.luminance() < 0.5f) Color.White else Color.Black
    for (step in 1..20) {
        val candidate = lerp(base, target, step / 20f)
        if (contrast(candidate, bg) >= ratio) return candidate
    }
    return target
}

/** Výchozí odstíny varování a chyby, ze kterých se dopočítá barva pro každé téma. */
private val WarningBase = Color(0xFFD9A400)
private val ErrorBase = Color(0xFFE5484D)

private fun palette(
    bg: Long,
    bars: Long,
    surface: Long,
    border: Long,
    fg: Long,
    heading: Long,
    muted: Long,
    accent: Long,
    onAccent: Long,
    selection: Long,
    isDark: Boolean,
    effects: ThemeEffects = ThemeEffects.None,
    skin: ThemeSkin? = null,
): SamarPalette {
    val background = Color(bg)
    return SamarPalette(
        bg = background,
        bars = Color(bars),
        surface = Color(surface),
        border = Color(border),
        fg = Color(fg),
        heading = Color(heading),
        muted = Color(muted),
        accent = Color(accent),
        onAccent = Color(onAccent),
        selection = Color(selection),
        warning = readableOn(WarningBase, background),
        error = readableOn(ErrorBase, background),
        highlight = DefaultHighlight,
        isDark = isDark,
        effects = effects,
        skin = skin,
    )
}

/** Default (výchozí): teplé světlé téma. */
val DefaultPalette =
    palette(
        bg = 0xFFFBF7F0, bars = 0xFFF3ECE0, surface = 0xFFFFFFFF, border = 0xFFE2D8C7,
        fg = 0xFF4A4038, heading = 0xFF2B2622, muted = 0xFF8F8272,
        accent = 0xFFC2552D, onAccent = 0xFFFFF8F0, selection = 0xFFF6E3D6, isDark = false,
    )

/** Dark: tmavě zelenošedé téma. */
val DarkPalette =
    palette(
        bg = 0xFF0B0F0E, bars = 0xFF111816, surface = 0xFF111816, border = 0xFF1F2A26,
        fg = 0xFFB7C4BE, heading = 0xFFE9F2EE, muted = 0xFF74857D,
        accent = 0xFF3DDC97, onAccent = 0xFF04140D, selection = 0xFF14261F, isDark = true,
    )

/** Ocean: tmavě modré téma. */
val OceanPalette =
    palette(
        bg = 0xFF0A1B26, bars = 0xFF0F2633, surface = 0xFF0F2633, border = 0xFF1D3C4C,
        fg = 0xFFB4CBD6, heading = 0xFFEAF6FA, muted = 0xFF6F8E9C,
        accent = 0xFF35C6D9, onAccent = 0xFF03202A, selection = 0xFF133645, isDark = true,
    )

/** X: černá s oranžovým zvýrazněním. */
val XPalette =
    palette(
        bg = 0xFF000000, bars = 0xFF151515, surface = 0xFF1B1B1B, border = 0xFF2E2E2E,
        fg = 0xFFC6C6C6, heading = 0xFFFFFFFF, muted = 0xFF8A8A8A,
        accent = 0xFFFF9000, onAccent = 0xFF000000, selection = 0xFF2B1F0A, isDark = true,
    )

/**
 * UFO: tmavě fialové téma se zelenou září, tažným paprskem, hvězdným pozadím a kresleným skinem
 * (ikony sekcí a ilustrace, [UfoSkin]).
 */
val UfoPalette =
    palette(
        bg = 0xFF07060F, bars = 0xFF0C0A1A, surface = 0xFF110E24, border = 0xFF2A2452,
        fg = 0xFFBDB8E0, heading = 0xFFF2F0FF, muted = 0xFF7A74A8,
        accent = 0xFFA6FF3D, onAccent = 0xFF0B1500, selection = 0xFF221B47, isDark = true,
        effects = ThemeEffects(glow = Color(0xFFA6FF3D), beam = true, stars = true),
        skin = UfoSkin,
    )

/**
 * AMOLED: zelená na čistě černé, dosavadní tmavý vzhled beze změny barev (plochy, lišty
 * i nadpisy mají barvu pozadí a zvýraznění jako dřív).
 */
val AmoledPalette =
    SamarPalette(
        bg = Color(0xFF000000),
        bars = Color(0xFF000000),
        surface = Color(0xFF000000),
        border = Color(0xFF0F2A0F),
        fg = Color(0xFF00AA00),
        heading = Color(0xFF00FF00),
        muted = Color(0xFF007700),
        accent = Color(0xFF00FF00),
        onAccent = Color(0xFF000000),
        selection = Color(0xFF003300),
        warning = Color(0xFFF9E2AF),
        error = Color(0xFFF38BA8),
        highlight = DefaultHighlight,
        isDark = true,
    )
