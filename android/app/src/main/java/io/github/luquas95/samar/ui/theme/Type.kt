package io.github.luquas95.samar.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import io.github.luquas95.samar.R

/**
 * Figtree (SIL OFL 1.1, licence v `assets/licenses/LICENSE-Figtree.txt`): písmo rozhraní i textu
 * poznámek (issue #300). Kód a zkratky mají systémové písmo s pevnou šířkou.
 */
val Figtree =
    FontFamily(
        Font(R.font.figtree_regular, FontWeight.Normal),
        Font(R.font.figtree_italic, FontWeight.Normal, FontStyle.Italic),
        Font(R.font.figtree_medium, FontWeight.Medium),
        Font(R.font.figtree_semibold, FontWeight.SemiBold),
        Font(R.font.figtree_bold, FontWeight.Bold),
        Font(R.font.figtree_bold_italic, FontWeight.Bold, FontStyle.Italic),
    )

private val Default = Typography()

private fun TextStyle.figtree(): TextStyle = copy(fontFamily = Figtree)

/** Typografie Material 3 s písmem Figtree; nadpisy a popisky v polotučném řezu. */
val SamarTypography =
    Typography(
        displayLarge = Default.displayLarge.figtree(),
        displayMedium = Default.displayMedium.figtree(),
        displaySmall = Default.displaySmall.figtree(),
        headlineLarge = Default.headlineLarge.figtree().copy(fontWeight = FontWeight.Bold),
        headlineMedium = Default.headlineMedium.figtree().copy(fontWeight = FontWeight.Bold),
        headlineSmall = Default.headlineSmall.figtree().copy(fontWeight = FontWeight.SemiBold),
        titleLarge = Default.titleLarge.figtree().copy(fontWeight = FontWeight.SemiBold),
        titleMedium = Default.titleMedium.figtree().copy(fontWeight = FontWeight.SemiBold),
        titleSmall = Default.titleSmall.figtree().copy(fontWeight = FontWeight.SemiBold),
        bodyLarge = Default.bodyLarge.figtree(),
        bodyMedium = Default.bodyMedium.figtree(),
        bodySmall = Default.bodySmall.figtree(),
        labelLarge = Default.labelLarge.figtree(),
        labelMedium = Default.labelMedium.figtree(),
        labelSmall = Default.labelSmall.figtree().copy(fontWeight = FontWeight.SemiBold),
    )
