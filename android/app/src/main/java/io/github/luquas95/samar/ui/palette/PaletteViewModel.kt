package io.github.luquas95.samar.ui.palette

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.Period
import io.github.luquas95.samar.core.PeriodicNote
import io.github.luquas95.samar.core.RenderedTemplate
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.VaultRepository
import io.github.luquas95.samar.ui.common.createNoteWithTemplate
import java.time.LocalDateTime
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Co paleta potřebuje od vaultu (rozhraní kvůli testům bez JNI). */
interface PaletteBackend {
    suspend fun dailyNote(now: LocalDateTime): PeriodicNote

    suspend fun createFolder(path: String)

    suspend fun createNote(path: String): CreatedNote

    suspend fun renderTemplate(template: String, notePath: String, now: LocalDateTime): RenderedTemplate

    suspend fun saveNote(path: String, text: String)
}

class VaultPaletteBackend(private val vault: VaultRepository) : PaletteBackend {
    override suspend fun dailyNote(now: LocalDateTime): PeriodicNote = vault.periodicNote(Period.DAY, now.toLocalDate())

    override suspend fun createFolder(path: String) {
        vault.createFolder(path)
    }

    override suspend fun createNote(path: String): CreatedNote = vault.createNote(path)

    override suspend fun renderTemplate(template: String, notePath: String, now: LocalDateTime): RenderedTemplate =
        vault.renderTemplate(template, notePath, now = now)

    override suspend fun saveNote(path: String, text: String) {
        vault.saveNote(path, text, overwrite = false)
    }
}

data class PaletteUiState(
    val query: String = "",
    val commands: List<PaletteCommand> = emptyList(),
    val busy: Boolean = false,
)

/** Jednorázové události palety. */
sealed interface PaletteEvent {
    /** Otevřít poznámku (denní poznámka). [templateProblem] = chyba šablony k ohlášení, [created] = právě se založila. */
    /** [cursor] = kam postavit kurzor v právě založené poznámce (UTF-16, značka `{{cursor}}` šablony). */
    data class OpenNote(
        val path: String,
        val templateProblem: String? = null,
        val created: Boolean = false,
        val cursor: Int? = null,
    ) : PaletteEvent

    data class Failed(val text: String) : PaletteEvent

    data object NoVault : PaletteEvent
}

/**
 * Paleta příkazů. [enabled] = zapnuté moduly (`null` = vše), [hasNote] = paleta otevřená nad
 * poznámkou. Hledání drží [PaletteUiState.query]; filtr podle popisků dělá obrazovka
 * ([PaletteCommands.filter]), protože popisky jsou v prostředcích.
 */
class PaletteViewModel(
    private val backend: () -> PaletteBackend?,
    enabled: Flow<Set<String>?>,
    private val hasNote: Boolean,
    private val clock: () -> LocalDateTime = LocalDateTime::now,
) : ViewModel() {
    private val mutable = MutableStateFlow(PaletteUiState(commands = PaletteCommands.available(null, hasNote)))
    val state: StateFlow<PaletteUiState> = mutable.asStateFlow()

    private val eventChannel = Channel<PaletteEvent>(Channel.BUFFERED)
    val events: Flow<PaletteEvent> = eventChannel.receiveAsFlow()

    init {
        viewModelScope.launch {
            enabled.collect { modules ->
                mutable.update { it.copy(commands = PaletteCommands.available(modules, hasNote)) }
            }
        }
    }

    fun setQuery(query: String) {
        mutable.update { it.copy(query = query) }
    }

    /** Otevře dnešní denní poznámku; chybí-li, založí ji (i se složkou) a vyplní šablonu. */
    fun openDaily() {
        val target = backend()
        if (target == null) {
            eventChannel.trySend(PaletteEvent.NoVault)
            return
        }
        if (mutable.value.busy) return
        mutable.update { it.copy(busy = true) }
        viewModelScope.launch {
            val event =
                try {
                    val now = clock()
                    val daily = target.dailyNote(now)
                    if (daily.exists) {
                        PaletteEvent.OpenNote(daily.path)
                    } else {
                        val parent = daily.path.substringBeforeLast('/', "")
                        if (parent.isNotEmpty()) ensureFolder(target, parent)
                        val created =
                            createNoteWithTemplate(
                                daily.path,
                                create = { path ->
                                    val note = target.createNote(path)
                                    if (note.template == null) note.copy(template = daily.template) else note
                                },
                                render = { template, notePath -> target.renderTemplate(template, notePath, now) },
                                save = { notePath, text -> target.saveNote(notePath, text) },
                            )
                        PaletteEvent.OpenNote(created.path, created.templateProblem, created = true, cursor = created.cursor)
                    }
                } catch (error: SamarException) {
                    PaletteEvent.Failed(error.message.orEmpty())
                }
            mutable.update { it.copy(busy = false) }
            eventChannel.trySend(event)
        }
    }

    private suspend fun ensureFolder(target: PaletteBackend, path: String) {
        try {
            target.createFolder(path)
        } catch (error: SamarException) {
            if (error.code != ErrorCode.ALREADY_EXISTS) throw error
        }
    }
}
