package io.github.luquas95.samar.sync

import android.content.Context
import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.core.ModuleIds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Mutex

/**
 * Služby synchronizace úkolů s kalendářem pro celý proces (obrazovka i [CalDavWorker] sdílejí
 * stejný [CalDavRunner]). Vytváří je [SyncServices], aby běh úkolů a běh souborů sdílely zámek.
 *
 * @param lock zámek běhů, které zapisují do poznámek
 * @param afterSync po běhu, který změnil poznámky (totéž co po stažení souborů)
 * @param globalConfig cesta ke globálnímu `config.toml` aplikace (stejná jako při otevření vaultu)
 */
class CalDavServices internal constructor(
    private val appContext: Context,
    lock: Mutex,
    afterSync: suspend (vaultRoot: String) -> Unit,
    globalConfig: () -> String,
) {
    val config: CalDavConfigStore = PrefsCalDavConfigStore(appContext)

    val secrets: CalDavSecrets = KeystoreCalDavSecrets(appContext)

    /** Kopie stavu modulu Úkoly v kalendáři po vaultech (pracovník běží i bez otevřeného vaultu). */
    private val modules: SyncModuleStore = PrefsSyncModuleStore(appContext, MODULE_PREFS)

    /** Ruční běh nesmí skončit s obrazovkou, která ho spustila. */
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val runner: CalDavRunner =
        CalDavRunner(
            configStore = config,
            secrets = secrets,
            call = { root, request -> CoreTools.caldavRun(root, globalConfig(), request) },
            afterSync = afterSync,
            lock = lock,
            moduleOn = modules::isOn,
            onConfigChanged = ::reschedule,
        )

    /**
     * Ruční běh úkolů vaultu [root]; doběhne, i když obrazovka mezitím zmizí. [approveFirst] =
     * uživatel právě potvrdil plán první synchronizace, [confirmedDeletes] = mazání, která potvrdil.
     */
    suspend fun runManual(root: String, approveFirst: Boolean, confirmedDeletes: List<String>): CalDavRecord? =
        scope.async { runner.run(root, SyncTrigger.MANUAL, approveFirst, confirmedDeletes) }.await()

    /** Naplánuje nebo zruší běh na pozadí vaultu [root] podle připojení a stavu modulu. */
    fun reschedule(root: String) {
        CalDavScheduler.apply(appContext, root, backgroundMinutes(config.load(root), secrets.has(root), modules.isOn(root)))
    }

    /** Totéž pro všechny vaulty s připojeným kalendářem (start aplikace). */
    fun rescheduleAll() {
        config.roots().forEach(::reschedule)
    }

    /** Vault [root] má zapnuté moduly [enabled]: vypnutí modulu běh na pozadí zruší, zapnutí obnoví. */
    fun modulesLoaded(root: String, enabled: Set<String>) {
        val on = ModuleIds.CALDAV in enabled
        if (modules.isOn(root) == on) return
        modules.set(root, on)
        reschedule(root)
    }

    /**
     * Odpojí kalendář vaultu [root]: smaže připojení i heslo kalendáře a zruší běh na pozadí.
     * Stavový soubor ve vaultu zůstává, heslo WebDAV také.
     */
    fun disconnect(root: String) {
        config.remove(root)
        secrets.write(root, null)
        runner.forget(root)
        reschedule(root)
    }

    private companion object {
        const val MODULE_PREFS = "caldav-module"
    }
}
