package io.github.luquas95.samar.ui.maintenance

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.DiffLine
import io.github.luquas95.samar.core.NoteVersion
import io.github.luquas95.samar.core.SamarException
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Vybraná verze: text po řádcích a případně rozdíl proti aktuálnímu textu poznámky. */
data class VersionDetail(
    val version: NoteVersion,
    /** `null` = načítá se. */
    val lines: List<String>? = null,
    val showDiff: Boolean = false,
    /** `null` = nespočítaný nebo se počítá. */
    val diff: List<DiffLine>? = null,
    val error: String? = null,
)

data class HistoryUiState(
    val phase: MaintenancePhase = MaintenancePhase.WAITING_VAULT,
    val versions: List<NoteVersion> = emptyList(),
    val loadError: String? = null,
    val detail: VersionDetail? = null,
    val confirmRestore: Boolean = false,
)

/** Jednorázová událost: obnovit text verze v editoru. */
data class RestoreRequest(val text: String)

/**
 * Historie verzí poznámky [path] (`.samar/history`, modul `history`): seznam verzí, náhled,
 * rozdíl proti aktuálnímu textu a obnova. Obnova jen vrátí text ([restores]); do poznámky ho
 * vloží editor jako jednu úpravu, stejně jako desktop.
 */
class HistoryViewModel(
    vaults: Flow<MaintenanceBackend?>,
    val path: String,
) : ViewModel() {
    private val mutable = MutableStateFlow(HistoryUiState())
    val state: StateFlow<HistoryUiState> = mutable.asStateFlow()

    private val restoreChannel = Channel<RestoreRequest>(Channel.BUFFERED)
    val restores: Flow<RestoreRequest> = restoreChannel.receiveAsFlow()

    private var backend: MaintenanceBackend? = null
    private var detailJob: Job? = null

    /** Úplný text vybrané verze (pro obnovu). */
    private var detailText: String? = null

    init {
        viewModelScope.launch {
            vaults.collectLatest { next ->
                backend = next
                if (next == null) {
                    mutable.value = HistoryUiState()
                } else {
                    load(next)
                }
            }
        }
    }

    private suspend fun load(target: MaintenanceBackend) {
        mutable.update { it.copy(phase = MaintenancePhase.LOADING, loadError = null) }
        try {
            val versions = target.noteVersions(path)
            mutable.update { it.copy(phase = MaintenancePhase.READY, versions = versions) }
        } catch (error: SamarException) {
            mutable.update { it.copy(phase = MaintenancePhase.FAILED, loadError = error.message.orEmpty()) }
        }
    }

    fun reload() {
        val target = backend ?: return
        viewModelScope.launch { load(target) }
    }

    /** Ukáže verzi [version] (text načte na pozadí). */
    fun select(version: NoteVersion) {
        val target = backend ?: return
        detailJob?.cancel()
        detailText = null
        mutable.update { it.copy(detail = VersionDetail(version), confirmRestore = false) }
        detailJob =
            viewModelScope.launch {
                try {
                    val text = target.readVersion(path, version.time)
                    detailText = text
                    mutable.update { s ->
                        val detail = s.detail?.takeIf { it.version == version } ?: return@update s
                        s.copy(detail = detail.copy(lines = splitLines(text)))
                    }
                } catch (error: SamarException) {
                    mutable.update { s ->
                        val detail = s.detail?.takeIf { it.version == version } ?: return@update s
                        s.copy(detail = detail.copy(lines = emptyList(), error = error.message.orEmpty()))
                    }
                }
            }
    }

    /** Zpět ze zobrazené verze na seznam. */
    fun closeDetail() {
        detailJob?.cancel()
        detailText = null
        mutable.update { it.copy(detail = null, confirmRestore = false) }
    }

    /** Přepne náhled verze / rozdíl proti aktuálnímu textu poznámky. */
    fun toggleDiff() {
        val target = backend ?: return
        val detail = mutable.value.detail ?: return
        val show = !detail.showDiff
        mutable.update { it.copy(detail = detail.copy(showDiff = show)) }
        if (!show || detail.diff != null) return
        val version = detail.version
        viewModelScope.launch {
            try {
                val old = detailText ?: target.readVersion(path, version.time).also { detailText = it }
                val current = target.readCurrent(path).orEmpty()
                val diff = target.diffLines(old, current)
                mutable.update { s ->
                    val d = s.detail?.takeIf { it.version == version } ?: return@update s
                    s.copy(detail = d.copy(diff = diff))
                }
            } catch (error: SamarException) {
                mutable.update { s ->
                    val d = s.detail?.takeIf { it.version == version } ?: return@update s
                    s.copy(detail = d.copy(diff = emptyList(), error = error.message.orEmpty()))
                }
            }
        }
    }

    fun askRestore() {
        if (detailText == null) return
        mutable.update { it.copy(confirmRestore = true) }
    }

    fun dismissRestore() {
        mutable.update { it.copy(confirmRestore = false) }
    }

    /** Potvrzená obnova: pošle text verze editoru. */
    fun restore() {
        val text = detailText ?: return
        mutable.update { it.copy(confirmRestore = false) }
        restoreChannel.trySend(RestoreRequest(text))
    }

    companion object {
        /** Řádky textu pro líný seznam (bez koncového prázdného řádku za posledním `\n`). */
        fun splitLines(text: String): List<String> {
            if (text.isEmpty()) return emptyList()
            val lines = text.split('\n')
            return if (text.endsWith('\n')) lines.dropLast(1) else lines
        }
    }
}
