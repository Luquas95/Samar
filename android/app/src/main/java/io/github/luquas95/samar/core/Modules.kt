package io.github.luquas95.samar.core

/**
 * Id vestavěných modulů (ADR 0009), které mají protějšek v aplikaci pro Android. Seznam modulů,
 * jejich názvy a závislosti jsou v jádru (`samar_core::module::BUILTIN`, funkce `modules`);
 * tady jsou jen id míst, kde se funkce na Androidu ukazuje. Vypnutý modul se nevykresluje
 * a nenabízí (hlídá [ModuleIds.on]).
 */
object ModuleIds {
    const val TASKS = "tasks"
    const val TASK_VIEWS = "task-views"
    const val TOC = "toc"
    const val MATH = "math"
    const val MERMAID = "mermaid"
    const val OUTLINE = "outline"
    const val PROPERTIES = "properties"
    const val TAGS = "tags"
    const val TABLES = "tables"
    const val HIGHLIGHTR = "highlightr"
    const val EDIT_TOOLBAR = "edit-toolbar"
    const val WORD_COUNT = "word-count"
    const val TEMPLATES = "templates"
    const val DAILY_NOTES = "daily-notes"
    const val CALENDAR = "calendar"
    const val HISTORY = "history"
    const val SYNC = "sync"
    const val CALDAV = "caldav"
    const val EXPORT = "export"
    const val LINK_PREVIEW = "link-preview"

    /** Moduly, jejichž funkce aplikace pro Android má (ostatní jsou jen na desktopu). */
    val ON_ANDROID: Set<String> =
        setOf(
            TASKS, TASK_VIEWS, TOC, MATH, MERMAID, OUTLINE, PROPERTIES, TAGS, TABLES, HIGHLIGHTR,
            EDIT_TOOLBAR, WORD_COUNT, TEMPLATES, DAILY_NOTES, CALENDAR, HISTORY, SYNC, CALDAV, EXPORT,
        )

    /**
     * Je modul [id] zapnutý? [enabled] = zapnuté moduly otevřeného vaultu ([VaultManager.modules]);
     * `null` (ještě nenačteno, chyba jádra) = výchozí stav, tedy zapnuto (všechny vestavěné moduly
     * jsou ve výchozím stavu zapnuté).
     */
    fun on(enabled: Set<String>?, id: String): Boolean = enabled?.contains(id) ?: true
}
