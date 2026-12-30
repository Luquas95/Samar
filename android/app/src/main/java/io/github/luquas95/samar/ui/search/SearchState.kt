package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.SamarException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Proč se nepodařilo načíst nebo uložit. */
sealed interface LoadError {
    /** Žádný vault není otevřený. */
    data object NoVault : LoadError

    /** Soubor se mezi načtením a uložením změnil jinde (`saveNote` vrátil `saved = false`). */
    data object Conflict : LoadError

    /** Chyba jádra se zprávou pro uživatele. */
    data class Core(val error: SamarException) : LoadError
}

/** Stav jednoho načítání. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>

    data class Ready<T>(val value: T) : Load<T>

    data class Failed(val error: LoadError) : Load<Nothing>
}

/** Hodnota, pokud je načtená. */
val <T> Load<T>.valueOrNull: T? get() = (this as? Load.Ready<T>)?.value

/** Žádost o otevření poznámky v editoru (obrazovka ji provede a potvrdí). */
data class OpenRequest(val path: String, val line: Int? = null, val cursor: Int? = null)

/**
 * Spouští jen poslední úlohu: nová úloha zruší předchozí (i její čekání na debounce). Volá se
 * z hlavního vlákna. Zrušení nepřeruší běžící volání jádra, jen zahodí jeho výsledek.
 */
internal class LatestRunner(private val scope: CoroutineScope) {
    private var job: Job? = null

    fun launchLatest(delayMillis: Long = 0, block: suspend CoroutineScope.() -> Unit): Job {
        job?.cancel()
        val next =
            scope.launch {
                if (delayMillis > 0) delay(delayMillis)
                block()
            }
        job = next
        return next
    }

    fun cancel() {
        job?.cancel()
        job = null
    }
}
