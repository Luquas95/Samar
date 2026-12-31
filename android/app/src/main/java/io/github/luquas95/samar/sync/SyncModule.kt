package io.github.luquas95.samar.sync

import android.content.Context
import android.content.SharedPreferences
import io.github.luquas95.samar.core.ModuleIds

/**
 * Trvale uložený stav modulu Synchronizace po vaultech. Zdrojem pravdy je `[modules]` v nastavení
 * vaultu; pracovník WorkManageru ale běží i bez otevřeného vaultu, proto má tuto kopii.
 */
interface SyncModuleStore {
    /** Je modul ve vaultu [root] zapnutý? Bez záznamu platí výchozí stav, tedy zapnuto. */
    fun isOn(root: String): Boolean

    fun set(root: String, on: Boolean)
}

/**
 * [SyncModuleStore] v SharedPreferences [name] (`sync-module`, pro úkoly v kalendáři
 * `caldav-module`): klíč je kořen vaultu, ukládá se jen vypnutí.
 */
class PrefsSyncModuleStore(context: Context, name: String = PREFS) : SyncModuleStore {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(name, Context.MODE_PRIVATE)

    override fun isOn(root: String): Boolean = prefs.getBoolean(root, true)

    override fun set(root: String, on: Boolean) {
        val edit = prefs.edit()
        if (on) edit.remove(root) else edit.putBoolean(root, false)
        edit.apply()
    }

    private companion object {
        const val PREFS = "sync-module"
    }
}

/** Práce ve WorkManageru (rozhraní kvůli testům; skutečné je [SyncScheduler]). */
interface SyncSchedule {
    /** Naplánuje periodickou práci podle [config], nebo ji zruší (jen ručně, neúplné nastavení). */
    fun apply(config: SyncConfig, configured: Boolean)

    /** Zruší periodickou i ruční práci. */
    fun cancelAll()
}

/**
 * Hlídá, aby synchronizace běžela jen se zapnutým modulem ve vaultu, kterému patří
 * ([SyncConfig.vaultRoot]): vypnutí zruší naplánovanou práci, zapnutí ji podle nastavení obnoví.
 */
class SyncModuleGate(
    private val configStore: SyncConfigStore,
    private val store: SyncModuleStore,
    private val schedule: SyncSchedule,
    private val isConfigured: (SyncConfig) -> Boolean,
) {
    /** Vault [root] má zapnuté moduly [enabled] (po otevření, přepnutí modulu i po synchronizaci). */
    fun modulesLoaded(root: String, enabled: Set<String>) {
        val on = ModuleIds.SYNC in enabled
        if (store.isOn(root) == on) return
        store.set(root, on)
        val config = configStore.load()
        if (config.vaultRoot == root) reschedule(config, isConfigured(config))
    }

    /** Naplánuje práci podle [config]; s vypnutým modulem všechnu zruší. */
    fun reschedule(config: SyncConfig, configured: Boolean) {
        if (store.isOn(config.vaultRoot)) schedule.apply(config, configured) else schedule.cancelAll()
    }

    /** Provede [sync], jen když je modul zapnutý. */
    suspend fun runIfOn(sync: suspend () -> Unit) {
        if (store.isOn(configStore.load().vaultRoot)) sync()
    }
}
