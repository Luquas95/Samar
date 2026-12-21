package io.github.luquas95.samar.ui.theme

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.sin
import kotlin.random.Random

/*
 * Efekty tématu UFO (issue #300). Všechny se kreslí jen ve fázi kreslení (bez nové kompozice);
 * pohyb (dýchání, poblikávání, paprsek) běží jen v tématu s efektem a bez „Omezit animace“.
 */

/** Stálá hodnota pro statickou záři (omezené animace). */
private object Steady : State<Float> {
    override val value: Float = 0.8f
}

/**
 * Zelená záře kolem aktivního nebo hlavního prvku (tlačítko se zvýrazněním, aktivní ikona,
 * vybrané téma, dnešek). [cornerRadius] = zaoblení prvku. Mimo UFO nic nekreslí.
 */
@Composable
fun Modifier.themeGlow(enabled: Boolean = true, cornerRadius: Dp = 8.dp): Modifier {
    val glow = LocalSamarPalette.current.effects.glow
    if (glow == null || !enabled) return this
    val motion = LocalMotion.current
    val strength: State<Float> =
        if (motion.reduced) {
            Steady
        } else {
            // Pomalé „dýchání“ záře.
            rememberInfiniteTransition(label = "záře")
                .animateFloat(
                    initialValue = 0.45f,
                    targetValue = 1f,
                    animationSpec = infiniteRepeatable(tween(2400, easing = FastOutSlowInEasing), RepeatMode.Reverse),
                    label = "dýchání",
                )
        }
    return drawBehind {
        val base = strength.value
        val radius = cornerRadius.toPx()
        for (ring in 1..4) {
            val spread = ring * 2.dp.toPx()
            drawRoundRect(
                color = glow.copy(alpha = base * 0.28f / ring),
                topLeft = Offset(-spread, -spread),
                size = size.copy(width = size.width + 2 * spread, height = size.height + 2 * spread),
                cornerRadius = CornerRadius(radius + spread),
                style = Stroke(width = 2.dp.toPx()),
            )
        }
    }
}

/**
 * Tažný paprsek: kužel světla pod ikonou, který se krátce rozsvítí, když se změní [trigger]
 * (otevření panelu, výběr sekce, stisk ikony). Mimo UFO a s omezenými animacemi nic nekreslí.
 */
@Composable
fun Modifier.tractorBeam(trigger: Any?): Modifier {
    val palette = LocalSamarPalette.current
    val glow = palette.effects.glow
    if (!palette.effects.beam || glow == null) return this
    val motion = LocalMotion.current
    val light = remember { Animatable(0f) }
    LaunchedEffect(trigger, motion.reduced) {
        if (motion.reduced || trigger == null) {
            light.snapTo(0f)
            return@LaunchedEffect
        }
        light.snapTo(0f)
        light.animateTo(1f, tween(MotionDurations.SHORT, easing = LinearEasing))
        light.animateTo(0f, tween(700, easing = FastOutSlowInEasing))
    }
    return drawBehind {
        val alpha = light.value
        if (alpha <= 0f) return@drawBehind
        val top = size.height * 0.75f
        val depth = 44.dp.toPx()
        val narrow = size.width * 0.18f
        val wide = size.width * 0.75f
        val cx = size.width / 2
        val cone =
            Path().apply {
                moveTo(cx - narrow, top)
                lineTo(cx + narrow, top)
                lineTo(cx + wide, top + depth)
                lineTo(cx - wide, top + depth)
                close()
            }
        drawPath(
            path = cone,
            brush = Brush.verticalGradient(listOf(glow.copy(alpha = 0.55f * alpha), Color.Transparent), startY = top, endY = top + depth),
        )
    }
}

/** Jedna hvězda pozadí: poloha (0–1), velikost a fáze poblikávání. */
private class Star(val x: Float, val y: Float, val radius: Float, val phase: Float)

private val Stars: List<Star> =
    Random(300).let { random ->
        List(90) { Star(random.nextFloat(), random.nextFloat(), 0.6f + random.nextFloat() * 1.1f, random.nextFloat() * 2f * PI.toFloat()) }
    }

/**
 * Jemné hvězdné pozadí prázdné plochy (UFO): pomalu poblikává. Nekreslí se pod text poznámky,
 * jen do prázdných ploch (domovská obrazovka). Mimo UFO nic.
 */
@Composable
fun Starfield(modifier: Modifier = Modifier) {
    val palette = LocalSamarPalette.current
    if (!palette.effects.stars) return
    val motion = LocalMotion.current
    val phase: State<Float> =
        if (motion.reduced) {
            remember { object : State<Float> { override val value = 0f } }
        } else {
            rememberInfiniteTransition(label = "hvězdy")
                .animateFloat(
                    initialValue = 0f,
                    targetValue = 2f * PI.toFloat(),
                    animationSpec = infiniteRepeatable(tween(7000, easing = LinearEasing)),
                    label = "poblikávání",
                )
        }
    val color = palette.heading
    Canvas(modifier) {
        val t = phase.value
        for (star in Stars) {
            val twinkle = 0.25f + 0.35f * (1f + sin(t + star.phase)) / 2f
            drawCircle(
                color = color.copy(alpha = twinkle),
                radius = star.radius.dp.toPx(),
                center = Offset(star.x * size.width, star.y * size.height),
            )
        }
    }
}
