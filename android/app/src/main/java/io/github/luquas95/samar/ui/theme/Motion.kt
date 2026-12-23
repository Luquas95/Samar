package io.github.luquas95.samar.ui.theme

import android.content.Context
import android.provider.Settings
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.material3.MotionScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntOffset
import androidx.lifecycle.compose.LifecycleResumeEffect

/** Délky animací (issue #300: krátké a účelné, 120–220 ms). */
object MotionDurations {
    /** Bublina, aktivní položka, jezdec přepínače. */
    const val SHORT = 120

    /** Rozbalení složky, nabídky, dialogy. */
    const val MEDIUM = 180

    /** Vysunutí panelu, prolnutí barev tématu. */
    const val PANEL = 220
    const val THEME = 220
}

/**
 * Pohyb rozhraní. [reduced] = vypnuté animace: volba „Omezit animace“ (`appearance.reduce-motion`)
 * nebo systémové „Odstranit animace“ (měřítko délky animací 0). Přechody jsou pak okamžité
 * a nekonečné efekty (dýchání záře, hvězdy, paprsek) se nespouštějí.
 */
@Immutable
data class Motion(val reduced: Boolean) {
    /** Plynulý náběh i doběh, nebo okamžitě. */
    fun <T> spec(durationMillis: Int = MotionDurations.MEDIUM): FiniteAnimationSpec<T> =
        if (reduced) snap() else tween(durationMillis, easing = FastOutSlowInEasing)

    /** Rozbalení (složka ve stromu, oddíl). */
    fun expand(): EnterTransition =
        if (reduced) EnterTransition.None else expandVertically(spec(MotionDurations.MEDIUM)) + fadeIn(spec(MotionDurations.MEDIUM))

    fun collapse(): ExitTransition =
        if (reduced) ExitTransition.None else shrinkVertically(spec(MotionDurations.MEDIUM)) + fadeOut(spec(MotionDurations.MEDIUM))

    /** Posun (panel); [spec] pro [IntOffset]. */
    fun offset(durationMillis: Int = MotionDurations.PANEL): FiniteAnimationSpec<IntOffset> = spec(durationMillis)

    /**
     * Pohyb komponent Material 3 (bublina, rozbalovací nabídka, přepínač): s omezeným pohybem
     * všechny přechody okamžité, jinak standardní schéma Material.
     */
    fun materialScheme(): MotionScheme = if (reduced) ReducedMotionScheme else MotionScheme.standard()

    companion object {
        /**
         * Pohyb podle volby „Omezit animace“ ([userReduced]) a systémového měřítka délky animací
         * ([animatorScale], `Settings.Global.ANIMATOR_DURATION_SCALE`): kterékoli z nich animace vypne.
         */
        fun of(userReduced: Boolean, animatorScale: Float): Motion = Motion(reduced = userReduced || animationsOff(animatorScale))
    }
}

/** Schéma pohybu Material bez animací (všechny přechody hned, [snap]). */
private object ReducedMotionScheme : MotionScheme {
    override fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T> = snap()

    override fun <T> fastSpatialSpec(): FiniteAnimationSpec<T> = snap()

    override fun <T> slowSpatialSpec(): FiniteAnimationSpec<T> = snap()

    override fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T> = snap()

    override fun <T> fastEffectsSpec(): FiniteAnimationSpec<T> = snap()

    override fun <T> slowEffectsSpec(): FiniteAnimationSpec<T> = snap()
}

/**
 * Vypíná systém animace? „Odstranit animace“ v přístupnosti i měřítko délky animací 0
 * ve vývojářských volbách nastaví `ANIMATOR_DURATION_SCALE` na 0.
 */
fun animationsOff(animatorScale: Float): Boolean = animatorScale <= 0f

val LocalMotion = staticCompositionLocalOf { Motion(reduced = false) }

/** Systémové měřítko délky animací (1 = normální, 0 = vypnuté). */
fun systemAnimatorScale(context: Context): Float =
    Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)

/** Pohyb podle volby [userReduced] a systému; systém se znovu přečte po návratu do aplikace. */
@Composable
fun rememberMotion(userReduced: Boolean): Motion {
    val context = LocalContext.current
    var scale by remember { mutableFloatStateOf(systemAnimatorScale(context)) }
    LifecycleResumeEffect(context) {
        scale = systemAnimatorScale(context)
        onPauseOrDispose {}
    }
    return remember(userReduced, scale) { Motion.of(userReduced, scale) }
}
