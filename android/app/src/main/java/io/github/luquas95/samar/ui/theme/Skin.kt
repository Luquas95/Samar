package io.github.luquas95.samar.ui.theme

import androidx.annotation.DrawableRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.vectorResource
import io.github.luquas95.samar.R

/*
 * Skin tématu (issue #303): volitelná sada ikon sekcí a ilustrací, součást popisu tématu jako
 * data (téma = paleta + efekty + skin). Obrazovky se ptají na místo ([SkinIcon], [SkinSpot]),
 * nikdy na konkrétní téma; téma bez skinu ([SamarPalette.skin] `null`) nic z toho nemá.
 */

/** Ikony, které smí skin nahradit (řada ikon panelu a Nastavení v patičce). */
enum class SkinIcon { HOME, SEARCH, TASKS, CALENDAR, MODULES, SETTINGS }

/** Místa pro ilustrace. Ilustrace je jen tam, kde není obsah, a jen když se vejde. */
enum class SkinSpot {
    /** Panel dole nad košem, když je pod stromem volné místo. */
    PANEL_FOOT,

    /** Domů dole, široká plocha (tablet). */
    HOME_BAND_WIDE,

    /** Domů dole, úzká plocha (telefon). */
    HOME_BAND_NARROW,

    /** Domů bez obsahu. */
    EMPTY_HOME,

    /** Hledání bez výsledků. */
    EMPTY_SEARCH,

    /** Prázdný koš. */
    EMPTY_TRASH,
}

/**
 * Jedna ilustrace: rastr s průhledným pozadím ([res]), poměr stran [aspect] (šířka / výška)
 * a jestli se jemně vznáší ([floats], vypíná „Omezit animace“; obrázek zůstane).
 */
@Immutable
data class SkinArt(@DrawableRes val res: Int, val aspect: Float, val floats: Boolean = false)

/** Skin tématu: náhradní ikony ([icons], vector drawable) a ilustrace ([art]). */
@Immutable
data class ThemeSkin(val icons: Map<SkinIcon, Int>, val art: Map<SkinSpot, SkinArt>)

/**
 * Kreslený skin tématu UFO: ikony Phosphor (MIT) a ilustrace z návrhu (vygenerované nástrojem
 * pro návrh, pozadí odstraněné skriptem; přehled licencí v Nastavení → O aplikaci).
 */
val UfoSkin =
    ThemeSkin(
        icons =
            mapOf(
                SkinIcon.HOME to R.drawable.ic_phosphor_planet,
                SkinIcon.SEARCH to R.drawable.ic_phosphor_binoculars,
                SkinIcon.TASKS to R.drawable.ic_phosphor_rocket_launch,
                SkinIcon.CALENDAR to R.drawable.ic_phosphor_moon_stars,
                SkinIcon.MODULES to R.drawable.ic_phosphor_flying_saucer,
                SkinIcon.SETTINGS to R.drawable.ic_phosphor_gear_six,
            ),
        art =
            mapOf(
                SkinSpot.PANEL_FOOT to SkinArt(R.drawable.ufo_krajina_panel, 704f / 294f),
                SkinSpot.HOME_BAND_WIDE to SkinArt(R.drawable.ufo_krajina_pas, 1584f / 175f),
                SkinSpot.HOME_BAND_NARROW to SkinArt(R.drawable.ufo_krajina_panel, 704f / 294f),
                SkinSpot.EMPTY_HOME to SkinArt(R.drawable.ufo_talir, 411f / 660f, floats = true),
                SkinSpot.EMPTY_SEARCH to SkinArt(R.drawable.ufo_lupa, 443f / 590f),
                SkinSpot.EMPTY_TRASH to SkinArt(R.drawable.ufo_kos, 488f / 510f),
            ),
    )

/** Ikona [key] ze skinu aktuálního tématu, jinak [fallback] (Lucide). */
@Composable
fun skinIcon(key: SkinIcon, fallback: ImageVector): ImageVector {
    val res = LocalThemePalette.current.skin?.icons?.get(key) ?: return fallback
    return ImageVector.vectorResource(res)
}

/** Ilustrace pro místo [spot] ze skinu aktuálního tématu, nebo `null` (téma ji nemá). */
@Composable
fun skinArt(spot: SkinSpot): SkinArt? = LocalThemePalette.current.skin?.art?.get(spot)
