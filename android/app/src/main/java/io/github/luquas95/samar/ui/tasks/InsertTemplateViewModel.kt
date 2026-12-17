package io.github.luquas95.samar.ui.tasks

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.github.luquas95.samar.SamarApplication
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import java.time.LocalDateTime
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Stav obrazovky Vložit šablonu. */
data class InsertTemplateUiState(
    val hasVault: Boolean = true,
    /** Poznámka, do které se šablona vkládá. */
    val notePath: String,
    val loading: Boolean = false,
    /** Jména šablon; `null` = zatím nenačtené. */
    val templates: List<String>? = null,
    /** Chyba seznamu šablon (např. `not_implemented`). */
    val error: UiMessage? = null,
    val filter: String = "",
    /** Vyplňuje se šablona (otázky, `renderTemplate`). */
    val busy: Boolean = false,
    val form: TemplateForm? = null,
    /** Vyplněná šablona s chybami výrazů čeká na potvrzení. */
    val warnings: TemplateWarnings? = null,
    /** Chyba otázek nebo vyplnění (dialog). */
    val failure: UiMessage? = null,
) {
    /** Šablony podle filtru (bez ohledu na velikost písmen). */
    val visibleTemplates: List<String>
        get() {
            val all = templates ?: return emptyList()
            val needle = filter.trim()
            return if (needle.isEmpty()) all else all.filter { it.contains(needle, ignoreCase = true) }
        }
}

sealed interface InsertTemplateEvent {
    /** Vyplněný text pro editor; [cursor] = pozice kurzoru v [text] (UTF-16), `null` = na konec. */
    data class Deliver(val text: String, val cursor: Int?) : InsertTemplateEvent
}

/**
 * ViewModel vložení šablony do poznámky [notePath]: seznam šablon, otázky šablony,
 * vyplnění (`renderTemplate`). Výsledek předá obrazovce událostí [InsertTemplateEvent.Deliver],
 * ta ho vrátí editoru přes `savedStateHandle` (klíče [TEMPLATE_TEXT], [TEMPLATE_CURSOR]).
 */
class InsertTemplateViewModel(
    private val savedState: SavedStateHandle,
    private val notePath: String,
    backends: Flow<TasksBackend?>,
    private val now: () -> LocalDateTime = LocalDateTime::now,
) : ViewModel() {
    private val state =
        MutableStateFlow(InsertTemplateUiState(notePath = notePath, filter = savedState[KEY_FILTER] ?: ""))
    val uiState: StateFlow<InsertTemplateUiState> = state.asStateFlow()

    private val eventChannel = Channel<InsertTemplateEvent>(Channel.BUFFERED)
    val events: Flow<InsertTemplateEvent> = eventChannel.receiveAsFlow()

    private var backend: TasksBackend? = null
    private var loadJob: Job? = null

    /** Vyplněný text s chybami, který čeká na potvrzení. */
    private var held: RenderedTemplate? = null

    init {
        viewModelScope.launch {
            backends.collectLatest { next ->
                backend = next
                if (next == null) {
                    loadJob?.cancel()
                    state.update { it.copy(hasVault = false, loading = false, templates = null) }
                } else {
                    state.update { it.copy(hasVault = true) }
                    reload()
                }
            }
        }
    }

    /** Načte seznam šablon znovu. */
    fun reload() {
        val current = backend ?: return
        loadJob?.cancel()
        loadJob =
            viewModelScope.launch {
                state.update { it.copy(loading = true, error = null) }
                try {
                    val names = current.listTemplates()
                    state.update { it.copy(loading = false, templates = names) }
                } catch (error: SamarException) {
                    state.update { it.copy(loading = false, templates = null, error = error.toUiMessage()) }
                }
            }
    }

    fun setFilter(text: String) {
        savedState[KEY_FILTER] = text
        state.update { it.copy(filter = text) }
    }

    /** Výběr šablony: bez otázek se rovnou vyplní, jinak se ukáže formulář. */
    fun choose(name: String) {
        val current = backend ?: return
        if (state.value.busy) return
        state.update { it.copy(busy = true, failure = null) }
        viewModelScope.launch {
            try {
                val questions = current.templateQuestions(name)
                if (questions.isEmpty()) {
                    render(current, name, emptyMap())
                } else {
                    state.update { it.copy(form = TemplateForm.of(name, questions)) }
                }
            } catch (error: SamarException) {
                state.update { it.copy(failure = error.toUiMessage()) }
            } finally {
                state.update { it.copy(busy = false) }
            }
        }
    }

    fun answer(key: String, value: String) {
        state.update { old -> old.copy(form = old.form?.withAnswer(key, value)) }
    }

    fun confirmForm() {
        val current = backend ?: return
        val form = state.value.form ?: return
        state.update { it.copy(form = null, busy = true) }
        viewModelScope.launch {
            try {
                render(current, form.template, form.answers)
            } catch (error: SamarException) {
                state.update { it.copy(failure = error.toUiMessage()) }
            } finally {
                state.update { it.copy(busy = false) }
            }
        }
    }

    fun cancelForm() {
        state.update { it.copy(form = null) }
    }

    private suspend fun render(current: TasksBackend, name: String, answers: Map<String, String>) {
        val rendered = current.renderTemplate(name, notePath, answers, now())
        if (rendered.errors.isEmpty()) {
            deliver(rendered)
        } else {
            held = rendered
            state.update { it.copy(warnings = TemplateWarnings(name, rendered.errors)) }
        }
    }

    /** Chyby výrazů potvrzené: vložit i tak ([insert]), nebo zahodit. */
    fun resolveWarnings(insert: Boolean) {
        val rendered = held
        held = null
        state.update { it.copy(warnings = null) }
        if (insert && rendered != null) deliver(rendered)
    }

    fun dismissFailure() {
        state.update { it.copy(failure = null) }
    }

    private fun deliver(rendered: RenderedTemplate) {
        val cursor = rendered.cursor?.coerceIn(0, rendered.text.length)
        eventChannel.trySend(InsertTemplateEvent.Deliver(rendered.text, cursor))
    }

    companion object {
        /** Klíč `savedStateHandle` předchozí obrazovky (editor) s vyplněným textem (`String`). */
        const val TEMPLATE_TEXT = "template_text"

        /** Klíč s pozicí kurzoru v textu (`Int`, UTF-16); chybí = kurzor na konec vloženého textu. */
        const val TEMPLATE_CURSOR = "template_cursor"

        private const val KEY_FILTER = "template_filter"

        fun factory(app: SamarApplication, notePath: String): ViewModelProvider.Factory =
            viewModelFactory {
                initializer {
                    InsertTemplateViewModel(
                        savedState = createSavedStateHandle(),
                        notePath = notePath,
                        backends = app.vaultManager.current.map { it?.let(::RepositoryTasksBackend) },
                    )
                }
            }
    }
}
