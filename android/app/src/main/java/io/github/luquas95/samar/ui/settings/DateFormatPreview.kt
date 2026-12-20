package io.github.luquas95.samar.ui.settings

import java.time.LocalDate
import java.time.temporal.IsoFields

/**
 * Náhled názvu periodické poznámky pro formát data ve stylu moment.js (NAS-3: pod polem
 * „→ 2026-12-19“ místo vysvětlování syntaxe). Umí jen čísla (rok, měsíc, den, ISO týden);
 * názvy měsíců a dnů závisí na jazyku jádra, u nich náhled není (`null`). Týden je ISO
 * (pondělí, týden se 4. lednem), stejně jako česká lokalizace moment.js.
 */
object DateFormatPreview {
    private val TOKENS = listOf("YYYY", "GGGG", "gggg", "YY", "GG", "gg", "MM", "M", "DD", "D", "WW", "W", "ww", "w")

    /** Písmena, která moment.js bere jako (pro náhled nepodporované) tokeny. */
    private const val TOKEN_LETTERS = "YMDdGgWwQHhkmsSAaXxEeZzNo"

    fun format(pattern: String, date: LocalDate): String? {
        if (pattern.isBlank()) return null
        val out = StringBuilder()
        var i = 0
        while (i < pattern.length) {
            val c = pattern[i]
            if (c == '[') {
                val end = pattern.indexOf(']', i + 1)
                if (end < 0) return null
                out.append(pattern, i + 1, end)
                i = end + 1
                continue
            }
            val token = TOKENS.firstOrNull { pattern.startsWith(it, i) }
            if (token != null) {
                // „MMM“, „DDD“, „Do“ a podobné delší tokeny náhled neumí.
                val next = pattern.getOrNull(i + token.length)
                if (next != null && (next == token.last() || (token in setOf("D", "DD") && next == 'o'))) return null
                out.append(value(token, date))
                i += token.length
                continue
            }
            if (c in TOKEN_LETTERS) return null
            out.append(c)
            i++
        }
        return out.toString()
    }

    private fun value(token: String, date: LocalDate): String {
        val weekYear = date.get(IsoFields.WEEK_BASED_YEAR)
        val week = date.get(IsoFields.WEEK_OF_WEEK_BASED_YEAR)
        return when (token) {
            "YYYY" -> date.year.toString().padStart(4, '0')
            "YY" -> (date.year % 100).toString().padStart(2, '0')
            "GGGG", "gggg" -> weekYear.toString().padStart(4, '0')
            "GG", "gg" -> (weekYear % 100).toString().padStart(2, '0')
            "MM" -> date.monthValue.toString().padStart(2, '0')
            "M" -> date.monthValue.toString()
            "DD" -> date.dayOfMonth.toString().padStart(2, '0')
            "D" -> date.dayOfMonth.toString()
            "WW", "ww" -> week.toString().padStart(2, '0')
            else -> week.toString()
        }
    }

    /** Den, ke kterému se náhled počítá: dnes, pondělí týdne, nebo první den měsíce (podle klíče volby). */
    fun sampleDate(key: String, today: LocalDate): LocalDate =
        when {
            key.startsWith("weekly-notes") -> today.with(java.time.DayOfWeek.MONDAY)
            key.startsWith("monthly-notes") -> today.withDayOfMonth(1)
            else -> today
        }

    /** Je volba [key] formát data periodické poznámky? */
    fun isDateFormat(key: String): Boolean = key.endsWith("-notes.format")
}
