package io.github.luquas95.samar.ui.navigation

import androidx.annotation.Keep
import kotlinx.serialization.Serializable

/**
 * Cíle navigace (type-safe navigation-compose). Sdílený soubor: cíle přidává a mění jen
 * správce sdílených souborů, aby na sebe balíky mohly navigovat (interní plán Androidu).
 * Cesty v parametrech jsou relativní k vaultu, oddělovač `/`.
 */
sealed interface Route {
    // Balík A (ui/vault)

    /** Výběr nebo založení vaultu, žádost o oprávnění „Přístup ke všem souborům“. */
    @Serializable data object VaultPicker : Route

    /** Strom souborů vaultu (domovská obrazovka s otevřeným vaultem). */
    @Serializable data object Files : Route

    // Balík B (ui/editor)

    /**
     * Editor poznámky; [line] = řádek, na který skočit (z hledání, zpětných odkazů, úkolů).
     * [cursor] = přesná pozice kurzoru v textu (UTF-16), např. značka `{{cursor}}` šablony právě
     * založené poznámky; má přednost před [line], a když v otevřeném textu nesedí, použije se
     * [line], jinak konec textu.
     */
    @Serializable data class Editor(
        val path: String,
        val line: Int? = null,
        /** Poznámka se právě založila k psaní: pole editoru dostane klávesnici, i když má text ze šablony. */
        val write: Boolean = false,
        val cursor: Int? = null,
    ) : Route

    // Balík C (ui/search)

    @Serializable data object QuickSwitch : Route

    /**
     * Hledání se záložkami Text a Tagy (nález HLE-2, issue #289). [query] = rovnou hledat (např.
     * „Zobrazit všechny“ z widgetu Hledání na ploše), [tab] = otevřená záložka, [tag] = tag, jehož
     * poznámky se mají na záložce Tagy rovnou ukázat (klepnutí na tag v editoru).
     */
    @Serializable data class Search(
        val query: String? = null,
        val tab: SearchTab = SearchTab.TEXT,
        val tag: String? = null,
    ) : Route

    /** Zpětné a odchozí odkazy poznámky. */
    @Serializable data class Links(val path: String) : Route

    // Balík D (ui/tasks)

    @Serializable data object Tasks : Route

    /** Kalendář a periodické poznámky. */
    @Serializable data object Calendar : Route

    /** Vložení šablony do poznámky [path]. */
    @Serializable data class InsertTemplate(val path: String) : Route

    // Balík E (ui/settings, sync)

    @Serializable data object Settings : Route

    /** Podstránka Nastavení ([page] = `SettingsPage.wire`: `editor`, `files`, `templates`…). */
    @Serializable data class SettingsPage(val page: String) : Route

    @Serializable data object Sync : Route

    /** Moduly (zapnutí a vypnutí, ADR 0009). */
    @Serializable data object Modules : Route

    // Údržba (ui/maintenance): koš a historie verzí

    /** Koš vaultu (`.samar/trash`) a historie smazaných poznámek: obnova, trvalé smazání. */
    @Serializable data object Trash : Route

    /** Historie verzí poznámky [path]: seznam, náhled, rozdíl proti aktuální, obnova. */
    @Serializable data class History(val path: String) : Route

    // Paleta příkazů (ui/palette)

    /** Paleta příkazů; [path] = poznámka otevřená v editoru (příkazy poznámky), jinak jen obecné. */
    @Serializable data class Palette(val path: String? = null) : Route
}

/** Záložka obrazovky Hledání ([Route.Search]); [Keep], aby serializátor přežil minifikaci. */
@Keep
@Serializable
enum class SearchTab {
    /** Fulltext s historií dotazů. */
    TEXT,

    /** Strom tagů a poznámky vybraného tagu (modul Tagy). */
    TAGS,
}
