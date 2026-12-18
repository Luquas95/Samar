package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.IndexReport
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.VaultInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Vault v paměti: vrstvy jako mapy klíč → hodnota, sloučení = vault přebíjí globální. */
internal class FakeSettingsBackend : SettingsBackend {
    val vault = linkedMapOf<String, JsonElement>()
    val global = linkedMapOf<String, JsonElement>()
    val writes = mutableListOf<Triple<ConfigScope, String, JsonElement>>()
    var warnings: List<String> = emptyList()
    var failWrite: SamarException? = null
    var failInfo: SamarException? = null
    var rebuilds = 0

    override suspend fun info(): VaultInfo {
        failInfo?.let { throw it }
        return VaultInfo(name = "projekty", root = "/storage/emulated/0/projekty", warnings = warnings)
    }

    override suspend fun readConfig(scope: ConfigScope): JsonObject =
        when (scope) {
            ConfigScope.VAULT -> nested(vault)
            ConfigScope.GLOBAL -> nested(global)
            ConfigScope.MERGED -> nested(LinkedHashMap(global).apply { putAll(vault) })
        }

    override suspend fun writeSetting(scope: ConfigScope, key: String, value: JsonElement): List<String> {
        failWrite?.let { throw it }
        writes += Triple(scope, key, value)
        val layer = if (scope == ConfigScope.VAULT) vault else global
        if (value is JsonNull) layer.remove(key) else layer[key] = value
        return warnings
    }

    override suspend fun rebuildIndex(): IndexReport {
        rebuilds++
        return IndexReport(added = 3, updated = 0, removed = 0, unchanged = 7)
    }

    private fun nested(flat: Map<String, JsonElement>): JsonObject {
        val root = linkedMapOf<String, Any>()
        for ((key, value) in flat) {
            val parts = key.split('.')
            var node = root
            for (part in parts.dropLast(1)) {
                @Suppress("UNCHECKED_CAST")
                node = node.getOrPut(part) { linkedMapOf<String, Any>() } as LinkedHashMap<String, Any>
            }
            node[parts.last()] = value
        }
        return toJson(root)
    }

    private fun toJson(map: Map<String, Any>): JsonObject =
        JsonObject(
            map.mapValues { (_, value) ->
                @Suppress("UNCHECKED_CAST")
                if (value is JsonElement) value else toJson(value as Map<String, Any>)
            },
        )
}

@OptIn(ExperimentalCoroutinesApi::class)
class SettingsViewModelTest {
    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun withoutVaultOnlyDeviceSettingsAreShown() =
        runTest {
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(null))
            val state = model.state.value
            assertFalse(state.loading)
            assertFalse(state.hasVault)
        }

    @Test
    fun loadsLayersAndWarnings() =
        runTest {
            val backend =
                FakeSettingsBackend().apply {
                    vault["tasks.done-date"] = JsonPrimitive(false)
                    global["editor.wrap"] = JsonPrimitive(false)
                    warnings = listOf("config.toml: neznámá volba „tasks.foo“")
                }
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(backend))
            val state = model.state.value
            assertFalse(state.loading)
            assertEquals("projekty", state.vault?.name)
            assertEquals(listOf("config.toml: neznámá volba „tasks.foo“"), state.warnings)
            assertEquals(
                buildJsonObject {
                    putJsonObject("editor") { put("wrap", false) }
                    putJsonObject("tasks") { put("done-date", false) }
                },
                state.merged,
            )
        }

    @Test
    fun writeGoesToSchemaLayerAndRefreshes() =
        runTest {
            val backend = FakeSettingsBackend()
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(backend))
            val doneDate = requireNotNull(SettingsSchema.byKey("tasks.done-date"))
            val delay = requireNotNull(SettingsSchema.byKey("editor.autosave-delay"))
            model.write(doneDate, JsonPrimitive(false))
            backend.warnings = listOf("varování")
            model.write(delay, JsonPrimitive(3000))
            assertEquals(
                listOf(
                    Triple(ConfigScope.VAULT, "tasks.done-date", JsonPrimitive(false) as JsonElement),
                    Triple(ConfigScope.GLOBAL, "editor.autosave-delay", JsonPrimitive(3000) as JsonElement),
                ),
                backend.writes,
            )
            val state = model.state.value
            assertEquals(SettingValue.Bool(false), valueOf(doneDate, state.merged))
            assertEquals(SettingValue.Int(3000), valueOf(delay, state.merged))
            assertEquals(listOf("varování"), state.warnings)
            assertTrue(state.saving.isEmpty())
        }

    @Test
    fun resetRemovesValue() =
        runTest {
            val backend = FakeSettingsBackend().apply { vault["tasks.done-date"] = JsonPrimitive(false) }
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(backend))
            val doneDate = requireNotNull(SettingsSchema.byKey("tasks.done-date"))
            model.write(doneDate, null)
            assertEquals(JsonNull, backend.writes.single().third)
            assertEquals(SettingValue.Bool(true), valueOf(doneDate, model.state.value.merged))
        }

    @Test
    fun writeErrorIsShownOnce() =
        runTest {
            val backend =
                FakeSettingsBackend().apply { failWrite = SamarException(ErrorCode.CONFIG, "Soubor nejde zapsat.") }
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(backend))
            model.write(requireNotNull(SettingsSchema.byKey("homepage")), JsonPrimitive("Domů.md"))
            assertEquals(UiError("Soubor nejde zapsat.", ErrorCode.CONFIG), model.state.value.writeError)
            model.writeErrorShown()
            assertNull(model.state.value.writeError)
            assertTrue(model.state.value.saving.isEmpty())
        }

    @Test
    fun loadErrorCanBeRetried() =
        runTest {
            val backend =
                FakeSettingsBackend().apply { failInfo = SamarException(ErrorCode.INVALID_HANDLE, "Vault je zavřený.") }
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(backend))
            assertEquals(ErrorCode.INVALID_HANDLE, model.state.value.loadError?.code)
            backend.failInfo = null
            model.reload()
            assertNull(model.state.value.loadError)
            assertEquals("projekty", model.state.value.vault?.name)
        }

    @Test
    fun rebuildReportsResult() =
        runTest {
            val backend = FakeSettingsBackend()
            val model = SettingsViewModel(MutableStateFlow<SettingsBackend?>(backend))
            model.rebuildIndex()
            assertEquals(1, backend.rebuilds)
            val rebuild = model.state.value.rebuild
            assertTrue(rebuild is RebuildState.Done)
            assertEquals(3, (rebuild as RebuildState.Done).report.added)
            model.rebuildShown()
            assertEquals(RebuildState.Idle, model.state.value.rebuild)
        }

    @Test
    fun switchingVaultReloads() =
        runTest {
            val vaults = MutableStateFlow<SettingsBackend?>(FakeSettingsBackend())
            val model = SettingsViewModel(vaults)
            assertTrue(model.state.value.hasVault)
            vaults.value = null
            assertFalse(model.state.value.hasVault)
            assertNull(model.state.value.vault)
        }
}
