package io.github.luquas95.samar.ui.home

import io.github.luquas95.samar.core.CoreJson
import io.github.luquas95.samar.core.GraphNode
import io.github.luquas95.samar.core.LocalGraph
import kotlinx.serialization.decodeFromString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Widget Graf bez Compose: tvar JSON z jádra (`localGraph`), umístění, popisky a klepnutí. */
class HomeGraphTest {
    private fun node(title: String, x: Float = 0f, y: Float = 0f, degree: Int = 1, distance: Int = 1, center: Boolean = false) =
        GraphNode("$title.md", title, center = center, x = x, y = y, degree = degree, distance = distance)

    @Test
    fun localGraphDecodesFromCore() {
        val json =
            """
            {"center":"Projekty/Web.md","title":"Web","found":true,"depth":2,
             "nodes":[{"path":"Projekty/Web.md","title":"Web","center":true,"x":-1.0,"y":0.25,"degree":1,"distance":0},
                      {"path":"Úvod.md","title":"Úvod","center":false,"x":1.0,"y":-0.5,"degree":1,"distance":1,"budoucí":1}],
             "edges":[[0,1]],"truncated":false,"total":2}
            """.trimIndent()
        val graph = CoreJson.decodeFromString<LocalGraph>(json)
        assertEquals("Projekty/Web.md", graph.center)
        assertEquals("Web", graph.title)
        assertTrue(graph.found)
        assertEquals(2, graph.depth)
        assertEquals(listOf(listOf(0, 1)), graph.edges)
        assertEquals(GraphNode("Úvod.md", "Úvod", x = 1f, y = -0.5f, degree = 1, distance = 1), graph.nodes[1])
        assertTrue(graph.nodes[0].center)
    }

    @Test
    fun emptyStatesDecodeWithNullCenter() {
        val none = CoreJson.decodeFromString<LocalGraph>("""{"center":null,"title":"","found":false,"depth":1,"nodes":[],"edges":[],"truncated":false,"total":0}""")
        assertNull(none.center)
        assertFalse(none.found)
        val missing = CoreJson.decodeFromString<LocalGraph>("""{"center":"Chybí.md","title":"Chybí","found":false}""")
        assertEquals("Chybí.md", missing.center)
        assertTrue(missing.nodes.isEmpty())
    }

    @Test
    fun theGraphFitsTheTileAndStretchesOnlyALittle() {
        val nodes = listOf(node("A", x = -1f, y = -0.5f), node("B", x = 1f, y = 0.5f))
        // Čtverec: delší osa vyplní šířku bez okraje, kratší se natáhne nejvýš MAX_STRETCH×.
        val square = HomeGraph.fit(nodes, 200f, 200f, 10f, 10f)
        assertEquals(10f, square[0].x, 0.01f)
        assertEquals(190f, square[1].x, 0.01f)
        assertEquals(100f - 0.5f * 90f * HomeGraph.MAX_STRETCH, square[0].y, 0.01f)
        assertEquals(100f + 0.5f * 90f * HomeGraph.MAX_STRETCH, square[1].y, 0.01f)
        // Široká nízká dlaždice (telefon): výška vyplní, šířka se natáhne nejvýš MAX_STRETCH×.
        val wide = HomeGraph.fit(nodes, 1000f, 120f, 10f, 10f)
        assertEquals(10f, wide[0].y, 0.01f)
        assertEquals(110f, wide[1].y, 0.01f)
        val uniform = 50f / 0.5f
        assertEquals(500f + uniform * HomeGraph.MAX_STRETCH, wide[1].x, 0.01f)
        // Jediný uzel je uprostřed.
        assertEquals(listOf(GraphPoint(50f, 40f)), HomeGraph.fit(listOf(node("S", center = true)), 100f, 80f, 10f, 10f))
    }

    @Test
    fun smallGraphsLabelEveryNodeLargeOnesTheCenterAndBusiestNeighbours() {
        val small = LocalGraph(nodes = listOf(node("C", distance = 0, center = true), node("Z", distance = 2), node("B", degree = 5), node("A", degree = 1)))
        assertEquals(listOf(0, 2, 3, 1), HomeGraph.labelOrder(small))

        val neighbours = (1..20).map { node("N%02d".format(it), degree = it) }
        val far = (1..10).map { node("F$it", degree = 50, distance = 2) }
        val large = LocalGraph(nodes = listOf(node("C", distance = 0, center = true)) + neighbours + far)
        val order = HomeGraph.labelOrder(large)
        assertEquals(HomeGraph.FEW_LABELS, order.size)
        assertEquals(0, order[0])
        // Sousedé s nejvyšším stupněm, vzdálené uzly bez popisku.
        assertEquals(listOf("N20", "N19", "N18"), order.drop(1).take(3).map { large.nodes[it].title })
        assertTrue(order.none { large.nodes[it].distance == 2 })
    }

    @Test
    fun labelsSitBelowTheNodeStayInsideAndDoNotOverlap() {
        val below = HomeGraph.labelBox(GraphPoint(50f, 20f), 4f, 40f, 10f, 200f, 100f, 2f)
        assertEquals(GraphBox(30f, 26f, 70f, 36f), below)
        // U pravého a spodního okraje se popisek posune dovnitř a nad uzel.
        val corner = HomeGraph.labelBox(GraphPoint(195f, 95f), 4f, 40f, 10f, 200f, 100f, 2f)
        assertEquals(GraphBox(160f, 79f, 200f, 89f), corner)

        val placed =
            HomeGraph.placeLabels(
                listOf(
                    0 to GraphBox(0f, 0f, 50f, 10f),
                    1 to GraphBox(40f, 5f, 90f, 15f),
                    2 to GraphBox(50f, 0f, 100f, 10f),
                ),
            )
        // Druhý by zakryl střed, třetí se jen dotýká hrany.
        assertEquals(listOf(0, 2), placed.map { it.first })
    }

    @Test
    fun aTapHitsTheNearestNodeWithinReach() {
        val points = listOf(GraphPoint(10f, 10f), GraphPoint(30f, 10f), GraphPoint(100f, 100f))
        val radii = listOf(4f, 4f, 40f)
        assertEquals(1, HomeGraph.hit(points, radii, GraphPoint(22f, 12f), slop = 15f))
        assertEquals(0, HomeGraph.hit(points, radii, GraphPoint(12f, 10f), slop = 15f))
        // Velký uzel zasáhne i dál než prst.
        assertEquals(2, HomeGraph.hit(points, radii, GraphPoint(130f, 100f), slop = 15f))
        assertNull(HomeGraph.hit(points, radii, GraphPoint(60f, 50f), slop = 15f))
    }
}
