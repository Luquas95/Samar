package io.github.luquas95.samar.ui.navigation

/**
 * Klíče výsledků mezi obrazovkami (`NavBackStackEntry.savedStateHandle`). Sdílený soubor:
 * obrazovka, která výsledek vrací, ho zapíše do `navController.previousBackStackEntry`
 * (to je cíl, ze kterého se na ni přešlo), a ten si ho přečte ze svého `entry.savedStateHandle`.
 */
object NavResults {
    /** Vyplněná šablona pro editor (`String`); zapisuje Vložit šablonu (ui/tasks). */
    const val TEMPLATE_TEXT = "template_text"

    /** Pozice kurzoru ve vyplněné šabloně (`Int`, UTF-16); chybí = kurzor za vložený text. */
    const val TEMPLATE_CURSOR = "template_cursor"

    /**
     * Obrazovka Odkazy (ui/search) změnila vlastnosti poznámky; hodnota = cesta (`String`).
     * Editor po návratu poznámku načte znovu, aby změnu nepřepsal starším textem.
     */
    const val NOTE_CHANGED = "note_changed"

    /**
     * Historie verzí (ui/maintenance): text verze, kterou má editor obnovit (`String`). Editor ho
     * použije jako jednu úpravu (jde vrátit tlačítkem Zpět), stejně jako desktop.
     */
    const val RESTORE_VERSION = "restore_version"

    /**
     * Paleta příkazů (ui/palette): příkaz poznámky, který má editor provést (`String`, hodnota
     * z `PaletteCommand.wire` u příkazů, které provádí editor).
     */
    const val PALETTE_ACTION = "palette_action"
}
