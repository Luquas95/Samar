package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds

/** Texty modulů pro Android (MOD-1, MOD-4); klíč je id modulu z jádra. */
internal object ModuleTexts {
    private val DESCRIPTIONS: Map<String, Int> =
        mapOf(
            ModuleIds.WORD_COUNT to R.string.settings_module_desc_word_count,
            ModuleIds.TASKS to R.string.settings_module_desc_tasks,
            ModuleIds.TASK_VIEWS to R.string.settings_module_desc_task_views,
            ModuleIds.TOC to R.string.settings_module_desc_toc,
            ModuleIds.MATH to R.string.settings_module_desc_math,
            ModuleIds.MERMAID to R.string.settings_module_desc_mermaid,
            ModuleIds.OUTLINE to R.string.settings_module_desc_outline,
            ModuleIds.PROPERTIES to R.string.settings_module_desc_properties,
            ModuleIds.TAGS to R.string.settings_module_desc_tags,
            ModuleIds.TABLES to R.string.settings_module_desc_tables,
            ModuleIds.HIGHLIGHTR to R.string.settings_module_desc_highlightr,
            ModuleIds.EDIT_TOOLBAR to R.string.settings_module_desc_edit_toolbar,
            ModuleIds.TEMPLATES to R.string.settings_module_desc_templates,
            ModuleIds.DAILY_NOTES to R.string.settings_module_desc_daily_notes,
            ModuleIds.CALENDAR to R.string.settings_module_desc_calendar,
            ModuleIds.HISTORY to R.string.settings_module_desc_history,
            ModuleIds.SYNC to R.string.settings_module_desc_sync,
            ModuleIds.CALDAV to R.string.settings_module_desc_caldav,
            ModuleIds.EXPORT to R.string.settings_module_desc_export,
        )

    private val NAMES: Map<String, Int> = mapOf(ModuleIds.EDIT_TOOLBAR to R.string.settings_module_name_edit_toolbar)

    /** Popis modulu pro Android, `null` = modul jen na desktopu (pak text jádra přes [clean]). */
    fun description(id: String): Int? = DESCRIPTIONS[id]

    fun name(id: String): Int? = NAMES[id]

    /** Text jádra bez značek Markdownu (zpětné apostrofy) a zdvojených mezer. */
    fun clean(text: String): String =
        text.replace("`", "").replace(Regex(" {2,}"), " ").replace(" .", ".").replace(" ,", ",").trim()
}
