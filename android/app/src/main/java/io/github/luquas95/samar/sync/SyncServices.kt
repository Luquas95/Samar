package io.github.luquas95.samar.sync

import android.content.Context
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.CoreTools

/**
 * Služby synchronizace pro celý proces (obrazovka i [SyncWorker] sdílejí stejný [SyncRunner],
 * takže vidí stejný průběh). Bez knihovny DI; vznikají při prvním použití.
 */
class SyncServices private constructor(context: Context) {
    private val appContext = context.applicationContext

    val config: SyncConfigStore = PrefsSyncConfigStore(appContext)

    val secrets: SyncSecrets = KeystoreSyncSecrets(appContext)

    val runner: SyncRunner =
        SyncRunner(
            configStore = config,
            secrets = secrets,
            storage = PrefsSyncStateStorage(appContext),
            call = { root, request -> CoreTools.syncRun(root, request) },
            afterSync = { root ->
                val app = appContext as? SamarApplication
                val vault = app?.vaultManager?.current?.value
                if (vault != null && vault.root == root) {
                    vault.syncIndex()
                }
            },
        )

    /** Je nastavení úplné (adresa, uživatel, hesla)? */
    fun isConfigured(config: SyncConfig = this.config.load()): Boolean {
        val password = if (secrets.has(SecretKind.PASSWORD)) 1 else 0
        val passphrase = if (secrets.has(SecretKind.PASSPHRASE)) MIN_PASSPHRASE_LENGTH else 0
        return validate(config, password, passphrase).isEmpty()
    }

    /** Znovu naplánuje periodickou synchronizaci podle uloženého nastavení. */
    fun reschedule() {
        val current = config.load()
        SyncScheduler.apply(appContext, current, isConfigured(current))
    }

    companion object {
        @Volatile private var instance: SyncServices? = null

        fun get(context: Context): SyncServices =
            instance ?: synchronized(this) {
                instance ?: SyncServices(context).also { instance = it }
            }
    }
}
