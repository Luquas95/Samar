package io.github.luquas95.samar.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

/**
 * Barvy tématu podle `docs/DESIGN.md`. Panely se odlišují čarou ([border]), ne plochou: žádné
 * šedé pozadí. Další barvy ([highlight]) jen pro zvýraznění, barevné tagy a zvýrazněný kód.
 */
@Immutable
data class SamarPalette(
    val bg: Color,
    val fg: Color,
    val accent: Color,
    val border: Color,
    val muted: Color,
    val warning: Color,
    val error: Color,
    val selection: Color,
    val highlight: HighlightColors,
    val isDark: Boolean,
)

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

/** AMOLED: zelená na čistě černé (výchozí téma desktopu). */
val AmoledPalette =
    SamarPalette(
        bg = Color(0xFF000000),
        fg = Color(0xFF00AA00),
        accent = Color(0xFF00FF00),
        border = Color(0xFF0F2A0F),
        muted = Color(0xFF007700),
        warning = Color(0xFFF9E2AF),
        error = Color(0xFFF38BA8),
        selection = Color(0xFF003300),
        highlight = DefaultHighlight,
        isDark = true,
    )

/** Světlé téma: stejné hodnoty jako předvolba `light` na desktopu (`docs/DESIGN.md`, Předvolby). */
val LightPalette =
    SamarPalette(
        bg = Color(0xFFFFFFFF),
        fg = Color(0xFF1F1F1F),
        accent = Color(0xFF006E00),
        border = Color(0xFFD4D4D4),
        muted = Color(0xFF6A6A6A),
        warning = Color(0xFF8A6200),
        error = Color(0xFFB00020),
        selection = Color(0xFFCFE8CF),
        highlight = DefaultHighlight,
        isDark = false,
    )
