package io.github.luquas95.samar.resources

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Kontrola textů bez zařízení: každý použitý `R.string`/`R.plurals` existuje a volání předává
 * tolik argumentů, kolik má text zástupných znaků (`%1$s`, `%d`). Aplikace je jen česky
 * (texty ve `values/`), `values-cs/` jen opravuje české texty knihoven.
 */
class StringResourcesTest {
    private val app: File =
        generateSequence(File(System.getProperty("user.dir")).absoluteFile) { it.parentFile }
            .map { dir -> if (File(dir, "src/main/res").isDirectory) dir else File(dir, "app") }
            .first { File(it, "src/main/res/values").isDirectory }

    private val values = File(app, "src/main/res/values")
    private val sources = File(app, "src/main/java")

    private data class Res(val kind: String, val name: String)

    /** Text → nejvyšší počet argumentů (u `plurals` přes všechny tvary). */
    private val formats: Map<Res, Int> by lazy {
        val map = mutableMapOf<Res, Int>()
        values.listFiles { f -> f.name.endsWith(".xml") }.orEmpty().forEach { file ->
            val xml = file.readText()
            STRING.findAll(xml).forEach { map[Res("string", it.groupValues[1])] = argCount(it.groupValues[2]) }
            PLURALS.findAll(xml).forEach { m ->
                map[Res("plurals", m.groupValues[1])] = ITEM.findAll(m.groupValues[2]).maxOfOrNull { argCount(it.groupValues[1]) } ?: 0
            }
        }
        map
    }

    @Test
    fun everyReferencedStringExists() {
        val missing =
            kotlinFiles().flatMap { file ->
                REFERENCE.findAll(file.readText()).map { Res(it.groupValues[1], it.groupValues[2]) }.filter { it !in formats }
                    .map { "${file.name}: R.${it.kind}.${it.name}" }
            }
        assertEquals(emptyList<String>(), missing)
    }

    @Test
    fun formatArgumentsMatchTheText() {
        val wrong = mutableListOf<String>()
        var checked = 0
        kotlinFiles().forEach { file ->
            val text = file.readText()
            CALL.findAll(text).forEach { match ->
                val res = Res(match.groupValues[2], match.groupValues[3])
                val expected = formats[res] ?: return@forEach
                val rest = text.substring(match.range.last + 1)
                var args = if (rest.trimStart().startsWith(",")) topLevelArgs(rest.trimStart().drop(1)) else 0
                // pluralStringResource(id, count, args…): první argument je počet, ne argument textu.
                if (res.kind == "plurals") args -= 1
                checked++
                if (args != expected) wrong += "${file.name}: ${match.groupValues[1]}(R.${res.kind}.${res.name}) má $args argumentů, text $expected"
            }
        }
        assertTrue("zkontrolováno jen $checked volání", checked > 300)
        assertEquals(emptyList<String>(), wrong)
    }

    @Test
    fun textsHaveConsistentPlaceholders() {
        val broken =
            values.listFiles { f -> f.name.endsWith(".xml") }.orEmpty().flatMap { file ->
                STRING.findAll(file.readText()).mapNotNull { m ->
                    val body = m.groupValues[2]
                    val positional = POSITIONAL.findAll(body).count()
                    val plain = PLAIN.findAll(body).count()
                    // Míchání „%1$s“ a „%s“ v jednom textu Android formátuje špatně.
                    if (positional > 0 && plain > 0) "${m.groupValues[1]}: $body" else null
                }.toList()
            }
        assertEquals(emptyList<String>(), broken)
    }

    @Test
    fun czechFolderOnlyOverridesLibraryTexts() {
        val cs = File(app, "src/main/res/values-cs")
        val names = cs.listFiles { f -> f.name.endsWith(".xml") }.orEmpty().flatMap { file ->
            Regex("""<string name="([^"]+)"([^>]*)>""").findAll(file.readText()).map { it.groupValues[1] to it.groupValues[2] }.toList()
        }
        // Text aplikace patří do values/ (aplikace je jen česky); values-cs/ jen opravuje texty
        // knihoven (tools:ignore="PrivateResource"), stejně jako values/ pro systém v jiném jazyce.
        val own = names.filterNot { (_, attrs) -> attrs.contains("PrivateResource") }
        assertEquals(emptyList<Pair<String, String>>(), own)
    }

    private fun kotlinFiles(): List<File> = sources.walkTopDown().filter { it.isFile && it.extension == "kt" }.toList()

    private fun argCount(body: String): Int {
        val indexes = POSITIONAL.findAll(body).map { it.groupValues[1].toInt() }.toList()
        return indexes.maxOrNull() ?: PLAIN.findAll(body).count()
    }

    /** Počet argumentů na nejvyšší úrovni do zavírací závorky volání. */
    private fun topLevelArgs(text: String): Int {
        var depth = 0
        var count = 0
        var current = StringBuilder()
        var inString = false
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (inString) {
                if (c == '\\') i++ else if (c == '"') inString = false
            } else {
                when (c) {
                    '"' -> inString = true
                    '(', '[', '{' -> depth++
                    ')', ']', '}' -> {
                        if (depth == 0) {
                            if (current.isNotBlank()) count++
                            return count
                        }
                        depth--
                    }
                    ',' -> if (depth == 0) {
                        if (current.isNotBlank()) count++
                        current = StringBuilder()
                        i++
                        continue
                    }
                }
            }
            current.append(c)
            i++
        }
        return count
    }

    private companion object {
        val STRING = Regex("""<string name="([^"]+)"[^>]*>(.*?)</string>""", RegexOption.DOT_MATCHES_ALL)
        val PLURALS = Regex("""<plurals name="([^"]+)"[^>]*>(.*?)</plurals>""", RegexOption.DOT_MATCHES_ALL)
        val ITEM = Regex("""<item[^>]*>(.*?)</item>""", RegexOption.DOT_MATCHES_ALL)
        val POSITIONAL = Regex("""%(\d+)\$[-#+ 0,(]*\d*(?:\.\d+)?[a-zA-Z]""")
        val PLAIN = Regex("""%(?!\d+\$)(?!%)[-#+ 0,(]*\d*(?:\.\d+)?[sdfxXc]""")
        val REFERENCE = Regex("""\bR\.(string|plurals)\.(\w+)""")
        val CALL = Regex("""\b(stringResource|getString|pluralStringResource|getQuantityString)\(\s*R\.(string|plurals)\.(\w+)""")
    }
}
