package io.github.luquas95.samar

import android.app.Application
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import io.github.luquas95.samar.core.VaultManager
import io.github.luquas95.samar.sync.SyncServices
import io.github.luquas95.samar.ui.theme.ThemeModeStore

/**
 * Sdílené služby aplikace (jednoduchý kontejner bez knihovny DI). Obrazovky je berou přes
 * [samarApp]; nové služby přidává jen správce sdílených souborů (android/PLAN.md).
 */
class SamarApplication : Application() {
    /** Otevřený vault (balík Vault ho otevírá, ostatní čtou `vaultManager.current`). */
    val vaultManager: VaultManager by lazy { VaultManager(this) }

    /** Volba tématu (mění balík Nastavení). */
    val themeStore: ThemeModeStore by lazy { ThemeModeStore(this) }

    override fun onCreate() {
        super.onCreate()
        // Periodická synchronizace podle uloženého nastavení (WorkManager). Chyba plánování
        // (Keystore, WorkManager) nesmí shodit start aplikace; obrazovka Synchronizace ji ukáže.
        runCatching { SyncServices.get(this).reschedule() }
    }
}

/** Kontejner služeb z Compose. */
@Composable
fun samarApp(): SamarApplication = LocalContext.current.applicationContext as SamarApplication
