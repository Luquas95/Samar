package io.github.luquas95.samar.ui.tasks

/** Čitelná podoba textu úkolu v přehledu (čistá logika, testovaná v `TaskTextTest`). */
object TaskText {
    private val WIKILINK = Regex("""!?\[\[([^\[\]|]*)(?:\|([^\[\]]*))?]]""")
    private val MARKDOWN_LINK = Regex("""!?\[([^\[\]]*)]\(([^()\s]*)\)""")
    private val SPACES = Regex("""\s{2,}""")

    /** Symboly výchozích stavů, které zaškrtávátko vyjádří samo (`[ ]`, `[x]`). */
    private val PLAIN_SYMBOLS = setOf(" ", "x", "X")

    /**
     * Odkazy bez závorek: `[[cíl|alias]]` → alias, `[[cíl]]` → cíl, `[[cíl#nadpis]]` →
     * `cíl › nadpis`, `[[cíl#^blok]]` → cíl, `[text](adresa)` → text (prázdný text → adresa).
     */
    fun readable(text: String): String {
        if ('[' !in text) return text
        val withoutWikilinks =
            WIKILINK.replace(text) { match ->
                val alias = match.groupValues[2].trim()
                if (alias.isNotEmpty()) alias else linkTarget(match.groupValues[1])
            }
        return MARKDOWN_LINK
            .replace(withoutWikilinks) { match ->
                match.groupValues[1].trim().ifEmpty { match.groupValues[2] }
            }.replace(SPACES, " ")
            .trim()
    }

    private fun linkTarget(target: String): String {
        val note = target.substringBefore('#').trim()
        val anchor = target.substringAfter('#', missingDelimiterValue = "").trim()
        return when {
            anchor.isEmpty() || anchor.startsWith('^') -> note.ifEmpty { anchor.removePrefix("^") }
            note.isEmpty() -> anchor
            else -> "$note › $anchor"
        }
    }

    /** Stav úkolu je vlastní (`[/]`, `[-]`, `[?]`…) a zaškrtávátko ho samo nerozliší. */
    fun isCustomStatus(symbol: String): Boolean = symbol.isNotEmpty() && symbol !in PLAIN_SYMBOLS
}
