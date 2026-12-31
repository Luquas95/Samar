package io.github.luquas95.samar.sync

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.util.concurrent.TimeUnit

/**
 * Pracovník WorkManageru: jeden běh synchronizace úkolů vaultu s kalendářem na pozadí
 * ([CalDavRunner]). Nikdy nepotvrzuje plán první synchronizace ani mazání; s nepotvrzenou první
 * synchronizací, vypnutým modulem nebo neúplným připojením skončí bez běhu ([backgroundAllowed]).
 */
class CalDavWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val root = inputData.getString(KEY_ROOT) ?: return Result.success()
        SyncServices.get(applicationContext).caldav.runner.run(root, SyncTrigger.PERIODIC)
        return Result.success()
    }

    internal companion object {
        const val KEY_ROOT = "root"
    }
}

/** Plánování synchronizace úkolů ve WorkManageru: každý vault má vlastní periodickou práci. */
object CalDavScheduler {
    /** Jméno periodické práce vaultu [root]. */
    fun workName(root: String): String = "samar-caldav-periodic:$root"

    /**
     * Naplánuje periodickou synchronizaci úkolů vaultu [root] po [minutes] minutách, nebo ji
     * s `null` zruší (jen ručně, nepotvrzená první synchronizace, vypnutý modul, odpojeno).
     */
    fun apply(context: Context, root: String, minutes: Long?) {
        val manager = WorkManager.getInstance(context.applicationContext)
        if (minutes == null) {
            manager.cancelUniqueWork(workName(root))
            return
        }
        val request =
            PeriodicWorkRequestBuilder<CalDavWorker>(minutes, TimeUnit.MINUTES)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, BACKOFF_SECONDS, TimeUnit.SECONDS)
                .setInputData(workDataOf(CalDavWorker.KEY_ROOT to root))
                .build()
        manager.enqueueUniquePeriodicWork(workName(root), ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    private const val BACKOFF_SECONDS = 60L
}
