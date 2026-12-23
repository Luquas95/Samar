package io.github.luquas95.samar.ui.home

import io.github.luquas95.samar.core.GraphNode
import io.github.luquas95.samar.core.LocalGraph
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** Bod na plátně (px). */
data class GraphPoint(val x: Float, val y: Float)

/** Obdélník na plátně (px). */
data class GraphBox(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    fun overlaps(other: GraphBox): Boolean =
        left < other.right && other.left < right && top < other.bottom && other.top < bottom
}

/**
 * Geometrie widgetu Graf bez Compose: umístění uzlů do dlaždice, velikost uzlů, které popisky
 * ukázat a kam je dát, zásah klepnutím. Polohy uzlů (−1..1) dává jádro (`localGraph`).
 */
object HomeGraph {
    /** Rozložení se smí do dlaždice natáhnout nejvýš tolikrát víc v jedné ose než v druhé. */
    const val MAX_STRETCH = 1.4f

    /** Do tolika uzlů se popisují všechny (pokud se nepřekrývají). */
    const val ALL_LABELS = 12

    /** U většího grafu nejvýš tolik popisků: střed a sousedé s nejvyšším stupněm. */
    const val FEW_LABELS = 8

    /** Poloměr uzlu v dp: větší s počtem odkazů, střed největší. */
    fun radiusDp(node: GraphNode): Float =
        if (node.center) 7f else 3.5f + sqrt(min(node.degree, 16).toFloat()) * 1.1f

    /**
     * Polohy uzlů na plátně [width] × [height] s okrajem [padX], [padY] (px). Graf se vejde celý
     * a zachová poměr stran; do volného místa se smí natáhnout nejvýš [MAX_STRETCH]krát (široká
     * nízká dlaždice na telefonu).
     */
    fun fit(nodes: List<GraphNode>, width: Float, height: Float, padX: Float, padY: Float): List<GraphPoint> {
        val cx = width / 2
        val cy = height / 2
        val availX = max(cx - padX, 0f)
        val availY = max(cy - padY, 0f)
        val extentX = nodes.maxOfOrNull { abs(it.x) } ?: 0f
        val extentY = nodes.maxOfOrNull { abs(it.y) } ?: 0f
        val fitX = if (extentX > EPSILON) availX / extentX else Float.POSITIVE_INFINITY
        val fitY = if (extentY > EPSILON) availY / extentY else Float.POSITIVE_INFINITY
        val uniform = min(fitX, fitY).takeIf { it.isFinite() } ?: 0f
        val scaleX = min(fitX, uniform * MAX_STRETCH).takeIf { it.isFinite() } ?: 0f
        val scaleY = min(fitY, uniform * MAX_STRETCH).takeIf { it.isFinite() } ?: 0f
        return nodes.map { GraphPoint(cx + it.x * scaleX, cy + it.y * scaleY) }
    }

    /**
     * Které uzly popsat, v pořadí důležitosti (dřív = přednost při překryvu): malý graf
     * (nejvýš [ALL_LABELS] uzlů) celý, jinak jen střed a nejvýš [FEW_LABELS] − 1 sousedů
     * s nejvyšším stupněm. Vrací indexy do [LocalGraph.nodes].
     */
    fun labelOrder(graph: LocalGraph): List<Int> {
        val nodes = graph.nodes
        val byImportance =
            nodes.indices.sortedWith(
                compareBy<Int>({ if (nodes[it].center) 0 else 1 }, { nodes[it].distance }, { -nodes[it].degree }, { nodes[it].title }),
            )
        if (nodes.size <= ALL_LABELS) return byImportance
        return byImportance.filter { nodes[it].center || nodes[it].distance == 1 }.take(FEW_LABELS)
    }

    /**
     * Místo popisku [textWidth] × [textHeight] u uzlu v [point] s poloměrem [radius]: pod uzlem
     * na střed, u spodního okraje nad uzlem, vodorovně posunutý dovnitř plátna.
     */
    fun labelBox(point: GraphPoint, radius: Float, textWidth: Float, textHeight: Float, width: Float, height: Float, gap: Float): GraphBox {
        val left = (point.x - textWidth / 2).coerceIn(0f, max(width - textWidth, 0f))
        val below = point.y + radius + gap
        val top = if (below + textHeight <= height) below else max(point.y - radius - gap - textHeight, 0f)
        return GraphBox(left, top, left + textWidth, top + textHeight)
    }

    /**
     * Popisky, které se nepřekrývají: [candidates] (index uzlu a místo popisku) v pořadí
     * důležitosti, popisek se přeskočí, když by zakryl už přijatý. Vrací přijaté dvojice.
     */
    fun placeLabels(candidates: List<Pair<Int, GraphBox>>): List<Pair<Int, GraphBox>> {
        val placed = mutableListOf<Pair<Int, GraphBox>>()
        for (candidate in candidates) {
            if (placed.none { it.second.overlaps(candidate.second) }) placed += candidate
        }
        return placed
    }

    /**
     * Uzel pod prstem v [tap]: nejbližší, jehož střed je do [slop] px (nebo do poloměru uzlu,
     * je-li větší). [radii] v px po uzlech. `null` = klepnutí mimo uzly.
     */
    fun hit(points: List<GraphPoint>, radii: List<Float>, tap: GraphPoint, slop: Float): Int? {
        var best: Int? = null
        var bestDistance = Float.MAX_VALUE
        for ((index, point) in points.withIndex()) {
            val dx = point.x - tap.x
            val dy = point.y - tap.y
            val distance = dx * dx + dy * dy
            val reach = max(slop, radii.getOrElse(index) { 0f })
            if (distance <= reach * reach && distance < bestDistance) {
                best = index
                bestDistance = distance
            }
        }
        return best
    }

    private const val EPSILON = 1e-6f
}
