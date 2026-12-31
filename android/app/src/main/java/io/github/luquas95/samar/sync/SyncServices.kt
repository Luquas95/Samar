package io.github.luquas95.samar.sync

import android.content.Context
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.CoreTools
import java.io.File
import kotlinx.coroutines.sync.Mutex

/**
 * Služby synchronizace pro celý proces (obrazovka i [SyncWorker] sdílejí stejný [SyncRunner],
 * takže vidí stejný průběh). Bez knihovny DI; vznikají při prvním použití.
 */
class SyncServices private constructor(context: Context) {
    private val appContext = context.applicationContext

    val config: SyncConfigStore = PrefsSyncConfigStore(appContext)

    val secrets: SyncSecrets = KeystoreSyncSecrets(appContext)

    /**
     * Zámek běhů, které zapisují do poznámek vaultu: synchronizace souborů a synchronizace úkolů
     * s kalendářem nikdy neběží současně.
     */
    private val notesLock = Mutex()

    val runner: SyncRunner =
        SyncRunner(
            configStore = config,
            secrets = secrets,
            storage = PrefsSyncStateStorage(appContext),
            call = { root, request -> CoreTools.syncRun(root, request) },
            afterSync = ::afterSync,
            lock = notesLock,
        )

    /** Úkoly v kalendáři (CalDAV): připojení po vaultech, běh a plánování. */
    val caldav: CalDavServices =
        CalDavServices(
            appContext = appContext,
            lock = notesLock,
            afterSync = ::afterSync,
            globalConfig = {
                val app = appContext as? SamarApplication
                (app?.vaultManager?.globalConfig ?: File(appContext.filesDir, "config.toml")).absolutePath
            },
        )

    /** Po běhu, který změnil soubory vaultu [root]: srovná index otevřeného vaultu. */
    private suspend fun afterSync(root: String) {
        val app = appContext as? SamarApplication
        val vault = app?.vaultManager?.current?.value
        if (vault != null && vault.root == root) {
            vault.syncIndex()
            // Přenesené nastavení vaultu mohlo změnit i zapnuté moduly.
            app.vaultManager.refreshModules()
        }
    }

    /** Stav modulu Synchronizace a plánování podle něj. */
    val module: SyncModuleGate =
        SyncModuleGate(
            configStore = config,
            store = PrefsSyncModuleStore(appContext),
            schedule =
                object : SyncSchedule {
                    override fun apply(config: SyncConfig, configured: Boolean) =
                        SyncScheduler.apply(appContext, config, configured)

                    override fun cancelAll() = SyncScheduler.cancelAll(appContext)
                },
            isConfigured = ::isConfigured,
        )

    /** Je nastavení úplné (adresa, uživatel, hesla)? */
    fun isConfigured(config: SyncConfig = this.config.load()): Boolean {
        val password = if (secrets.has(SecretKind.PASSWORD)) 1 else 0
        val passphrase = if (secrets.has(SecretKind.PASSPHRASE)) MIN_PASSPHRASE_LENGTH else 0
        return validate(config, password, passphrase).isEmpty()
    }

    /** Znovu naplánuje periodickou synchronizaci podle uloženého nastavení a stavu modulu. */
    fun reschedule() {
        val current = config.load()
        module.reschedule(current, isConfigured(current))
    }

    companion object {
        @Volatile private var instance: SyncServices? = null

        fun get(context: Context): SyncServices =
            instance ?: synchronized(this) {
                instance ?: SyncServices(context).also { instance = it }
            }
    }
}
