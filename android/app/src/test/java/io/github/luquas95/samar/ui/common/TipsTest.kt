package io.github.luquas95.samar.ui.common

import io.github.luquas95.samar.ui.editor.EditorTool
import io.github.luquas95.samar.ui.editor.tip
import io.github.luquas95.samar.ui.vault.PanelSection
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Bubliny na Androidu (ADR 0056, issue #298): texty prvků, které mají protějšek na počítači,
 * jsou ze společné tabulky ([Tips], vygenerovaná z `samar_core::tips`), a každé tlačítko jen
 * s ikonou jde přes společného pomocníka s bublinou.
 */
class TipsTest {
    private val app: File =
        generateSequence(File(System.getProperty("user.dir")).absoluteFile) { it.parentFile }
            .map { dir -> if (File(dir, "src/main/res").isDirectory) dir else File(dir, "app") }
            .first { File(it, "src/main/res/values").isDirectory }

    private fun kotlinFiles(): List<File> =
        File(app, "src/main/java").walkTopDown().filter { it.isFile && it.extension == "kt" }.toList()

    /** Texty ze souborů XML ve `values`: jméno → text. */
    private val strings: Map<String, String> by lazy {
        File(app, "src/main/res/values").listFiles { f -> f.name.endsWith(".xml") }.orEmpty()
            .flatMap { STRING.findAll(it.readText()).map { m -> m.groupValues[1] to m.groupValues[2] } }
            .toMap()
    }

    @Test
    fun `tabulka ma stejne identifikatory jako pocitac`() {
        // Identifikátory a pořadí jsou z crates/samar-core/src/tips.rs (hlídá test v Rustu).
        val ids = Tips.ALL.keys
        assertTrue(ids.all { it.matches(Regex("[a-z0-9-]+")) })
        assertEquals(ids.size, ids.toSet().size)
        assertTrue("Domů" in Tips.ALL.values)
    }

    @Test
    fun `sekce panelu maji texty z tabulky`() {
        val pc = mapOf(
            PanelSection.HOME to "section-home",
            PanelSection.SEARCH to "section-search",
            PanelSection.TASKS to "section-tasks",
            PanelSection.CALENDAR to "section-calendar",
            PanelSection.MODULES to "section-modules",
        )
        assertEquals(PanelSection.entries.toSet(), pc.keys)
        pc.forEach { (section, id) -> assertEquals(section.name, Tips.ALL[id], section.tip) }
    }

    @Test
    fun `znacky v liste editoru maji texty z tabulky`() {
        val pc = mapOf(
            EditorTool.BOLD to "format-bold",
            EditorTool.ITALIC to "format-italic",
            EditorTool.STRIKE to "format-strike",
            EditorTool.HIGHLIGHT to "format-highlight",
            EditorTool.CODE to "format-code",
            EditorTool.WIKILINK to "format-link",
        )
        pc.forEach { (tool, id) -> assertEquals(tool.name, Tips.ALL[id], tool.tip()) }
        EditorTool.entries.filter { it !in pc }.forEach { assertEquals(it.name, null, it.tip()) }
    }

    @Test
    fun `text z tabulky se nebere z retezcu Androidu`() {
        // Bublina s textem, který je v tabulce, ho má brát z [Tips]: kopie v strings.xml by se
        // časem rozešla s počítačem.
        val shared = Tips.ALL.values.toSet()
        val wrong =
            kotlinFiles().flatMap { file ->
                LABEL.findAll(file.readText())
                    .map { it.groupValues[1] }
                    .filter { strings[it] in shared }
                    .map { "${file.name}: R.string.$it" }
                    .toList()
            }
        assertEquals(emptyList<String>(), wrong)
    }

    @Test
    fun `tlacitka jen s ikonou maji bublinu`() {
        // IconButton jen uvnitř pomocníka HintIconButton (bublina a popis pro čtečku).
        val raw =
            kotlinFiles().filter { it.name != "Hint.kt" }.flatMap { file ->
                RAW_ICON_BUTTON.findAll(file.readText()).map { "${file.name}: ${it.value.trim()}" }.toList()
            }
        assertEquals(emptyList<String>(), raw)
    }

    private companion object {
        val STRING = Regex("""<string name="([^"]+)"[^>]*>(.*?)</string>""", RegexOption.DOT_MATCHES_ALL)

        /** Popis bubliny z řetězce: `label = stringResource(R.string.x)`. */
        val LABEL = Regex("""label = stringResource\(R\.string\.([a-z0-9_]+)\)""")

        /** Přímé `IconButton(` (ne `HintIconButton(`). */
        val RAW_ICON_BUTTON = Regex("""(?<![A-Za-z])(IconButton|IconToggleButton|FilledIconButton|OutlinedIconButton)\(""")
    }
}
