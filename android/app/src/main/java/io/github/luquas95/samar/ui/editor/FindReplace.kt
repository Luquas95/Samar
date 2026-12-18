package io.github.luquas95.samar.ui.editor

// Hledání a nahrazování v otevřené poznámce. Čisté funkce nad textem (pozice UTF-16).

/** Volby hledání: rozlišovat velikost písmen, jen celá slova. */
data class FindOptions(val caseSensitive: Boolean = false, val wholeWord: Boolean = false)

private fun isWordChar(c: Char): Boolean = c.isLetterOrDigit() || c == '_'

/** Všechny výskyty [query] v [text] (nepřekrývající se), nejvýš [limit]. */
fun findMatches(text: String, query: String, options: FindOptions = FindOptions(), limit: Int = 10_000): List<MatchRun> {
    if (query.isEmpty()) return emptyList()
    val result = ArrayList<MatchRun>()
    var from = 0
    while (from <= text.length - query.length && result.size < limit) {
        val index = text.indexOf(query, from, ignoreCase = !options.caseSensitive)
        if (index < 0) break
        val end = index + query.length
        val whole =
            !options.wholeWord ||
                ((index == 0 || !isWordChar(text[index - 1])) && (end == text.length || !isWordChar(text[end])))
        if (whole) {
            result += MatchRun(index, end)
            from = end
        } else {
            from = index + 1
        }
    }
    return result
}

/** Index prvního výskytu, který začíná na [cursor] nebo za ním (dokola od začátku); -1 = žádný. */
fun nextMatchIndex(matches: List<MatchRun>, cursor: Int): Int {
    if (matches.isEmpty()) return -1
    val index = matches.indexOfFirst { it.start >= cursor }
    return if (index < 0) 0 else index
}

/** Index posledního výskytu, který začíná před [cursor] (dokola od konce); -1 = žádný. */
fun previousMatchIndex(matches: List<MatchRun>, cursor: Int): Int {
    if (matches.isEmpty()) return -1
    val index = matches.indexOfLast { it.start < cursor }
    return if (index < 0) matches.lastIndex else index
}

/** Nahradí výskyt [match] textem [replacement]; vybere nahrazený text. */
fun replaceMatch(match: MatchRun, replacement: String): TextChange =
    TextChange(match.start, match.end, replacement, match.start + replacement.length)

/** Nahradí všechny [matches] jedinou úpravou (jeden krok zpět); `null`, když není co nahradit. */
fun replaceAllMatches(text: String, matches: List<MatchRun>, replacement: String): TextChange? {
    if (matches.isEmpty()) return null
    val first = matches.first().start
    val last = matches.last().end
    val out = StringBuilder()
    var position = first
    for (match in matches) {
        out.append(text, position, match.start).append(replacement)
        position = match.end
    }
    val replaced = out.toString()
    return TextChange(first, last, replaced, first + replaced.length)
}
