package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ModuleIds
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Model Nastavení: filtr Androidu, řádky, krok čísel, hledání a cíle navigace. */
class SettingsModelTest {
    private val device = DeviceValues(theme = "ufo", reduceMotion = false)
    private val schema = TestSchema.schema()

    @Test
    fun filterKeepsOnlySettingsAndroidUses() {
        val keys = AndroidSettings.settings(schema).map { it.key }
        // Písmo, režim editoru, hesla synchronizace a volby modulů jen pro počítač se neukazují.
        assertFalse("theme.font.size" in keys)
        assertFalse("editor.mode" in keys)
        assertFalse("sync.password" in keys)
        assertFalse("graph.labels" in keys)
        assertTrue(keys.containsAll(listOf("theme.preset", "appearance.reduce-motion", "editor.wrap", "tasks.done-date", "history.interval")))
    }

    @Test
    fun sectionsFollowCoreOrderWithoutKeysAndLists() {
        assertEquals(
            listOf("general" to "Obecné", "appearance" to "Vzhled", "home" to "Plocha Domů", "editor" to "Editor", "files" to "Soubory a odkazy", "about" to "O aplikaci"),
            AndroidSettings.sections(schema),
        )
    }

    @Test
    fun navModulesAreAndroidModulesWithOptionsOrOwnPage() {
        val nav = AndroidSettings.navModules(schema, TestSchema.modules).map { it.id }
        // toc nemá volby, graph Android nemá; sync má vlastní obrazovku.
        assertEquals(listOf(ModuleIds.TASKS, ModuleIds.SYNC, ModuleIds.HISTORY), nav)
        assertEquals(3 to 4, AndroidSettings.moduleCount(TestSchema.modules))
    }

    @Test
    fun deviceRowsTakeValueFromDevice() {
        val theme = rowOf(schema.settings.first { it.key == AndroidSettings.THEME_KEY }, device)
        assertEquals(JsonPrimitive("ufo"), theme.value)
        assertEquals(ValueSource.DEVICE, theme.source)
        assertTrue(theme.changed)
        assertNull(theme.resetScope)
        assertFalse(theme.scoped)
        val motion = rowOf(schema.settings.first { it.key == AndroidSettings.REDUCE_MOTION_KEY }, device)
        assertFalse(motion.changed)
    }

    @Test
    fun changedComparesValuesNotNotation() {
        assertTrue(sameValue(JsonPrimitive(5), JsonPrimitive(5L)))
        assertFalse(sameValue(JsonPrimitive("5"), JsonPrimitive(5)))
        assertFalse(sameValue(JsonPrimitive(true), JsonPrimitive(false)))
        assertTrue(sameValue(JsonPrimitive(""), JsonPrimitive("")))
    }

    @Test
    fun rowsCarrySourceAndResetLayer() {
        val changed = TestSchema.schema(vault = mapOf("editor.wrap" to JsonPrimitive(false)))
        val row = rowsOf(changed, "editor", device).first { it.key == "editor.wrap" }
        assertEquals(ValueSource.VAULT, row.source)
        assertEquals(ConfigScope.VAULT, row.resetScope)
        assertTrue(row.changed)
        assertTrue(row.scoped)
        // Volba jen globální: přepínač rozsahu se jí netýká a zápis jde vždy globálně.
        val history = schema.settings.first { it.key == "history.interval" }
        assertFalse(rowOf(history, device).scoped)
        assertEquals(ConfigScope.GLOBAL, writeScope(history, ConfigScope.VAULT))
        assertEquals(ConfigScope.VAULT, writeScope(schema.settings.first { it.key == "editor.wrap" }, ConfigScope.VAULT))
    }

    @Test
    fun stepFollowsRangeLikeDesktop() {
        assertEquals(1L, stepOf(0, 8))
        assertEquals(1L, stepOf(8, 32))
        assertEquals(10L, stepOf(0, 3000))
        assertEquals(100L, stepOf(200, 60000))
        assertEquals(10L, stepOf(0, 1440))
        assertEquals(8L, stepped(5, -10, 8, 32))
        assertEquals(32L, stepped(30, 10, 8, 32))
    }

    @Test
    fun parseChecksIntegerRange() {
        val delay = schema.settings.first { it.key == "editor.autosave-delay" }
        assertEquals(OptionInput.Valid(JsonPrimitive(1500L)), parseOption(delay, " 1500 "))
        assertEquals(OptionInput.OutOfRange(200, 60000), parseOption(delay, "100"))
        assertEquals(OptionInput.OutOfRange(200, 60000), parseOption(delay, "abc"))
        val homepage = schema.settings.first { it.key == "homepage" }
        assertEquals(OptionInput.Valid(JsonPrimitive("Domů.md")), parseOption(homepage, " Domů.md "))
    }

    @Test
    fun autosaveDelayIsShownInSeconds() {
        val delay = schema.settings.first { it.key == "editor.autosave-delay" }.copy(unit = "s", unitScale = 1000, step = 500)
        assertEquals(500L, stepOf(delay))
        assertEquals("1", shownNumber(delay, 1000))
        assertEquals("0,5 s", shownWithUnit(delay, 500))
        assertEquals("60 s", shownWithUnit(delay, 60000))
        assertEquals(OptionInput.Valid(JsonPrimitive(2500L)), parseOption(delay, "2,5"))
        assertEquals(OptionInput.Valid(JsonPrimitive(2500L)), parseOption(delay, " 2.5 "))
        assertEquals(OptionInput.OutOfRange(200, 60000), parseOption(delay, "0,1"))
        assertEquals(OptionInput.OutOfRange(200, 60000), parseOption(delay, "61"))
        assertEquals(OptionInput.OutOfRange(200, 60000), parseOption(delay, "1,2345"))
    }

    @Test
    fun searchMatchesLabelDescriptionAndKey() {
        assertEquals(listOf("editor.wrap"), searchSettings("ZALAMOVÁNÍ", schema, TestSchema.modules).settings.map { it.key })
        assertEquals(listOf("editor.wrap"), searchSettings("řádky se", schema, TestSchema.modules).settings.map { it.key })
        assertEquals(listOf("editor.autosave-delay"), searchSettings("autosave", schema, TestSchema.modules).settings.map { it.key })
        // Volby, které Android neukazuje, hledání nenajde.
        assertTrue(searchSettings("písma", schema, TestSchema.modules).settings.isEmpty())
        val modules = searchSettings("úkol", schema, TestSchema.modules)
        assertEquals(listOf(ModuleIds.TASKS), modules.modules.map { it.id })
        assertEquals(listOf("editor"), searchSettings("editor", schema, TestSchema.modules).sections)
        assertTrue(searchSettings("graf", schema, TestSchema.modules).isEmpty)
        assertTrue(searchSettings("  ", schema, TestSchema.modules).isEmpty)
    }

    @Test
    fun previewOnlyInAppearanceAndEditor() {
        assertTrue(hasPreview(schema, "appearance"))
        assertTrue(hasPreview(schema, "editor"))
        assertFalse(hasPreview(schema, "files"))
        assertFalse(hasPreview(schema, null))
    }

    @Test
    fun oldPagesMapToSections() {
        assertEquals(ModuleIds.TEMPLATES, sectionOfPage("templates"))
        assertEquals(ModuleIds.TASKS, sectionOfPage("tasks"))
        assertEquals(ModuleIds.DAILY_NOTES, sectionOfPage("periodic"))
        assertEquals(AndroidSettings.GENERAL, sectionOfPage("vault"))
        assertEquals("editor", sectionOfPage("editor"))
        assertNull(sectionOfPage(null))
    }

    @Test
    fun titlesComeFromSchemaAndModules() {
        assertEquals("Soubory a odkazy", sectionTitle("files", schema, TestSchema.modules, "Všechny moduly"))
        assertEquals("Úkoly", sectionTitle(ModuleIds.TASKS, schema, TestSchema.modules, "Všechny moduly"))
        assertEquals("Všechny moduly", sectionTitle(AndroidSettings.ALL_MODULES, schema, TestSchema.modules, "Všechny moduly"))
    }
}
