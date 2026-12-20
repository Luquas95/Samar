package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ModuleIds
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Nastavení rozdělené na podstránky (NAS-1) nesmí žádnou volbu schématu ztratit a moduly
 * Androidu musí odpovídat modulům jádra.
 */
class SettingsCoverageTest {
    @Test
    fun everySectionHasExactlyOnePage() {
        SettingSection.entries.forEach { section ->
            assertEquals("oddíl $section", 1, SettingsPage.entries.count { it.section == section })
        }
    }

    @Test
    fun everySchemaOptionIsReachableFromSomePage() {
        val reachable = SettingsPage.entries.mapNotNull { it.section }.toSet()
        val lost = SettingsSchema.all.filter { it.section !in reachable }.map { it.key }
        assertEquals(emptyList<String>(), lost)
        // S otevřeným vaultem a všemi moduly rozcestník nabízí všechny podstránky s volbami.
        val shown = SettingsPage.visible(hasVault = true, modules = null).mapNotNull { it.section }.toSet()
        assertEquals(SettingSection.entries.toSet(), shown)
    }

    @Test
    fun pageWiresAreUniqueAndStable() {
        assertEquals(SettingsPage.entries.size, SettingsPage.entries.map { it.wire }.toSet().size)
        // Cíl z Vložení šablony (TasksNavigation) míří na podstránku šablon.
        assertEquals(SettingsPage.TEMPLATES, SettingsPage.fromWire("templates"))
    }

    @Test
    fun schemaKeysAreUnique() {
        val keys = SettingsSchema.all.map { it.key }
        assertEquals(keys.size, keys.toSet().size)
    }

    @Test
    fun presetDefaultsAreAmongPresets() {
        SettingsSchema.all.forEach { spec ->
            val kind = spec.kind as? SettingKind.Presets ?: return@forEach
            val default = (defaultValueOf(spec) as SettingValue.Int).value
            assertTrue("${spec.key}: výchozí $default", kind.options.any { it.value == default })
            kind.options.forEach { assertTrue("${spec.key}: ${it.value}", it.value in kind.min..kind.max) }
        }
    }

    @Test
    fun valueOutsidePresetsIsKeptNotRewritten() {
        val autosave = SettingsSchema.byKey("editor.autosave-delay")!!
        val stored = kotlinx.serialization.json.buildJsonObject {
            put("editor", kotlinx.serialization.json.buildJsonObject { put("autosave-delay", kotlinx.serialization.json.JsonPrimitive(1500)) })
        }
        // Hodnota mimo předvolby (ruční úprava config.toml) se čte beze změny; UI ji nabídne jako „Vlastní“.
        assertEquals(SettingValue.Int(1500), valueOf(autosave, stored))
    }

    @Test
    fun androidModuleIdsExistInCore() {
        val core = rustModuleIds()
        assertTrue("jádro: ${core.size} modulů", core.size > 30)
        val unknown = (ModuleIds.ON_ANDROID + ModuleIds.LINK_PREVIEW).filter { it !in core }
        assertEquals(emptyList<String>(), unknown)
        // Každý modul, který Android má, má vlastní popis (MOD-1); ostatní dostanou text jádra.
        val withoutText = ModuleIds.ON_ANDROID.filter { ModuleTexts.description(it) == null }
        assertEquals(emptyList<String>(), withoutText)
    }

    /** Id vestavěných modulů z `crates/samar-core/src/module.rs` (`pub mod ids`). */
    private fun rustModuleIds(): Set<String> {
        val file =
            generateSequence(File(System.getProperty("user.dir")).absoluteFile) { it.parentFile }
                .map { File(it, "crates/samar-core/src/module.rs") }
                .first { it.isFile }
        val block = file.readText().substringAfter("pub mod ids {").substringBefore("}")
        return Regex(""""([a-z-]+)"""").findAll(block).map { it.groupValues[1] }.toSet()
    }
}
