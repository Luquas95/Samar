package io.github.luquas95.samar.ui.theme

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.roundToInt
import kotlin.math.sin

/*
 * Kreslení ilustrací skinu (issue #303). Pravidlo: ilustrace nikdy pod textem a nikdy neubírají
 * místo obsahu. Obsah se změří první; ilustrace dostane jen zbylé místo, a když se nevejde
 * v nejmenší velikosti, nezobrazí se vůbec (ani se nesloží, takže nic neběží).
 */

/** Šířka plochy, od které Domů dostane široký pás krajiny (tablet). */
private val WideBand = 600.dp

/** Mezera mezi obrázkem a obsahem prázdného stavu. */
private val ArtGap = 16.dp

/** Velikost obrázku nad prázdným stavem: nejvýš a nejméně (menší by nebyl čitelný). */
private val HeroMax = 220.dp
private val HeroMin = 96.dp

/**
 * Ilustrace [art] bez popisu pro čtečku (jen dekorace). Talíř se jemně vznáší; „Omezit animace“
 * pohyb vypne a obrázek nechá stát.
 */
@Composable
fun SkinImage(art: SkinArt, modifier: Modifier = Modifier) {
    val motion = LocalMotion.current
    val hover =
        if (art.floats && !motion.reduced) {
            rememberInfiniteTransition(label = "vznášení")
                .animateFloat(
                    initialValue = 0f,
                    targetValue = 2f * PI.toFloat(),
                    animationSpec = infiniteRepeatable(tween(HOVER_PERIOD_MS, easing = LinearEasing)),
                    label = "talíř",
                )
        } else {
            null
        }
    val lift = with(LocalDensity.current) { HOVER_DP.dp.toPx() }
    Image(
        painter = painterResource(art.res),
        contentDescription = null,
        contentScale = ContentScale.Fit,
        modifier =
            modifier.graphicsLayer {
                // Čte se jen ve fázi kreslení: vznášení nepřekresluje kompozici.
                if (hover != null) translationY = sin(hover.value) * lift
            },
    )
}

private const val HOVER_PERIOD_MS = 3600
private const val HOVER_DP = 5f

/** Výsledek [planArt]: výška obrázku nad obsahem (0 = bez něj) a jestli je vidět pás dole. */
internal data class ArtPlan(val hero: Int, val band: Boolean)

/**
 * Kolik místa dostanou ilustrace prázdného stavu na ploše výšky [height] s obsahem výšky
 * [content] (vše v pixelech). Obsah má vždy přednost; obrázek nad ním ([heroMax], nejméně
 * [heroMin], 0 = téma ho nemá) má přednost před pásem dole ([band], 0 = žádný). Když se obsah
 * nevejde ani sám, žádná ilustrace není.
 */
internal fun planArt(height: Int, content: Int, gap: Int, heroMax: Int, heroMin: Int, band: Int): ArtPlan {
    if (content > height) return ArtPlan(0, false)
    fun heroIn(space: Int): Int {
        if (heroMax <= 0) return 0
        val size = minOf(heroMax, space - content - gap)
        return if (size >= heroMin) size else 0
    }
    val alone = heroIn(height)
    if (band <= 0) return ArtPlan(alone, false)
    if (alone == 0) return ArtPlan(0, content + band <= height)
    val withBand = heroIn(height - band)
    return if (withBand > 0) ArtPlan(withBand, true) else ArtPlan(alone, false)
}

/**
 * Prázdný stav s ilustracemi: [content] (texty a tlačítka, vlastní velikost) uprostřed, nad ním
 * obrázek [hero] a dole přes celou šířku pás krajiny ([bandWide] od 600 dp, jinak [bandNarrow]).
 * Ilustrace dostanou jen místo, které obsah nepotřebuje ([planArt]). [stars] = hvězdné pozadí
 * tématu (jen UFO, [Starfield]). Bez ilustrací je obsah jen uprostřed plochy.
 */
@Composable
fun ArtLayout(
    hero: SkinArt?,
    modifier: Modifier = Modifier,
    bandWide: SkinArt? = null,
    bandNarrow: SkinArt? = null,
    stars: Boolean = false,
    content: @Composable () -> Unit,
) {
    if (hero == null && bandWide == null && bandNarrow == null) {
        Box(modifier, contentAlignment = Alignment.Center) {
            if (stars) Starfield(Modifier.matchParentSize())
            content()
        }
        return
    }
    SubcomposeLayout(modifier) { constraints ->
        val width = constraints.maxWidth
        val height = constraints.maxHeight
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val main = subcompose(ArtSlot.CONTENT, content).map { it.measure(loose) }
        val contentHeight = main.maxOfOrNull { it.height } ?: 0
        val band = if (width.toDp() >= WideBand) bandWide else bandNarrow
        val bandHeight = band?.let { (width / it.aspect).roundToInt() } ?: 0
        // Obrázek se vejde i na šířku (s okrajem 24 dp po stranách).
        val heroMax =
            hero?.let { art -> minOf(HeroMax.roundToPx(), ((width - 48.dp.roundToPx()) / art.aspect).roundToInt()) } ?: 0
        val plan =
            planArt(
                height = height,
                content = contentHeight,
                gap = ArtGap.roundToPx(),
                heroMax = heroMax,
                heroMin = HeroMin.roundToPx(),
                band = bandHeight,
            )
        val background =
            if (stars) {
                subcompose(ArtSlot.STARS) { Starfield() }.map { it.measure(Constraints.fixed(width, height)) }
            } else {
                emptyList()
            }
        val heroImage =
            if (plan.hero > 0 && hero != null) {
                val heroWidth = (plan.hero * hero.aspect).roundToInt()
                subcompose(ArtSlot.HERO) { SkinImage(hero) }.map { it.measure(Constraints.fixed(heroWidth, plan.hero)) }
            } else {
                emptyList()
            }
        val bandImage =
            if (plan.band && band != null) {
                subcompose(ArtSlot.BAND) { SkinImage(band) }.map { it.measure(Constraints.fixed(width, bandHeight)) }
            } else {
                emptyList()
            }
        val area = height - if (bandImage.isEmpty()) 0 else bandHeight
        val block = contentHeight + if (heroImage.isEmpty()) 0 else plan.hero + ArtGap.roundToPx()
        layout(width, height) {
            background.forEach { it.place(0, 0) }
            var y = ((area - block) / 2).coerceAtLeast(0)
            heroImage.forEach {
                it.place((width - it.width) / 2, y)
                y += plan.hero + ArtGap.roundToPx()
            }
            main.forEach { it.place((width - it.width) / 2, y) }
            bandImage.forEach { it.place(0, height - bandHeight) }
        }
    }
}

private enum class ArtSlot { STARS, HERO, CONTENT, BAND }

/** Kam patří pás krajiny pod obsahem stránky, která se roluje ([planFootBand]). */
internal enum class FootBand {
    /** Obsah i pás se vejdou: pás je přikotvený na spodním okraji obrazovky. */
    ANCHORED,

    /** Obsah je delší než obrazovka: pás je na konci obsahu, celý se ukáže po dorolování. */
    END,

    /** Pod obsahem není místo ani na zmenšený pás: nekreslí se. */
    HIDDEN,
}

/** Umístění pásu a jeho výška v px (u [FootBand.ANCHORED] případně zmenšená, 0 = bez pásu). */
internal data class FootPlan(val place: FootBand, val height: Int)

/** Nejmenší zmenšení pásu krajiny v procentech plné výšky; menší pás se už nekreslí. */
internal const val FOOT_BAND_MIN_PERCENT = 60

/**
 * Umístění pásu výšky [band] pod obsahem výšky [content] na obrazovce výšky [viewport] (px).
 * Pás nikdy nepřekrývá obsah a v klidu nikdy není vidět jen zčásti: buď se vejde celý pod obsah
 * (přikotvený dole), nebo se vejde zmenšený (proporcionálně, nejméně na [FOOT_BAND_MIN_PERCENT] %
 * plné výšky), nebo je až za koncem delšího obsahu, nebo se nekreslí.
 */
internal fun planFootBand(viewport: Int, content: Int, band: Int): FootPlan {
    val free = viewport - content
    return when {
        band <= 0 -> FootPlan(FootBand.HIDDEN, 0)
        band <= free -> FootPlan(FootBand.ANCHORED, band)
        content > viewport -> FootPlan(FootBand.END, band)
        free > 0 && free.toLong() * 100 >= band.toLong() * FOOT_BAND_MIN_PERCENT -> FootPlan(FootBand.ANCHORED, free)
        else -> FootPlan(FootBand.HIDDEN, 0)
    }
}

/**
 * Obsah rolované stránky (vlastní výška, vždy nahoře) a pod ním pás krajiny [band] ([planFootBand]);
 * [viewport] = výška viditelné části stránky v px. Plný pás je přes celou šířku, zmenšený je
 * uprostřed. Bez pásu jen obsah. Pás se skládá, jen když se kreslí, takže skrytý nic nespouští
 * (vznášení, animace).
 */
@Composable
fun FootBandLayout(band: SkinArt?, viewport: Int, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    SubcomposeLayout(modifier) { constraints ->
        val width = constraints.maxWidth
        val loose = constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity)
        val main = subcompose(FootSlot.CONTENT, content).map { it.measure(loose) }
        val contentHeight = main.maxOfOrNull { it.height } ?: 0
        val fullHeight = band?.let { (width / it.aspect).roundToInt() } ?: 0
        val plan = planFootBand(viewport, contentHeight, fullHeight)
        val bandHeight = plan.height
        val bandWidth = band?.let { if (bandHeight == fullHeight) width else (bandHeight * it.aspect).roundToInt().coerceAtMost(width) } ?: 0
        val bandImage =
            if (plan.place != FootBand.HIDDEN && band != null && bandHeight > 0) {
                subcompose(FootSlot.BAND) { SkinImage(band) }.map { it.measure(Constraints.fixed(bandWidth, bandHeight)) }
            } else {
                emptyList()
            }
        val natural =
            when (plan.place) {
                FootBand.ANCHORED -> maxOf(viewport, contentHeight + bandHeight)
                FootBand.END -> contentHeight + bandHeight
                FootBand.HIDDEN -> contentHeight
            }
        // Nejmenší výšku (fillMaxSize před verticalScroll) vyplnit sám: menší rozvržení by rodič
        // vycentroval a nad obsahem by zůstal prázdný pruh.
        val height = natural.coerceIn(constraints.minHeight, constraints.maxHeight)
        layout(width, height) {
            main.forEach { it.place(0, 0) }
            bandImage.forEach { it.place((width - it.width) / 2, height - it.height) }
        }
    }
}

private enum class FootSlot { CONTENT, BAND }

/**
 * Kolik pixelů zůstává v seznamu pod poslední položkou. 0, když seznam není vidět celý
 * (poslední položka [lastIndex] není poslední z [total]); prázdný seznam má volnou celou výšku.
 */
internal fun freeBelow(total: Int, lastIndex: Int?, lastEnd: Int, viewportEnd: Int): Int =
    when {
        total == 0 -> viewportEnd
        lastIndex == null || lastIndex != total - 1 -> 0
        else -> (viewportEnd - lastEnd).coerceAtLeast(0)
    }

private fun LazyListLayoutInfo.freeBelow(): Int {
    val last = visibleItemsInfo.lastOrNull()
    return freeBelow(totalItemsCount, last?.index, last?.let { it.offset + it.size } ?: 0, viewportEndOffset - afterContentPadding)
}

/**
 * Ilustrace [spot] dole v seznamu [list] (panel pod stromem): jen když je pod poslední položkou
 * dost volného místa, takže nikdy nepřekryje řádek ani neubere místo. Při rozbalení složky, které
 * místo zaplní, zmizí. Seznam pod ní dál dostává dotyky (obrázek je nereaguje).
 */
@Composable
fun BoxScope.ListFootArt(list: LazyListState, spot: SkinSpot, padding: Dp = 8.dp) {
    val art = skinArt(spot) ?: return
    val margin = with(LocalDensity.current) { padding.roundToPx() }
    val show by remember(list, art, margin) {
        derivedStateOf {
            val info = list.layoutInfo
            val width = info.viewportSize.width - 2 * margin
            width > 0 && info.freeBelow() >= (width / art.aspect).roundToInt() + 2 * margin
        }
    }
    if (show) {
        SkinImage(
            art,
            Modifier
                .align(Alignment.BottomCenter)
                .padding(padding)
                .fillMaxWidth()
                .aspectRatio(art.aspect)
                .clip(MaterialTheme.shapes.medium),
        )
    }
}
