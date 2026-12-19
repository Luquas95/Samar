package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ModuleIds
import java.time.LocalDate
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsPagesTest {
    private val day = LocalDate.of(2026, 12, 19)

    @Test
    fun dateFormatPreviewCoversObsidianDefaults() {
        assertEquals("2026-12-19", DateFormatPreview.format("YYYY-MM-DD", day))
        assertEquals("2026/12/2026-12-19", DateFormatPreview.format("YYYY/MM/YYYY-MM-DD", day))
        assertEquals("2026-W51", DateFormatPreview.format("GGGG-[W]WW", day))
        assertEquals("2026-12", DateFormatPreview.format("YYYY-MM", day))
        assertEquals("19. 12. 26", DateFormatPreview.format("D. M. YY", day))
    }

    @Test
    fun dateFormatPreviewUsesIsoWeekYear() {
        // 1. 1. 2027 je pátek, patří do 53. týdne roku 2026.
        assertEquals("2026-W53", DateFormatPreview.format("GGGG-[W]WW", LocalDate.of(2027, 1, 1)))
    }

    @Test
    fun dateFormatPreviewSkipsNamesAndBrokenPatterns() {
        assertNull(DateFormatPreview.format("YYYY-MMMM", day))
        assertNull(DateFormatPreview.format("dddd", day))
        assertNull(DateFormatPreview.format("Do MM", day))
        assertNull(DateFormatPreview.format("[W", day))
        assertNull(DateFormatPreview.format("  ", day))
    }

    @Test
    fun dateFormatSampleDayFollowsPeriod() {
        assertEquals(LocalDate.of(2026, 12, 14), DateFormatPreview.sampleDate("weekly-notes.format", day))
        assertEquals(LocalDate.of(2026, 12, 1), DateFormatPreview.sampleDate("monthly-notes.format", day))
        assertEquals(day, DateFormatPreview.sampleDate("daily-notes.format", day))
        assertTrue(DateFormatPreview.isDateFormat("daily-notes.format"))
        assertFalse(DateFormatPreview.isDateFormat("templates.folder"))
    }

    @Test
    fun resetOnlyWhenValueDiffersFromDefault() {
        val homepage = SettingsSchema.byKey("homepage")!!
        assertFalse(canReset(homepage, SettingValue.Text(""), isSet = true))
        assertTrue(canReset(homepage, SettingValue.Text("Domů"), isSet = true))
        assertFalse(canReset(homepage, SettingValue.Text("Domů"), isSet = false))
        val autosave = SettingsSchema.byKey("editor.autosave-delay")!!
        assertFalse(canReset(autosave, SettingValue.Int(1000), isSet = true))
        assertTrue(canReset(autosave, SettingValue.Int(1500), isSet = true))
    }

    @Test
    fun sectionScopeIsWrittenOncePerSection() {
        assertEquals(ConfigScope.GLOBAL, sectionScope(SettingSection.EDITOR))
        assertEquals(ConfigScope.VAULT, sectionScope(SettingSection.FILES))
        assertEquals(ConfigScope.VAULT, sectionScope(SettingSection.TEMPLATES))
    }

    @Test
    fun presetsAcceptOnlyTheirRange() {
        val indent = SettingsSchema.byKey("editor.indent")!!
        assertEquals(ParsedInput.Valid(JsonPrimitive(4)), parseInput(indent, "4"))
        assertEquals(ParsedInput.OutOfRange(0, 8), parseInput(indent, "9"))
    }

    @Test
    fun pagesNeedVaultAndModules() {
        val withoutVault = SettingsPage.visible(hasVault = false, modules = null)
        assertEquals(listOf(SettingsPage.APPEARANCE, SettingsPage.VAULT, SettingsPage.ABOUT), withoutVault)
        val all = SettingsPage.visible(hasVault = true, modules = null)
        assertEquals(SettingsPage.entries.toList(), all)
        val noTasks = SettingsPage.visible(hasVault = true, modules = setOf(ModuleIds.DAILY_NOTES, ModuleIds.TEMPLATES))
        assertFalse(SettingsPage.TASKS in noTasks)
        assertTrue(SettingsPage.PERIODIC in noTasks)
        SettingsPage.entries.forEach { assertEquals(it, SettingsPage.fromWire(it.wire)) }
        assertNull(SettingsPage.fromWire("nic"))
    }

    @Test
    fun everyAndroidModuleHasAndroidDescription() {
        ModuleIds.ON_ANDROID.forEach { assertNotNull(it, ModuleTexts.description(it)) }
        assertNull(ModuleTexts.description("graph"))
    }

    @Test
    fun desktopDescriptionLosesMarkdown() {
        assertEquals(
            "Diagramy mermaid se vykreslí.",
            ModuleTexts.clean("Diagramy ` ```mermaid ` se vykreslí."),
        )
        assertEquals("Vzorce \$…\$ a \$\$…\$\$ se vysází.", ModuleTexts.clean("Vzorce `\$…\$` a `\$\$…\$\$` se vysází."))
    }
}
