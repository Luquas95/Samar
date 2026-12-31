package io.github.luquas95.samar

import android.app.Application
import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import io.github.luquas95.samar.core.VaultManager
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.ui.theme.ThemeStore

/**
 * Sdílené služby aplikace (jednoduchý kontejner bez knihovny DI). Obrazovky je berou přes
 * [samarApp]; nové služby přidává jen správce sdílených souborů (interní plán Androidu).
 */
class SamarApplication : Application() {
    /** Otevřený vault (balík Vault ho otevírá, ostatní čtou `vaultManager.current`). */
    val vaultManager: VaultManager by lazy {
        VaultManager(this) { root, enabled ->
            schedulingSync { SyncServices.get(this).module.modulesLoaded(root, enabled) }
            schedulingSync { SyncServices.get(this).caldav.modulesLoaded(root, enabled) }
        }
    }

    /** Téma a omezení animací (mění balík Nastavení). */
    val themeStore: ThemeStore by lazy { ThemeStore(this) }

    override fun onCreate() {
        super.onCreate()
        // Periodická synchronizace podle uloženého nastavení (WorkManager).
        schedulingSync { SyncServices.get(this).reschedule() }
        // Totéž pro úkoly v kalendáři každého vaultu s připojeným kalendářem.
        schedulingSync { SyncServices.get(this).caldav.rescheduleAll() }
    }

    /**
     * Chyba plánování (Keystore, WorkManager) nesmí shodit start aplikace ani otevření vaultu;
     * obrazovka Synchronizace ji ukáže.
     */
    private fun schedulingSync(block: () -> Unit) {
        try {
            block()
        } catch (error: Exception) {
            Log.w(TAG, "Periodickou synchronizaci nejde naplánovat", error)
        }
    }

    private companion object {
        const val TAG = "Samar"
    }
}

/** Kontejner služeb z Compose. */
@Composable
fun samarApp(): SamarApplication = LocalContext.current.applicationContext as SamarApplication
