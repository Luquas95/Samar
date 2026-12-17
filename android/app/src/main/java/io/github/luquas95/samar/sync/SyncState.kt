package io.github.luquas95.samar.sync

import android.content.Context
import android.content.SharedPreferences
import io.github.luquas95.samar.core.CoreJson
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SyncAction
import io.github.luquas95.samar.core.SyncReport
import kotlinx.serialization.Serializable

/** Jak skončil poslední běh synchronizace. */
@Serializable
enum class RecordKind {
    /** Proběhla (případně s konflikty nebo chybami jednotlivých souborů ve zprávě). */
    DONE,

    /** První synchronizace s tímto serverem: jen plán, čeká na potvrzení. */
    PLAN,

    /** Proběhla, ale hromadné mazání čeká na potvrzení ([SyncReport.heldDeletes]). */
    HELD_DELETES,

    /** Selhala celá (síť, přihlášení, šifrování, chybí funkce jádra). */
    FAILED,

    /** Nešlo ji spustit: nastavení je neúplné. */
    NOT_CONFIGURED,
}

/** Kdo běh spustil. */
@Serializable
enum class SyncTrigger {
    MANUAL,
    PERIODIC,
}

/** Poslední běh synchronizace (ukazuje ho obrazovka Synchronizace). */
@Serializable
data class SyncRecord(
    /** Konec běhu, ISO `YYYY-MM-DDTHH:MM:SS` (místní čas). */
    val finishedAt: String,
    val kind: RecordKind,
    val trigger: SyncTrigger = SyncTrigger.MANUAL,
    /** Server, se kterým běh proběhl (bez koncového `/`). */
    val url: String = "",
    val report: SyncReport? = null,
    /** Zpráva chyby u [RecordKind.FAILED]. */
    val error: String? = null,
    val errorCode: ErrorCode? = null,
    /** Chybějící nastavení u [RecordKind.NOT_CONFIGURED]. */
    val problems: List<SyncProblem> = emptyList(),
)

/**
 * Trvalý stav synchronizace (SharedPreferences `sync_state`): poslední běh a rozhodnutí
 * uživatele, která platí pro příští běh.
 */
@Serializable
data class SyncState(
    val last: SyncRecord? = null,
    /** Server, jehož plán první synchronizace uživatel potvrdil (bez koncového `/`). */
    val approvedUrl: String? = null,
    /** Mazání potvrzená uživatelem; použijí se v příštím běhu a pak se zapomenou. */
    val confirmedDeletes: List<String> = emptyList(),
    /** Mazání, která uživatel odmítl: znovu se na ně neptá, dokud se seznam nezmění. */
    val declinedDeletes: List<String> = emptyList(),
) {
    /** Čeká zadržené mazání na odpověď (a uživatel ho už neodmítl)? */
    val pendingDeletes: List<String>
        get() {
            val held = last?.takeIf { it.kind == RecordKind.HELD_DELETES }?.report?.heldDeletes.orEmpty()
            return if (held.isEmpty() || held.toSet() == declinedDeletes.toSet()) emptyList() else held
        }

    /** Čeká plán první synchronizace na potvrzení? */
    val pendingPlan: SyncReport?
        get() = last?.takeIf { it.kind == RecordKind.PLAN }?.report
}

/** Úložiště [SyncState]; rozhraní kvůli testům. */
interface SyncStateStorage {
    fun read(): SyncState

    fun write(state: SyncState)
}

/** [SyncStateStorage] v SharedPreferences `sync_state` (JSON). */
class PrefsSyncStateStorage(context: Context) : SyncStateStorage {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun read(): SyncState {
        val json = prefs.getString(KEY, null) ?: return SyncState()
        return runCatching { CoreJson.decodeFromString(SyncState.serializer(), json) }.getOrElse { SyncState() }
    }

    override fun write(state: SyncState) {
        prefs.edit().putString(KEY, CoreJson.encodeToString(SyncState.serializer(), state)).apply()
    }

    private companion object {
        const val PREFS = "sync_state"
        const val KEY = "state"
    }
}

/** Skupina akcí plánu pro přehled (pořadí = pořadí zobrazení). */
enum class PlanGroup {
    UPLOAD,
    DOWNLOAD,
    MERGE,
    DELETE_REMOTE,
    DELETE_LOCAL,
    OTHER,
}

/** Do které skupiny přehledu patří akce plánu. */
fun planGroupOf(action: SyncAction): PlanGroup =
    when (action) {
        SyncAction.UPLOAD -> PlanGroup.UPLOAD
        SyncAction.DOWNLOAD -> PlanGroup.DOWNLOAD
        SyncAction.MERGE, SyncAction.COMPARE -> PlanGroup.MERGE
        SyncAction.DELETE_REMOTE -> PlanGroup.DELETE_REMOTE
        SyncAction.DELETE_LOCAL -> PlanGroup.DELETE_LOCAL
        SyncAction.FORGET, SyncAction.UNKNOWN -> PlanGroup.OTHER
    }

/** Plán rozdělený do skupin (prázdné skupiny vynechané), cesty seřazené. */
fun planGroups(report: SyncReport): List<Pair<PlanGroup, List<String>>> {
    val grouped = report.plan.groupBy({ planGroupOf(it.action) }, { it.path })
    return PlanGroup.entries.mapNotNull { group ->
        grouped[group]?.takeIf { it.isNotEmpty() }?.let { group to it.sorted() }
    }
}

/** Položka souhrnu běhu. */
enum class SummaryPart {
    UPLOADED,
    DOWNLOADED,
    MERGED,
    DELETED,
    CONFLICTS,
    ERRORS,
    TRASH_REMOVED,
}

/** Nenulové počty z výsledku v pořadí zobrazení; prázdný seznam = beze změn. */
fun summaryOf(report: SyncReport): List<Pair<SummaryPart, Int>> =
    listOf(
        SummaryPart.UPLOADED to report.uploaded,
        SummaryPart.DOWNLOADED to report.downloaded,
        SummaryPart.MERGED to report.merged,
        SummaryPart.DELETED to report.deletedLocal + report.deletedRemote,
        SummaryPart.CONFLICTS to report.conflicts.size,
        SummaryPart.ERRORS to report.errors.size,
        SummaryPart.TRASH_REMOVED to report.trashRemoved,
    ).filter { it.second > 0 }

/** Změnil běh soubory ve vaultu (je potřeba srovnat index)? */
fun changedLocalFiles(report: SyncReport): Boolean =
    !report.dryRun && (report.downloaded > 0 || report.merged > 0 || report.deletedLocal > 0 || report.conflicts.isNotEmpty())
