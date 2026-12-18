package io.github.luquas95.samar.ui.tasks

import io.github.luquas95.samar.core.CoreDates
import java.time.LocalDate

/**
 * Přednastavené pohledy obrazovky Úkoly. Každý je dotaz `tasks` (syntaxe pluginu Tasks,
 * `crates/samar-query`), který vyhodnotí jádro; [CUSTOM] je dotaz, který napíše uživatel.
 * [wire] je hodnota pro uložení volby.
 */
enum class TaskPreset(val wire: String) {
    /** Nehotové s termínem nebo plánem dnes či dříve (po termínu). */
    TODAY("today"),

    /** Nehotové s termínem nebo plánem po dnešku. */
    UPCOMING("upcoming"),

    /** Nehotové bez jakéhokoli data. */
    NO_DATE("no-date"),

    /** Všechny nehotové. */
    ALL_OPEN("all-open"),

    /** Vlastní dotaz. */
    CUSTOM("custom"),
    ;

    companion object {
        fun fromWire(value: String?): TaskPreset = entries.firstOrNull { it.wire == value } ?: TODAY
    }
}

/** Seskupení výsledku; [instruction] je argument pokynu `group by`, `null` = bez skupin. */
enum class TaskGrouping(val wire: String, val instruction: String?) {
    NONE("none", null),
    FILENAME("filename", "filename"),
    FOLDER("folder", "folder"),
    DUE("due", "due"),
    PRIORITY("priority", "priority"),
    STATUS("status", "status.type"),
    ;

    companion object {
        fun fromWire(value: String?): TaskGrouping = entries.firstOrNull { it.wire == value } ?: FILENAME
    }
}

/** Sestavování dotazů `tasks` pro obrazovku Úkoly a kalendář (čistá logika, testy v JUnit). */
object TaskQueries {
    /** Tělo dotazu přednastaveného pohledu (bez seskupení a hledání). */
    fun presetBody(preset: TaskPreset): String =
        when (preset) {
            TaskPreset.TODAY ->
                "not done\n(due on or before today) OR (scheduled on or before today)\nsort by due"
            TaskPreset.UPCOMING ->
                "not done\n(due after today) OR (scheduled after today)\nsort by happens"
            TaskPreset.NO_DATE -> "not done\nno due date\nno scheduled date\nno start date"
            TaskPreset.ALL_OPEN -> "not done\nsort by due"
            TaskPreset.CUSTOM -> ""
        }

    /**
     * Celý dotaz: tělo pohledu (u [TaskPreset.CUSTOM] vlastní dotaz), filtr podle textu
     * [search] a seskupení [grouping]. Vlastní dotaz s vlastním `group by` se seskupením
     * nepřepisuje.
     */
    fun build(preset: TaskPreset, grouping: TaskGrouping, search: String, customQuery: String): String {
        val lines = mutableListOf<String>()
        val body = if (preset == TaskPreset.CUSTOM) customQuery else presetBody(preset)
        lines += body.lines().map { it.trimEnd() }.filter { it.isNotBlank() }
        searchFilter(search)?.let { lines += it }
        val hasOwnGrouping = lines.any { it.trimStart().lowercase().startsWith("group by ") }
        if (!hasOwnGrouping) {
            grouping.instruction?.let { lines += "group by $it" }
        }
        return lines.joinToString("\n")
    }

    /**
     * Filtr z hledaného textu: `#tag` hledá v tagech, jinak v popisu úkolu. Text je vždy
     * jeden řádek (nový řádek by v dotazu znamenal další pokyn), `null` = prázdné hledání.
     */
    fun searchFilter(search: String): String? {
        val text = search.replace('\n', ' ').replace('\r', ' ').trim()
        if (text.isEmpty()) return null
        // Závorky a operátory by změnily význam filtru (AND/OR/NOT), proto se vynechají.
        val safe =
            text
                .replace("(", " ")
                .replace(")", " ")
                .split(' ')
                .filter { it.isNotEmpty() && it != "AND" && it != "OR" && it != "NOT" }
                .joinToString(" ")
        if (safe.isEmpty()) return null
        return if (safe.startsWith("#")) {
            val tag = safe.trimStart('#')
            if (tag.isEmpty()) null else "tag includes $tag"
        } else {
            "description includes $safe"
        }
    }

    /** Všechny úkoly s datem (začátek, plán, termín) v rozsahu dní, pro značky v kalendáři. */
    fun range(from: LocalDate, to: LocalDate): String =
        "happens on ${CoreDates.date(from)} ${CoreDates.date(to)}"
}
