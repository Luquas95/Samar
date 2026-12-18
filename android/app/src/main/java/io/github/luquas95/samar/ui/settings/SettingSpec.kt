package io.github.luquas95.samar.ui.settings

import androidx.annotation.StringRes
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ConfigScope
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull

/** Volba výběru: [wire] = hodnota v `config.toml`, [label] = popisek. */
data class SettingChoice(val wire: String, @StringRes val label: Int)

/** Typ volby (ADR 0010): podle něj se generuje řádek v Nastavení a ověřuje vstup. */
sealed interface SettingKind {
    data object Bool : SettingKind

    data object Text : SettingKind

    data class Int(val min: kotlin.Int, val max: kotlin.Int) : SettingKind

    data class Choice(val options: List<SettingChoice>) : SettingKind
}

/** Oddíl Nastavení (pořadí = pořadí zobrazení). */
enum class SettingSection(@StringRes val title: Int) {
    EDITOR(R.string.settings_section_editor),
    FILES(R.string.settings_section_files),
    TASKS(R.string.settings_section_tasks),
    PERIODIC(R.string.settings_section_periodic),
    TEMPLATES(R.string.settings_section_templates),
}

/**
 * Jedna volba mobilní verze. [key] je cesta v `config.toml` (stejná jako na desktopu,
 * `crates/samar-app/src/app/modules.rs` a `settings.rs`), [scope] vrstva, do které se zapisuje:
 * VAULT = `.samar/config.toml` vaultu (platí na všech zařízeních), GLOBAL = jen toto zařízení.
 */
data class SettingSpec(
    val key: String,
    val scope: ConfigScope,
    val section: SettingSection,
    val kind: SettingKind,
    @StringRes val label: Int,
    @StringRes val description: Int,
    val default: JsonPrimitive,
)

/** Hodnota volby pro zobrazení. */
sealed interface SettingValue {
    data class Bool(val value: Boolean) : SettingValue

    data class Text(val value: String) : SettingValue

    data class Int(val value: Long) : SettingValue
}

/** Výsledek ověření vstupu z textového pole. */
sealed interface ParsedInput {
    data class Valid(val value: JsonElement) : ParsedInput

    /** Číslo mimo rozsah nebo neplatné. */
    data class OutOfRange(val min: Int, val max: Int) : ParsedInput

    /** Hodnota mimo nabídku. */
    data object Invalid : ParsedInput
}

/** Schéma voleb pro mobil. UI Nastavení se z něj generuje. */
object SettingsSchema {
    private fun bool(value: Boolean) = JsonPrimitive(value)

    private fun text(value: String) = JsonPrimitive(value)

    private fun int(value: Int) = JsonPrimitive(value)

    private fun periodic(prefix: String, defaultFormat: String, labels: IntArray): List<SettingSpec> =
        listOf(
            SettingSpec("$prefix.folder", ConfigScope.VAULT, SettingSection.PERIODIC, SettingKind.Text, labels[0], labels[1], text("")),
            SettingSpec("$prefix.format", ConfigScope.VAULT, SettingSection.PERIODIC, SettingKind.Text, labels[2], labels[3], text(defaultFormat)),
            SettingSpec("$prefix.template", ConfigScope.VAULT, SettingSection.PERIODIC, SettingKind.Text, labels[4], labels[5], text("")),
        )

    val all: List<SettingSpec> =
        listOf(
            // Editor: jen toto zařízení (na telefonu se píše jinak než na desktopu).
            SettingSpec(
                "editor.autosave-delay", ConfigScope.GLOBAL, SettingSection.EDITOR, SettingKind.Int(200, 60_000),
                R.string.settings_editor_autosave, R.string.settings_editor_autosave_desc, int(1000),
            ),
            SettingSpec(
                "editor.indent", ConfigScope.GLOBAL, SettingSection.EDITOR, SettingKind.Int(0, 8),
                R.string.settings_editor_indent, R.string.settings_editor_indent_desc, int(0),
            ),
            SettingSpec(
                "editor.wrap", ConfigScope.GLOBAL, SettingSection.EDITOR, SettingKind.Bool,
                R.string.settings_editor_wrap, R.string.settings_editor_wrap_desc, bool(true),
            ),
            // Soubory vaultu.
            SettingSpec(
                "homepage", ConfigScope.VAULT, SettingSection.FILES, SettingKind.Text,
                R.string.settings_files_homepage, R.string.settings_files_homepage_desc, text(""),
            ),
            SettingSpec(
                "new-notes.location", ConfigScope.VAULT, SettingSection.FILES,
                SettingKind.Choice(
                    listOf(
                        SettingChoice("root", R.string.settings_files_location_root),
                        SettingChoice("current", R.string.settings_files_location_current),
                        SettingChoice("folder", R.string.settings_files_location_folder),
                    ),
                ),
                R.string.settings_files_location, R.string.settings_files_location_desc, text("root"),
            ),
            SettingSpec(
                "new-notes.folder", ConfigScope.VAULT, SettingSection.FILES, SettingKind.Text,
                R.string.settings_files_folder, R.string.settings_files_folder_desc, text(""),
            ),
            SettingSpec(
                "attachments.folder", ConfigScope.VAULT, SettingSection.FILES, SettingKind.Text,
                R.string.settings_files_attachments, R.string.settings_files_attachments_desc, text(""),
            ),
            SettingSpec(
                "index.exclude", ConfigScope.VAULT, SettingSection.FILES, SettingKind.Text,
                R.string.settings_files_exclude, R.string.settings_files_exclude_desc, text(""),
            ),
            // Úkoly.
            SettingSpec(
                "tasks.done-date", ConfigScope.VAULT, SettingSection.TASKS, SettingKind.Bool,
                R.string.settings_tasks_done_date, R.string.settings_tasks_done_date_desc, bool(true),
            ),
            SettingSpec(
                "tasks.cancelled-date", ConfigScope.VAULT, SettingSection.TASKS, SettingKind.Bool,
                R.string.settings_tasks_cancelled_date, R.string.settings_tasks_cancelled_date_desc, bool(true),
            ),
            SettingSpec(
                "tasks.recurrence-position", ConfigScope.VAULT, SettingSection.TASKS,
                SettingKind.Choice(
                    listOf(
                        SettingChoice("above", R.string.settings_tasks_recurrence_above),
                        SettingChoice("below", R.string.settings_tasks_recurrence_below),
                    ),
                ),
                R.string.settings_tasks_recurrence, R.string.settings_tasks_recurrence_desc, text("above"),
            ),
        ) +
            periodic(
                "daily-notes", "YYYY-MM-DD",
                intArrayOf(
                    R.string.settings_daily_folder, R.string.settings_daily_folder_desc,
                    R.string.settings_daily_format, R.string.settings_daily_format_desc,
                    R.string.settings_daily_template, R.string.settings_daily_template_desc,
                ),
            ) +
            periodic(
                "weekly-notes", "GGGG-[W]WW",
                intArrayOf(
                    R.string.settings_weekly_folder, R.string.settings_weekly_folder_desc,
                    R.string.settings_weekly_format, R.string.settings_weekly_format_desc,
                    R.string.settings_weekly_template, R.string.settings_weekly_template_desc,
                ),
            ) +
            periodic(
                "monthly-notes", "YYYY-MM",
                intArrayOf(
                    R.string.settings_monthly_folder, R.string.settings_monthly_folder_desc,
                    R.string.settings_monthly_format, R.string.settings_monthly_format_desc,
                    R.string.settings_monthly_template, R.string.settings_monthly_template_desc,
                ),
            ) +
            listOf(
                SettingSpec(
                    "templates.folder", ConfigScope.VAULT, SettingSection.TEMPLATES, SettingKind.Text,
                    R.string.settings_templates_folder, R.string.settings_templates_folder_desc, text(".samar/templates"),
                ),
                SettingSpec(
                    "templates.default", ConfigScope.VAULT, SettingSection.TEMPLATES, SettingKind.Text,
                    R.string.settings_templates_default, R.string.settings_templates_default_desc, text(""),
                ),
            )

    fun byKey(key: String): SettingSpec? = all.firstOrNull { it.key == key }
}

/** Hodnota na cestě [key] (`tasks.done-date` → `{"tasks":{"done-date":…}}`); `null` = nenastaveno. */
fun lookup(config: JsonObject, key: String): JsonElement? {
    var node: JsonElement = config
    for (part in key.split('.')) {
        node = (node as? JsonObject)?.get(part) ?: return null
    }
    return node.takeUnless { it is JsonNull }
}

/** Je volba [key] zapsaná ve vrstvě [layer]? */
fun isSet(layer: JsonObject, key: String): Boolean = lookup(layer, key) != null

/**
 * Hodnota volby pro zobrazení: z [merged] (výsledné nastavení), jinak výchozí. Hodnota jiného
 * typu (ruční úprava souboru) se ukáže jako výchozí, jádro ji hlásí ve varováních.
 */
fun valueOf(spec: SettingSpec, merged: JsonObject): SettingValue {
    val raw = lookup(merged, spec.key) as? JsonPrimitive
    return when (spec.kind) {
        SettingKind.Bool -> SettingValue.Bool(raw?.booleanOrNull ?: spec.default.booleanOrNull ?: false)
        is SettingKind.Int -> SettingValue.Int(raw?.takeUnless { it.isString }?.longOrNull ?: spec.default.longOrNull ?: 0L)
        SettingKind.Text -> SettingValue.Text(raw?.takeIf { it.isString }?.content ?: spec.default.content)
        is SettingKind.Choice -> {
            val stored = raw?.takeIf { it.isString }?.content
            val known = spec.kind.options.any { it.wire == stored }
            SettingValue.Text(if (known && stored != null) stored else spec.default.content)
        }
    }
}

/** Ověří vstup z pole pro volbu [spec] a převede ho na hodnotu pro `writeSetting`. */
fun parseInput(spec: SettingSpec, input: String): ParsedInput =
    when (val kind = spec.kind) {
        SettingKind.Bool ->
            when (input.trim().lowercase()) {
                "true" -> ParsedInput.Valid(JsonPrimitive(true))
                "false" -> ParsedInput.Valid(JsonPrimitive(false))
                else -> ParsedInput.Invalid
            }
        SettingKind.Text -> ParsedInput.Valid(JsonPrimitive(input.trim()))
        is SettingKind.Int -> {
            val number = input.trim().toIntOrNull()
            if (number == null || number < kind.min || number > kind.max) {
                ParsedInput.OutOfRange(kind.min, kind.max)
            } else {
                ParsedInput.Valid(JsonPrimitive(number))
            }
        }
        is SettingKind.Choice ->
            if (kind.options.any { it.wire == input }) ParsedInput.Valid(JsonPrimitive(input)) else ParsedInput.Invalid
    }

/** Text hodnoty do textového pole. */
fun inputOf(value: SettingValue): String =
    when (value) {
        is SettingValue.Bool -> value.value.toString()
        is SettingValue.Int -> value.value.toString()
        is SettingValue.Text -> value.value
    }
