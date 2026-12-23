package io.github.luquas95.samar.ui.home

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.LocalGraph
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/**
 * Widget Graf: okolí poznámky jako na počítači. Polohy uzlů spočítalo jádro, tady se jen kreslí
 * do dlaždice v barvách tématu (hrany tlumeně, střed akcentem) a klepnutí na uzel otevře poznámku.
 * Prázdné stavy mají stejné texty jako na počítači.
 */
@Composable
internal fun GraphBody(graph: LocalGraph, editing: Boolean, viewModel: HomeViewModel) {
    val center = graph.center
    when {
        center == null -> Muted(stringResource(R.string.home_graph_pick))
        !graph.found -> Muted(stringResource(R.string.home_note_missing, center))
        graph.edges.isEmpty() -> Muted(stringResource(R.string.home_graph_empty))
        else -> GraphCanvas(graph, editing, viewModel)
    }
}

/** Popisek uzlu: index uzlu, změřený text a jeho místo. */
private class Label(val node: Int, val text: TextLayoutResult, val box: GraphBox)

@Composable
private fun GraphCanvas(graph: LocalGraph, editing: Boolean, viewModel: HomeViewModel) {
    val palette = LocalSamarPalette.current
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer()
    val labelStyle = MaterialTheme.typography.labelSmall
    val description =
        stringResource(R.string.home_graph_description, graph.title) + ", " +
            pluralStringResource(R.plurals.home_graph_notes, graph.nodes.size, graph.nodes.size)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val width = constraints.maxWidth.toFloat()
        val height = if (constraints.hasBoundedHeight) constraints.maxHeight.toFloat() else with(density) { FALLBACK_HEIGHT.toPx() }
        val padX = with(density) { 12.dp.toPx() }
        val padY = with(density) { 10.dp.toPx() }
        val points = remember(graph, width, height) { HomeGraph.fit(graph.nodes, width, height, padX, padY) }
        val radii = remember(graph, density) { graph.nodes.map { with(density) { HomeGraph.radiusDp(it).dp.toPx() } } }
        val labels =
            remember(graph, width, height, density, labelStyle, palette) {
                val gap = with(density) { 2.dp.toPx() }
                val maxWidth = with(density) { LABEL_MAX_WIDTH.roundToPx() }
                val measured =
                    HomeGraph.labelOrder(graph).map { index ->
                        val node = graph.nodes[index]
                        val style =
                            if (node.center) {
                                labelStyle.copy(color = palette.heading, fontWeight = FontWeight.Bold)
                            } else {
                                labelStyle.copy(color = palette.fg)
                            }
                        val text =
                            measurer.measure(
                                node.title,
                                style = style,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                constraints = Constraints(maxWidth = maxWidth.coerceAtLeast(1)),
                            )
                        val box =
                            HomeGraph.labelBox(
                                points[index],
                                radii[index],
                                text.size.width.toFloat(),
                                text.size.height.toFloat(),
                                width,
                                height,
                                gap,
                            )
                        Label(index, text, box)
                    }
                val placed = HomeGraph.placeLabels(measured.map { it.node to it.box }).map { it.first }.toSet()
                measured.filter { it.node in placed }
            }
        val actionLabels = labels.map { stringResource(R.string.home_open_note_named, graph.nodes[it.node].title) }
        val slop = with(density) { TAP_SLOP.toPx() }
        Box(
            Modifier
                .fillMaxSize()
                .semantics {
                    contentDescription = description
                    if (!editing) {
                        customActions =
                            labels.mapIndexed { i, label ->
                                val node = graph.nodes[label.node]
                                CustomAccessibilityAction(actionLabels[i]) {
                                    viewModel.openNote(node.path)
                                    true
                                }
                            }
                    }
                }
                .pointerInput(graph, points, editing) {
                    if (editing) return@pointerInput
                    detectTapGestures { tap ->
                        val hit = HomeGraph.hit(points, radii, GraphPoint(tap.x, tap.y), slop)
                        if (hit != null) viewModel.openNote(graph.nodes[hit].path)
                    }
                },
        ) {
            val edge = palette.muted.copy(alpha = 0.55f)
            val near = palette.fg.copy(alpha = 0.85f)
            val far = palette.muted
            val ring = palette.accent.copy(alpha = 0.35f)
            val labelBack = palette.surface.copy(alpha = 0.85f)
            Canvas(Modifier.fillMaxSize()) {
                val stroke = 1.dp.toPx()
                for (pair in graph.edges) {
                    val a = points.getOrNull(pair.getOrElse(0) { -1 }) ?: continue
                    val b = points.getOrNull(pair.getOrElse(1) { -1 }) ?: continue
                    drawLine(edge, Offset(a.x, a.y), Offset(b.x, b.y), strokeWidth = stroke)
                }
                for ((index, node) in graph.nodes.withIndex()) {
                    if (node.center) continue
                    val p = points[index]
                    drawCircle(if (node.distance <= 1) near else far, radii[index], Offset(p.x, p.y))
                }
                graph.nodes.indexOfFirst { it.center }.takeIf { it >= 0 }?.let { index ->
                    val p = points[index]
                    drawCircle(ring, radii[index] + 4.dp.toPx(), Offset(p.x, p.y), style = Stroke(width = 2.dp.toPx()))
                    drawCircle(palette.accent, radii[index], Offset(p.x, p.y))
                }
                val padH = 3.dp.toPx()
                for (label in labels) {
                    val box = label.box
                    drawRoundRect(
                        labelBack,
                        topLeft = Offset(box.left - padH, box.top),
                        size = Size(box.right - box.left + 2 * padH, box.bottom - box.top),
                        cornerRadius = CornerRadius(4.dp.toPx()),
                    )
                    drawText(label.text, topLeft = Offset(box.left, box.top))
                }
            }
            if (graph.truncated) {
                Text(
                    text = pluralStringResource(R.plurals.home_graph_truncated, graph.total, graph.nodes.size, graph.total),
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.muted,
                    modifier = Modifier.align(Alignment.BottomStart),
                )
            }
        }
    }
}

/** Výška plátna, když dlaždice výšku neomezuje (nemělo by nastat, graf má pevnou výšku). */
private val FALLBACK_HEIGHT = 200.dp

/** Nejširší popisek uzlu; delší název se zkrátí „…“. */
private val LABEL_MAX_WIDTH = 140.dp

/** Jak daleko od středu uzlu ještě klepnutí uzel zasáhne. */
private val TAP_SLOP = 22.dp
