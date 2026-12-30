//! Nastavení: čtení vrstev `config.toml` a zápis jedné volby (ADR 0010).
//!
//! Schéma voleb (oddíly, názvy, typy, výchozí hodnoty) je sdílené s počítačem (`samar-settings`)
//! a Kotlin ho dostává přes `settingsSchema` i s platnými hodnotami; jádro čte a zapisuje hodnoty
//! se zachováním komentářů (`samar_core::settings::write_value`). Volby synchronizace (`sync.*`)
//! se čtou jen z globální vrstvy (ADR 0038), stejně jako na desktopu.
//!
//! Význam voleb, které aplikace používá (prodleva uložení, zalamování, domovská poznámka,
//! umístění nových poznámek), vyhodnocuje jádro stejnými funkcemi jako desktop
//! (`samar_core::VaultConfig`), aby se Kotlin a desktop nerozešly v mezích a výchozích hodnotách.

use samar_core::NewNoteLocation;
use samar_core::settings::{Kind, Source, Value, write_value};

use crate::dto::{
    EditorOptions, SchemaChoiceDto, SchemaSectionDto, SchemaSettingDto, SettingsSchemaDto,
};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};

/// `readConfig()`: vrstva `vault`, `global` nebo `merged` jako JSON objekt.
pub fn read_config(state: &VaultState, scope: &str) -> FfiResult<serde_json::Value> {
    let loaded = lock(&state.config);
    let table = match scope {
        "vault" => loaded.layers.vault.clone(),
        "global" => loaded.layers.global.clone(),
        "merged" => loaded.layers.merged(),
        other => {
            return Err(FfiError::invalid(format!(
                "Neznámá vrstva nastavení „{other}“ (vault, global, merged)."
            )));
        }
    };
    serde_json::to_value(&table)
        .map_err(|error| FfiError::internal(format!("Nastavení nejde převést na JSON: {error}")))
}

/// Hodnota volby z JSON: `true`/`false`, celé číslo, řetězec; `null` = odebrat (výchozí).
fn value_of(json: &serde_json::Value) -> FfiResult<Option<Value>> {
    match json {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::Bool(flag) => Ok(Some(Value::Bool(*flag))),
        serde_json::Value::Number(number) => number
            .as_i64()
            .map(|n| Some(Value::Int(n)))
            .ok_or_else(|| FfiError::invalid(format!("Volba musí být celé číslo, ne {number}."))),
        serde_json::Value::String(text) => Ok(Some(Value::Text(text.clone()))),
        other => Err(FfiError::invalid(format!(
            "Volba nemůže mít hodnotu {other} (jen bool, celé číslo, text, null)."
        ))),
    }
}

/// `writeSetting()`: zapíše volbu `key` (cesta s tečkami, `tasks.done-date`) do vrstvy `vault`
/// nebo `global`, znovu načte nastavení a vrátí varování.
pub fn write_setting(
    state: &VaultState,
    scope: &str,
    key: &str,
    value: &serde_json::Value,
) -> FfiResult<Vec<String>> {
    let path = match scope {
        "vault" => state.vault.config_file(),
        "global" => state.global_config.clone(),
        other => {
            return Err(FfiError::invalid(format!(
                "Do vrstvy „{other}“ nejde zapisovat (vault, global)."
            )));
        }
    };
    if key.trim().is_empty() {
        return Err(FfiError::invalid("Chybí klíč volby."));
    }
    if scope == "vault" && key == "files.delete-to" && value.as_str() == Some("direct") {
        return Err(FfiError::invalid(
            "Přímé mazání jde zapnout jen v rozsahu „Všechny vaulty“.",
        ));
    }
    let value = value_of(value)?;
    write_value(&path, key, value.as_ref())
        .map_err(|error| FfiError::new(ErrorCode::Config, error))?;
    Ok(state.reload_config())
}

/// `editorOptions()`: odsazení, zalamování a prodleva automatického uložení ze sloučeného
/// nastavení (vault má přednost před globální vrstvou). Meze a výchozí hodnoty jako na desktopu
/// (`VaultConfig::indent_spaces`, `wrap_lines`, `autosave_delay`).
pub fn editor_options(state: &VaultState) -> EditorOptions {
    let loaded = lock(&state.config);
    let config = &loaded.config;
    EditorOptions {
        indent: config.indent_spaces(),
        wrap: config.wrap_lines(),
        autosave_delay_ms: u64::try_from(config.autosave_delay().as_millis()).unwrap_or(1000),
    }
}

/// `homepage()`: domovská poznámka (`homepage`, `.md` se doplní), jen když ten soubor existuje;
/// jinak `None`. Stejně jako desktop při otevření vaultu (`VaultConfig::homepage_note`).
pub fn homepage(state: &VaultState) -> Option<String> {
    lock(&state.config).config.homepage_note(&state.vault)
}

/// `newNoteFolder()`: složka (cesta od kořene, `""` = kořen) pro novou poznámku nebo složku
/// založenou mimo kontextové menu stromu, podle `[new-notes] location` a `folder`; bez nich podle
/// `.obsidian/app.json`. `current` = cesta aktivní poznámky pro volbu `current` (bez ní kořen).
/// Chybějící pevnou složku založí až `createNote`/`createFolder` (zakládají i rodiče).
pub fn new_note_folder(state: &VaultState, current: Option<&str>) -> String {
    let location = lock(&state.config)
        .config
        .new_note_location_in(&state.vault);
    match location {
        NewNoteLocation::Root => String::new(),
        NewNoteLocation::Current => current
            .map(|path| path.trim_matches('/'))
            .and_then(|path| path.rsplit_once('/'))
            .map(|(parent, _)| parent.to_owned())
            .unwrap_or_default(),
        NewNoteLocation::Folder(folder) => folder,
    }
}

/// Hodnota volby jako JSON (bool, číslo, text).
fn json_of(value: &Value) -> serde_json::Value {
    match value {
        Value::Bool(flag) => serde_json::Value::Bool(*flag),
        Value::Int(number) => serde_json::Value::from(*number),
        Value::Text(text) => serde_json::Value::String(text.clone()),
    }
}

/// `settingsSchema()`: oddíly a volby ze sdíleného schématu (`samar_settings`, stejné jako okno
/// Nastavení na počítači) s platnou hodnotou a jejím původem. Hodnotu počítá jádro stejně jako
/// počítač: vault má přednost před globální vrstvou, volby jen globální (`global_only`) se čtou
/// jen z globální vrstvy, neplatná hodnota v souboru = výchozí. Volby vzhledu `theme.*` patří na
/// počítači do `theme.toml`; tady mají výchozí hodnotu (Android drží téma na zařízení).
pub fn settings_schema(state: &VaultState) -> SettingsSchemaDto {
    let loaded = lock(&state.config);
    let settings = samar_settings::full_schema()
        .into_iter()
        .map(|setting| {
            let (value, source) = if setting.key.starts_with(samar_settings::THEME_PREFIX) {
                (setting.default.clone(), Source::Default)
            } else if samar_settings::global_only(setting.key) {
                loaded.layers.global_value(&setting)
            } else {
                loaded.layers.value(&setting)
            };
            let (kind, min, max, choices) = match setting.kind {
                Kind::Bool => ("bool", None, None, Vec::new()),
                Kind::Int { min, max } => ("int", Some(min), Some(max), Vec::new()),
                // Pro dotykové zařízení je to číslo od nuly; hodnotu pod minimem odmítne zápis.
                Kind::AutoInt { max, .. } => ("int", Some(0), Some(max), Vec::new()),
                Kind::Text => ("text", None, None, Vec::new()),
                Kind::Choice(choices) => (
                    "choice",
                    None,
                    None,
                    choices
                        .iter()
                        .map(|(value, label)| SchemaChoiceDto {
                            value: (*value).to_owned(),
                            label: samar_settings::touch_choice(setting.key, value)
                                .unwrap_or(label)
                                .to_owned(),
                        })
                        .collect(),
                ),
            };
            let unit = samar_settings::display_unit(setting.key);
            SchemaSettingDto {
                key: setting.key.to_owned(),
                section: setting.section.to_owned(),
                label: setting.label.to_owned(),
                // Dotykové zařízení: popis bez myši a touchpadu (jediné místo v `samar-settings`).
                description: samar_settings::touch_description(setting.key)
                    .unwrap_or(setting.description)
                    .to_owned(),
                kind: kind.to_owned(),
                min,
                max,
                unit: unit.map(|unit| unit.suffix.to_owned()),
                unit_scale: unit.map(|unit| unit.scale),
                step: unit.and_then(|unit| unit.step),
                choices,
                default: json_of(&setting.default),
                value: json_of(&value),
                source: match source {
                    Source::Default => "default",
                    Source::Global => "global",
                    Source::Vault => "vault",
                }
                .to_owned(),
                global_only: samar_settings::global_only(setting.key),
            }
        })
        .collect();
    SettingsSchemaDto {
        sections: samar_settings::SECTIONS
            .iter()
            .map(|(id, name)| SchemaSectionDto {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
            })
            .collect(),
        preview_sections: samar_settings::PREVIEW_SECTIONS
            .iter()
            .map(|id| (*id).to_owned())
            .collect(),
        preview_note: samar_settings::PREVIEW_NOTE.to_owned(),
        settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn settings_are_written_and_read_back() {
        let vault = TestVault::new(&[]);
        let value = serde_json::json!(false);
        write_setting(&vault.state, "vault", "tasks.done-date", &value).expect("zápis");
        let config = read_config(&vault.state, "vault").expect("čtení");
        assert_eq!(config["tasks"]["done-date"], serde_json::json!(false));
        write_setting(
            &vault.state,
            "global",
            "sync.url",
            &serde_json::json!("https://x.example"),
        )
        .expect("globální");
        let merged = read_config(&vault.state, "merged").expect("sloučené");
        assert_eq!(
            merged["sync"]["url"],
            serde_json::json!("https://x.example")
        );
        assert!(write_setting(&vault.state, "jinde", "a", &value).is_err());
        assert!(value_of(&serde_json::json!([1])).is_err());
    }

    #[test]
    fn editor_options_have_desktop_defaults_and_limits() {
        let vault = TestVault::new(&[]);
        assert_eq!(
            editor_options(&vault.state),
            EditorOptions {
                indent: 0,
                wrap: true,
                autosave_delay_ms: 1000,
            }
        );
        // Mobil zapisuje volby editoru do globální vrstvy; hodnota mimo meze se ořízne.
        let global = |key: &str, value: serde_json::Value| {
            write_setting(&vault.state, "global", key, &value).expect("zápis");
        };
        global("editor.autosave-delay", serde_json::json!(50));
        global("editor.wrap", serde_json::json!(false));
        global("editor.indent", serde_json::json!(12));
        assert_eq!(
            editor_options(&vault.state),
            EditorOptions {
                indent: 8,
                wrap: false,
                autosave_delay_ms: 200,
            }
        );
        global("editor.autosave-delay", serde_json::json!(2500));
        assert_eq!(editor_options(&vault.state).autosave_delay_ms, 2500);
    }

    #[test]
    fn homepage_needs_an_existing_note() {
        let vault = TestVault::new(&[("Domov.md", "# Domov")]);
        assert_eq!(homepage(&vault.state), None);
        let set = |value: &str| {
            write_setting(&vault.state, "vault", "homepage", &serde_json::json!(value))
                .expect("zápis");
        };
        set("Domov");
        assert_eq!(homepage(&vault.state).as_deref(), Some("Domov.md"));
        set("Domov.md");
        assert_eq!(homepage(&vault.state).as_deref(), Some("Domov.md"));
        set("Chybí");
        assert_eq!(homepage(&vault.state), None);
    }

    #[test]
    fn new_notes_go_where_the_location_says() {
        let vault = TestVault::new(&[]);
        let set = |key: &str, value: &str| {
            write_setting(&vault.state, "vault", key, &serde_json::json!(value)).expect("zápis");
        };
        // Výchozí: kořen, i když je otevřená poznámka ve složce.
        assert_eq!(new_note_folder(&vault.state, Some("Projekty/a.md")), "");
        set("new-notes.location", "current");
        assert_eq!(
            new_note_folder(&vault.state, Some("Projekty/Web/a.md")),
            "Projekty/Web"
        );
        assert_eq!(new_note_folder(&vault.state, Some("a.md")), "");
        assert_eq!(new_note_folder(&vault.state, None), "");
        set("new-notes.location", "folder");
        set("new-notes.folder", "/Inbox/");
        assert_eq!(
            new_note_folder(&vault.state, Some("Projekty/a.md")),
            "Inbox"
        );
        // Pevná složka s `..` nebo prázdná = kořen (jako desktop).
        set("new-notes.folder", "../mimo");
        assert_eq!(new_note_folder(&vault.state, None), "");
    }

    #[test]
    fn schema_has_sections_values_and_sources() {
        let vault = TestVault::new(&[]);
        let schema = settings_schema(&vault.state);
        assert_eq!(schema.sections.len(), samar_settings::SECTIONS.len());
        assert_eq!(schema.sections[0].id, "general");
        assert_eq!(schema.preview_sections, vec!["appearance", "editor"]);
        assert!(schema.preview_note.starts_with("# Základy"));
        let find = |schema: &SettingsSchemaDto, key: &str| {
            schema
                .settings
                .iter()
                .find(|s| s.key == key)
                .cloned()
                .expect("volba ve schématu")
        };
        // Výchozí hodnota, typ a meze.
        let indent = find(&schema, "editor.indent");
        assert_eq!(indent.kind, "int");
        assert_eq!((indent.min, indent.max), (Some(0), Some(8)));
        assert_eq!(indent.value, serde_json::json!(0));
        assert_eq!(indent.source, "default");
        // Prodleva uložení je v milisekundách, ukazuje se v sekundách; minuty mají jen příponu.
        assert_eq!(
            (indent.unit, indent.unit_scale, indent.step),
            (None, None, None)
        );
        let delay = find(&schema, "editor.autosave-delay");
        assert_eq!((delay.min, delay.max), (Some(200), Some(60_000)));
        assert_eq!(delay.value, serde_json::json!(1000));
        assert_eq!(
            (delay.unit.as_deref(), delay.unit_scale, delay.step),
            (Some("s"), Some(1000), Some(500))
        );
        let interval = find(&schema, "history.interval");
        assert_eq!(
            (interval.unit.as_deref(), interval.unit_scale, interval.step),
            (Some("min"), Some(1), None)
        );
        let recurrence = find(&schema, "tasks.recurrence-position");
        assert_eq!(recurrence.section, "tasks");
        assert_eq!(recurrence.choices[0].value, "above");
        assert!(find(&schema, "sync.url").global_only);
        // Zápis do vaultu a do globální vrstvy, vault má přednost.
        write_setting(
            &vault.state,
            "global",
            "editor.wrap",
            &serde_json::json!(false),
        )
        .expect("globální");
        let schema = settings_schema(&vault.state);
        let wrap = find(&schema, "editor.wrap");
        assert_eq!(
            (wrap.value.clone(), wrap.source.as_str()),
            (serde_json::json!(false), "global")
        );
        write_setting(
            &vault.state,
            "vault",
            "editor.wrap",
            &serde_json::json!(true),
        )
        .expect("vault");
        let wrap = find(&settings_schema(&vault.state), "editor.wrap");
        assert_eq!(
            (wrap.value.clone(), wrap.source.as_str()),
            (serde_json::json!(true), "vault")
        );
        // Vrácení výchozí: odebrání z vrstvy, odkud hodnota je.
        write_setting(
            &vault.state,
            "vault",
            "editor.wrap",
            &serde_json::Value::Null,
        )
        .expect("vrácení");
        write_setting(
            &vault.state,
            "global",
            "editor.wrap",
            &serde_json::Value::Null,
        )
        .expect("vrácení");
        let wrap = find(&settings_schema(&vault.state), "editor.wrap");
        assert_eq!(
            (wrap.value, wrap.source.as_str()),
            (serde_json::json!(true), "default")
        );
        // Volba jen globální: hodnota z vaultu se ignoruje.
        write_setting(
            &vault.state,
            "vault",
            "sync.interval",
            &serde_json::json!(5),
        )
        .expect("vault");
        let interval = find(&settings_schema(&vault.state), "sync.interval");
        assert_eq!(interval.source, "default");
        // Neplatná hodnota v souboru = výchozí.
        write_setting(
            &vault.state,
            "vault",
            "editor.indent",
            &serde_json::json!(99),
        )
        .expect("zápis");
        let indent = find(&settings_schema(&vault.state), "editor.indent");
        assert_eq!(
            (indent.value, indent.source.as_str()),
            (serde_json::json!(0), "default")
        );
    }

    #[test]
    fn new_notes_follow_obsidian_without_samar_settings() {
        let vault = TestVault::new(&[(
            ".obsidian/app.json",
            r#"{"newFileLocation":"folder","newFileFolderPath":"Doručené"}"#,
        )]);
        assert_eq!(new_note_folder(&vault.state, None), "Doručené");
    }
}
