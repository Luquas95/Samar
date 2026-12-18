package io.github.luquas95.samar.ui.palette

import androidx.annotation.StringRes
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds
import java.text.Normalizer
import java.util.Locale

/** Skupina příkazů v paletě. */
enum class PaletteGroup(@StringRes val title: Int) {
    NOTE(R.string.palette_group_note),
    GO(R.string.palette_group_go),
    VAULT(R.string.palette_group_vault),
}

/** Kdo příkaz provede. */
enum class PaletteTarget {
    /** Paleta otevře obrazovku sama (navigace). */
    NAVIGATE,

    /** Paleta otevře / založí dnešní denní poznámku. */
    DAILY,

    /** Editor: paleta se zavře a předá [PaletteCommand.wire] přes `NavResults.PALETTE_ACTION`. */
    EDITOR,
}

/**
 * Příkaz palety. [wire] = stabilní jméno (u [PaletteTarget.EDITOR] ho dostane editor),
 * [module] = modul, bez kterého se příkaz nenabízí (`null` = jádro), [needsNote] = jen
 * s otevřenou poznámkou, [keywords] = další slova pro hledání (bez diakritiky).
 */
enum class PaletteCommand(
    val wire: String,
    @StringRes val label: Int,
    val group: PaletteGroup,
    val target: PaletteTarget,
    val module: String? = null,
    val needsNote: Boolean = false,
    val keywords: String = "",
) {
    // Poznámka (provádí editor nebo obrazovka nad poznámkou).
    OUTLINE("outline", R.string.palette_cmd_outline, PaletteGroup.NOTE, PaletteTarget.EDITOR, ModuleIds.OUTLINE, true, "nadpisy osnova toc"),
    READING("toggle-reading", R.string.palette_cmd_reading, PaletteGroup.NOTE, PaletteTarget.EDITOR, needsNote = true, keywords = "cteni nahled preview source"),
    FIND("find", R.string.palette_cmd_find, PaletteGroup.NOTE, PaletteTarget.EDITOR, needsNote = true, keywords = "najit nahradit replace"),
    TEMPLATE("insert-template", R.string.palette_cmd_template, PaletteGroup.NOTE, PaletteTarget.NAVIGATE, ModuleIds.TEMPLATES, true, "sablona"),
    ATTACHMENT("insert-attachment", R.string.palette_cmd_attachment, PaletteGroup.NOTE, PaletteTarget.EDITOR, needsNote = true, keywords = "obrazek soubor priloha image"),
    PROPERTIES("properties", R.string.palette_cmd_properties, PaletteGroup.NOTE, PaletteTarget.EDITOR, ModuleIds.PROPERTIES, true, "frontmatter yaml"),
    LINKS("links", R.string.palette_cmd_links, PaletteGroup.NOTE, PaletteTarget.NAVIGATE, needsNote = true, keywords = "backlinks zpetne odkazy zminky"),
    HISTORY("history", R.string.palette_cmd_history, PaletteGroup.NOTE, PaletteTarget.NAVIGATE, ModuleIds.HISTORY, true, "verze obnovit"),
    INFO("note-info", R.string.palette_cmd_info, PaletteGroup.NOTE, PaletteTarget.EDITOR, needsNote = true, keywords = "slova znaky pocet"),
    EXPORT_HTML("export-html", R.string.palette_cmd_export_html, PaletteGroup.NOTE, PaletteTarget.EDITOR, ModuleIds.EXPORT, true, "export"),
    EXPORT_PDF("export-pdf", R.string.palette_cmd_export_pdf, PaletteGroup.NOTE, PaletteTarget.EDITOR, ModuleIds.EXPORT, true, "export tisk"),
    SHARE_TEXT("share-text", R.string.palette_cmd_share_text, PaletteGroup.NOTE, PaletteTarget.EDITOR, needsNote = true, keywords = "poslat markdown"),

    // Přejít.
    QUICK_SWITCH("quick-switch", R.string.palette_cmd_quick_switch, PaletteGroup.GO, PaletteTarget.NAVIGATE, keywords = "otevrit poznamku"),
    SEARCH("search", R.string.palette_cmd_search, PaletteGroup.GO, PaletteTarget.NAVIGATE, keywords = "fulltext najit"),
    DAILY("daily-note", R.string.palette_cmd_daily, PaletteGroup.GO, PaletteTarget.DAILY, ModuleIds.DAILY_NOTES, keywords = "dnes denik"),
    CALENDAR("calendar", R.string.palette_cmd_calendar, PaletteGroup.GO, PaletteTarget.NAVIGATE, ModuleIds.CALENDAR, keywords = "datum"),
    TASKS("tasks", R.string.palette_cmd_tasks, PaletteGroup.GO, PaletteTarget.NAVIGATE, ModuleIds.TASK_VIEWS, keywords = "todo ukoly"),
    TAGS("tags", R.string.palette_cmd_tags, PaletteGroup.GO, PaletteTarget.NAVIGATE, ModuleIds.TAGS, keywords = "stitky"),

    // Vault.
    TRASH("trash", R.string.palette_cmd_trash, PaletteGroup.VAULT, PaletteTarget.NAVIGATE, keywords = "smazane obnovit kos"),
    SYNC("sync", R.string.palette_cmd_sync, PaletteGroup.VAULT, PaletteTarget.NAVIGATE, ModuleIds.SYNC, keywords = "git synchronizace"),
    MODULES("modules", R.string.palette_cmd_modules, PaletteGroup.VAULT, PaletteTarget.NAVIGATE, keywords = "zapnout vypnout"),
    SETTINGS("settings", R.string.palette_cmd_settings, PaletteGroup.VAULT, PaletteTarget.NAVIGATE, keywords = "volby predvolby"),
    ;

    companion object {
        /** Příkaz podle [wire]; neznámý = `null`. */
        fun fromWire(wire: String?): PaletteCommand? = entries.firstOrNull { it.wire == wire }
    }
}

/** Čisté funkce palety: dostupnost podle modulů a hledání bez ohledu na diakritiku. */
object PaletteCommands {
    /**
     * Příkazy, které se nabízí: vypnutý modul (`enabled`, `null` = vše zapnuté) příkaz skryje,
     * příkazy poznámky jen s otevřenou poznámkou ([hasNote]).
     */
    fun available(enabled: Set<String>?, hasNote: Boolean): List<PaletteCommand> =
        PaletteCommand.entries.filter { command ->
            (hasNote || !command.needsNote) && (command.module == null || ModuleIds.on(enabled, command.module))
        }

    /** Text bez diakritiky a malými písmeny („Úkoly“ → „ukoly“). */
    fun fold(text: String): String =
        Normalizer.normalize(text, Normalizer.Form.NFD)
            .replace(MARKS, "")
            .lowercase(Locale.ROOT)

    private val MARKS = Regex("\\p{Mn}+")

    /**
     * Příkazy odpovídající [query]: každé slovo dotazu musí být v popisku ([label]) nebo
     * klíčových slovech. Řadí napřed shody na začátku popisku, jinak zachová pořadí.
     */
    fun filter(commands: List<PaletteCommand>, query: String, label: (PaletteCommand) -> String): List<PaletteCommand> {
        val words = fold(query).split(' ').filter { it.isNotBlank() }
        if (words.isEmpty()) return commands
        val matches =
            commands.mapNotNull { command ->
                val title = fold(label(command))
                val haystack = "$title ${command.keywords} ${command.wire}"
                if (words.all { haystack.contains(it) }) command to title.startsWith(words.first()) else null
            }
        return matches.sortedByDescending { it.second }.map { it.first }
    }
}
