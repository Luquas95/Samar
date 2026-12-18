package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.NoteContent
import io.github.luquas95.samar.core.SamarException
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Výsledek uložení poznámky. */
sealed interface SaveOutcome {
    data object Saved : SaveOutcome

    /** Text je stejný jako naposledy uložený nebo načtený, nic se nezapsalo. */
    data object Unchanged : SaveOutcome

    /** Soubor mezitím změnil nebo smazal jiný program ([state] = MODIFIED / DELETED). */
    data class Conflict(val state: ExternalState) : SaveOutcome

    data class Failed(val error: SamarException) : SaveOutcome
}

/**
 * Ukládání jedné poznámky: pamatuje si text na disku ([savedText]), ukládání řadí za sebe (zámek)
 * a konflikt z jádra (`saved = false`) vrací jako [SaveOutcome.Conflict], ne jako chybu.
 */
class SaveController(files: NoteFiles, val path: String) {
    private val mutex = Mutex()

    /** Zdroj souborů; mění se, když se vault zavře a otevře znovu (nový handle). */
    @Volatile
    var files: NoteFiles = files

    /**
     * Po úspěšném uložení: [previous] = text na disku před ním (`null` při přepsání cizí změny),
     * [text] = uložený text. Editor tu ukládá verzi do historie; chyba uložení neruší.
     */
    @Volatile
    var onSaved: (suspend (previous: String?, text: String) -> Unit)? = null

    /** Text, který je podle posledního čtení nebo uložení na disku; `null` = ještě nenačteno. */
    @Volatile
    var savedText: String? = null
        private set

    /** Liší se [text] od toho na disku? Před načtením nikdy. */
    fun isDirty(text: String): Boolean {
        val saved = savedText ?: return false
        return saved != text
    }

    /** Přečte poznámku z disku a zapamatuje si ji. */
    suspend fun load(): NoteContent =
        mutex.withLock {
            val note = files.readNote(path)
            savedText = note.text
            note
        }

    /** Uloží [text]; s [overwrite] přepíše i cizí změnu. */
    suspend fun save(text: String, overwrite: Boolean = false): SaveOutcome =
        mutex.withLock {
            if (!overwrite && savedText == text) return@withLock SaveOutcome.Unchanged
            val previous = if (overwrite) null else savedText
            try {
                val result = files.saveNote(path, text, overwrite)
                if (result.saved) {
                    savedText = text
                    try {
                        onSaved?.invoke(previous, text)
                    } catch (error: SamarException) {
                        // Historie verzí je jen pojistka.
                    }
                    SaveOutcome.Saved
                } else {
                    val state = if (result.conflict == ExternalState.DELETED) ExternalState.DELETED else ExternalState.MODIFIED
                    SaveOutcome.Conflict(state)
                }
            } catch (error: SamarException) {
                SaveOutcome.Failed(error)
            }
        }

    /** Změnil soubor někdo jiný od posledního čtení nebo uložení? */
    suspend fun checkExternal(): ExternalState = files.checkExternal(path)

    /**
     * Konflikt, který už nejde ukázat (editor se zavřel): uloží [text] do nové poznámky vedle
     * původní ([conflictCopyPath]), aby se nic neztratilo. Vrátí její cestu, nebo `null`.
     */
    suspend fun saveConflictCopy(text: String, stamp: String): String? {
        val copy = conflictCopyPath(path, stamp)
        return try {
            files.createNote(copy)
            if (files.saveNote(copy, text, true).saved) copy else null
        } catch (error: SamarException) {
            null
        }
    }
}
