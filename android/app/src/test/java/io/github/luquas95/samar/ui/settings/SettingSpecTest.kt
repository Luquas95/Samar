package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ConfigScope
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingSpecTest {
    private fun spec(key: String): SettingSpec = requireNotNull(SettingsSchema.byKey(key)) { key }

    private val merged: JsonObject =
        buildJsonObject {
            put("homepage", "Domů.md")
            putJsonObject("tasks") {
                put("done-date", false)
                put("recurrence-position", "nekde")
            }
            putJsonObject("editor") {
                put("autosave-delay", 2500)
                put("wrap", "ano")
            }
        }

    @Test
    fun schemaKeysAreUniqueAndSyncIsNotInIt() {
        val keys = SettingsSchema.all.map { it.key }
        assertEquals(keys.size, keys.toSet().size)
        // Volby synchronizace a hesla mají vlastní obrazovku (hesla nikdy do config.toml).
        assertTrue(keys.none { it.startsWith("sync.") })
    }

    @Test
    fun scopesMatchIntent() {
        assertEquals(ConfigScope.VAULT, spec("tasks.done-date").scope)
        assertEquals(ConfigScope.GLOBAL, spec("editor.autosave-delay").scope)
        assertTrue(SettingsSchema.all.none { it.scope == ConfigScope.MERGED })
    }

    @Test
    fun lookupFollowsDottedPath() {
        assertEquals(JsonPrimitive(false), lookup(merged, "tasks.done-date"))
        assertEquals(JsonPrimitive("Domů.md"), lookup(merged, "homepage"))
        assertNull(lookup(merged, "tasks.cancelled-date"))
        assertNull(lookup(merged, "homepage.x"))
        assertTrue(isSet(merged, "editor.wrap"))
        assertFalse(isSet(merged, "daily-notes.folder"))
    }

    @Test
    fun valuesFallBackToDefaults() {
        assertEquals(SettingValue.Bool(false), valueOf(spec("tasks.done-date"), merged))
        assertEquals(SettingValue.Bool(true), valueOf(spec("tasks.cancelled-date"), merged))
        assertEquals(SettingValue.Int(2500), valueOf(spec("editor.autosave-delay"), merged))
        assertEquals(SettingValue.Text("Domů.md"), valueOf(spec("homepage"), merged))
        // Neznámá hodnota výběru a špatný typ dají výchozí hodnotu.
        assertEquals(SettingValue.Text("above"), valueOf(spec("tasks.recurrence-position"), merged))
        assertEquals(SettingValue.Bool(true), valueOf(spec("editor.wrap"), merged))
        assertEquals(SettingValue.Text("YYYY-MM-DD"), valueOf(spec("daily-notes.format"), merged))
        assertEquals(SettingValue.Text("GGGG-[W]WW"), valueOf(spec("weekly-notes.format"), merged))
    }

    @Test
    fun numericInputIsRangeChecked() {
        val delay = spec("editor.autosave-delay")
        assertEquals(ParsedInput.Valid(JsonPrimitive(1500)), parseInput(delay, " 1500 "))
        assertEquals(ParsedInput.OutOfRange(200, 60_000), parseInput(delay, "100"))
        assertEquals(ParsedInput.OutOfRange(200, 60_000), parseInput(delay, "rychle"))
    }

    @Test
    fun textAndChoiceInput() {
        assertEquals(ParsedInput.Valid(JsonPrimitive("Deník")), parseInput(spec("daily-notes.folder"), " Deník "))
        val position = spec("tasks.recurrence-position")
        assertEquals(ParsedInput.Valid(JsonPrimitive("below")), parseInput(position, "below"))
        assertEquals(ParsedInput.Invalid, parseInput(position, "vedle"))
        assertEquals(ParsedInput.Valid(JsonPrimitive(true)), parseInput(spec("editor.wrap"), "true"))
    }

    @Test
    fun inputTextOfValues() {
        assertEquals("12", inputOf(SettingValue.Int(12)))
        assertEquals("false", inputOf(SettingValue.Bool(false)))
        assertEquals("a/b", inputOf(SettingValue.Text("a/b")))
    }

    @Test
    fun rowsMarkDeviceSettingOverriddenByVault() {
        val vaultLayer = buildJsonObject { putJsonObject("editor") { put("wrap", false) } }
        val globalLayer = buildJsonObject { putJsonObject("editor") { put("wrap", true) } }
        val state =
            SettingsUiState(
                loading = false,
                hasVault = true,
                merged = vaultLayer,
                vaultLayer = vaultLayer,
                globalLayer = globalLayer,
                saving = setOf("editor.indent"),
            )
        val rows = rowsOf(state, SettingSection.EDITOR).associateBy { it.spec.key }
        val wrap = rows.getValue("editor.wrap")
        assertTrue(wrap.overriddenByVault)
        assertTrue(wrap.isSet)
        assertEquals(SettingValue.Bool(false), wrap.value)
        assertTrue(rows.getValue("editor.indent").saving)
        assertFalse(rows.getValue("editor.autosave-delay").isSet)
    }
}
