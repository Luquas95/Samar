//! Okno Nastavení (Ctrl+,, ADR 0010): generuje se ze schématu voleb jádra a zapnutých modulů.
//!
//! Sekce Obecné, Editor, Vzhled, Zkratky, Moduly, Šablony, Soubory, Seznamy, O aplikaci a sekce
//! zapnutých modulů, které mají volby. Hledání prochází popisky, popisy a klíče všech voleb.
//! Změna se hned zapíše do `config.toml` (vaultu, nebo globálního) přes `toml_edit`
//! a konfigurace se přenačte; „Výchozí“ volbu ze souboru odebere. Zkratky mají vlastní editor
//! s detekcí kolizí, moduly přepínače s popisem a závislostmi, Seznamy (`BLOCKS`) upravují
//! seznamové volby jako text TOML.

use std::collections::{BTreeMap, HashMap};

use iced::widget::{
    Space, button, column, container, mouse_area, pick_list, row, scrollable, text, text_input,
};
use iced::{Element, Length};
use samar_core::Shortcut;
use samar_core::settings::{Kind, Setting, Source, Value, lookup, validate, write_value};

use super::modules::ModuleToggle;
use super::{Message, Samar, keys};
use crate::style;

/// Předpona voleb, které se zapisují do `theme.toml` místo `config.toml`.
const THEME_PREFIX: &str = "theme.";

/// Pevné sekce okna (id, název).
const SECTIONS: [(&str, &str); 9] = [
    ("general", "Obecné"),
    ("editor", "Editor"),
    ("appearance", "Vzhled"),
    ("keys", "Zkratky"),
    ("modules", "Moduly"),
    ("templates", "Šablony"),
    ("files", "Soubory"),
    ("lists", "Seznamy"),
    ("about", "O aplikaci"),
];

/// Volby se seznamem položek, které se upravují jako TOML: klíč, název a popis s ukázkou.
pub(crate) const BLOCKS: &[(&str, &str, &str)] = &[
    (
        "toolbar.item",
        "Lišta poznámky",
        "Tlačítka lišty nad poznámkou, např. [[toolbar.item]] action = \"save\", label = \"Uložit\".",
    ),
    (
        "editor.rule",
        "Režim editoru podle složky",
        "Např. [[editor.rule]] folder = \"Deník\", mode = \"reading\".",
    ),
    (
        "templates.rule",
        "Šablona podle složky",
        "Např. [[templates.rule]] folder = \"Projekty\", template = \"Projekt\".",
    ),
    (
        "tasks.status",
        "Vlastní stavy úkolů",
        "Např. [[tasks.status]] symbol = \"/\", name = \"Rozpracováno\", kind = \"in-progress\".",
    ),
    (
        "extensions",
        "Oprávnění rozšíření",
        "Např. [extensions.název] read = true, write = false, network = false.",
    ),
];

const MODES: &[(&str, &str)] = &[
    ("live-preview", "Live Preview"),
    ("source", "Zdroj"),
    ("reading", "Čtení"),
];

const HIGHLIGHTS: &[(&str, &str)] = &[
    ("yellow", "Žlutá"),
    ("green", "Zelená"),
    ("orange", "Oranžová"),
    ("red", "Červená"),
    ("purple", "Fialová"),
    ("pink", "Růžová"),
    ("cyan", "Tyrkysová"),
    ("blue", "Modrá"),
    ("grey", "Šedá"),
];

/// Kam se zakládá nová poznámka (`[new-notes] location`).
const NEW_NOTE_LOCATIONS: &[(&str, &str)] = &[
    ("root", "Kořen vaultu"),
    ("current", "Složka aktivní poznámky"),
    ("folder", "Pevná složka"),
];

/// Popisky akcí jádra, které nemají příkaz v paletě.
const CORE_LABELS: [(&str, &str); 5] = [
    ("command-palette", "Paleta příkazů"),
    ("select-next", "Editor: vybrat další výskyt"),
    ("find-next", "Hledat další"),
    ("find-previous", "Hledat předchozí"),
    ("settings", "Nastavení…"),
];

/// Volby jádra.
/// Stahování obrázků z internetu (`![](https://…)`); výchozí vypnuto, jen v globálním nastavení.
pub(crate) fn images_network_setting() -> Setting {
    Setting {
        key: "images.network",
        section: "files",
        label: "Stahovat obrázky z internetu",
        description: "Obrázky s adresou http(s):// se stáhnou do cache a ukážou v poznámce. Platí jen v globálním nastavení, ne v config.toml vaultu. Vypnuto: ukazují se jen už stažené obrázky. Adresy v místní síti (localhost, 192.168.…, 10.…) se nestahují nikdy.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

/// Čísla řádků vlevo od editoru (ve zdroji i v Live Preview); výchozí vypnuto.
pub(crate) fn line_numbers_setting() -> Setting {
    Setting {
        key: "editor.line-numbers",
        section: "editor",
        label: "Čísla řádků",
        description: "Vlevo od textu se ukazují čísla řádků poznámky (ve zdroji i v Live Preview, ne v režimu čtení). Zalomený řádek má číslo jen jednou.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

pub(crate) fn core_schema() -> Vec<Setting> {
    let mut schema = vec![
        super::restore::restore_setting(),
        Setting {
            key: "homepage",
            section: "general",
            label: "Domovská poznámka",
            description: "Poznámka otevřená při startu (cesta od kořene vaultu, .md lze vynechat).",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "editor.mode",
            section: "editor",
            label: "Výchozí režim",
            description: "Režim, ve kterém se poznámky otevírají (pravidla [[editor.rule]] mají přednost).",
            kind: Kind::Choice(MODES),
            default: Value::Text("live-preview".to_owned()),
        },
        Setting {
            key: "new-notes.location",
            section: "files",
            label: "Nové poznámky",
            description: "Kam se zakládá nová poznámka z lišty, palety nebo Ctrl+N. Kontextové menu stromu zakládá vždy ve složce, na kterou se kliklo. Nenastavené = podle Obsidianu (.obsidian/app.json), jinak kořen.",
            kind: Kind::Choice(NEW_NOTE_LOCATIONS),
            default: Value::Text("root".to_owned()),
        },
        Setting {
            key: "new-notes.folder",
            section: "files",
            label: "Složka nových poznámek",
            description: "Cesta od kořene vaultu pro volbu „Pevná složka“; chybějící složka se založí.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "new-notes.link-format",
            section: "files",
            label: "Formát odkazů",
            description: "Jak Samar vkládá odkaz na poznámku nebo přílohu (např. po vyjmutí výběru do nové poznámky). Nenastavené = podle Obsidianu, jinak wikilink.",
            kind: Kind::Choice(&[
                ("wiki", "Wikilink [[Název]]"),
                ("markdown", "Markdown [Název](cesta.md)"),
            ]),
            default: Value::Text("wiki".to_owned()),
        },
        Setting {
            key: "new-notes.link-path",
            section: "files",
            label: "Cesta v odkazech",
            description: "Jak se ve vkládaném odkazu zapíše cesta. Nejkratší: jen název, je-li jednoznačný (Markdown odkaz vždy s cestou od kořene). Nenastavené = podle Obsidianu, jinak nejkratší.",
            kind: Kind::Choice(&[
                ("shortest", "Nejkratší"),
                ("relative", "Relativní k poznámce (../složka/x.md)"),
                ("absolute", "Od kořene vaultu"),
            ]),
            default: Value::Text("shortest".to_owned()),
        },
        images_network_setting(),
        Setting {
            key: "index.exclude",
            section: "files",
            label: "Vynechat z indexu",
            description: "Složky (cesty od kořene, oddělené čárkou), které se neindexují: nejsou v hledání, grafu ani Úkolech. Složka šablon a node_modules se vynechávají vždy.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "attachments.folder",
            section: "files",
            label: "Složka příloh",
            description: "Kam se ukládá obrázek ze schránky a soubor přetažený do poznámky. „/“ = kořen vaultu, „./“ = složka poznámky, „./Obrázky“ = její podsložka, jinak cesta od kořene. Prázdné = podle Obsidianu (.obsidian/app.json), jinak „Přílohy“.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "editor.indent",
            section: "editor",
            label: "Odsazení",
            description: "Kolik mezer vloží Tab; 0 = tabulátor.",
            kind: Kind::Int { min: 0, max: 8 },
            default: Value::Int(0),
        },
        Setting {
            key: "editor.line-width",
            section: "editor",
            label: "Šířka řádku",
            description: "Nejširší řádek textu v pixelech, editor se vycentruje; 0 = celá šířka panelu (méně než 200 také).",
            kind: Kind::Int { min: 0, max: 4000 },
            default: Value::Int(0),
        },
        Setting {
            key: "editor.wrap",
            section: "editor",
            label: "Zalamování řádků",
            description: "Dlouhé řádky, tabulky a bloky kódu se zalomí do šířky editoru. Vypnuté = řádky se nezalamují a editor roluje i do strany (Shift+kolečko, touchpad, posuvník dole).",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        line_numbers_setting(),
        Setting {
            key: "editor.autosave-delay",
            section: "editor",
            label: "Automatické uložení",
            description: "Za kolik milisekund po poslední úpravě se poznámka uloží (200–60000).",
            kind: Kind::Int {
                min: 200,
                max: 60_000,
            },
            default: Value::Int(1000),
        },
        Setting {
            key: "theme.preset",
            section: "appearance",
            label: "Téma",
            description: "Barvy rozhraní i poznámek; vlastní barvy níže je přepíšou. „Podle systému“ střídá Default a Dark podle světlého či tmavého vzhledu systému. Zapisuje se do theme.toml vaultu.",
            kind: Kind::Choice(samar_theme::PRESETS),
            default: Value::Text("default".to_owned()),
        },
        Setting {
            key: "theme.font.ui",
            section: "appearance",
            label: "Písmo rozhraní",
            description: "Název rodiny písma nainstalované v systému.",
            kind: Kind::Text,
            default: Value::Text("Figtree".to_owned()),
        },
        Setting {
            key: "theme.font.editor",
            section: "appearance",
            label: "Písmo editoru",
            description: "Název rodiny písma pro text poznámek.",
            kind: Kind::Text,
            default: Value::Text("Figtree".to_owned()),
        },
        Setting {
            key: "theme.font.size",
            section: "appearance",
            label: "Velikost písma",
            description: "Velikost písma rozhraní i editoru v pixelech.",
            kind: Kind::Int { min: 8, max: 40 },
            default: Value::Int(13),
        },
        Setting {
            key: "theme.colors.accent",
            section: "appearance",
            label: "Barva zvýraznění",
            description: "Aktivní prvky, odkazy a kurzor, zápis #rrggbb (prázdné = podle tématu).",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "theme.colors.fg",
            section: "appearance",
            label: "Barva textu",
            description: "Zápis #rrggbb (prázdné = podle tématu).",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "theme.colors.bg",
            section: "appearance",
            label: "Barva pozadí",
            description: "Zápis #rrggbb (prázdné = podle tématu).",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "formatting.colored-tags",
            section: "appearance",
            label: "Barevné tagy",
            description: "Každý tag má vlastní barvu odvozenou z názvu.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "formatting.default-highlight",
            section: "appearance",
            label: "Barva ==zvýraznění==",
            description: "Barva z palety tématu pro zvýraznění bez vlastní barvy.",
            kind: Kind::Choice(HIGHLIGHTS),
            default: Value::Text("yellow".to_owned()),
        },
    ];
    // Volby vzhledu v pohybu (ADR 0057).
    schema.extend(super::look::look_settings());
    schema
}

/// Kam se změny zapisují.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Scope {
    #[default]
    Vault,
    Global,
}

/// Zpráva okna Nastavení.
#[derive(Debug, Clone)]
pub(crate) enum SettingsMessage {
    Close,
    Section(&'static str),
    Search(String),
    Scope(Scope),
    /// Rozepsaný text pole (text, číslo).
    Draft(&'static str, String),
    /// Potvrzení pole (Enter).
    Commit(&'static str),
    /// Okamžitá změna (zaškrtávátko, výběr).
    Set(&'static str, Value),
    /// Návrat k výchozí hodnotě (odebrání ze souboru).
    Reset(&'static str),
    /// Úprava textu seznamové volby (`BLOCKS`) a její uložení.
    BlockEdit(&'static str, iced::widget::text_editor::Action),
    BlockSave(&'static str),
    KeyDraft(&'static str, String),
    KeyCommit(&'static str),
    KeyReset(&'static str),
    /// Nahrát zkratku akce stiskem (UX-06).
    KeyRecord(&'static str),
    Module(&'static str, bool),
}

/// Stav otevřeného okna.
#[derive(Debug, Clone, Default)]
pub(crate) struct SettingsWindow {
    section: &'static str,
    search: String,
    scope: Scope,
    drafts: HashMap<&'static str, String>,
    errors: HashMap<&'static str, String>,
    key_drafts: HashMap<&'static str, String>,
    /// Akce, jejíž zkratka se právě nahrává stiskem.
    recording: Option<&'static str>,
}

/// Volba pro pick_list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChoiceItem {
    value: &'static str,
    label: &'static str,
}

/// Šířka odkazů „Nahrát“ a „Výchozí“ za polem zkratky.
const KEY_LINK_WIDTH: f32 = 72.0;

impl std::fmt::Display for ChoiceItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

impl Samar {
    /// Celé schéma: jádro a zapnuté moduly.
    pub(crate) fn schema(&self) -> Vec<Setting> {
        let mut schema = core_schema();
        schema.extend(self.modules.settings().cloned());
        schema
    }

    pub(super) fn open_settings(&mut self) -> iced::Task<Message> {
        self.overlay = None;
        self.task_dialog = None;
        self.settings = Some(SettingsWindow {
            section: "general",
            scope: if self.workspace.is_some() {
                Scope::Vault
            } else {
                Scope::Global
            },
            ..SettingsWindow::default()
        });
        self.editor.set_suspended(true);
        iced::widget::operation::focus(search_id())
    }

    /// Varování k nastavení otevřeného vaultu: chyby souborů, migrace a neplatné hodnoty.
    pub(super) fn config_warnings(&self) -> Vec<String> {
        let Some(workspace) = &self.workspace else {
            return Vec::new();
        };
        let mut warnings: Vec<String> = workspace.config_warnings().to_vec();
        let merged = workspace.layers().merged();
        let schema: Vec<Setting> = core_schema()
            .into_iter()
            .chain(self.modules.all_settings().cloned())
            .collect();
        warnings.extend(validate(&schema, &merged));
        warnings
    }

    /// Přenačte nastavení z disku a promítne ho do celé aplikace (okno Nastavení, ruční úprava).
    pub(super) fn reload_config(&mut self) {
        let Some(workspace) = &mut self.workspace else {
            // Bez vaultu platí jen globální volby; vzhled v pohybu se převezme i tak.
            self.apply_look_settings();
            return;
        };
        workspace.reload_config();
        let options = workspace.index_options();
        if options != self.index_options {
            if let Some(indexer) = &self.indexer {
                indexer.configure(options.clone());
            }
            self.index_options = options;
        }
        let warnings = self.config_warnings();
        self.notice = None;
        self.load_modules();
        self.apply_vault_editor_mode();
        self.apply_vault_formatting();
        self.apply_vault_images();
        self.load_doc_options();
        // Otevřený tab Graf převezme změněné volby hned (#139).
        self.load_graph_options();
        self.load_keymap();
        self.load_bars();
        self.load_tasks();
        if let Some(workspace) = &self.workspace {
            self.time
                .pomodoro
                .set_settings(workspace.pomodoro_settings());
        }
        if !warnings.is_empty() {
            self.notice = Some(warnings.join(" "));
        }
    }

    /// Soubor, do kterého okno zapisuje.
    fn settings_target(&self, scope: Scope) -> Result<std::path::PathBuf, String> {
        let workspace = self
            .workspace
            .as_ref()
            .ok_or("Nastavení jde měnit jen s otevřeným vaultem.")?;
        let (global, vault) = workspace.config_files();
        match scope {
            Scope::Vault => Ok(vault),
            Scope::Global => global
                .map(ToOwned::to_owned)
                .ok_or_else(|| "Globální config.toml není k dispozici.".to_owned()),
        }
    }

    /// Zapíše volbu `path` (cesta v TOML); chyba se ukáže u položky `key`.
    fn write_setting(&mut self, key: &'static str, value: Option<&Value>) {
        self.write_setting_at(key, key, value);
    }

    fn write_setting_at(&mut self, key: &'static str, path: &str, value: Option<&Value>) {
        let Some(window) = &self.settings else {
            return;
        };
        if let Some(theme_key) = key.strip_prefix(THEME_PREFIX) {
            self.write_theme_setting(key, theme_key, value);
            return;
        }
        // Heslo jde do systémové klíčenky; v config.toml pak nezůstane (ADR 0047).
        let mut value = value;
        let mut keyring_note = None;
        if crate::secrets::is_secret(key) {
            let label = self
                .schema()
                .iter()
                .find(|s| s.key == key)
                .map_or(key, |s| s.label);
            match value {
                Some(Value::Text(secret)) if !secret.is_empty() => {
                    match crate::secrets::store(key, label, secret) {
                        Ok(()) => {
                            value = None;
                            keyring_note = Some("Uloženo do systémové klíčenky.".to_owned());
                        }
                        Err(error) => {
                            keyring_note =
                                Some(format!("{error} Heslo je v globálním config.toml."));
                        }
                    }
                }
                _ => {
                    let _ = crate::secrets::clear(key);
                }
            }
        }
        // Volby platné jen globálně se zapisují vždy do globálního souboru, ať je zvolený
        // kterýkoli cíl (do vaultu by se zapsaly zbytečně, ignorují se).
        let scope = if super::modules::global_only(key) {
            Scope::Global
        } else {
            window.scope
        };
        let result = self
            .settings_target(scope)
            .and_then(|file| write_value(&file, path, value));
        match result {
            Ok(()) => {
                if let Some(window) = &mut self.settings {
                    window.errors.remove(key);
                    window.drafts.remove(key);
                }
                self.reload_config();
                if keyring_note.is_some() {
                    self.notice = keyring_note;
                }
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
            }
        }
    }

    /// Volba `theme.*` jde do `theme.toml` vaultu, ne do `config.toml`; téma se hned přenačte.
    fn write_theme_setting(&mut self, key: &'static str, theme_key: &str, value: Option<&Value>) {
        let checked = match value {
            Some(Value::Text(color)) if theme_key.starts_with("colors.") => color
                .trim()
                .parse::<samar_theme::Rgba>()
                .map(|_| ())
                .map_err(|_| format!("„{color}“ není barva ve tvaru #rrggbb.")),
            _ => Ok(()),
        };
        let result = checked.and_then(|()| {
            self.theme_file()
                .ok_or_else(|| "Téma jde měnit jen s otevřeným vaultem.".to_owned())
                .and_then(|file| write_value(&file, theme_key, value).map(|()| file))
        });
        match result {
            Ok(file) => {
                if let Some(window) = &mut self.settings {
                    window.errors.remove(key);
                    window.drafts.remove(key);
                }
                let theme = samar_theme::Theme::load_or_default(&file).map_err(|e| e.to_string());
                self.apply_theme(theme);
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
            }
        }
    }

    /// Soubor tématu, které aplikace používá (`theme.toml` vaultu, nebo z proměnné prostředí).
    fn theme_file(&self) -> Option<std::path::PathBuf> {
        self.theme_path.clone().filter(|_| self.workspace.is_some())
    }

    /// Hodnota volby `theme.*` z `theme.toml` (bez souboru nebo klíče výchozí).
    fn theme_value(&self, setting: &Setting, theme_key: &str) -> (Value, Source) {
        let table: Option<toml::Table> = self
            .theme_file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| toml::from_str(&text).ok());
        let found = table
            .as_ref()
            .and_then(|table| lookup(table, theme_key))
            .and_then(|value| {
                // Velikost písma bývá v souboru desetinné číslo (13.0).
                let value = match value {
                    toml::Value::Float(size) => toml::Value::Integer(size.round() as i64),
                    other => other.clone(),
                };
                setting.parse(&value).ok()
            });
        match found {
            Some(value) => (value, Source::Vault),
            None => (setting.default.clone(), Source::Default),
        }
    }

    pub(super) fn settings_message(&mut self, message: SettingsMessage) {
        let schema = self.schema();
        let Some(window) = &mut self.settings else {
            return;
        };
        match message {
            SettingsMessage::Close => {
                self.settings = None;
                self.editor.request_focus();
            }
            SettingsMessage::Section(section) => {
                window.section = section;
                window.search.clear();
                if section == "lists" {
                    self.load_blocks();
                }
            }
            SettingsMessage::Search(query) => window.search = query,
            SettingsMessage::Scope(scope) => {
                window.scope = scope;
                if window.section == "lists" {
                    self.load_blocks();
                }
            }
            SettingsMessage::BlockEdit(key, action) => {
                if let Some(content) = self.settings_blocks.get_mut(key) {
                    content.perform(action);
                }
            }
            SettingsMessage::BlockSave(key) => self.save_block(key),
            SettingsMessage::Draft(key, value) => {
                window.drafts.insert(key, value);
            }
            SettingsMessage::Commit(key) => {
                let Some(setting) = schema.iter().find(|s| s.key == key) else {
                    return;
                };
                let draft = window.drafts.get(key).cloned().unwrap_or_default();
                if draft.trim().is_empty() && setting.kind == Kind::Text {
                    self.write_setting(key, None);
                    return;
                }
                match setting.parse_input(&draft) {
                    Ok(value) => self.write_setting(key, Some(&value)),
                    Err(error) => {
                        window.errors.insert(key, error);
                    }
                }
            }
            SettingsMessage::Set(key, value) => self.write_setting(key, Some(&value)),
            SettingsMessage::Reset(key) => self.write_setting(key, None),
            SettingsMessage::KeyDraft(action, value) => {
                window.key_drafts.insert(action, value);
            }
            SettingsMessage::KeyCommit(action) => {
                let draft = window.key_drafts.get(action).cloned().unwrap_or_default();
                let text = draft.trim();
                if !text.is_empty() && Shortcut::parse(text).is_none() {
                    window.errors.insert(
                        action,
                        format!("„{text}“ není platná zkratka (např. Ctrl+Shift+K)."),
                    );
                    return;
                }
                let value = Value::Text(text.to_owned());
                window.key_drafts.remove(action);
                self.write_setting_at(action, &format!("keys.{action}"), Some(&value));
            }
            SettingsMessage::KeyRecord(action) => {
                window.recording = (window.recording != Some(action)).then_some(action);
            }
            SettingsMessage::KeyReset(action) => {
                window.key_drafts.remove(action);
                self.write_setting_at(action, &format!("keys.{action}"), None);
            }
            SettingsMessage::Module(id, enable) => {
                self.toggle_module(&ModuleToggle { id, enable });
            }
        }
    }

    /// Stisk při nahrávání zkratky (UX-06): Esc nahrávání zruší, Backspace akci odpojí, jiná
    /// klávesa s Ctrl, Alt nebo funkční klávesa se uloží. Samotné modifikátory se čekají dál.
    /// `false` = nic se nenahrává, stisk patří dál.
    pub(super) fn record_key(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> bool {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;
        let Some(window) = &mut self.settings else {
            return false;
        };
        let Some(action) = window.recording else {
            return false;
        };
        let text = match key {
            Key::Named(Named::Escape) => {
                window.recording = None;
                return true;
            }
            Key::Named(Named::Backspace) if modifiers.is_empty() => String::new(),
            _ => match keys::shortcut_of(key, modifiers) {
                Some(shortcut) => shortcut.to_string(),
                None => return true,
            },
        };
        window.recording = None;
        window.key_drafts.insert(action, text);
        self.settings_message(SettingsMessage::KeyCommit(action));
        true
    }

    /// Platná zkratka každé akce (z `[keys]` nebo výchozí) a varování ke kolizím.
    fn effective_shortcuts(
        &self,
    ) -> (
        BTreeMap<&'static str, String>,
        BTreeMap<&'static str, Vec<&'static str>>,
    ) {
        let merged = self
            .workspace
            .as_ref()
            .map(|ws| ws.layers().merged())
            .unwrap_or_default();
        let mut shortcuts = BTreeMap::new();
        for (action, default) in keys::DEFAULTS {
            if !self.action_enabled(action) {
                continue;
            }
            let text = lookup(&merged, &format!("keys.{action}"))
                .and_then(toml::Value::as_str)
                .unwrap_or(default)
                .to_owned();
            shortcuts.insert(*action, text);
        }
        let mut owners: BTreeMap<Shortcut, Vec<&'static str>> = BTreeMap::new();
        for (action, text) in &shortcuts {
            if let Some(shortcut) = Shortcut::parse(text) {
                owners.entry(shortcut).or_default().push(action);
            }
        }
        let mut clashes: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
        for actions in owners.values().filter(|a| a.len() > 1) {
            for action in actions {
                clashes.insert(
                    action,
                    actions.iter().copied().filter(|a| a != action).collect(),
                );
            }
        }
        (shortcuts, clashes)
    }

    /// Popisek akce: z palety (registr modulů, příkazy jádra), jinak jméno akce.
    fn action_label(&self, action: &str) -> String {
        self.modules
            .all_commands()
            .find(|c| c.action == action)
            .map(|c| c.label.to_owned())
            .or_else(|| super::palette::command_label(action))
            .or_else(|| {
                CORE_LABELS
                    .iter()
                    .find(|(a, _)| *a == action)
                    .map(|(_, label)| (*label).to_owned())
            })
            .unwrap_or_else(|| action.to_owned())
    }

    pub(crate) fn settings_view<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let msg = |m: SettingsMessage| Message::Settings(m);

        // Sekce: pevné a zapnuté moduly s volbami.
        let schema = self.schema();
        let mut sections: Vec<(&'static str, String)> = SECTIONS
            .iter()
            .map(|(id, name)| (*id, (*name).to_owned()))
            .collect();
        for manifest in self.modules.manifests() {
            if self.modules.is_enabled(manifest.id)
                && schema.iter().any(|s| s.section == manifest.id)
                && !sections.iter().any(|(id, _)| *id == manifest.id)
            {
                sections.push((manifest.id, manifest.name.to_owned()));
            }
        }
        let mut nav = column![].spacing(2).width(Length::Fixed(170.0));
        for (id, name) in &sections {
            nav = nav.push(self.link(
                name.clone(),
                window.search.is_empty() && window.section == *id,
                msg(SettingsMessage::Section(id)),
            ));
        }

        let mut body = column![].spacing(10);
        let search = window.search.trim().to_lowercase();
        if search.is_empty() {
            let title = sections
                .iter()
                .find(|(id, _)| *id == window.section)
                .map_or_else(String::new, |(_, n)| n.clone());
            body = body.push(
                text(title)
                    .font(self.ui_font.font)
                    .size(size * 1.3)
                    .color(style::color(colors.accent)),
            );
            match window.section {
                "keys" => body = body.push(self.keys_editor(window)),
                "modules" => body = body.push(self.modules_editor()),
                "lists" => body = body.push(self.blocks_editor(window)),
                "about" => body = body.push(self.about_view()),
                section => {
                    let items: Vec<&Setting> =
                        schema.iter().filter(|s| s.section == section).collect();
                    if items.is_empty() {
                        let note = match section {
                            "templates" => "Modul Šablony je vypnutý (sekce Moduly).",
                            _ => "Žádné volby.",
                        };
                        body = body.push(self.label(note, colors.muted));
                    }
                    for setting in items {
                        body = body.push(self.setting_row(window, setting));
                    }
                }
            }
        } else {
            let found: Vec<&Setting> = schema
                .iter()
                .filter(|s| {
                    [s.label, s.description, s.key]
                        .iter()
                        .any(|t| t.to_lowercase().contains(&search))
                })
                .collect();
            body = body.push(self.label(format!("Nalezeno: {}", found.len()), colors.muted));
            for setting in found {
                body = body.push(self.setting_row(window, setting));
            }
            // Moduly se zapínají v sekci Moduly; hledání je najde také (#205).
            let modules = self
                .modules
                .manifests()
                .filter(|manifest| {
                    [manifest.name, manifest.description, manifest.id]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&search))
                })
                .count();
            if modules > 0 {
                body = body.push(self.label(format!("Moduly: {modules}"), colors.accent));
                body = body.push(self.module_list(&search));
            }
        }

        let scope_switch = row![
            self.label("Ukládat do:", colors.muted),
            self.link_small(
                "vaultu",
                window.scope == Scope::Vault,
                msg(SettingsMessage::Scope(Scope::Vault))
            ),
            self.link_small(
                "globálního nastavení",
                window.scope == Scope::Global,
                msg(SettingsMessage::Scope(Scope::Global))
            ),
            Space::new().width(Length::Fill),
            self.link_small("Zavřít", true, msg(SettingsMessage::Close)),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let header = column![
            row![
                text("Nastavení")
                    .font(self.ui_font.font)
                    .size(size * 1.4)
                    .color(style::color(colors.accent)),
                Space::new().width(Length::Fixed(24.0)),
                text_input("Hledat v nastavení…", &window.search)
                    .id(search_id())
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([3, 6])
                    .on_input(move |v| msg(SettingsMessage::Search(v))),
            ]
            .align_y(iced::Alignment::Center),
            scope_switch,
        ]
        .spacing(8);
        let theme = self.theme.clone();
        let base = self.theme();
        let content = column![
            header,
            row![
                nav,
                scrollable(body.padding(iced::Padding::ZERO.right(14)))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_, status| style::scroll(&theme, &base, status)),
            ]
            .spacing(16)
            .height(Length::Fill),
        ]
        .spacing(12);
        let border = style::color(colors.border);
        let background = style::color(colors.bg);
        let panel = container(content)
            .padding(16)
            // Na celou výšku okna (bez okrajů), ať se méně posouvá (UX-35).
            .width(Length::Fill)
            .max_width(860.0)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(background)),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            });
        mouse_area(
            container(mouse_area(panel).on_press(Message::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([24, 16])
                .align_x(iced::Alignment::Center),
        )
        .on_press(msg(SettingsMessage::Close))
        .into()
    }

    /// Řádek volby: popisek, popis, pole podle typu, původ hodnoty a „Výchozí“.
    fn setting_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let msg = |m: SettingsMessage| Message::Settings(m);
        let layers = self
            .workspace
            .as_ref()
            .map(|ws| ws.layers().clone())
            .unwrap_or_default();
        let key = setting.key;
        let global_only = super::modules::global_only(key);
        // Volba platná jen globálně: hodnota z vaultu se nezobrazí, protože se nepoužije (#136).
        let (value, source) = if let Some(theme_key) = key.strip_prefix(THEME_PREFIX) {
            self.theme_value(setting, theme_key)
        } else if global_only {
            layers.global_value(setting)
        } else {
            layers.value(setting)
        };
        let field: Element<'a, Message> = match setting.kind {
            Kind::Bool => crate::motion::Switch::new(
                value == Value::Bool(true),
                self.switch_style(),
                self.look.short(),
            )
            .on_toggle(move |on| msg(SettingsMessage::Set(key, Value::Bool(on))))
            .into(),
            Kind::Choice(choices) if key == "theme.preset" => self.theme_picker(choices, &value),
            Kind::Choice(choices) => {
                let items: Vec<ChoiceItem> = choices
                    .iter()
                    .map(|(value, label)| ChoiceItem { value, label })
                    .collect();
                let current = items
                    .iter()
                    .find(|i| Value::Text(i.value.to_owned()) == value)
                    .cloned();
                pick_list(items, current, move |item: ChoiceItem| {
                    msg(SettingsMessage::Set(
                        key,
                        Value::Text(item.value.to_owned()),
                    ))
                })
                .font(self.ui_font.font)
                .text_size(size)
                .padding([2, 6])
                .into()
            }
            Kind::Int { .. } | Kind::Text => {
                let shown = window
                    .drafts
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| value.as_text());
                text_input(&setting.default.as_text(), &shown)
                    .secure(crate::secrets::is_secret(key))
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([3, 6])
                    .width(Length::Fixed(260.0))
                    .on_input(move |v| msg(SettingsMessage::Draft(key, v)))
                    .on_submit(msg(SettingsMessage::Commit(key)))
                    .into()
            }
        };
        let origin = match source {
            Source::Default if global_only => "výchozí · jen globální",
            Source::Global if global_only => "globální · jen globální",
            Source::Default => "výchozí",
            Source::Global => "globální",
            Source::Vault => "vault",
        };
        let mut controls = row![field, self.label(origin, colors.muted)]
            .spacing(10)
            .align_y(iced::Alignment::Center);
        if source != Source::Default {
            controls =
                controls.push(self.link_small("Výchozí", false, msg(SettingsMessage::Reset(key))));
        }
        let mut item = column![
            self.label(setting.label, colors.fg),
            // Vysvětlivka je souvislý text, ne metadata: barva `fg` a čitelná velikost (UX-27).
            text(format!("{} · {}", setting.description, setting.key))
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(colors.fg)),
            // Na úzkém displeji (telefon) se odkaz „Výchozí“ zalomí pod pole, jinak by byl uříznutý.
            controls.wrap().vertical_spacing(4.0),
        ]
        .spacing(3);
        if let Some(error) = window.errors.get(key) {
            item = item.push(self.label(error.clone(), colors.error));
        }
        item.into()
    }

    /// Načte text seznamových voleb ze souboru zvoleného cíle (vault, nebo globální).
    fn load_blocks(&mut self) {
        let Some(scope) = self.settings.as_ref().map(|window| window.scope) else {
            return;
        };
        let file = self.settings_target(scope);
        self.settings_blocks.clear();
        for (key, _, _) in BLOCKS {
            let text = file
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|file| samar_core::settings::read_block(file, key))
                .unwrap_or_else(|error| format!("# {error}\n"));
            self.settings_blocks
                .insert(key, iced::widget::text_editor::Content::with_text(&text));
        }
    }

    /// Zapíše seznamovou volbu `key`; nesmyslné položky ohlásí přenačtení konfigurace.
    fn save_block(&mut self, key: &'static str) {
        let Some(scope) = self.settings.as_ref().map(|window| window.scope) else {
            return;
        };
        let text = self
            .settings_blocks
            .get(key)
            .map(iced::widget::text_editor::Content::text)
            .unwrap_or_default();
        let result = self
            .settings_target(scope)
            .and_then(|file| samar_core::settings::write_block(&file, key, &text));
        match result {
            Ok(()) => {
                if let Some(window) = &mut self.settings {
                    window.errors.remove(key);
                }
                self.reload_config();
                self.load_blocks();
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
            }
        }
    }

    /// Sekce Seznamy: víceřádková pole s TOML pro volby se seznamem položek.
    fn blocks_editor<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let mut body = column![self.label(
            "Upravuje se TOML v souboru zvoleného cíle. „Uložit“ zkontroluje zápis; chybnou položku nahlásí a vynechá.",
            colors.muted,
        )]
        .spacing(14);
        for (key, label, description) in BLOCKS {
            let Some(content) = self.settings_blocks.get(key) else {
                continue;
            };
            let editor = iced::widget::text_editor(content)
                .font(iced::Font::MONOSPACE)
                .size(size)
                .height(Length::Fixed(110.0))
                .on_action(move |action| {
                    Message::Settings(SettingsMessage::BlockEdit(key, action))
                });
            let mut item = column![
                self.label(*label, colors.fg),
                text(format!("{description} · {key}"))
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(colors.fg)),
                editor,
                self.link_small(
                    "Uložit",
                    true,
                    Message::Settings(SettingsMessage::BlockSave(key))
                ),
            ]
            .spacing(4);
            if let Some(error) = window.errors.get(key) {
                item = item.push(self.label(error.clone(), colors.error));
            }
            body = body.push(item);
        }
        body.into()
    }

    /// Sekce O aplikaci: verze, licence a cesty ke konfiguraci.
    fn about_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let mut body = column![
            self.label(
                format!("Samar {}", env!("CARGO_PKG_VERSION")),
                colors.accent
            ),
            self.label(
                "Nativní poznámkový nástroj nad Markdownem. Licence MIT OR Apache-2.0.",
                colors.fg,
            ),
        ]
        .spacing(6);
        if let Some(workspace) = &self.workspace {
            let (global, vault) = workspace.config_files();
            body = body.push(self.label(
                format!("Nastavení vaultu: {}", vault.display()),
                colors.muted,
            ));
            if let Some(global) = global {
                body = body.push(self.label(
                    format!("Globální nastavení: {}", global.display()),
                    colors.muted,
                ));
            }
        }
        if let Some(theme) = &self.theme_path {
            body = body.push(self.label(format!("Téma: {}", theme.display()), colors.muted));
        }
        body = body.push(self.link_small(
            "Přehled klávesových zkratek",
            false,
            Message::Settings(SettingsMessage::Section("keys")),
        ));
        body =
            body.push(self.link_small("Uživatelská příručka (README)", false, Message::OpenHelp));
        body.into()
    }

    /// Editor zkratek: akce zapnutých modulů a jádra, pole se zkratkou, kolize.
    fn keys_editor<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let msg = |m: SettingsMessage| Message::Settings(m);
        let (shortcuts, clashes) = self.effective_shortcuts();
        let merged = self
            .workspace
            .as_ref()
            .map(|ws| ws.layers().merged())
            .unwrap_or_default();
        let mut list = column![self.label(
            "Zkratku nahraje „Nahrát“ a stisk, nebo ji napiš a ulož Enterem; prázdné pole akci odpojí. Kolize jsou červeně.",
            colors.muted
        )]
        .spacing(4);
        // Pořadí jako ve výchozí mapě kláves: akce jsou tam po skupinách (navigace, taby,
        // hledání, formátování…), ne podle abecedy identifikátorů (UX-06).
        for (action, _) in keys::DEFAULTS {
            let Some(current) = shortcuts.get(action).cloned() else {
                continue;
            };
            let action: &'static str = action;
            let shown = window.key_drafts.get(action).cloned().unwrap_or(current);
            let mut line = row![
                container(self.label(self.action_label(action), colors.fg)).width(Length::Fill),
                text_input("bez zkratky", &shown)
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([2, 6])
                    .width(Length::Fixed(170.0))
                    .on_input(move |v| msg(SettingsMessage::KeyDraft(action, v)))
                    .on_submit(msg(SettingsMessage::KeyCommit(action))),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center);
            let recording = window.recording == Some(action);
            // Odkazy za polem mají pevnou šířku, aby pole byla ve všech řádcích pod sebou,
            // ať „Výchozí“ v řádku je, nebo není.
            line = line.push(
                container(self.with_tip(
                    self.link_small(
                        if recording { "Stiskni…" } else { "Nahrát" },
                        recording,
                        msg(SettingsMessage::KeyRecord(action)),
                    ),
                    "Nahrát zkratku stiskem: Esc zruší, Backspace akci odpojí".to_owned(),
                ))
                .width(Length::Fixed(KEY_LINK_WIDTH)),
            );
            let reset: Element<'_, Message> =
                if lookup(&merged, &format!("keys.{action}")).is_some() {
                    self.link_small("Výchozí", false, msg(SettingsMessage::KeyReset(action)))
                } else {
                    Space::new().into()
                };
            line = line.push(container(reset).width(Length::Fixed(KEY_LINK_WIDTH)));
            list = list.push(line);
            if let Some(others) = clashes.get(action) {
                let names: Vec<String> = others.iter().map(|a| self.action_label(a)).collect();
                list =
                    list.push(self.label(format!("Kolize s: {}", names.join(", ")), colors.error));
            }
            if let Some(error) = window.errors.get(action) {
                list = list.push(self.label(error.clone(), colors.error));
            }
        }
        list.into()
    }

    /// Sekce Moduly: přepínač, popis a závislosti každého modulu.
    fn modules_editor(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let intro = self.label(
            "Vypnutý modul se neinicializuje: jeho příkazy, panely a bloky zmizí. Vypnutí vypne i moduly, které na něm závisí.",
            colors.muted,
        );
        column![intro, self.module_list("")].spacing(10).into()
    }

    /// Přepínače modulů, jejichž název, popis nebo id obsahuje `search` (malými písmeny).
    fn module_list(&self, search: &str) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let mut list = column![].spacing(10);
        for manifest in self.modules.manifests().filter(|manifest| {
            [manifest.name, manifest.description, manifest.id]
                .iter()
                .any(|text| text.to_lowercase().contains(search))
        }) {
            let on = self.modules.is_enabled(manifest.id);
            let id = manifest.id;
            let theme = self.theme.clone();
            let mut details: Vec<String> = Vec::new();
            if !manifest.depends.is_empty() {
                let names: Vec<&str> = manifest
                    .depends
                    .iter()
                    .filter_map(|d| self.modules.manifest(d).map(|m| m.name))
                    .collect();
                details.push(format!("Závisí na: {}", names.join(", ")));
            }
            let dependents: Vec<&str> = self
                .modules
                .dependents(id)
                .iter()
                .filter_map(|d| self.modules.manifest(d).map(|m| m.name))
                .collect();
            if !dependents.is_empty() {
                details.push(format!("Potřebují ho: {}", dependents.join(", ")));
            }
            let switch = crate::motion::Switch::new(on, self.switch_style(), self.look.short())
                .on_toggle(move |enable| Message::Settings(SettingsMessage::Module(id, enable)));
            let mut item = column![
                row![
                    switch,
                    text(manifest.name)
                        .font(self.ui_font.font)
                        .size(size)
                        .color(style::color(theme.colors.fg)),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                text(format!("{} · {}", manifest.description, manifest.id))
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(colors.fg)),
            ]
            .spacing(2);
            if !details.is_empty() {
                item = item.push(
                    text(details.join(" · "))
                        .font(self.ui_font.font)
                        .size(style::small_size(size))
                        .color(style::color(colors.muted)),
                );
            }
            list = list.push(item);
        }
        list.into()
    }
}

pub(crate) fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-search")
}

/// Barvy náhledu tématu v nabídce: pozadí, plocha, text, nadpis a zvýraznění.
fn swatch_colors(name: &str) -> Vec<samar_theme::Rgba> {
    let pick = |name: &str| {
        samar_theme::preset_colors(name).map(|c| [c.bg, c.surface, c.fg, c.heading, c.accent])
    };
    match name {
        // Podle systému: půlka světlého a půlka tmavého tématu.
        "system" => pick("default")
            .into_iter()
            .flat_map(|c| c.into_iter().take(3))
            .chain(pick("dark").into_iter().flat_map(|c| c.into_iter().skip(2)))
            .collect(),
        _ => pick(name).map(Vec::from).unwrap_or_default(),
    }
}

impl Samar {
    /// Výběr tématu: dlaždice s náhledem barev, ne řada přepínacích tlačítek (issue #300).
    fn theme_picker<'a>(
        &'a self,
        choices: &'static [(&'static str, &'static str)],
        value: &Value,
    ) -> Element<'a, Message> {
        let size = self.theme.font.size;
        let mut tiles = row![].spacing(8);
        for (name, label) in choices {
            let active = *value == Value::Text((*name).to_owned());
            let mut strip = row![].spacing(0);
            for color in swatch_colors(name) {
                strip = strip.push(
                    container(Space::new())
                        .width(Length::Fixed(16.0))
                        .height(Length::Fixed(22.0))
                        .style(move |_| container::Style {
                            background: Some(style::color(color).into()),
                            ..container::Style::default()
                        }),
                );
            }
            let border = style::color(self.theme.colors.border);
            let swatch = container(strip)
                .clip(true)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: border,
                        width: 1.0,
                        radius: style::RADIUS_ROW.into(),
                    },
                    ..container::Style::default()
                });
            let theme = self.theme.clone();
            let tile = button(
                column![
                    swatch,
                    text(*label)
                        .font(self.ui_font.font)
                        .size(size - 1.0)
                        .color(style::color(if active {
                            self.theme.colors.heading
                        } else {
                            self.theme.colors.fg
                        })),
                ]
                .spacing(6),
            )
            .padding(6)
            .on_press(Message::Settings(SettingsMessage::Set(
                "theme.preset",
                Value::Text((*name).to_owned()),
            )))
            .style(move |_, status| {
                let c = &theme.colors;
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: (active || hovered).then(|| style::color(c.selection).into()),
                    border: iced::Border {
                        color: style::color(if active { c.accent } else { c.border }),
                        width: if active { 2.0 } else { 1.0 },
                        radius: style::RADIUS_TILE.into(),
                    },
                    shadow: if active {
                        style::glow(&theme, 0.8)
                    } else {
                        iced::Shadow::default()
                    },
                    ..button::Style::default()
                }
            });
            tiles = tiles.push(tile);
        }
        tiles.wrap().vertical_spacing(8).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use std::fs;

    /// Ukázka v nápovědě položky lišty poznámky projde parserem `[[toolbar.item]]`.
    #[test]
    fn the_toolbar_item_hint_parses() {
        let (_, _, description) = BLOCKS
            .iter()
            .find(|(key, _, _)| *key == "toolbar.item")
            .unwrap();
        let example = description
            .split_once("[[toolbar.item]]")
            .unwrap()
            .1
            .trim()
            .trim_end_matches('.');
        let source = format!("[[toolbar.item]]\n{}\n", example.replace(", ", "\n"));
        let config: samar_core::VaultConfig = toml::from_str(&source).unwrap();
        let (items, warnings) = config.toolbar_items();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(items.len(), 1, "{source}");
        assert_eq!(items[0].label, "Uložit");
        assert_eq!(
            items[0].command,
            samar_core::ToolbarCommand::Action("save".into())
        );
    }

    #[test]
    #[cfg(unix)]
    fn passwords_go_to_the_keyring_and_never_into_config_toml() {
        let dir = vault_dir(&[("a.md", "A")]);
        let tools = tempfile::tempdir().unwrap();
        let _tool = crate::secrets::tests::fake_tool(tools.path());
        let global = dir.path().join("global.toml");
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        app.load_modules();
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Draft(
            "sync.password",
            "tajne-heslo-1".into(),
        ));
        app.settings_message(SettingsMessage::Commit("sync.password"));
        let written = fs::read_to_string(&global).unwrap_or_default();
        assert!(!written.contains("tajne-heslo-1"), "{written}");
        assert_eq!(
            crate::secrets::lookup("sync.password"),
            Ok(Some("tajne-heslo-1".to_owned()))
        );
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("klíčenky"))
        );
        // Výchozí hodnota heslo smaže i z klíčenky.
        app.settings_message(SettingsMessage::Reset("sync.password"));
        assert_eq!(crate::secrets::lookup("sync.password"), Ok(None));
    }

    #[test]
    fn without_a_keyring_the_password_stays_in_config_toml_with_a_notice() {
        let dir = vault_dir(&[("a.md", "A")]);
        let _tool = crate::secrets::tests::no_tool();
        let global = dir.path().join("global.toml");
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        app.load_modules();
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Draft("sync.password", "heslo-2".into()));
        app.settings_message(SettingsMessage::Commit("sync.password"));
        assert!(fs::read_to_string(&global).unwrap().contains("heslo-2"));
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("config.toml"))
        );
    }

    #[test]
    fn global_only_settings_ignore_the_vault_and_are_written_globally() {
        // map.network ve vaultu se ignoruje; klik v Nastavení zapíše globální hodnotu (#136).
        let dir = vault_dir(&[(".samar/config.toml", "[map]\nnetwork = true\n")]);
        let global = dir.path().join("global.toml");
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        let _ = app.open_settings();
        app.settings.as_mut().unwrap().scope = Scope::Vault;
        let network = super::super::modules::map_network_setting();
        let layers = app.workspace.as_ref().unwrap().layers().clone();
        assert_eq!(
            layers.global_value(&network),
            (Value::Bool(false), Source::Default)
        );
        app.settings_message(SettingsMessage::Set("map.network", Value::Bool(true)));
        let written = fs::read_to_string(&global).unwrap();
        assert!(written.contains("network = true"), "{written}");
        let layers = app.workspace.as_ref().unwrap().layers().clone();
        assert_eq!(
            layers.global_value(&network),
            (Value::Bool(true), Source::Global)
        );
    }

    #[test]
    fn graph_settings_reach_the_open_graph_tab() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_graph_view();
        assert!(app.graph.labels);
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Set("graph.labels", Value::Bool(false)));
        assert!(
            !app.graph.labels,
            "otevřený graf převezme volbu hned (#139)"
        );
        // Jiná změna nastavení nepřepíše přepínač z lišty grafu.
        app.graph.labels = true;
        app.settings_message(SettingsMessage::Set("tasks.done-date", Value::Bool(false)));
        assert!(app.graph.labels);
    }

    #[test]
    fn appearance_goes_to_the_theme_file_and_applies_at_once() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        let set = |app: &mut Samar, m| app.settings_message(m);
        set(
            &mut app,
            SettingsMessage::Set("theme.preset", Value::Text("light".into())),
        );
        // „light“ je starý název tématu Default; nové barvy platí hned (prolnutí je v testech
        // vypnuté).
        assert_eq!(app.theme.colors.bg, samar_theme::Rgba::hex(0xFBF7F0));
        set(
            &mut app,
            SettingsMessage::Draft("theme.colors.accent", "zelená".into()),
        );
        set(&mut app, SettingsMessage::Commit("theme.colors.accent"));
        assert!(
            app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("theme.colors.accent")
        );
        set(
            &mut app,
            SettingsMessage::Draft("theme.colors.accent", "#123456".into()),
        );
        set(&mut app, SettingsMessage::Commit("theme.colors.accent"));
        assert_eq!(
            app.theme.colors.accent,
            samar_theme::Rgba::rgb(0x12, 0x34, 0x56)
        );
        set(
            &mut app,
            SettingsMessage::Draft("theme.font.size", "16".into()),
        );
        set(&mut app, SettingsMessage::Commit("theme.font.size"));
        assert!((app.theme.font.size - 16.0).abs() < f32::EPSILON);
        let theme = fs::read_to_string(dir.path().join(".samar/theme.toml")).unwrap();
        assert!(
            theme.contains("preset = \"light\"") && theme.contains("#123456"),
            "{theme}"
        );
        // Do config.toml se vzhled nezapisuje.
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
        assert!(!config.contains("theme"), "{config}");
    }

    #[test]
    fn editor_options_and_lists_are_applied() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        let set = |app: &mut Samar, m| app.settings_message(m);
        set(
            &mut app,
            SettingsMessage::Draft("editor.indent", "2".into()),
        );
        set(&mut app, SettingsMessage::Commit("editor.indent"));
        set(
            &mut app,
            SettingsMessage::Draft("editor.line-width", "700".into()),
        );
        set(&mut app, SettingsMessage::Commit("editor.line-width"));
        assert_eq!(app.line_width, Some(700.0));
        assert!(app.editor.wraps());
        set(
            &mut app,
            SettingsMessage::Set("editor.wrap", Value::Bool(false)),
        );
        assert!(!app.editor.wraps());
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(config.contains("wrap = false"), "{config}");
        let _ = app.update(Message::OpenNote("a.md".into()));
        app.editor.apply(crate::editor_view::Action::Indent);
        assert!(
            app.editor.editor().text().starts_with("  "),
            "{:?}",
            app.editor.editor().text()
        );

        set(&mut app, SettingsMessage::Section("lists"));
        let content = app.settings_blocks.get_mut("editor.rule").unwrap();
        *content = iced::widget::text_editor::Content::with_text(
            "[[editor.rule]]\nfolder = \"Deník\"\nmode = \"reading\"\n",
        );
        set(&mut app, SettingsMessage::BlockSave("editor.rule"));
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(
            config.contains("[[editor.rule]]") && config.contains("Deník"),
            "{config}"
        );
        let content = app.settings_blocks.get_mut("editor.rule").unwrap();
        *content = iced::widget::text_editor::Content::with_text("homepage = \"x\"");
        set(&mut app, SettingsMessage::BlockSave("editor.rule"));
        assert!(
            app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("editor.rule")
        );
    }

    #[test]
    fn unchecking_a_module_others_depend_on_asks_first() {
        use super::super::modules::{CALENDAR, DAILY_NOTES};
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Module(DAILY_NOTES, false));
        assert!(
            matches!(
                &app.prompt,
                Some(crate::app::Prompt::ConfirmModuleOff { id, dependents, .. })
                    if *id == DAILY_NOTES && dependents == &["Kalendář"]
            ),
            "{:?}",
            app.prompt
        );
        assert!(app.module_on(DAILY_NOTES) && app.module_on(CALENDAR));
        // Zrušení vrátí do Nastavení a nic nevypne.
        let _ = app.update(Message::PromptCancel);
        assert!(app.prompt.is_none() && app.settings.is_some());
        assert!(app.editor.is_suspended());
        assert!(app.module_on(DAILY_NOTES) && app.module_on(CALENDAR));
        // Potvrzení vypne i Kalendář.
        app.settings_message(SettingsMessage::Module(DAILY_NOTES, false));
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none() && app.settings.is_some());
        assert!(!app.module_on(DAILY_NOTES) && !app.module_on(CALENDAR));
    }

    #[test]
    fn settings_are_written_reloaded_and_validated() {
        let dir = vault_dir(&[
            ("a.md", "x"),
            (".samar/config.toml", "# můj\n[tasks]\ndone-date = true\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        assert!(app.settings.is_some());
        let set = |app: &mut Samar, m| app.settings_message(m);
        set(
            &mut app,
            SettingsMessage::Set("tasks.done-date", Value::Bool(false)),
        );
        assert!(!app.editor.tasks().done_date);
        set(
            &mut app,
            SettingsMessage::Draft("pomodoro.work", "50".into()),
        );
        set(&mut app, SettingsMessage::Commit("pomodoro.work"));
        set(
            &mut app,
            SettingsMessage::Draft("pomodoro.short-break", "nula".into()),
        );
        set(&mut app, SettingsMessage::Commit("pomodoro.short-break"));
        assert!(
            app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("pomodoro.short-break")
        );
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(
            config.contains("# můj")
                && config.contains("done-date = false")
                && config.contains("work = 50"),
            "{config}"
        );
        set(&mut app, SettingsMessage::Reset("tasks.done-date"));
        assert!(app.editor.tasks().done_date);

        // Zkratky: neplatná se neuloží, platná ano, kolize se ukáže.
        set(
            &mut app,
            SettingsMessage::KeyDraft("find", "Ctrl+Nesmysl+".into()),
        );
        set(&mut app, SettingsMessage::KeyCommit("find"));
        assert!(app.settings.as_ref().unwrap().errors.contains_key("find"));
        set(&mut app, SettingsMessage::KeyDraft("find", "Ctrl+O".into()));
        set(&mut app, SettingsMessage::KeyCommit("find"));
        let (shortcuts, clashes) = app.effective_shortcuts();
        assert_eq!(shortcuts.get("find").map(String::as_str), Some("Ctrl+O"));
        assert_eq!(clashes.get("find"), Some(&vec!["quick-switcher"]));
        set(&mut app, SettingsMessage::KeyReset("find"));
        assert!(app.effective_shortcuts().1.is_empty());

        // Nahrání stiskem (UX-06): modifikátor sám nic, kombinace se uloží, Esc zruší,
        // Backspace odpojí.
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        set(&mut app, SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Control), Modifiers::CTRL));
        assert!(app.record_key(
            &Key::Character("k".into()),
            Modifiers::CTRL | Modifiers::SHIFT
        ));
        assert_eq!(
            app.effective_shortcuts().0.get("find").map(String::as_str),
            Some("Ctrl+Shift+K")
        );
        assert!(
            !app.record_key(&Key::Character("k".into()), Modifiers::CTRL),
            "už nenahrává"
        );
        set(&mut app, SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Escape), Modifiers::empty()));
        assert_eq!(
            app.effective_shortcuts().0.get("find").map(String::as_str),
            Some("Ctrl+Shift+K"),
            "Esc nic nezmění"
        );
        set(&mut app, SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Backspace), Modifiers::empty()));
        assert_eq!(
            app.effective_shortcuts().0.get("find").map(String::as_str),
            Some("")
        );
        set(&mut app, SettingsMessage::KeyReset("find"));

        // Moduly z okna; neplatná hodnota ručně v souboru = varování.
        set(
            &mut app,
            SettingsMessage::Module(super::super::modules::TOC, false),
        );
        assert!(!app.module_on(super::super::modules::TOC));
        fs::write(
            dir.path().join(".samar/config.toml"),
            "[pomodoro]\nwork = 0\n",
        )
        .unwrap();
        app.reload_config();
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("pomodoro.work")),
            "{:?}",
            app.notice
        );
        set(&mut app, SettingsMessage::Close);
        assert!(app.settings.is_none());
    }
}
