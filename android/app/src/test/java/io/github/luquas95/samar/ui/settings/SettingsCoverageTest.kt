package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ModuleIds
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Filtr Androidu ([AndroidSettings]) musí odpovídat schématu jádra (`crates/samar-settings`)
 * a moduly Androidu modulům jádra.
 */
class SettingsCoverageTest {
    @Test
    fun androidKeysExistInCoreSchema() {
        val source = repoFile("crates/samar-settings/src/lib.rs").readText()
        val missing = AndroidSettings.KEYS.filter { "\"$it\"" !in source }
        assertEquals(emptyList<String>(), missing)
    }

    @Test
    fun androidSectionsExistInCoreSchema() {
        val source = repoFile("crates/samar-settings/src/lib.rs").readText()
        val block = source.substringAfter("pub const SECTIONS").substringBefore("];")
        val core = Regex("""\("([a-z-]+)",""").findAll(block).map { it.groupValues[1] }.toList()
        assertTrue("oddíly jádra: $core", core.containsAll(AndroidSettings.SECTIONS))
        // Pořadí jako na počítači.
        assertEquals(AndroidSettings.SECTIONS, core.filter { it in AndroidSettings.SECTIONS })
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
        assertTrue(AndroidSettings.MODULE_PAGES.all { it in ModuleIds.ON_ANDROID })
    }

    private fun repoFile(path: String): File =
        generateSequence(File(System.getProperty("user.dir")).absoluteFile) { it.parentFile }
            .map { File(it, path) }
            .first { it.isFile }

    /** Id vestavěných modulů z `crates/samar-core/src/module.rs` (`pub mod ids`). */
    private fun rustModuleIds(): Set<String> {
        val block = repoFile("crates/samar-core/src/module.rs").readText().substringAfter("pub mod ids {").substringBefore("}")
        return Regex(""""([a-z-]+)"""").findAll(block).map { it.groupValues[1] }.toSet()
    }
}
