package io.github.luquas95.samar.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.IndexReport
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.ModuleToggleResult
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SettingsSchema
import io.github.luquas95.samar.core.ToggleStatus
import io.github.luquas95.samar.core.VaultInfo
import io.github.luquas95.samar.core.VaultManager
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

/** Co Nastavení potřebuje od otevřeného vaultu (rozhraní kvůli testům bez JNI). */
interface SettingsBackend {
    suspend fun info(): VaultInfo

    suspend fun schema(): SettingsSchema

    /** Vrstva nastavení jako JSON (Synchronizace předvyplní formulář z globální vrstvy). */
    suspend fun readConfig(scope: ConfigScope): JsonObject

    suspend fun writeSetting(scope: ConfigScope, key: String, value: JsonElement): List<String>

    suspend fun rebuildIndex(): IndexReport

    suspend fun modules(): List<ModuleInfo>

    suspend fun setModule(id: String, enabled: Boolean, force: Boolean): ModuleToggleResult

    /** Po změně modulů: ať se projeví v celé aplikaci ([VaultManager.refreshModules]). */
    suspend fun modulesApplied()
}

/** [SettingsBackend] nad otevřeným vaultem. */
class VaultSettingsBackend(private val vault: VaultRepository, private val manager: VaultManager? = null) : SettingsBackend {
    override suspend fun info(): VaultInfo = vault.info()

    override suspend fun schema(): SettingsSchema = vault.settingsSchema()

    override suspend fun readConfig(scope: ConfigScope): JsonObject = vault.readConfig(scope)

    override suspend fun writeSetting(scope: ConfigScope, key: String, value: JsonElement): List<String> =
        vault.writeSetting(scope, key, value)

    override suspend fun rebuildIndex(): IndexReport = vault.syncIndex(rebuild = true)

    override suspend fun modules(): List<ModuleInfo> = vault.modules()

    override suspend fun setModule(id: String, enabled: Boolean, force: Boolean): ModuleToggleResult =
        vault.setModule(id, enabled, force)

    override suspend fun modulesApplied() {
        manager?.refreshModules()
    }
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

/**
 * Dotaz na vypnutí modulu [id], na kterém závisí zapnuté moduly [dependents] (jména).
 * [connected] = jde o Synchronizaci nebo Úkoly v kalendáři s nastaveným připojením.
 */
data class ModuleConfirm(val id: String, val name: String, val dependents: List<String>, val connected: Boolean = false)

/** Stav Nastavení. */
data class SettingsUiState(
    val loading: Boolean = true,
    /** Je otevřený vault? Bez něj jsou vidět jen volby zařízení (téma, O aplikaci). */
    val hasVault: Boolean = false,
    val vault: VaultInfo? = null,
    val schema: SettingsSchema = SettingsSchema(),
    val modules: List<ModuleInfo> = emptyList(),
    /** Varování nastavení (z `vaultInfo` a po každém zápisu). */
    val warnings: List<String> = emptyList(),
    val loadError: UiError? = null,
    /** Otevřený oddíl; `null` = seznam oddílů (telefon), na tabletu se pak ukáže Obecné. */
    val section: String? = null,
    /** Text v poli „Hledat v nastavení…“. */
    val query: String = "",
    /** Kam se zapisují volby, které rozsah mají. */
    val scope: ConfigScope = ConfigScope.VAULT,
    /** Volba zvýrazněná po přechodu z výsledku hledání. */
    val focus: String? = null,
    /** Klíče (a id modulů), které se právě zapisují. */
    val saving: Set<String> = emptySet(),
    /** Chyba posledního zápisu (ukáže se jednou). */
    val writeError: UiError? = null,
    val rebuild: RebuildState = RebuildState.Idle,
    val confirm: ModuleConfirm? = null,
) {
    /** Jméno modulu podle id (pro závislosti), neznámý = id. */
    fun nameOf(id: String): String = modules.firstOrNull { it.id == id }?.name ?: id

    val searching: Boolean get() = query.isNotBlank()
}

/**
 * Nastavení (issue #306): schéma a hodnoty z jádra (`settingsSchema`), moduly (`modules`), zápis
 * volby (`writeSetting`, `null` = vrátit výchozí), zapnutí modulu s potvrzením závislých,
 * oddíl, hledání a rozsah zápisu. [vaults] = otevřený vault, při výměně se vše načte znovu.
 * [initialSection] = oddíl, se kterým se Nastavení otevřelo (cíl z jiné obrazovky).
 * [syncConnected] = má synchronizace nastavené připojení k serveru?
 * [calDavConnected] = má otevřený vault připojený kalendář pro úkoly?
 */
class SettingsViewModel(
    vaults: Flow<SettingsBackend?>,
    initialSection: String? = null,
    private val syncConnected: () -> Boolean = { false },
    private val calDavConnected: () -> Boolean = { false },
) : ViewModel() {
    private val mutable = MutableStateFlow(SettingsUiState(section = initialSection))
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

    /** Načte nastavení znovu (po chybě). */
    fun reload() {
        loadJob?.cancel()
        loadJob = viewModelScope.launch { load(backend) }
    }

    private suspend fun load(target: SettingsBackend?) {
        if (target == null) {
            mutable.update {
                it.copy(loading = false, hasVault = false, vault = null, schema = SettingsSchema(), modules = emptyList(), warnings = emptyList())
            }
            return
        }
        // Znovunačtení nechá dosavadní obsah vidět (žádné bliknutí na „Načítám…“).
        mutable.update { it.copy(loading = it.schema.settings.isEmpty(), hasVault = true, loadError = null) }
        try {
            val info = target.info()
            val schema = target.schema()
            val modules = target.modules()
            mutable.update {
                it.copy(loading = false, vault = info, schema = schema, modules = modules, warnings = info.warnings)
            }
        } catch (error: SamarException) {
            mutable.update { it.copy(loading = false, loadError = UiError.of(error)) }
        }
    }

    /** Otevře oddíl ([section] `null` = seznam oddílů); zruší hledání i zvýraznění. */
    fun openSection(section: String?) {
        mutable.update { it.copy(section = section, query = "", focus = null) }
    }

    fun search(query: String) {
        mutable.update { it.copy(query = query) }
    }

    /** Výsledek hledání: přejde na oddíl volby a zvýrazní ji. */
    fun gotoSetting(key: String) {
        val section = mutable.value.schema.settings.firstOrNull { it.key == key }?.section ?: return
        mutable.update { it.copy(section = section, query = "", focus = key) }
    }

    /** Přepínač „tento vault / všechny vaulty“. */
    fun setScope(scope: ConfigScope) {
        if (scope == ConfigScope.MERGED) return
        mutable.update { it.copy(scope = scope) }
    }

    /** Zapíše volbu [key] (do vrstvy podle rozsahu, viz [writeScope]); [value] `null` = odebrat. */
    fun write(key: String, value: JsonElement?) {
        val setting = mutable.value.schema.settings.firstOrNull { it.key == key } ?: return
        commit(key, writeScope(setting, mutable.value.scope), value)
    }

    /** „Vrátit výchozí“: odebere volbu z vrstvy, odkud hodnota je. */
    fun reset(row: OptionRow) {
        val scope = row.resetScope ?: return
        commit(row.key, scope, null)
    }

    private fun commit(key: String, scope: ConfigScope, value: JsonElement?) {
        val target = backend ?: return
        if (key in mutable.value.saving) return
        mutable.update { it.copy(saving = it.saving + key, writeError = null) }
        viewModelScope.launch {
            try {
                val warnings = target.writeSetting(scope, key, value ?: JsonNull)
                val schema = target.schema()
                mutable.update { it.copy(schema = schema, warnings = warnings) }
            } catch (error: SamarException) {
                mutable.update { it.copy(writeError = UiError.of(error)) }
            } finally {
                mutable.update { it.copy(saving = it.saving - key) }
            }
        }
    }

    /** Chyba zápisu se ukázala. */
    fun writeErrorShown() {
        mutable.update { it.copy(writeError = null) }
    }

    /** Přepínač modulu [id]. */
    fun toggleModule(id: String, enabled: Boolean) {
        val connected = (id == ModuleIds.SYNC && syncConnected()) || (id == ModuleIds.CALDAV && calDavConnected())
        if (!enabled && connected) {
            mutable.update { it.copy(confirm = ModuleConfirm(id, it.nameOf(id), emptyList(), connected = true)) }
            return
        }
        changeModule(id, enabled, force = false)
    }

    /** Potvrzené vypnutí i se závislými moduly. */
    fun confirmModuleOff() {
        val confirm = mutable.value.confirm ?: return
        mutable.update { it.copy(confirm = null) }
        // Dotaz na připojení závislé moduly nevyjmenoval: jsou-li, jádro se na ně zeptá.
        changeModule(confirm.id, enabled = false, force = !confirm.connected)
    }

    fun dismissConfirm() {
        mutable.update { it.copy(confirm = null) }
    }

    private fun changeModule(id: String, enabled: Boolean, force: Boolean) {
        val target = backend ?: return
        val busy = "module:$id"
        if (mutable.value.saving.any { it.startsWith("module:") }) return
        mutable.update { it.copy(saving = it.saving + busy, writeError = null) }
        viewModelScope.launch {
            try {
                val result = target.setModule(id, enabled, force)
                when (result.status) {
                    ToggleStatus.NEEDS_CONFIRMATION ->
                        mutable.update { s -> s.copy(confirm = ModuleConfirm(id, s.nameOf(id), result.dependents.map(s::nameOf))) }
                    ToggleStatus.DONE -> {
                        target.modulesApplied()
                        val modules = target.modules()
                        val schema = target.schema()
                        mutable.update { it.copy(modules = modules, schema = schema, warnings = result.warnings) }
                    }
                    ToggleStatus.UNKNOWN_MODULE, ToggleStatus.UNKNOWN -> load(target)
                }
            } catch (error: SamarException) {
                mutable.update { it.copy(writeError = UiError.of(error)) }
            } finally {
                mutable.update { it.copy(saving = it.saving - busy) }
            }
        }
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
