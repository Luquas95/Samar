package io.github.luquas95.samar.ui.tasks

import android.content.Context

/** Uložené volby obrazovky Úkoly (mezi spuštěními aplikace). */
interface TaskPrefs {
    var preset: TaskPreset
    var grouping: TaskGrouping

    /** Naposledy spuštěný vlastní dotaz. */
    var customQuery: String
}

/** Volby v SharedPreferences `tasks` (soukromé úložiště aplikace, ne config.toml vaultu). */
class SharedTaskPrefs(context: Context) : TaskPrefs {
    private val prefs = context.applicationContext.getSharedPreferences(NAME, Context.MODE_PRIVATE)

    override var preset: TaskPreset
        get() = TaskPreset.fromWire(prefs.getString(KEY_PRESET, null))
        set(value) = prefs.edit().putString(KEY_PRESET, value.wire).apply()

    override var grouping: TaskGrouping
        get() = TaskGrouping.fromWire(prefs.getString(KEY_GROUPING, null))
        set(value) = prefs.edit().putString(KEY_GROUPING, value.wire).apply()

    override var customQuery: String
        get() = prefs.getString(KEY_CUSTOM, null) ?: DEFAULT_CUSTOM_QUERY
        set(value) = prefs.edit().putString(KEY_CUSTOM, value).apply()

    private companion object {
        const val NAME = "tasks"
        const val KEY_PRESET = "preset"
        const val KEY_GROUPING = "grouping"
        const val KEY_CUSTOM = "custom_query"
    }
}

/** Výchozí vlastní dotaz (ukázka syntaxe pro uživatele). */
const val DEFAULT_CUSTOM_QUERY = "not done\ndue before in two weeks\nsort by priority"
