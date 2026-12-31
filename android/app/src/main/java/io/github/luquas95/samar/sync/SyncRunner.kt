package io.github.luquas95.samar.sync

import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SyncReport
import io.github.luquas95.samar.core.SyncRequest
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Požadavek pro jádro z nastavení, hesel a rozhodnutí uživatele ([SyncState]). */
fun buildRequest(
    config: SyncConfig,
    password: String,
    passphrase: String?,
    state: SyncState,
    now: LocalDateTime,
): SyncRequest =
    SyncRequest(
        url = config.url.trim(),
        user = config.user.trim(),
        password = password,
        allowHttp = config.allowHttp,
        passphrase = if (config.encrypt) passphrase?.takeIf { it.isNotEmpty() } else null,
        skip = emptyList(),
        confirmedDeletes = state.confirmedDeletes,
        firstApproved = state.approvedUrl != null && state.approvedUrl == config.normalizedUrl,
        dryRun = false,
        settings = config.settings,
        now = CoreDates.syncStamp(now),
    )

/** Druh záznamu podle výsledku jádra. */
fun kindOf(report: SyncReport): RecordKind =
    when {
        report.dryRun -> RecordKind.PLAN
        report.heldDeletes.isNotEmpty() -> RecordKind.HELD_DELETES
        else -> RecordKind.DONE
    }

/**
 * Stav po běhu: zapíše [record] a uklidí rozhodnutí, která běh spotřeboval. Potvrzená mazání
 * a potvrzení plánu se po neúspěšném běhu zachovají (zkusí se znovu).
 */
fun stateAfter(previous: SyncState, record: SyncRecord): SyncState =
    when (record.kind) {
        RecordKind.DONE -> previous.copy(last = record, approvedUrl = null, confirmedDeletes = emptyList(), declinedDeletes = emptyList())
        RecordKind.HELD_DELETES -> previous.copy(last = record, approvedUrl = null, confirmedDeletes = emptyList())
        RecordKind.PLAN -> previous.copy(last = record, confirmedDeletes = emptyList())
        RecordKind.FAILED, RecordKind.NOT_CONFIGURED -> previous.copy(last = record)
    }

private val STAMP: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss")

/**
 * Jeden běh synchronizace: sestaví požadavek, zavolá jádro a zapíše výsledek. Používá ho ruční
 * spuštění i [SyncWorker]. Druhý běh souborů se během prvního přeskočí; na běh úkolů v kalendáři
 * ([CalDavRunner]), který zapisuje do stejných poznámek, se počká (společný zámek [lock]).
 *
 * @param call volání jádra (`CoreTools::syncRun`), v testech náhrada
 * @param afterSync po běhu, který změnil soubory ve vaultu (`syncIndex` u otevřeného vaultu)
 * @param lock zámek sdílený s [CalDavRunner]: oba běhy nikdy neběží současně
 */
class SyncRunner(
    private val configStore: SyncConfigStore,
    private val secrets: SyncSecrets,
    private val storage: SyncStateStorage,
    private val call: suspend (vaultRoot: String, request: SyncRequest) -> SyncReport,
    private val afterSync: suspend (vaultRoot: String) -> Unit,
    private val clock: () -> LocalDateTime = LocalDateTime::now,
    private val lock: Mutex = Mutex(),
) {
    /** Běží už jeden běh souborů (i když teprve čeká na [lock])? */
    private val busy = AtomicBoolean(false)
    private val runningState = MutableStateFlow(false)
    private val syncState = MutableStateFlow(storage.read())

    /** Běží právě synchronizace? */
    val running: StateFlow<Boolean> = runningState.asStateFlow()

    /** Poslední běh a čekající rozhodnutí. */
    val state: StateFlow<SyncState> = syncState.asStateFlow()

    /**
     * Provede synchronizaci. Vrátí záznam běhu, nebo `null`, když už jiný běh probíhá.
     * Chyby jádra se nevyhazují, zapíšou se jako [RecordKind.FAILED].
     */
    suspend fun run(trigger: SyncTrigger): SyncRecord? {
        if (!busy.compareAndSet(false, true)) return null
        runningState.value = true
        try {
            return lock.withLock { runLocked(trigger) }
        } finally {
            runningState.value = false
            busy.set(false)
        }
    }

    /** Vlastní běh; volá se jen se zamčeným [lock]. */
    private suspend fun runLocked(trigger: SyncTrigger): SyncRecord {
        val config = configStore.load()
        val password = secrets.read(SecretKind.PASSWORD).orEmpty()
        val passphrase = if (config.encrypt) secrets.read(SecretKind.PASSPHRASE).orEmpty() else ""
        val now = clock()
        val finishedAt = { clock().format(STAMP) }
        val problems = validate(config, password.length, passphrase.length)
        val record =
            if (problems.isNotEmpty()) {
                SyncRecord(
                    finishedAt = now.format(STAMP),
                    kind = RecordKind.NOT_CONFIGURED,
                    trigger = trigger,
                    url = config.normalizedUrl,
                    problems = problems,
                )
            } else {
                val request = buildRequest(config, password, passphrase, syncState.value, now)
                try {
                    val report = call(config.vaultRoot, request)
                    SyncRecord(
                        finishedAt = finishedAt(),
                        kind = kindOf(report),
                        trigger = trigger,
                        url = config.normalizedUrl,
                        report = report,
                    )
                } catch (error: SamarException) {
                    SyncRecord(
                        finishedAt = finishedAt(),
                        kind = RecordKind.FAILED,
                        trigger = trigger,
                        url = config.normalizedUrl,
                        error = error.message,
                        errorCode = error.code,
                    )
                }
            }
        updateState { stateAfter(it, record) }
        val report = record.report
        if (report != null && changedLocalFiles(report)) {
            // Index otevřeného vaultu se srovná hned; chyba indexu synchronizaci nezmaří
            // (zrušení korutiny se ale šíří dál, proto jen SamarException).
            try {
                afterSync(config.vaultRoot)
            } catch (ignored: SamarException) {
                // Index se srovná při příštím návratu do aplikace (`syncIndex` v onResume).
            }
        }
        return record
    }

    /** Uživatel potvrdil plán první synchronizace se serverem [url]. */
    fun approvePlan(url: String) {
        updateState { it.copy(approvedUrl = normalizeUrl(url)) }
    }

    /** Uživatel potvrdil zadržená mazání: provedou se v příštím běhu. */
    fun confirmDeletes(paths: List<String>) {
        updateState { it.copy(confirmedDeletes = paths, declinedDeletes = emptyList()) }
    }

    /** Uživatel zadržená mazání odmítl: dokud se seznam nezmění, znovu se neptá. */
    fun declineDeletes(paths: List<String>) {
        updateState { it.copy(declinedDeletes = paths, confirmedDeletes = emptyList()) }
    }

    /** Po změně serveru: potvrzení a rozhodnutí o mazání pro starý server neplatí. */
    fun resetDecisions() {
        updateState { it.copy(approvedUrl = null, confirmedDeletes = emptyList(), declinedDeletes = emptyList()) }
    }

    private fun updateState(transform: (SyncState) -> SyncState) {
        syncState.update(transform)
        storage.write(syncState.value)
    }
}
