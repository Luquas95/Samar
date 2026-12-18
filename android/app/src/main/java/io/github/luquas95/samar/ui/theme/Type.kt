package io.github.luquas95.samar.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import io.github.luquas95.samar.R

/** Liberation Sans (SIL OFL, licence v assets/licenses), stejné písmo jako na desktopu. */
val LiberationSans =
    FontFamily(
        Font(R.font.liberation_sans_regular, FontWeight.Normal),
        Font(R.font.liberation_sans_bold, FontWeight.Bold),
        Font(R.font.liberation_sans_italic, FontWeight.Normal, FontStyle.Italic),
        Font(R.font.liberation_sans_bold_italic, FontWeight.Bold, FontStyle.Italic),
    )

private val Default = Typography()

private fun TextStyle.liberation(): TextStyle = copy(fontFamily = LiberationSans)

/** Typografie Material 3 s písmem Liberation Sans. */
val SamarTypography =
    Typography(
        displayLarge = Default.displayLarge.liberation(),
        displayMedium = Default.displayMedium.liberation(),
        displaySmall = Default.displaySmall.liberation(),
        headlineLarge = Default.headlineLarge.liberation(),
        headlineMedium = Default.headlineMedium.liberation(),
        headlineSmall = Default.headlineSmall.liberation(),
        titleLarge = Default.titleLarge.liberation(),
        titleMedium = Default.titleMedium.liberation(),
        titleSmall = Default.titleSmall.liberation(),
        bodyLarge = Default.bodyLarge.liberation(),
        bodyMedium = Default.bodyMedium.liberation(),
        bodySmall = Default.bodySmall.liberation(),
        labelLarge = Default.labelLarge.liberation(),
        labelMedium = Default.labelMedium.liberation(),
        labelSmall = Default.labelSmall.liberation(),
    )
