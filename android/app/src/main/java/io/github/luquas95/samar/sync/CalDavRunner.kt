package io.github.luquas95.samar.sync

import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.CalDavRequest
import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException
import java.time.LocalDateTime
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Poslední běh synchronizace úkolů jednoho vaultu (drží se jen v paměti procesu). */
data class CalDavRecord(
    val vaultRoot: String,
    /** Konec běhu (místní čas). */
    val finishedAt: LocalDateTime,
    val trigger: SyncTrigger,
    /** Výsledek jádra; `null` = běh selhal celý nebo se nespustil. */
    val report: CalDavReport? = null,
    /** Zpráva chyby, když běh selhal celý (síť, přihlášení, vypnutý modul). */
    val error: String? = null,
    val errorCode: ErrorCode? = null,
    /** Chybějící nastavení, kvůli kterému se běh nespustil. */
    val problems: List<CalDavProblem> = emptyList(),
) {
    /** Běh byl jen plán první synchronizace, která čeká na potvrzení. */
    val planWaiting: Boolean get() = report?.let { it.dryRun && it.firstRun } ?: false
}

/** Požadavek pro jádro. Potvrzení plánu a mazání smí poslat jen ruční běh. */
fun buildCalDavRequest(
    config: CalDavConfig,
    password: String,
    trigger: SyncTrigger,
    approveFirst: Boolean,
    confirmedDeletes: List<String>,
    now: LocalDateTime,
): CalDavRequest {
    val manual = trigger == SyncTrigger.MANUAL
    return CalDavRequest(
        url = config.url.trim(),
        user = config.user.trim(),
        password = password,
        allowHttp = config.allowHttp,
        confirmedDeletes = if (manual) confirmedDeletes else emptyList(),
        firstApproved = manual && approveFirst,
        dryRun = false,
        now = CoreDates.dateTime(now),
    )
}

/** Změnil běh poznámky ve vaultu (je potřeba srovnat index a obnovit otevřené poznámky)? */
fun changedNotes(report: CalDavReport): Boolean =
    !report.dryRun && report.addedLocal + report.changedLocal + report.cancelledLocal > 0

/**
 * Příznak [CalDavConfig.firstApproved] po běhu s výsledkem [report]: skutečný běh (i první
 * potvrzený) ho nastaví, plán první synchronizace ho zruší (např. po smazání stavového souboru
 * nebo výměně kalendáře na serveru), takže se běh na pozadí zastaví do dalšího potvrzení.
 */
fun approvedAfter(config: CalDavConfig, report: CalDavReport): Boolean =
    when {
        report.dryRun && report.firstRun -> false
        report.dryRun -> config.firstApproved
        else -> true
    }

/**
 * Jeden běh synchronizace úkolů s kalendářem: sestaví požadavek, zavolá jádro a zapamatuje si
 * výsledek. Používá ho ruční spuštění i [CalDavWorker].
 *
 * Běh úkolů a běh souborů ([SyncRunner]) zapisují do stejných poznámek, proto sdílejí zámek
 * [lock] a nikdy neběží současně: druhý počká, až první skončí.
 *
 * @param call volání jádra (`CoreTools::caldavRun`), v testech náhrada
 * @param afterSync po běhu, který změnil poznámky (totéž co po stažení souborů ve [SyncRunner])
 * @param moduleOn je ve vaultu zapnutý modul Úkoly v kalendáři?
 * @param onConfigChanged po změně příznaku první synchronizace (přeplánování běhu na pozadí)
 */
class CalDavRunner(
    private val configStore: CalDavConfigStore,
    private val secrets: CalDavSecrets,
    private val call: suspend (vaultRoot: String, request: CalDavRequest) -> CalDavReport,
    private val afterSync: suspend (vaultRoot: String) -> Unit,
    private val lock: Mutex,
    private val moduleOn: (vaultRoot: String) -> Boolean = { true },
    private val onConfigChanged: (vaultRoot: String) -> Unit = {},
    private val clock: () -> LocalDateTime = LocalDateTime::now,
) {
    private val busy = AtomicBoolean(false)
    private val runningState = MutableStateFlow<String?>(null)
    private val lastState = MutableStateFlow<Map<String, CalDavRecord>>(emptyMap())

    /** Kořen vaultu, jehož úkoly se právě synchronizují (nebo čekají na běh souborů); `null` = nic. */
    val running: StateFlow<String?> = runningState.asStateFlow()

    /** Poslední běh podle kořene vaultu (od spuštění aplikace). */
    val last: StateFlow<Map<String, CalDavRecord>> = lastState.asStateFlow()

    /**
     * Synchronizuje úkoly vaultu [root]. Vrátí záznam běhu, nebo `null`, když už běh úkolů probíhá
     * nebo se běh na pozadí nesmí spustit ([backgroundAllowed]). Chyby jádra se nevyhazují.
     *
     * [approveFirst] (uživatel právě potvrdil plán první synchronizace) a [confirmedDeletes]
     * (`href` mazání, která právě potvrdil) platí jen pro ruční běh; běh na pozadí nepotvrzuje nic.
     */
    suspend fun run(
        root: String,
        trigger: SyncTrigger,
        approveFirst: Boolean = false,
        confirmedDeletes: List<String> = emptyList(),
    ): CalDavRecord? {
        if (trigger == SyncTrigger.PERIODIC && !backgroundAllowed(configStore.load(root), secrets.has(root), moduleOn(root))) {
            return null
        }
        if (!busy.compareAndSet(false, true)) return null
        runningState.value = root
        try {
            return lock.withLock { runLocked(root, trigger, approveFirst, confirmedDeletes) }
        } finally {
            runningState.value = null
            busy.set(false)
        }
    }

    /** Vlastní běh; volá se jen se zamčeným [lock]. */
    private suspend fun runLocked(
        root: String,
        trigger: SyncTrigger,
        approveFirst: Boolean,
        confirmedDeletes: List<String>,
    ): CalDavRecord {
        val config = configStore.load(root) ?: CalDavConfig()
        val password = secrets.read(root).orEmpty()
        val problems = validateCalDav(config, password.isNotEmpty())
        val record =
            if (problems.isNotEmpty()) {
                CalDavRecord(vaultRoot = root, finishedAt = clock(), trigger = trigger, problems = problems)
            } else {
                val request = buildCalDavRequest(config, password, trigger, approveFirst, confirmedDeletes, clock())
                try {
                    val report = call(root, request)
                    CalDavRecord(vaultRoot = root, finishedAt = clock(), trigger = trigger, report = report)
                } catch (error: SamarException) {
                    CalDavRecord(
                        vaultRoot = root,
                        finishedAt = clock(),
                        trigger = trigger,
                        error = error.message,
                        errorCode = error.code,
                    )
                }
            }
        lastState.update { it + (root to record) }
        val report = record.report ?: return record
        val approved = approvedAfter(config, report)
        if (approved != config.firstApproved) {
            // Připojení mohl uživatel během běhu změnit nebo odpojit: příznak patří jen témuž kalendáři.
            val current = configStore.load(root)
            if (current != null && sameCalendar(current, config)) {
                configStore.save(root, current.copy(firstApproved = approved))
                onConfigChanged(root)
            }
        }
        if (changedNotes(report)) {
            // Chyba indexu synchronizaci nezmaří (zrušení korutiny se ale šíří dál).
            try {
                afterSync(root)
            } catch (ignored: SamarException) {
                // Index se srovná při příštím návratu do aplikace.
            }
        }
        return record
    }

    /** Po odpojení kalendáře: poslední běh vaultu [root] už neplatí. */
    fun forget(root: String) {
        lastState.update { it - root }
    }
}
