package io.github.luquas95.samar.ui.render

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.isSpecified
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.LocalThemePalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.diagramTheme

// Veřejné API balíku E pro vykreslené obrázky (Mermaid, LaTeX). Balík B (editor) ho jen volá;
// signatury jsou pevné. Obrázek vykreslí jádro (CoreTools.renderMermaid / renderMath) na pozadí,
// PNG se dekóduje na bitmapu a drží v DiagramCache podle zdroje, tématu, měřítka a barvy.

/** Nejdelší zdroj v popisu pro čtečku obrazovky. */
private const val DESCRIPTION_SOURCE_LENGTH = 200

/** Výchozí velikost písma vzorce, když styl textu žádnou nemá (sp). */
private const val DEFAULT_MATH_SIZE = 16f

/** Diagram Mermaid jako obrázek; chyba vykreslení = zdroj s hláškou. */
@Composable
fun MermaidImage(source: String, modifier: Modifier = Modifier) {
    val theme = LocalThemePalette.current.diagramTheme()
    val density = LocalDensity.current.density
    val key = remember(source, theme, density) { DiagramKey(DiagramKind.MERMAID, source, theme, clampScale(density)) }
    val description = stringResource(R.string.settings_render_mermaid, source.take(DESCRIPTION_SOURCE_LENGTH))
    DiagramView(
        key = key,
        // Obrázek v px při měřítku key.scale; v dp je to px / hustota.
        dpPerPx = 1f / key.scale,
        description = description,
        block = true,
        modifier = modifier,
    )
}

/** Vzorec LaTeX; [display] = blokový (`$$…$$`), jinak řádkový (`$…$`). */
@Composable
fun MathImage(latex: String, display: Boolean, modifier: Modifier = Modifier) {
    val palette = LocalThemePalette.current
    val density = LocalDensity.current
    val style = LocalTextStyle.current
    val fontSize = if (style.fontSize.isSpecified && style.fontSize.isSp) style.fontSize.value else DEFAULT_MATH_SIZE
    val color = palette.fg.toArgb()
    // Měřítko včetně velikosti písma systému, aby vzorec ladil s okolním textem (sp).
    val wanted = density.density * density.fontScale
    val key =
        remember(latex, display, fontSize, color, wanted, palette) {
            DiagramKey(DiagramKind.MATH, latex, palette.diagramTheme(), clampScale(wanted), display, fontSize, color)
        }
    val description = stringResource(R.string.settings_render_math, latex.take(DESCRIPTION_SOURCE_LENGTH))
    DiagramView(
        key = key,
        dpPerPx = (wanted / key.scale) / density.density,
        description = description,
        block = display,
        modifier = modifier,
    )
}

/** Načtení z cache nebo vykreslení, stav načítání a chyby, zvětšení klepnutím. */
@Composable
private fun DiagramView(
    key: DiagramKey,
    dpPerPx: Float,
    description: String,
    block: Boolean,
    modifier: Modifier,
) {
    val result by produceState(DiagramCache.peek(key), key) {
        value = DiagramCache.peek(key) ?: DiagramCache.load(key)
    }
    when (val current = result) {
        null -> DiagramLoading(key, block, modifier)
        is DiagramResult.Failed -> DiagramError(key.source, current, modifier)
        is DiagramResult.Image -> {
            var zoom by rememberSaveable(key.source) { mutableStateOf(false) }
            val bitmap = current.bitmap
            val zoomLabel = stringResource(R.string.settings_render_zoom)
            // [modifier] bývá přes celou šířku (místo náhledu); obrázek v něm zůstane ve své
            // velikosti, nejvýš na šířku místa. Řádkový vzorec vlevo, blok na střed.
            Box(modifier = modifier, contentAlignment = if (block) Alignment.Center else Alignment.CenterStart) {
                Image(
                    bitmap = bitmap,
                    contentDescription = description,
                    contentScale = ContentScale.Fit,
                    modifier =
                        Modifier
                            .widthIn(max = (bitmap.width * dpPerPx).dp)
                            .aspectRatio(bitmap.width.toFloat() / bitmap.height.coerceAtLeast(1))
                            .clickable(onClickLabel = zoomLabel) { zoom = true },
                )
            }
            if (zoom) {
                ZoomDialog(bitmap = bitmap, description = description, onDismiss = { zoom = false })
            }
        }
    }
}

/** Během vykreslení: blok má místo s ukazatelem průběhu, řádkový vzorec ukáže zdroj. */
@Composable
private fun DiagramLoading(key: DiagramKey, block: Boolean, modifier: Modifier) {
    val loading = stringResource(R.string.settings_render_loading)
    if (block) {
        Box(
            modifier = modifier.heightIn(min = 48.dp).semantics { contentDescription = loading },
            contentAlignment = Alignment.CenterStart,
        ) {
            CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp)
        }
    } else {
        Text(
            text = key.source,
            style = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = modifier,
        )
    }
}

/** Chyba vykreslení: zdroj a zpráva jádra. */
@Composable
private fun DiagramError(source: String, failure: DiagramResult.Failed, modifier: Modifier) {
    val palette = LocalSamarPalette.current
    val message =
        when {
            failure.code == ErrorCode.NOT_IMPLEMENTED -> stringResource(R.string.error_hint_not_implemented)
            failure.message.isNotEmpty() -> failure.message
            else -> stringResource(R.string.settings_render_failed)
        }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(
            text = source,
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(text = message, style = MaterialTheme.typography.bodySmall, color = palette.error)
    }
}

/** Zvětšení přes celou obrazovku: dvěma prsty zoom a posun, dvojklep vrátí původní velikost. */
@Composable
internal fun ZoomDialog(bitmap: androidx.compose.ui.graphics.ImageBitmap, description: String, onDismiss: () -> Unit) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        var scale by remember { mutableFloatStateOf(1f) }
        var offset by remember { mutableStateOf(Offset.Zero) }
        Box(
            modifier =
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.background)
                    .safeDrawingPadding(),
        ) {
            Image(
                bitmap = bitmap,
                contentDescription = description,
                contentScale = ContentScale.Fit,
                modifier =
                    Modifier
                        .fillMaxSize()
                        .padding(16.dp)
                        .pointerInput(Unit) {
                            detectTransformGestures { _, pan, zoom, _ ->
                                scale = (scale * zoom).coerceIn(1f, 8f)
                                offset = if (scale == 1f) Offset.Zero else offset + pan
                            }
                        }.pointerInput(Unit) {
                            detectTapGestures(
                                onDoubleTap = {
                                    scale = if (scale > 1f) 1f else 2.5f
                                    offset = Offset.Zero
                                },
                            )
                        }.graphicsLayer {
                            scaleX = scale
                            scaleY = scale
                            translationX = offset.x
                            translationY = offset.y
                        },
            )
            Row(modifier = Modifier.align(Alignment.TopEnd).padding(8.dp)) {
                IconButton(onClick = onDismiss) {
                    Icon(
                        imageVector = Lucide.X,
                        contentDescription = stringResource(R.string.action_close),
                        tint = MaterialTheme.colorScheme.onBackground,
                    )
                }
            }
        }
    }
}
