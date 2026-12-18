package io.github.luquas95.samar.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.ModuleToggleResult
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.ToggleStatus
import io.github.luquas95.samar.core.VaultManager
import io.github.luquas95.samar.core.VaultRepository
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Co obrazovka Moduly potřebuje od jádra (rozhraní kvůli testům bez JNI). */
interface ModulesBackend {
    suspend fun modules(): List<ModuleInfo>

    suspend fun setModule(id: String, enabled: Boolean, force: Boolean): ModuleToggleResult

    /** Po změně: ať se zapnuté moduly projeví v celé aplikaci ([VaultManager.refreshModules]). */
    suspend fun applied()
}

/** [ModulesBackend] nad otevřeným vaultem. */
class VaultModulesBackend(private val vault: VaultRepository, private val manager: VaultManager) : ModulesBackend {
    override suspend fun modules(): List<ModuleInfo> = vault.modules()

    override suspend fun setModule(id: String, enabled: Boolean, force: Boolean): ModuleToggleResult =
        vault.setModule(id, enabled, force)

    override suspend fun applied() {
        manager.refreshModules()
    }
}

/** Dotaz na vypnutí modulu [id], na kterém závisí zapnuté moduly [dependents] (jména). */
data class ModuleConfirm(val id: String, val name: String, val dependents: List<String>)

data class ModulesUiState(
    val loading: Boolean = true,
    val hasVault: Boolean = false,
    val modules: List<ModuleInfo> = emptyList(),
    val loadError: UiError? = null,
    /** Id modulu, jehož změna se právě zapisuje. */
    val saving: String? = null,
    val confirm: ModuleConfirm? = null,
    /** Varování po poslední změně (`[modules]` v `config.toml`). */
    val warnings: List<String> = emptyList(),
    /** Chyba poslední změny (ukáže se jednou). */
    val error: UiError? = null,
) {
    /** Moduly s protějškem na Androidu, v pořadí z jádra. */
    val android: List<ModuleInfo> get() = modules.filter { it.id in ModuleIds.ON_ANDROID }

    /** Moduly, které má jen desktop (nastavení vaultu sdílí i desktop, jdou přepnout). */
    val desktopOnly: List<ModuleInfo> get() = modules.filter { it.id !in ModuleIds.ON_ANDROID }

    val enabledCount: Int get() = modules.count { it.enabled }

    /** Jméno modulu podle id (pro závislosti), neznámý = id. */
    fun nameOf(id: String): String = modules.firstOrNull { it.id == id }?.name ?: id
}

/**
 * Moduly (ADR 0009): seznam z jádra se stavem podle `[modules]`, zapnutí a vypnutí. Vypnutí
 * modulu, na kterém závisí jiné zapnuté, se nejdřív potvrdí (vypne i je), jako na desktopu.
 */
class ModulesViewModel(vaults: Flow<ModulesBackend?>) : ViewModel() {
    private val mutable = MutableStateFlow(ModulesUiState())
    val state: StateFlow<ModulesUiState> = mutable.asStateFlow()

    private var backend: ModulesBackend? = null

    init {
        viewModelScope.launch {
            vaults.collectLatest { next ->
                backend = next
                load(next)
            }
        }
    }

    fun reload() {
        viewModelScope.launch { load(backend) }
    }

    private suspend fun load(target: ModulesBackend?) {
        if (target == null) {
            mutable.value = ModulesUiState(loading = false, hasVault = false)
            return
        }
        // Znovunačtení po změně (vault otevřený znovu) nechá seznam vidět: jinak by zmizel
        // a po návratu by byl posunutý na začátek.
        mutable.update { it.copy(loading = it.modules.isEmpty(), hasVault = true, loadError = null) }
        try {
            val modules = target.modules()
            mutable.update { it.copy(loading = false, modules = modules) }
        } catch (error: SamarException) {
            mutable.update { it.copy(loading = false, loadError = UiError.of(error)) }
        }
    }

    /** Přepínač modulu [id]. */
    fun toggle(id: String, enabled: Boolean) {
        change(id, enabled, force = false)
    }

    /** Potvrzené vypnutí i se závislými moduly. */
    fun confirmOff() {
        val confirm = mutable.value.confirm ?: return
        mutable.update { it.copy(confirm = null) }
        change(confirm.id, enabled = false, force = true)
    }

    fun dismissConfirm() {
        mutable.update { it.copy(confirm = null) }
    }

    fun errorShown() {
        mutable.update { it.copy(error = null) }
    }

    private fun change(id: String, enabled: Boolean, force: Boolean) {
        val target = backend ?: return
        if (mutable.value.saving != null) return
        mutable.update { it.copy(saving = id, error = null) }
        viewModelScope.launch {
            try {
                val result = target.setModule(id, enabled, force)
                when (result.status) {
                    ToggleStatus.NEEDS_CONFIRMATION ->
                        mutable.update { s ->
                            s.copy(confirm = ModuleConfirm(id, s.nameOf(id), result.dependents.map(s::nameOf)))
                        }
                    ToggleStatus.DONE -> {
                        target.applied()
                        val modules = target.modules()
                        mutable.update { it.copy(modules = modules, warnings = result.warnings) }
                    }
                    ToggleStatus.UNKNOWN_MODULE, ToggleStatus.UNKNOWN -> load(target)
                }
            } catch (error: SamarException) {
                mutable.update { it.copy(error = UiError.of(error)) }
            } finally {
                mutable.update { it.copy(saving = null) }
            }
        }
    }
}
