package io.github.luquas95.samar.ui.editor

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import java.io.File

/**
 * Načtené obrázky vložené v poznámce (`![[obr.png]]`), zmenšené na šířku editoru; klíč = cesta,
 * čas změny a šířka. Náhled kreslí pole ([FieldDecorator.drawPreviews]).
 */
internal object EmbedImageCache {
    private val cache =
        object : LruCache<String, Bitmap>((Runtime.getRuntime().maxMemory() / 16).toInt().coerceAtLeast(4 * 1024 * 1024)) {
            override fun sizeOf(key: String, value: Bitmap): Int = value.allocationByteCount
        }

    /** Obrázek nejvýš asi [maxWidthPx] široký (dekóduje se s podvzorkováním), nebo `null`. */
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
