package io.github.luquas95.samar.core

import android.content.Context
import java.io.File
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * Jediný otevřený vault aplikace. Obrazovky čtou [current] (`collectAsStateWithLifecycle`);
 * otevírá a zavírá ho jen balík Vault (`ui/vault`).
 *
 * Index vaultu leží v soukromé cache aplikace (`cacheDir/index`, ADR 0050: cache mimo vault),
 * globální nastavení v `filesDir/config.toml`.
 */
class VaultManager(context: Context) {
    private val appContext = context.applicationContext
    private val lock = Mutex()
    private val state = MutableStateFlow<VaultRepository?>(null)

    /** Otevřený vault, `null` = žádný (ukázat výběr vaultu). */
    val current: StateFlow<VaultRepository?> = state.asStateFlow()

    /** Globální `config.toml` aplikace (volby synchronizace a další globální volby). */
    val globalConfig: File get() = File(appContext.filesDir, "config.toml")

    private val indexCache: File get() = File(appContext.cacheDir, "index")

    /** Otevře vault ve složce [root] (předchozí zavře) a srovná index s diskem. */
    suspend fun open(root: String): VaultRepository =
        lock.withLock {
            CoreTools.version()
            val repository = VaultRepository.open(root, indexCache, globalConfig)
            try {
                repository.syncIndex()
            } catch (error: SamarException) {
                repository.close()
                throw error
            }
            state.value?.close()
            state.value = repository
            repository
        }

    /** Zavře otevřený vault. */
    suspend fun close() {
        lock.withLock {
            state.value?.close()
            state.value = null
        }
    }
}
