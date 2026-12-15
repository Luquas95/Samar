//! Okno Nastavení (Ctrl+,, ADR 0010): generuje se ze schématu voleb jádra a zapnutých modulů.
//!
//! Sekce Obecné, Editor, Vzhled, Zkratky, Moduly, Šablony, Soubory a sekce zapnutých modulů,
//! které mají volby. Hledání prochází popisky, popisy a klíče všech voleb. Změna se hned zapíše
//! do `config.toml` (vaultu, nebo globálního) přes `toml_edit` a konfigurace se přenačte;
//! „Výchozí“ volbu ze souboru odebere. Zkratky mají vlastní editor s detekcí kolizí, moduly
//! přepínače s popisem a závislostmi.

use std::collections::{BTreeMap, HashMap};

use iced::widget::{
    Space, checkbox, column, container, mouse_area, pick_list, row, scrollable, text, text_input,
};
use iced::{Element, Length};
use samar_core::Shortcut;
use samar_core::settings::{Kind, Setting, Source, Value, lookup, validate, write_value};

use super::modules::ModuleToggle;
use super::{Message, Samar, keys};
use crate::style;

/// Pevné sekce okna (id, název).
const SECTIONS: [(&str, &str); 7] = [
    ("general", "Obecné"),
    ("editor", "Editor"),
    ("appearance", "Vzhled"),
    ("keys", "Zkratky"),
    ("modules", "Moduly"),
    ("templates", "Šablony"),
    ("files", "Soubory"),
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
const CORE_LABELS: [(&str, &str); 4] = [
    ("command-palette", "Paleta příkazů"),
    ("find-next", "Hledat další"),
    ("find-previous", "Hledat předchozí"),
    ("settings", "Nastavení…"),
];

/// Volby jádra.
pub(crate) fn core_schema() -> Vec<Setting> {
    vec![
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
            description: "Kam se zakládá nová poznámka z lišty, palety nebo Ctrl+N. Kontextové menu stromu zakládá vždy ve složce, na kterou se kliklo.",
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
    ]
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
    KeyDraft(&'static str, String),
    KeyCommit(&'static str),
    KeyReset(&'static str),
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
}

/// Volba pro pick_list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChoiceItem {
    value: &'static str,
    label: &'static str,
}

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
            return;
        };
        workspace.reload_config();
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
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
            }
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
            }
            SettingsMessage::Search(query) => window.search = query,
            SettingsMessage::Scope(scope) => window.scope = scope,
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
            SettingsMessage::KeyReset(action) => {
                window.key_drafts.remove(action);
                self.write_setting_at(action, &format!("keys.{action}"), None);
            }
            SettingsMessage::Module(id, enable) => {
                self.toggle_module(&ModuleToggle { id, enable });
            }
        }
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
                section => {
                    let items: Vec<&Setting> =
                        schema.iter().filter(|s| s.section == section).collect();
                    if items.is_empty() {
                        let note = match section {
                            "templates" => "Modul Šablony je vypnutý (sekce Moduly).",
                            "files" => "Volby souborů mají moduly (např. Poznámky složek).",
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
            .width(Length::Fixed(860.0))
            .height(Length::Fixed(600.0))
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
                .padding([50, 0])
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
        let (value, source) = if global_only {
            layers.global_value(setting)
        } else {
            layers.value(setting)
        };
        let field: Element<'a, Message> = match setting.kind {
            Kind::Bool => {
                let theme = self.theme.clone();
                checkbox(value == Value::Bool(true))
                    .style(move |_, status| style::checkbox(&theme, status))
                    .on_toggle(move |on| msg(SettingsMessage::Set(key, Value::Bool(on))))
                    .into()
            }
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
            text(format!("{} · {}", setting.description, setting.key))
                .font(self.ui_font.font)
                .size(size * 0.8)
                .color(style::color(colors.muted)),
            // Na úzkém displeji (telefon) se odkaz „Výchozí“ zalomí pod pole, jinak by byl uříznutý.
            controls.wrap().vertical_spacing(4.0),
        ]
        .spacing(3);
        if let Some(error) = window.errors.get(key) {
            item = item.push(self.label(error.clone(), colors.error));
        }
        item.into()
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
            "Zkratka se uloží Enterem; prázdné pole akci odpojí. Kolize jsou červeně.",
            colors.muted
        )]
        .spacing(4);
        for (action, current) in shortcuts {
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
            if lookup(&merged, &format!("keys.{action}")).is_some() {
                line = line.push(self.link_small(
                    "Výchozí",
                    false,
                    msg(SettingsMessage::KeyReset(action)),
                ));
            }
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
        let size = self.theme.font.size;
        let mut list = column![self.label(
            "Vypnutý modul se neinicializuje: jeho příkazy, panely a bloky zmizí. Vypnutí vypne i moduly, které na něm závisí.",
            colors.muted
        )]
        .spacing(10);
        for manifest in self.modules.manifests() {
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
            let mut item = column![
                checkbox(on)
                    .label(manifest.name)
                    .font(self.ui_font.font)
                    .text_size(size)
                    .style(move |_, status| style::checkbox(&theme, status))
                    .on_toggle(move |enable| Message::Settings(SettingsMessage::Module(
                        id, enable
                    ))),
                text(format!("{} · {}", manifest.description, manifest.id))
                    .font(self.ui_font.font)
                    .size(size * 0.8)
                    .color(style::color(colors.muted)),
            ]
            .spacing(2);
            if !details.is_empty() {
                item = item.push(
                    text(details.join(" · "))
                        .font(self.ui_font.font)
                        .size(size * 0.8)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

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
        let written = std::fs::read_to_string(&global).unwrap();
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
        let config = std::fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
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

        // Moduly z okna; neplatná hodnota ručně v souboru = varování.
        set(
            &mut app,
            SettingsMessage::Module(super::super::modules::TOC, false),
        );
        assert!(!app.module_on(super::super::modules::TOC));
        std::fs::write(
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
