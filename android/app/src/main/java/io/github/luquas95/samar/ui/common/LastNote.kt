package io.github.luquas95.samar.ui.common

import android.content.Context
import android.content.SharedPreferences

/**
 * Naposledy otevřená poznámka vaultu a pozice v ní (výběr a horní řádek okna). Přežije ukončení
 * procesu (`force-stop`), na rozdíl od uloženého stavu obrazovky. Zapisuje editor (ui/editor),
 * čte strom (ui/vault): po studeném startu bez domovské poznámky otevře poslední poznámku na
 * poslední pozici.
 */
data class LastNote(
    val path: String,
    val selectionStart: Int = 0,
    val selectionEnd: Int = selectionStart,
    /** Začátek horního řádku okna (pozice v textu), `null` = neznámý. */
    val anchor: Int? = null,
)

/** Úložiště [LastNote] podle kořene vaultu (rozhraní kvůli testům bez Androidu). */
interface LastNoteStore {
    fun get(root: String): LastNote?

    fun put(root: String, note: LastNote)

    /** Zapomene poslední poznámku (smazaná, přejmenovaná mimo aplikaci). */
    fun clear(root: String)
}

/** [LastNoteStore] v SharedPreferences `last_note`. */
class PrefsLastNoteStore(context: Context) : LastNoteStore {
    private val prefs: SharedPreferences = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun get(root: String): LastNote? {
        val path = prefs.getString(key(root, "path"), null) ?: return null
        val start = prefs.getInt(key(root, "start"), 0)
        val end = prefs.getInt(key(root, "end"), start)
        val anchor = prefs.getInt(key(root, "anchor"), -1).takeIf { it >= 0 }
        return LastNote(path, start, end, anchor)
    }

    override fun put(root: String, note: LastNote) {
        prefs
            .edit()
            .putString(key(root, "path"), note.path)
            .putInt(key(root, "start"), note.selectionStart)
            .putInt(key(root, "end"), note.selectionEnd)
            .putInt(key(root, "anchor"), note.anchor ?: -1)
            .apply()
    }

    override fun clear(root: String) {
        prefs
            .edit()
            .remove(key(root, "path"))
            .remove(key(root, "start"))
            .remove(key(root, "end"))
            .remove(key(root, "anchor"))
            .apply()
    }

    private fun key(root: String, field: String) = "$root\u0000$field"

    private companion object {
        const val PREFS = "last_note"
    }
}
