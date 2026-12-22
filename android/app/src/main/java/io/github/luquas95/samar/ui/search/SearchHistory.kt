package io.github.luquas95.samar.ui.search

import android.content.Context
import android.content.SharedPreferences
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

/**
 * Naposledy otevřené poznámky (rychlé otevření) a poslední dotazy (hledání), zvlášť pro každý
 * vault. Seznamy jsou seřazené od nejnovějšího.
 */
interface HistoryStore {
    fun recentNotes(root: String): List<String>

    fun saveRecentNotes(root: String, paths: List<String>)

    fun recentQueries(root: String): List<String>

    fun saveRecentQueries(root: String, queries: List<String>)
}

/** Úpravy seznamu historie (čistá logika). */
object RecentList {
    const val MAX_NOTES = 30
    const val MAX_QUERIES = 15

    /** Přesune [item] na začátek (bez duplicit) a zkrátí seznam na [max] položek. */
    fun push(list: List<String>, item: String, max: Int): List<String> {
        if (item.isBlank()) return list.take(max)
        return (listOf(item) + list.filter { it != item }).take(max)
    }

    /**
     * Vrácení vymazané historie (akce „Vrátit“ v hlášce): [previous] = seznam před vymazáním,
     * [current] = co přibylo mezitím (zůstane navrchu). Bez duplicit, nejvýš [max] položek.
     */
    fun restore(current: List<String>, previous: List<String>, max: Int): List<String> =
        (current + previous.filter { it !in current }).take(max)

    /** Dotaz se porovnává bez okrajových mezer a bez ohledu na velikost písmen. */
    fun pushQuery(list: List<String>, query: String, max: Int = MAX_QUERIES): List<String> {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return list.take(max)
        return (listOf(trimmed) + list.filter { !it.equals(trimmed, ignoreCase = true) }).take(max)
    }
}

/** Historie v SharedPreferences `recent` (klíče `notes|<kořen>` a `queries|<kořen>`, JSON pole). */
class PrefsHistoryStore(context: Context) : HistoryStore {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun recentNotes(root: String): List<String> = read(notesKey(root))

    override fun saveRecentNotes(root: String, paths: List<String>) = write(notesKey(root), paths)

    override fun recentQueries(root: String): List<String> = read(queriesKey(root))

    override fun saveRecentQueries(root: String, queries: List<String>) = write(queriesKey(root), queries)

    private fun read(key: String): List<String> {
        val stored = prefs.getString(key, null) ?: return emptyList()
        return try {
            Json.decodeFromString(serializer, stored)
        } catch (ignored: SerializationException) {
            emptyList()
        } catch (ignored: IllegalArgumentException) {
            emptyList()
        }
    }

    private fun write(key: String, values: List<String>) {
        val editor = prefs.edit()
        if (values.isEmpty()) {
            editor.remove(key)
        } else {
            editor.putString(key, Json.encodeToString(serializer, values))
        }
        editor.apply()
    }

    companion object {
        /** Jméno souboru SharedPreferences (interní plán Androidu, balík C). */
        const val PREFS = "recent"

        private val serializer = ListSerializer(String.serializer())

        private fun notesKey(root: String) = "notes|$root"

        private fun queriesKey(root: String) = "queries|$root"
    }
}

/**
 * Zapíše poznámku [path] vaultu [root] mezi naposledy otevřené. Mohou ho volat i jiné balíky
 * (editor při otevření poznámky), aby rychlé otevření ukazovalo skutečně poslední poznámky.
 */
fun recordRecentNote(context: Context, root: String, path: String) {
    val store = PrefsHistoryStore(context)
    store.saveRecentNotes(root, RecentList.push(store.recentNotes(root), path, RecentList.MAX_NOTES))
}
