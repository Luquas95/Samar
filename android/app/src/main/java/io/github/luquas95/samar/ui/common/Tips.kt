// Vygenerováno z crates/samar-core/src/tips.rs, ručně neupravovat.
// Přegenerování: SAMAR_UPDATE_TIPS=1 cargo test -p samar-core tips
package io.github.luquas95.samar.ui.common

/**
 * Texty bublin společné s počítačem (ADR 0056): popis ovládacího prvku bez zkratky.
 * Stejný text dostane čtečka obrazovky (`contentDescription`).
 */
object Tips {
    const val PANEL_HIDE = "Skrýt panel"
    const val PANEL_SHOW = "Ukázat panel"
    const val SECTION_HOME = "Domů"
    const val SECTION_SEARCH = "Hledat"
    const val SECTION_TASKS = "Úkoly"
    const val SECTION_CALENDAR = "Kalendář"
    const val SECTION_GRAPH = "Graf"
    const val SECTION_MODULES = "Moduly"
    const val SETTINGS = "Nastavení"
    const val NEW_NOTE = "Nová poznámka"
    const val NEW_FOLDER = "Nová složka"
    const val HOME_EDIT_DONE = "Ukončit úpravy plochy"
    const val HOME_RESET = "Vrátit výchozí rozložení plochy"
    const val HOME_WIDGET_REMOVE = "Odebrat widget z plochy"
    const val HOME_WIDGET_RESIZE = "Změnit velikost (táhněte za roh)"
    const val FORMAT_BOLD = "Tučně"
    const val FORMAT_ITALIC = "Kurzívou"
    const val FORMAT_STRIKE = "Přeškrtnout"
    const val FORMAT_HIGHLIGHT = "Zvýraznit"
    const val FORMAT_CODE = "Kód"
    const val FORMAT_LINK = "Odkaz"
    const val MONTH_PREVIOUS = "Předchozí měsíc"
    const val MONTH_NEXT = "Další měsíc"

    /** Identifikátor prvku → popis (stejné identifikátory jako na počítači). */
    val ALL: Map<String, String> =
        linkedMapOf(
            "panel-hide" to PANEL_HIDE,
            "panel-show" to PANEL_SHOW,
            "section-home" to SECTION_HOME,
            "section-search" to SECTION_SEARCH,
            "section-tasks" to SECTION_TASKS,
            "section-calendar" to SECTION_CALENDAR,
            "section-graph" to SECTION_GRAPH,
            "section-modules" to SECTION_MODULES,
            "settings" to SETTINGS,
            "new-note" to NEW_NOTE,
            "new-folder" to NEW_FOLDER,
            "home-edit-done" to HOME_EDIT_DONE,
            "home-reset" to HOME_RESET,
            "home-widget-remove" to HOME_WIDGET_REMOVE,
            "home-widget-resize" to HOME_WIDGET_RESIZE,
            "format-bold" to FORMAT_BOLD,
            "format-italic" to FORMAT_ITALIC,
            "format-strike" to FORMAT_STRIKE,
            "format-highlight" to FORMAT_HIGHLIGHT,
            "format-code" to FORMAT_CODE,
            "format-link" to FORMAT_LINK,
            "month-previous" to MONTH_PREVIOUS,
            "month-next" to MONTH_NEXT,
        )
}
