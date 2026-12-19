package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.Property
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.common.LastNote

// Čisté funkce pro příkazy editoru (paleta, historie verzí, přílohy, export, poslední poznámka),
// bez Compose a bez jádra, aby šly testovat.

/**
 * Příkaz poznámky, který editor provede po návratu z palety (`NavResults.PALETTE_ACTION`).
 * [wire] je hodnota, kterou paleta (ui/palette, `PaletteCommand.wire`) vrací.
 */
enum class EditorCommand(val wire: String) {
    OUTLINE("outline"),
    READING("toggle-reading"),
    HISTORY("history"),
    LINKS("links"),
    TEMPLATE("insert-template"),
    FIND("find"),
    PROPERTIES("properties"),
    INFO("note-info"),
    EXPORT_HTML("export-html"),
    EXPORT_PDF("export-pdf"),
    SHARE_TEXT("share-text"),
    ATTACHMENT("insert-attachment"),
    ;

    companion object {
        private val byWire = entries.associateBy { it.wire }

        /** Krátké tvary ze zadání dávky (stejné příkazy jako [wire]). */
        private val aliases =
            mapOf("reading" to READING, "template" to TEMPLATE, "info" to INFO, "attachment" to ATTACHMENT)

        /** Příkaz podle hodnoty z palety; neznámá hodnota = `null`. */
        fun of(wire: String?): EditorCommand? = wire?.let { byWire[it] ?: aliases[it] }
    }
}

/**
 * Obnova verze z historie jako jedna úprava: nahradí se jen úsek, ve kterém se texty liší (kurzor
 * a historie Zpět/Znovu zůstanou rozumné). `null` = verze je stejná jako text.
 */
fun restoreChange(old: String, new: String): TextChange? {
    val delta = diffTexts(old, new) ?: return null
    return TextChange(delta.start, delta.oldEnd, new.substring(delta.start, delta.newEnd), delta.start)
}

/**
 * Vložení embedu přílohy [embed] místo výběru [start]..[end]: vždy na samostatný řádek (uprostřed
 * řádku se před něj, případně za něj, vloží konec řádku). Kurzor skončí za embedem.
 */
fun embedInsertion(text: String, start: Int, end: Int, embed: String): TextChange {
    val s = start.coerceIn(0, text.length)
    val e = end.coerceIn(s, text.length)
    val before = if (s > 0 && text[s - 1] != '\n') "\n" else ""
    val after = if (e < text.length && text[e] != '\n') "\n" else ""
    val inserted = before + embed + after
    return TextChange(s, e, inserted, s + before.length + embed.length)
}

/** Výběr a horní řádek okna, na které se poznámka otevře. */
data class RestoredPosition(val selectionStart: Int, val selectionEnd: Int, val anchor: Int?)

/**
 * Pozice z [last] (naposledy otevřená poznámka vaultu), když jde o poznámku [path]; oříznutá na
 * délku textu [textLength] (soubor se mohl mezitím zkrátit). Jiná poznámka = `null`.
 */
fun lastNotePosition(last: LastNote?, path: String, textLength: Int): RestoredPosition? {
    if (last == null || last.path != path) return null
    val start = last.selectionStart.coerceIn(0, textLength)
    val end = last.selectionEnd.coerceIn(0, textLength)
    return RestoredPosition(minOf(start, end), maxOf(start, end), last.anchor?.coerceIn(0, textLength))
}

/** Jméno souboru exportu poznámky [path] s příponou [extension] (bez znaků, které systém nebere). */
fun exportFileName(path: String, extension: String): String {
    val base = noteTitle(path).replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001f]"), "_").trim().ifEmpty { "poznamka" }
    return "$base.$extension"
}

/** Hodnota vlastnosti `samar-mode` znamená režim čtení (jako `EditorMode::parse` v jádru). */
fun isReadingMode(property: Property): Boolean =
    (property.list.firstOrNull() ?: property.text).trim().equals("reading", ignoreCase = true)

/** Anglické texty systému u chybějícího souboru (starší jádro je posílá bez překladu). */
private val MISSING_FILE_TEXTS = listOf("No such file or directory", "os error 2", "ENOENT")

/**
 * Chyba jádra znamená, že soubor poznámky neexistuje (smazaný nebo přesunutý mimo aplikaci)?
 * Kód `not_found`, nebo `io` se syrovou hláškou systému o chybějícím souboru.
 */
fun isMissingFile(error: SamarException): Boolean =
    error.code == ErrorCode.NOT_FOUND ||
        (error.code == ErrorCode.IO && MISSING_FILE_TEXTS.any { error.message.orEmpty().contains(it, ignoreCase = true) })
