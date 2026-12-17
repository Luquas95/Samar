package io.github.luquas95.samar.ui.search

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.PropertiesResult
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.core.SamarException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Vlastnosti poznámky; [frontmatter] je surový text pro případ `valid = false`. */
data class PropertiesView(val result: PropertiesResult, val frontmatter: String?)

data class PropertiesState(
    val path: String,
    val load: Load<PropertiesView> = Load.Loading,
    val saving: Boolean = false,
    val saveError: LoadError? = null,
    /** Kolikrát se poznámka uložila; obrazovka podle toho dá vědět editoru. */
    val revision: Int = 0,
)

/** Typ vlastnosti pro jádro: neznámý typ se upravuje jako text. */
fun PropertyKind.editable(): PropertyKind = if (this == PropertyKind.UNKNOWN) PropertyKind.TEXT else this

/**
 * Zobrazení a úprava vlastností (frontmatter) poznámky [path] funkcemi jádra `properties` a
 * `setProperty`. Každá úprava se počítá nad čerstvě načteným textem, takže nepřepíše změnu,
 * kterou mezitím uložil editor nebo jiný program.
 */
class PropertiesController(
    private val scope: CoroutineScope,
    private val source: () -> SearchSource?,
    path: String,
) {
    private val mutableState = MutableStateFlow(PropertiesState(path = path))
    private var loadJob: Job? = null

    val state: StateFlow<PropertiesState> = mutableState.asStateFlow()

    init {
        refresh()
    }

    fun refresh() {
        loadJob?.cancel()
        mutableState.update { it.copy(load = Load.Loading) }
        loadJob =
            scope.launch {
                val vault = source()
                if (vault == null) {
                    mutableState.update { it.copy(load = Load.Failed(LoadError.NoVault)) }
                    return@launch
                }
                val result: Load<PropertiesView> =
                    try {
                        val text = vault.readNote(mutableState.value.path)
                        Load.Ready(PropertiesView(vault.properties(text), frontmatterOf(text)))
                    } catch (error: SamarException) {
                        Load.Failed(LoadError.Core(error))
                    }
                mutableState.update { it.copy(load = result) }
            }
    }

    /** Nastaví vlastnost [key] typu [kind] z textu [input] (seznam oddělený čárkou). */
    fun set(key: String, kind: PropertyKind, input: String) = change(key.trim(), kind.editable(), input)

    /** Odebere vlastnost [key]. */
    fun remove(key: String) = change(key, PropertyKind.TEXT, null)

    fun dismissSaveError() {
        mutableState.update { it.copy(saveError = null) }
    }

    private fun change(key: String, kind: PropertyKind, input: String?) {
        if (key.isEmpty() || mutableState.value.saving) return
        loadJob?.cancel()
        mutableState.update { it.copy(saving = true, saveError = null) }
        scope.launch {
            val vault = source()
            if (vault == null) {
                mutableState.update { it.copy(saving = false, saveError = LoadError.NoVault) }
                return@launch
            }
            val path = mutableState.value.path
            try {
                val text = vault.readNote(path)
                val edit = vault.setProperty(text, key, kind, input)
                if (edit == null) {
                    val view = PropertiesView(vault.properties(text), frontmatterOf(text))
                    mutableState.update { it.copy(saving = false, load = Load.Ready(view)) }
                    return@launch
                }
                val updated = applyEdit(text, edit)
                val saved = vault.saveNote(path, updated)
                if (!saved.saved) {
                    mutableState.update { it.copy(saving = false, saveError = LoadError.Conflict) }
                    return@launch
                }
                val view = PropertiesView(vault.properties(updated), frontmatterOf(updated))
                mutableState.update {
                    it.copy(saving = false, load = Load.Ready(view), revision = it.revision + 1)
                }
            } catch (error: SamarException) {
                mutableState.update { it.copy(saving = false, saveError = LoadError.Core(error)) }
            }
        }
    }
}

class PropertiesViewModel(source: () -> SearchSource?, path: String) : ViewModel() {
    private val controller = PropertiesController(viewModelScope, source, path)

    val state: StateFlow<PropertiesState> = controller.state

    fun refresh() = controller.refresh()

    fun set(key: String, kind: PropertyKind, input: String) = controller.set(key, kind, input)

    fun remove(key: String) = controller.remove(key)

    fun dismissSaveError() = controller.dismissSaveError()
}
