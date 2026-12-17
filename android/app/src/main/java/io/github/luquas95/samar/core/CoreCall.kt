package io.github.luquas95.samar.core

import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.decodeFromString

/**
 * Zavolá jádro na [context] a sjednotí chyby: [SamarException] projde, chyba JNI
 * (`RuntimeException` z `jni`) a chyba JSON se změní na [SamarException] s kódem INTERNAL.
 * Zrušení korutiny nativní volání nepřeruší (dokončí se, výsledek se zahodí).
 */
internal suspend fun <T> coreCall(context: CoroutineContext, block: () -> T): T =
    withContext(context) {
        try {
            block()
        } catch (error: SamarException) {
            throw error
        } catch (error: SerializationException) {
            throw SamarException(ErrorCode.INTERNAL, "Jádro vrátilo nečekaná data: ${error.message}", error)
        } catch (error: IllegalArgumentException) {
            throw SamarException(ErrorCode.INTERNAL, "Jádro vrátilo nečekaná data: ${error.message}", error)
        } catch (error: RuntimeException) {
            throw SamarException(ErrorCode.INTERNAL, error.message ?: "Chyba volání jádra.", error)
        } catch (error: LinkageError) {
            // UnsatisfiedLinkError (chybí libsamar_ffi.so nebo funkce), ExceptionInInitializerError.
            throw SamarException(ErrorCode.INTERNAL, "Knihovna jádra chybí nebo nesedí: ${error.message}", error)
        }
    }

/** Dekóduje JSON z jádra. */
internal inline fun <reified T> decode(json: String): T = CoreJson.decodeFromString<T>(json)
