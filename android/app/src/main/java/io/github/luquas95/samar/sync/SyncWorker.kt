package io.github.luquas95.samar.sync

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/**
 * Pracovník WorkManageru: jeden běh synchronizace ([SyncRunner]). Výchozí továrna WorkManageru
 * ho vytvoří odrazem (konstruktor `Context, WorkerParameters`), registrace není potřeba.
 * Výsledek se zapíše do [SyncState]; chyba sítě nebo přihlášení se neopakuje hned, počká se
 * na další období (u periodické práce) nebo na uživatele.
 */
class SyncWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val trigger =
            if (inputData.getBoolean(KEY_MANUAL, false)) SyncTrigger.MANUAL else SyncTrigger.PERIODIC
        val services = SyncServices.get(applicationContext)
        // Práce mohla zůstat naplánovaná i po vypnutí modulu; pak skončí bez synchronizace.
        services.module.runIfOn { services.runner.run(trigger) }
        return Result.success()
    }

    internal companion object {
        const val KEY_MANUAL = "manual"
    }
}

/** Stav ručního spuštění ve WorkManageru (pro obrazovku). */
enum class ManualWorkState {
    IDLE,

    /** Ve frontě: čeká na připojení k síti. */
    WAITING,
    RUNNING,
}

/** Plánování synchronizace ve WorkManageru. */
object SyncScheduler {
    /** Jméno periodické práce. */
    const val PERIODIC_WORK = "samar-sync-periodic"

    /** Jméno ručního spuštění „Synchronizovat teď“. */
    const val MANUAL_WORK = "samar-sync-now"

    /** Podmínky sítě: na pozadí s „jen Wi-Fi“ neměřená síť, jinak jakékoli připojení. */
    fun networkType(wifiOnly: Boolean, manual: Boolean): NetworkType =
        if (wifiOnly && !manual) NetworkType.UNMETERED else NetworkType.CONNECTED

    /**
     * Naplánuje periodickou synchronizaci podle [config], nebo ji zruší (interval 0 nebo
     * neúplné nastavení). Stav modulu hlídá [SyncModuleGate], volá se jen přes něj.
     */
    fun apply(context: Context, config: SyncConfig, configured: Boolean) {
        val manager = WorkManager.getInstance(context.applicationContext)
        val minutes = periodicMinutes(config.intervalMinutes)
        if (minutes == null || !configured) {
            manager.cancelUniqueWork(PERIODIC_WORK)
            return
        }
        val request =
            PeriodicWorkRequestBuilder<SyncWorker>(minutes, TimeUnit.MINUTES)
                .setConstraints(constraints(networkType(config.wifiOnly, manual = false)))
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, BACKOFF_SECONDS, TimeUnit.SECONDS)
                .setInputData(workDataOf(SyncWorker.KEY_MANUAL to false))
                .build()
        manager.enqueueUniquePeriodicWork(PERIODIC_WORK, ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    /** „Synchronizovat teď“: hned, jakmile je síť (bez ohledu na „jen Wi-Fi“). */
    fun runNow(context: Context) {
        val request =
            OneTimeWorkRequestBuilder<SyncWorker>()
                .setConstraints(constraints(networkType(wifiOnly = false, manual = true)))
                .setInputData(workDataOf(SyncWorker.KEY_MANUAL to true))
                .build()
        WorkManager
            .getInstance(context.applicationContext)
            .enqueueUniqueWork(MANUAL_WORK, ExistingWorkPolicy.KEEP, request)
    }

    /** Zruší ruční spuštění, které ještě čeká na síť. */
    fun cancelManual(context: Context) {
        WorkManager.getInstance(context.applicationContext).cancelUniqueWork(MANUAL_WORK)
    }

    /** Zruší periodickou i ruční práci (vypnutý modul Synchronizace). */
    fun cancelAll(context: Context) {
        WorkManager.getInstance(context.applicationContext).cancelUniqueWork(PERIODIC_WORK)
        cancelManual(context)
    }

    /** Stav ručního spuštění. */
    fun manualState(context: Context): Flow<ManualWorkState> =
        WorkManager
            .getInstance(context.applicationContext)
            .getWorkInfosForUniqueWorkFlow(MANUAL_WORK)
            .map { infos -> manualStateOf(infos.map { it.state }) }

    /** Stav pro obrazovku ze stavů prací WorkManageru. */
    fun manualStateOf(states: List<WorkInfo.State>): ManualWorkState =
        when {
            states.any { it == WorkInfo.State.RUNNING } -> ManualWorkState.RUNNING
            states.any { it == WorkInfo.State.ENQUEUED || it == WorkInfo.State.BLOCKED } -> ManualWorkState.WAITING
            else -> ManualWorkState.IDLE
        }

    private fun constraints(network: NetworkType): Constraints =
        Constraints.Builder().setRequiredNetworkType(network).build()

    private const val BACKOFF_SECONDS = 60L
}
