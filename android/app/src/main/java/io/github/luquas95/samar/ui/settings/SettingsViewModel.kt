package io.github.luquas95.samar.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.IndexReport
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.VaultInfo
import io.github.luquas95.samar.core.VaultRepository
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject

/** Co obrazovka Nastavení potřebuje od otevřeného vaultu (rozhraní kvůli testům). */
interface SettingsBackend {
    suspend fun info(): VaultInfo

    suspend fun readConfig(scope: ConfigScope): JsonObject

    suspend fun writeSetting(scope: ConfigScope, key: String, value: JsonElement): List<String>

    suspend fun rebuildIndex(): IndexReport
}

/** [SettingsBackend] nad otevřeným vaultem. */
class VaultSettingsBackend(private val vault: VaultRepository) : SettingsBackend {
    override suspend fun info(): VaultInfo = vault.info()

    override suspend fun readConfig(scope: ConfigScope): JsonObject = vault.readConfig(scope)

    override suspend fun writeSetting(scope: ConfigScope, key: String, value: JsonElement): List<String> =
        vault.writeSetting(scope, key, value)

    override suspend fun rebuildIndex(): IndexReport = vault.syncIndex(rebuild = true)
}

/** Chyba pro zobrazení: text z jádra a kód (podle něj rada, `hintOf`). */
data class UiError(val message: String, val code: ErrorCode) {
    companion object {
        fun of(error: SamarException): UiError = UiError(error.message.orEmpty(), error.code)
    }
}

/** Znovusestavení indexu. */
sealed interface RebuildState {
    data object Idle : RebuildState

    data object Running : RebuildState

    data class Done(val report: IndexReport) : RebuildState

    data class Failed(val error: UiError) : RebuildState
}

private val EMPTY = JsonObject(emptyMap())

/** Stav obrazovky Nastavení. */
data class SettingsUiState(
    val loading: Boolean = true,
    /** Je otevřený vault? Bez něj jsou vidět jen volby zařízení (téma, O aplikaci). */
    val hasVault: Boolean = false,
    val vault: VaultInfo? = null,
    val merged: JsonObject = EMPTY,
    val vaultLayer: JsonObject = EMPTY,
    val globalLayer: JsonObject = EMPTY,
    /** Varování nastavení (z `vaultInfo` a po každém zápisu). */
    val warnings: List<String> = emptyList(),
    val loadError: UiError? = null,
    /** Klíče, které se právě zapisují. */
    val saving: Set<String> = emptySet(),
    /** Chyba posledního zápisu (ukáže se jednou). */
    val writeError: UiError? = null,
    val rebuild: RebuildState = RebuildState.Idle,
)

/** Řádek nastavení pro zobrazení. */
data class SettingRow(
    val spec: SettingSpec,
    val value: SettingValue,
    /** Je volba zapsaná ve vrstvě [SettingSpec.scope] (jde vrátit na výchozí)? */
    val isSet: Boolean,
    /** Volba zařízení, kterou přebíjí `config.toml` vaultu. */
    val overriddenByVault: Boolean,
    val saving: Boolean,
)

/** Řádky oddílu z aktuálního stavu. */
fun rowsOf(state: SettingsUiState, section: SettingSection): List<SettingRow> =
    SettingsSchema.all
        .filter { it.section == section }
        .map { spec ->
            val layer = if (spec.scope == ConfigScope.VAULT) state.vaultLayer else state.globalLayer
            SettingRow(
                spec = spec,
                value = valueOf(spec, state.merged),
                isSet = isSet(layer, spec.key),
                overriddenByVault = spec.scope == ConfigScope.GLOBAL && isSet(state.vaultLayer, spec.key),
                saving = spec.key in state.saving,
            )
        }

/**
 * Nastavení: čte vrstvy `config.toml` otevřeného vaultu a zapisuje volby podle [SettingsSchema].
 * [vaults] = otevřený vault (`VaultManager.current`), při výměně vaultu se vše načte znovu.
 */
class SettingsViewModel(vaults: Flow<SettingsBackend?>) : ViewModel() {
    private val mutable = MutableStateFlow(SettingsUiState())
    val state: StateFlow<SettingsUiState> = mutable.asStateFlow()

    private var backend: SettingsBackend? = null
    private var loadJob: Job? = null

    init {
        viewModelScope.launch {
            vaults.collectLatest { next ->
                backend = next
                load(next)
            }
        }
    }

    /** Načte nastavení znovu (po chybě, po návratu na obrazovku). */
    fun reload() {
        loadJob?.cancel()
        loadJob = viewModelScope.launch { load(backend) }
    }

    private suspend fun load(target: SettingsBackend?) {
        if (target == null) {
            mutable.value = SettingsUiState(loading = false, hasVault = false)
            return
        }
        mutable.update { it.copy(loading = true, hasVault = true, loadError = null) }
        try {
            val info = target.info()
            val layers = readLayers(target)
            mutable.update {
                it.copy(
                    loading = false,
                    vault = info,
                    merged = layers.first,
                    vaultLayer = layers.second,
                    globalLayer = layers.third,
                    warnings = info.warnings,
                )
            }
        } catch (error: SamarException) {
            mutable.update { it.copy(loading = false, loadError = UiError.of(error)) }
        }
    }

    private suspend fun readLayers(target: SettingsBackend): Triple<JsonObject, JsonObject, JsonObject> =
        Triple(
            target.readConfig(ConfigScope.MERGED),
            target.readConfig(ConfigScope.VAULT),
            target.readConfig(ConfigScope.GLOBAL),
        )

    /** Zapíše volbu [spec]; [value] `null` ji odebere (platí výchozí hodnota). */
    fun write(spec: SettingSpec, value: JsonElement?) {
        val target = backend ?: return
        if (spec.key in mutable.value.saving) return
        mutable.update { it.copy(saving = it.saving + spec.key, writeError = null) }
        viewModelScope.launch {
            try {
                val warnings = target.writeSetting(spec.scope, spec.key, value ?: JsonNull)
                val layers = readLayers(target)
                mutable.update {
                    it.copy(
                        merged = layers.first,
                        vaultLayer = layers.second,
                        globalLayer = layers.third,
                        warnings = warnings,
                    )
                }
            } catch (error: SamarException) {
                mutable.update { it.copy(writeError = UiError.of(error)) }
            } finally {
                mutable.update { it.copy(saving = it.saving - spec.key) }
            }
        }
    }

    /** Chyba zápisu se ukázala. */
    fun writeErrorShown() {
        mutable.update { it.copy(writeError = null) }
    }

    /** Zahodí index a sestaví ho znovu ze souborů (ADR 0004: index je jen cache). */
    fun rebuildIndex() {
        val target = backend ?: return
        if (mutable.value.rebuild == RebuildState.Running) return
        mutable.update { it.copy(rebuild = RebuildState.Running) }
        viewModelScope.launch {
            val result =
                try {
                    RebuildState.Done(target.rebuildIndex())
                } catch (error: SamarException) {
                    RebuildState.Failed(UiError.of(error))
                }
            mutable.update { it.copy(rebuild = result) }
        }
    }

    /** Výsledek znovusestavení se ukázal. */
    fun rebuildShown() {
        mutable.update { if (it.rebuild is RebuildState.Running) it else it.copy(rebuild = RebuildState.Idle) }
    }
}
