package io.github.luquas95.samar.ui.render

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.core.DiagramTheme
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

/** Co se vykresluje: diagram Mermaid, nebo vzorec LaTeX. */
internal enum class DiagramKind {
    MERMAID,
    MATH,
}

/**
 * Klíč cache: zdroj a vše, co mění obrázek (téma, měřítko, velikost a barva písma).
 * U Mermaid jsou [fontSize] a [color] nulové (barvy dává téma).
 */
internal data class DiagramKey(
    val kind: DiagramKind,
    val source: String,
    val theme: DiagramTheme,
    val scale: Float,
    val display: Boolean = false,
    val fontSize: Float = 0f,
    val color: Int = 0,
)

/** Výsledek vykreslení. */
internal sealed interface DiagramResult {
    data class Image(val bitmap: ImageBitmap) : DiagramResult

    data class Failed(val message: String, val code: ErrorCode) : DiagramResult
}

/** Měřítko pro jádro: rozsah (0, 8] podle kontraktu (dokument FFI, funkce 40 a 41). */
internal fun clampScale(scale: Float): Float = if (scale.isNaN() || scale <= 0f) 1f else scale.coerceAtMost(8f)

/**
 * Vykreslené obrázky v paměti (LRU podle velikosti bitmap) a chyby (LRU podle počtu, aby se
 * rozepsaný chybný diagram nevykresloval pořád znovu). Vykreslení běží na pozadí, nejvýš
 * [PARALLEL] najednou (Mermaid je pomalý a editor jich může mít víc).
 */
internal object DiagramCache {
    private const val MAX_BYTES = 24 * 1024 * 1024
    private const val MAX_FAILURES = 64
    private const val PARALLEL = 2

    private val images =
        object : LruCache<DiagramKey, ImageBitmap>(MAX_BYTES) {
            override fun sizeOf(key: DiagramKey, value: ImageBitmap): Int = value.asAndroidBitmap().byteCount
        }
    private val failures = LruCache<DiagramKey, DiagramResult.Failed>(MAX_FAILURES)
    private val permits = Semaphore(PARALLEL)

    /** Výsledek z cache bez vykreslení, `null` = ještě není. */
    fun peek(key: DiagramKey): DiagramResult? = images.get(key)?.let { DiagramResult.Image(it) } ?: failures.get(key)

    /** Výsledek z cache, nebo ho vykreslí jádrem a uloží. */
    suspend fun load(key: DiagramKey): DiagramResult {
        peek(key)?.let { return it }
        return permits.withPermit {
            peek(key) ?: render(key).also { result ->
                when (result) {
                    is DiagramResult.Image -> images.put(key, result.bitmap)
                    is DiagramResult.Failed -> failures.put(key, result)
                }
            }
        }
    }

    private suspend fun render(key: DiagramKey): DiagramResult =
        try {
            val png =
                when (key.kind) {
                    DiagramKind.MERMAID -> CoreTools.renderMermaid(key.source, key.theme, key.scale)
                    DiagramKind.MATH -> CoreTools.renderMath(key.source, key.display, key.fontSize, key.color, key.scale)
                }
            val bitmap = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(png, 0, png.size) }
            if (bitmap == null) {
                DiagramResult.Failed("", ErrorCode.RENDER)
            } else {
                DiagramResult.Image(bitmap.asImageBitmap())
            }
        } catch (error: SamarException) {
            DiagramResult.Failed(error.message.orEmpty(), error.code)
        }
}
