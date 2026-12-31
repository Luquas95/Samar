package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.IndexReport
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.ModuleToggleResult
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SchemaChoice
import io.github.luquas95.samar.core.SchemaSection
import io.github.luquas95.samar.core.SchemaSetting
import io.github.luquas95.samar.core.SettingsSchema
import io.github.luquas95.samar.core.ToggleStatus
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
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Malé schéma pro testy (tvar jako `settingsSchema` z jádra). */
internal object TestSchema {
    fun setting(
        key: String,
        section: String,
        kind: String,
        default: JsonPrimitive,
        label: String = key,
        description: String = "",
        min: Long? = null,
        max: Long? = null,
        choices: List<SchemaChoice> = emptyList(),
        globalOnly: Boolean = false,
    ) = SchemaSetting(key, section, label, description, kind, min, max, choices, default, default, "default", globalOnly)

    val settings: List<SchemaSetting> =
        listOf(
            setting(
                "theme.preset", "appearance", "choice", JsonPrimitive("default"), label = "Motiv",
                choices = listOf(SchemaChoice("default", "Default"), SchemaChoice("ufo", "UFO")),
            ),
            setting("theme.font.size", "appearance", "int", JsonPrimitive(15), label = "Velikost písma", min = 8, max = 32),
            setting("appearance.reduce-motion", "appearance", "bool", JsonPrimitive(false), label = "Omezit animace"),
            setting("homepage", "home", "text", JsonPrimitive(""), label = "Domovská poznámka"),
            setting("editor.wrap", "editor", "bool", JsonPrimitive(true), label = "Zalamování řádků", description = "Dlouhé řádky se zalomí"),
            setting("editor.autosave-delay", "editor", "int", JsonPrimitive(1000), label = "Automatické uložení", min = 200, max = 60000),
            setting("editor.mode", "editor", "choice", JsonPrimitive("live"), label = "Režim editoru"),
            setting("index.exclude", "files", "text", JsonPrimitive(""), label = "Vynechat z indexu"),
            setting("tasks.done-date", "tasks", "bool", JsonPrimitive(true), label = "Datum dokončení"),
            setting("sync.password", "sync", "text", JsonPrimitive(""), label = "Heslo", globalOnly = true),
            setting("history.interval", "history", "int", JsonPrimitive(10), label = "Interval", min = 0, max = 1440, globalOnly = true),
            setting("graph.labels", "graph", "bool", JsonPrimitive(true), label = "Popisky grafu"),
        )

    val sections =
        listOf(
            SchemaSection("general", "Obecné"),
            SchemaSection("appearance", "Vzhled"),
            SchemaSection("home", "Plocha Domů"),
            SchemaSection("editor", "Editor"),
            SchemaSection("files", "Soubory a odkazy"),
            SchemaSection("keys", "Zkratky"),
            SchemaSection("about", "O aplikaci"),
        )

    val modules =
        listOf(
            ModuleInfo(ModuleIds.TASKS, "Úkoly", "Úkoly v poznámkách", enabled = true),
            ModuleInfo(ModuleIds.SYNC, "Synchronizace", "WebDAV", enabled = true),
            ModuleInfo(ModuleIds.HISTORY, "Historie", "Verze", enabled = false),
            ModuleInfo(ModuleIds.TOC, "Obsah", "Blok toc", enabled = true),
            ModuleInfo("graph", "Graf", "Graf odkazů", enabled = true),
        )

    /** Schéma s hodnotami z vrstev [global] a [vault] (vault přebíjí, globální volby jen globálně). */
    fun schema(global: Map<String, JsonElement> = emptyMap(), vault: Map<String, JsonElement> = emptyMap()): SettingsSchema =
        SettingsSchema(
            sections = sections,
            previewSections = listOf("appearance", "editor"),
            previewNote = "# Základy",
            settings =
                settings.map { setting ->
                    val fromVault = if (setting.globalOnly) null else vault[setting.key]
                    val fromGlobal = global[setting.key]
                    when {
                        fromVault != null -> setting.copy(value = fromVault as JsonPrimitive, source = "vault")
                        fromGlobal != null -> setting.copy(value = fromGlobal as JsonPrimitive, source = "global")
                        else -> setting
                    }
                },
        )
}

/** Vault v paměti: vrstvy jako mapy klíč → hodnota. */
internal class FakeSettingsBackend : SettingsBackend {
    val vault = linkedMapOf<String, JsonElement>()
    val global = linkedMapOf<String, JsonElement>()
    val writes = mutableListOf<Triple<ConfigScope, String, JsonElement>>()
    val modules = TestSchema.modules.toMutableList()
    var warnings: List<String> = emptyList()
    var failWrite: SamarException? = null
    var failInfo: SamarException? = null
    var rebuilds = 0
    var applied = 0

    /** Globální vrstva `config.toml`, jak ji vrátí [readConfig]. */
    var globalConfig: JsonObject = JsonObject(emptyMap())

    override suspend fun info(): VaultInfo {
        failInfo?.let { throw it }
        return VaultInfo(name = "projekty", root = "/storage/emulated/0/projekty", warnings = warnings)
    }

    override suspend fun schema(): SettingsSchema = TestSchema.schema(global, vault)

    override suspend fun readConfig(scope: ConfigScope): JsonObject =
        if (scope == ConfigScope.GLOBAL) globalConfig else JsonObject(emptyMap())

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

    override suspend fun modules(): List<ModuleInfo> = modules.toList()

    override suspend fun setModule(id: String, enabled: Boolean, force: Boolean): ModuleToggleResult {
        // Na úkolech závisí historie (jen pro test): bez potvrzení se vypnutí zastaví.
        if (id == ModuleIds.TASKS && !enabled && !force) {
            return ModuleToggleResult(ToggleStatus.NEEDS_CONFIRMATION, dependents = listOf(ModuleIds.SYNC))
        }
        val index = modules.indexOfFirst { it.id == id }
        if (index < 0) return ModuleToggleResult(ToggleStatus.UNKNOWN_MODULE)
        modules[index] = modules[index].copy(enabled = enabled)
        return ModuleToggleResult(ToggleStatus.DONE, changed = listOf(id))
    }

    override suspend fun modulesApplied() {
        applied++
    }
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
    fun withoutVaultNothingLoads() =
        runTest {
            val model = SettingsViewModel(MutableStateFlow(null))
            assertFalse(model.state.value.loading)
            assertFalse(model.state.value.hasVault)
            assertTrue(model.state.value.schema.settings.isEmpty())
        }

    @Test
    fun loadsSchemaModulesAndWarnings() =
        runTest {
            val backend = FakeSettingsBackend().apply { warnings = listOf("neplatná volba") }
            val model = SettingsViewModel(MutableStateFlow(backend), initialSection = "editor")
            val state = model.state.value
            assertTrue(state.hasVault)
            assertEquals("projekty", state.vault?.name)
            assertEquals(listOf("neplatná volba"), state.warnings)
            assertEquals(TestSchema.settings.size, state.schema.settings.size)
            assertEquals(TestSchema.modules.size, state.modules.size)
            assertEquals("editor", state.section)
        }

    @Test
    fun writeGoesToSelectedScopeAndGlobalOnlyAlwaysGlobal() =
        runTest {
            val backend = FakeSettingsBackend()
            val model = SettingsViewModel(MutableStateFlow(backend))
            model.write("editor.wrap", JsonPrimitive(false))
            assertEquals(Triple(ConfigScope.VAULT, "editor.wrap", JsonPrimitive(false)), backend.writes.last())
            assertEquals("vault", model.state.value.schema.settings.first { it.key == "editor.wrap" }.source)

            model.setScope(ConfigScope.GLOBAL)
            model.write("editor.autosave-delay", JsonPrimitive(2000))
            assertEquals(ConfigScope.GLOBAL, backend.writes.last().first)

            model.setScope(ConfigScope.VAULT)
            model.write("history.interval", JsonPrimitive(30))
            assertEquals(ConfigScope.GLOBAL, backend.writes.last().first)
            assertTrue(model.state.value.saving.isEmpty())
        }

    @Test
    fun resetRemovesValueFromItsLayer() =
        runTest {
            val backend = FakeSettingsBackend().apply { global["editor.wrap"] = JsonPrimitive(false) }
            val model = SettingsViewModel(MutableStateFlow(backend))
            val row = rowOf(model.state.value.schema.settings.first { it.key == "editor.wrap" }, DeviceValues("default", false))
            assertTrue(row.changed)
            assertEquals(ConfigScope.GLOBAL, row.resetScope)
            model.reset(row)
            assertEquals(Triple(ConfigScope.GLOBAL, "editor.wrap", JsonNull), backend.writes.last())
            val after = rowOf(model.state.value.schema.settings.first { it.key == "editor.wrap" }, DeviceValues("default", false))
            assertFalse(after.changed)
            assertNull(after.resetScope)
        }

    @Test
    fun writeErrorIsShownOnce() =
        runTest {
            val backend = FakeSettingsBackend().apply { failWrite = SamarException(ErrorCode.IO, "disk plný") }
            val model = SettingsViewModel(MutableStateFlow(backend))
            model.write("editor.wrap", JsonPrimitive(false))
            assertEquals("disk plný", model.state.value.writeError?.message)
            model.writeErrorShown()
            assertNull(model.state.value.writeError)
        }

    @Test
    fun loadErrorCanBeRetried() =
        runTest {
            val backend = FakeSettingsBackend().apply { failInfo = SamarException(ErrorCode.IO, "nejde číst") }
            val model = SettingsViewModel(MutableStateFlow(backend))
            assertEquals("nejde číst", model.state.value.loadError?.message)
            backend.failInfo = null
            model.reload()
            assertNull(model.state.value.loadError)
            assertEquals("projekty", model.state.value.vault?.name)
        }

    @Test
    fun rebuildReportsResult() =
        runTest {
            val backend = FakeSettingsBackend()
            val model = SettingsViewModel(MutableStateFlow(backend))
            model.rebuildIndex()
            assertEquals(1, backend.rebuilds)
            assertTrue(model.state.value.rebuild is RebuildState.Done)
            model.rebuildShown()
            assertEquals(RebuildState.Idle, model.state.value.rebuild)
        }

    @Test
    fun moduleToggleAppliesAndAsksBeforeTurningOffDependents() =
        runTest {
            val backend = FakeSettingsBackend()
            val model = SettingsViewModel(MutableStateFlow(backend))
            model.toggleModule(ModuleIds.HISTORY, true)
            assertTrue(model.state.value.modules.first { it.id == ModuleIds.HISTORY }.enabled)
            assertEquals(1, backend.applied)

            model.toggleModule(ModuleIds.TASKS, false)
            val confirm = model.state.value.confirm
            assertEquals(ModuleIds.TASKS, confirm?.id)
            assertEquals(listOf("Synchronizace"), confirm?.dependents)
            assertTrue(model.state.value.modules.first { it.id == ModuleIds.TASKS }.enabled)

            model.confirmModuleOff()
            assertNull(model.state.value.confirm)
            assertFalse(model.state.value.modules.first { it.id == ModuleIds.TASKS }.enabled)
        }

    @Test
    fun turningOffTheCalendarModuleWithAConnectedCalendarAsksFirst() =
        runTest {
            var connected = true
            val model = SettingsViewModel(MutableStateFlow(FakeSettingsBackend()), calDavConnected = { connected })
            model.toggleModule(ModuleIds.CALDAV, false)
            assertEquals(ModuleIds.CALDAV, model.state.value.confirm?.id)
            assertEquals(true, model.state.value.confirm?.connected)
            model.dismissConfirm()

            // Bez připojeného kalendáře se neptá.
            connected = false
            model.toggleModule(ModuleIds.CALDAV, false)
            assertNull(model.state.value.confirm)
        }

    @Test
    fun turningOffConnectedSyncAsksFirst() =
        runTest {
            val backend = FakeSettingsBackend()
            var connected = true
            val model = SettingsViewModel(MutableStateFlow(backend), syncConnected = { connected })
            fun syncOn() = model.state.value.modules.first { it.id == ModuleIds.SYNC }.enabled
            model.toggleModule(ModuleIds.SYNC, true)
            assertNull(model.state.value.confirm)
            assertTrue(syncOn())

            model.toggleModule(ModuleIds.SYNC, false)
            assertEquals(true, model.state.value.confirm?.connected)
            assertTrue(syncOn())
            model.dismissConfirm()
            assertTrue(syncOn())
            model.toggleModule(ModuleIds.SYNC, false)
            model.confirmModuleOff()
            assertNull(model.state.value.confirm)
            assertFalse(syncOn())

            // Bez připojení se neptá.
            connected = false
            model.toggleModule(ModuleIds.SYNC, true)
            model.toggleModule(ModuleIds.SYNC, false)
            assertNull(model.state.value.confirm)
            assertFalse(syncOn())
        }

    @Test
    fun searchResultOpensSectionAndFocusesSetting() =
        runTest {
            val model = SettingsViewModel(MutableStateFlow(FakeSettingsBackend()))
            model.search("zalom")
            assertTrue(model.state.value.searching)
            model.gotoSetting("editor.wrap")
            val state = model.state.value
            assertEquals("editor", state.section)
            assertEquals("editor.wrap", state.focus)
            assertFalse(state.searching)
            model.openSection(null)
            assertNull(model.state.value.section)
            assertNull(model.state.value.focus)
        }

    @Test
    fun switchingVaultReloads() =
        runTest {
            val first = FakeSettingsBackend()
            val second = FakeSettingsBackend().apply { warnings = listOf("jiný vault") }
            val vaults = MutableStateFlow<SettingsBackend?>(first)
            val model = SettingsViewModel(vaults)
            assertTrue(model.state.value.warnings.isEmpty())
            vaults.value = second
            assertEquals(listOf("jiný vault"), model.state.value.warnings)
            vaults.value = null
            assertFalse(model.state.value.hasVault)
        }
}
