package io.github.luquas95.samar.ui.settings

import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.core.ModuleInfo
import io.github.luquas95.samar.core.SchemaSetting
import io.github.luquas95.samar.core.SettingsSchema
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull

/**
 * Co z nastavení sdíleného s počítačem (`settingsSchema`, crate `samar-settings`) Android ukazuje.
 * Je to jediné místo filtru: oddíly, názvy, popisy, typy a výchozí hodnoty se berou z jádra,
 * tady je jen výběr.
 *
 * Proč seznam povolených klíčů a ne příznak ve schématu: Android má ukázat jen volby, které
 * opravdu používá (čte je jádro přes FFI, nebo Kotlin). Nová volba počítače se tak na Androidu
 * neobjeví, dokud ji Android neumí, a schéma počítače nenese nic o mobilu.
 */
object AndroidSettings {
    /** Oddíl skupiny Samar s obecnými údaji o vaultu. */
    const val GENERAL = "general"
    const val APPEARANCE = "appearance"
    const val HOME = "home"
    const val EDITOR = "editor"
    const val FILES = "files"
    const val ABOUT = "about"

    /** Přehled všech modulů („Všechny moduly…“), stejné id jako na počítači. */
    const val ALL_MODULES = "modules"

    /** Klíč tématu a „Omezit animace“: Android je drží na zařízení (`ThemeStore`), ne v `config.toml`. */
    const val THEME_KEY = "theme.preset"
    const val REDUCE_MOTION_KEY = "appearance.reduce-motion"
    val DEVICE_KEYS: Set<String> = setOf(THEME_KEY, REDUCE_MOTION_KEY)

    /**
     * Oddíly skupiny Samar na Androidu v pořadí počítače. Chybí „Zkratky“ (klávesové zkratky
     * počítače, keymap; Android má jen Ctrl+B pro panel) a „Seznamy“ (úprava voleb jako text TOML).
     */
    val SECTIONS: List<String> = listOf(GENERAL, APPEARANCE, HOME, EDITOR, FILES, ABOUT)

    /**
     * Volby, které Android používá. Vynechané: písma, vlastní barvy, velikost písma, barevné tagy
     * a barva zvýraznění (téma Androidu je jen paleta tématu), bubliny myši, obnova okna, režim
     * editoru a čísla řádků (editor Androidu je jiný), stahování obrázků, volby modulů, které
     * Android nemá. Volby synchronizace mají vlastní obrazovku (hesla v Android Keystore).
     */
    val KEYS: Set<String> =
        setOf(
            THEME_KEY,
            REDUCE_MOTION_KEY,
            "homepage",
            "editor.indent",
            "editor.wrap",
            "editor.autosave-delay",
            "new-notes.location",
            "new-notes.folder",
            "new-notes.link-format",
            "new-notes.link-path",
            "attachments.folder",
            "index.exclude",
            "tasks.done-date",
            "tasks.cancelled-date",
            "tasks.recurrence-position",
            "daily-notes.folder",
            "daily-notes.format",
            "daily-notes.template",
            "weekly-notes.folder",
            "weekly-notes.format",
            "weekly-notes.template",
            "monthly-notes.folder",
            "monthly-notes.format",
            "monthly-notes.template",
            "templates.folder",
            "templates.default",
            "history.interval",
            "history.keep-days",
            "history.max-mb",
        )

    /**
     * Popisy, které na Androidu platí jinak než na počítači: téma se ukládá na zařízení (ne do
     * `theme.toml`, vlastní barvy Android nemá) a domovskou poznámku otevře vault po otevření
     * (volba „Při spuštění otevřít“ je jen na počítači). Ostatní popisy jsou z jádra.
     */
    val DESCRIPTIONS: Map<String, Int> =
        mapOf(
            THEME_KEY to R.string.settings_theme_desc_android,
            "homepage" to R.string.settings_homepage_desc_android,
        )

    /** Moduly s vlastní stránkou na Androidu i bez voleb ve schématu (synchronizace). */
    val MODULE_PAGES: Set<String> = setOf(ModuleIds.SYNC)

    /** Ukazuje se volba [setting] na Androidu? */
    fun visible(setting: SchemaSetting): Boolean =
        setting.key in KEYS && (setting.section in SECTIONS || setting.section in ModuleIds.ON_ANDROID)

    /** Volby schématu, které Android ukazuje, v pořadí jádra. */
    fun settings(schema: SettingsSchema): List<SchemaSetting> = schema.settings.filter(::visible)

    /** Oddíly skupiny Samar na Androidu (id, název z jádra). */
    fun sections(schema: SettingsSchema): List<Pair<String, String>> =
        SECTIONS.mapNotNull { id -> schema.sections.firstOrNull { it.id == id }?.let { id to it.name } }

    /**
     * Moduly s vlastní položkou v navigaci: moduly Androidu, které tu mají volby nebo vlastní
     * stránku, v pořadí jádra (jako počítač ukazuje moduly s volbami).
     */
    fun navModules(schema: SettingsSchema, modules: List<ModuleInfo>): List<ModuleInfo> {
        val withSettings = settings(schema).map { it.section }.toSet()
        return modules.filter { it.id in ModuleIds.ON_ANDROID && (it.id in withSettings || it.id in MODULE_PAGES) }
    }

    /** Počet zapnutých a všech modulů Androidu pro „Moduly · N z M zapnuto“. */
    fun moduleCount(modules: List<ModuleInfo>): Pair<Int, Int> {
        val android = modules.filter { it.id in ModuleIds.ON_ANDROID }
        return android.count { it.enabled } to android.size
    }
}

/** Hodnoty voleb uložených na zařízení (téma a omezení animací). */
data class DeviceValues(val theme: String, val reduceMotion: Boolean)

/** Odkud je hodnota volby. */
enum class ValueSource { DEFAULT, GLOBAL, VAULT, DEVICE }

/**
 * Řádek volby pro zobrazení. [changed] = hodnota se liší od výchozí (pak „Změněno oproti výchozí
 * hodnotě.“ a „Vrátit výchozí“), [resetScope] = vrstva, ze které „Vrátit výchozí“ volbu odebere
 * (`null` u volby na zařízení).
 */
data class OptionRow(
    val setting: SchemaSetting,
    val value: JsonPrimitive,
    val source: ValueSource,
) {
    val key: String get() = setting.key
    val device: Boolean get() = setting.key in AndroidSettings.DEVICE_KEYS
    val changed: Boolean get() = !sameValue(value, setting.default)
    val resetScope: ConfigScope?
        get() =
            when (source) {
                ValueSource.VAULT -> ConfigScope.VAULT
                ValueSource.GLOBAL -> ConfigScope.GLOBAL
                else -> null
            }

    /** Dotýká se volby přepínač „tento vault / všechny vaulty“? */
    val scoped: Boolean get() = !device && !setting.globalOnly
}

/** Stejná hodnota bez ohledu na zápis čísla (`5` × `5.0`) a uvozovky. */
internal fun sameValue(a: JsonPrimitive, b: JsonPrimitive): Boolean =
    when {
        a.isString || b.isString -> a.isString && b.isString && a.content == b.content
        a.booleanOrNull != null || b.booleanOrNull != null -> a.booleanOrNull == b.booleanOrNull
        else -> a.longOrNull == b.longOrNull
    }

/** Řádek z volby schématu; volby na zařízení berou hodnotu z [device]. */
fun rowOf(setting: SchemaSetting, device: DeviceValues): OptionRow =
    when (setting.key) {
        AndroidSettings.THEME_KEY -> OptionRow(setting, JsonPrimitive(device.theme), ValueSource.DEVICE)
        AndroidSettings.REDUCE_MOTION_KEY -> OptionRow(setting, JsonPrimitive(device.reduceMotion), ValueSource.DEVICE)
        else ->
            OptionRow(
                setting,
                setting.value,
                when (setting.source) {
                    "vault" -> ValueSource.VAULT
                    "global" -> ValueSource.GLOBAL
                    else -> ValueSource.DEFAULT
                },
            )
    }

/** Řádky oddílu [section] (oddíl Samaru nebo id modulu). */
fun rowsOf(schema: SettingsSchema, section: String, device: DeviceValues): List<OptionRow> =
    AndroidSettings.settings(schema).filter { it.section == section }.map { rowOf(it, device) }

/** Vrstva, do které se volba zapíše: volby jen globální vždy globálně, jinak podle přepínače. */
fun writeScope(setting: SchemaSetting, selected: ConfigScope): ConfigScope =
    if (setting.globalOnly) ConfigScope.GLOBAL else selected

/** Krok tlačítek − a + podle rozsahu (0–8 po 1, 0–3000 po 10, 200–60000 po 100), jako počítač. */
fun stepOf(min: Long, max: Long): Long {
    val span = (max - min).coerceAtLeast(1)
    var digits = 0
    var rest = span
    while (rest >= 10) {
        rest /= 10
        digits++
    }
    var step = 1L
    repeat((digits - 2).coerceAtLeast(0)) { step *= 10 }
    return step
}

/** Hodnota o krok výš nebo níž, v mezích volby. */
fun stepped(value: Long, delta: Long, min: Long, max: Long): Long = (value + delta).coerceIn(min, max)

/** Výsledek ověření textu z pole volby. */
sealed interface OptionInput {
    data class Valid(val value: JsonPrimitive) : OptionInput

    data class OutOfRange(val min: Long, val max: Long) : OptionInput
}

/** Ověří text z pole volby [setting] (`int` v mezích, jinak text). */
fun parseOption(setting: SchemaSetting, text: String): OptionInput {
    if (setting.kind != "int") return OptionInput.Valid(JsonPrimitive(text.trim()))
    val min = setting.min ?: Long.MIN_VALUE
    val max = setting.max ?: Long.MAX_VALUE
    val number = text.trim().toLongOrNull()
    return if (number == null || number < min || number > max) OptionInput.OutOfRange(min, max) else OptionInput.Valid(JsonPrimitive(number))
}

/** Výsledky hledání v Nastavení. */
data class SearchHits(
    val settings: List<SchemaSetting> = emptyList(),
    val modules: List<ModuleInfo> = emptyList(),
    val sections: List<String> = emptyList(),
) {
    val isEmpty: Boolean get() = settings.isEmpty() && modules.isEmpty() && sections.isEmpty()
}

/**
 * Hledání podle názvu, popisu i klíče (malá písmena), jako na počítači; jen ve volbách, oddílech
 * a modulech, které Android ukazuje. Prázdný dotaz = nic.
 */
fun searchSettings(query: String, schema: SettingsSchema, modules: List<ModuleInfo>): SearchHits {
    val needle = query.trim().lowercase()
    if (needle.isEmpty()) return SearchHits()
    fun matches(vararg texts: String) = texts.any { it.lowercase().contains(needle) }
    return SearchHits(
        settings = AndroidSettings.settings(schema).filter { matches(it.label, it.description, it.key) },
        modules = modules.filter { it.id in ModuleIds.ON_ANDROID && matches(it.name, it.description, it.id) },
        sections = AndroidSettings.sections(schema).filter { (id, name) -> matches(name, id) }.map { it.first },
    )
}

/** Název oddílu: oddíl Samaru, modul, nebo „Všechny moduly“ ([allModules]). */
fun sectionTitle(id: String, schema: SettingsSchema, modules: List<ModuleInfo>, allModules: String): String =
    when (id) {
        AndroidSettings.ALL_MODULES -> allModules
        else -> schema.sections.firstOrNull { it.id == id }?.name ?: modules.firstOrNull { it.id == id }?.name ?: id
    }

/** Má oddíl živý náhled? */
fun hasPreview(schema: SettingsSchema, section: String?): Boolean = section != null && section in schema.previewSections

/**
 * Oddíl pro cíl navigace z dřívějších podstránek (`Route.SettingsPage`): `templates` (Vložení
 * šablony), `tasks`, `periodic`, `vault`; ostatní id jsou stejná jako oddíly.
 */
fun sectionOfPage(page: String?): String? =
    when (page) {
        null, "" -> null
        "vault" -> AndroidSettings.GENERAL
        "periodic" -> ModuleIds.DAILY_NOTES
        else -> page
    }
