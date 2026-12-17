package io.github.luquas95.samar.ui.editor

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.render.MathImage
import io.github.luquas95.samar.ui.render.MermaidImage
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Náhledy pod jedním řádkem (diagramy, vzorce, obrázky), nad místem vloženým ve výstupu pole. */
@Composable
internal fun PreviewSlotContent(slot: PreviewSlot, vaultRoot: String?, modifier: Modifier = Modifier) {
    Column(modifier = modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        for (item in slot.items) {
            PreviewItemView(item, vaultRoot)
        }
    }
}

@Composable
private fun PreviewItemView(item: PreviewItem, vaultRoot: String?) {
    val description =
        stringResource(
            R.string.editor_preview_description,
            when (item) {
                is PreviewItem.Diagram -> item.source.lineSequence().firstOrNull().orEmpty()
                is PreviewItem.Formula -> item.latex
                is PreviewItem.Picture -> item.path
            },
        )
    val modifier = Modifier.fillMaxWidth().padding(vertical = 2.dp).semantics { contentDescription = description }
    when (item) {
        is PreviewItem.Diagram -> MermaidImage(source = item.source, modifier = modifier)
        is PreviewItem.Formula -> MathImage(latex = item.latex, display = item.display, modifier = modifier)
        is PreviewItem.Picture ->
            if (vaultRoot != null) {
                EmbedImage(file = File(vaultRoot, item.path), name = item.path, modifier = modifier)
            }
    }
}

/** Načtené obrázky (zmenšené na šířku editoru); klíč = cesta, čas změny a šířka. */
private object EmbedImageCache {
    private val cache =
        object : LruCache<String, Bitmap>((Runtime.getRuntime().maxMemory() / 16).toInt().coerceAtLeast(4 * 1024 * 1024)) {
            override fun sizeOf(key: String, value: Bitmap): Int = value.allocationByteCount
        }

    fun load(file: File, maxWidthPx: Int): Bitmap? {
        if (!file.isFile) return null
        val key = "${file.absolutePath}:${file.lastModified()}:$maxWidthPx"
        cache.get(key)?.let { return it }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= maxWidthPx.coerceAtLeast(1)) sample *= 2
        val options = BitmapFactory.Options().apply { inSampleSize = sample }
        val bitmap = BitmapFactory.decodeFile(file.absolutePath, options) ?: return null
        cache.put(key, bitmap)
        return bitmap
    }
}

private sealed interface EmbedState {
    data object Loading : EmbedState

    data class Ready(val image: ImageBitmap) : EmbedState

    data object Failed : EmbedState
}

/** Obrázek vložený v poznámce (`![[obr.png]]`), nejvýš na šířku editoru, bez zvětšování. */
@Composable
private fun EmbedImage(file: File, name: String, modifier: Modifier = Modifier) {
    BoxWithConstraints(modifier = modifier) {
        val density = LocalDensity.current
        val maxWidthPx = with(density) { maxWidth.roundToPx() }
        val state by produceState<EmbedState>(EmbedState.Loading, file, maxWidthPx) {
            value =
                withContext(Dispatchers.IO) {
                    try {
                        EmbedImageCache.load(file, maxWidthPx)
                    } catch (error: OutOfMemoryError) {
                        null
                    } catch (error: SecurityException) {
                        null
                    }
                }?.let { EmbedState.Ready(it.asImageBitmap()) } ?: EmbedState.Failed
        }
        when (val current = state) {
            EmbedState.Loading -> Spacer(Modifier.height(48.dp))
            EmbedState.Failed ->
                Text(
                    text = stringResource(R.string.editor_image_failed, name),
                    style = MaterialTheme.typography.bodySmall,
                    color = LocalSamarPalette.current.error,
                )
            is EmbedState.Ready -> {
                val image = current.image
                val width = with(density) { image.width.toDp() }.coerceAtMost(maxWidth)
                Image(
                    bitmap = image,
                    contentDescription = null,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.width(width).aspectRatio(image.width.toFloat() / image.height.coerceAtLeast(1)),
                )
            }
        }
    }
}
