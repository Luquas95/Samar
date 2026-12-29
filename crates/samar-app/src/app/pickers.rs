//! Výběry místo psaní v Nastavení: složka, poznámka a šablona zvoleného vaultu, písmo ze systému
//! a slovníky pravopisu. Nabídka hledá psaním (`focus_ring::Select`) a co v ní není, jde napsat.
//!
//! Hodnota, která na disku není, v nabídce zůstane s poznámkou „neexistuje“.

use iced::Element;
use samar_core::Vault;
use samar_core::settings::{Kind, Setting, Value};

use super::settings::{Scope, SettingsMessage, SettingsWindow, field_id};
use super::{Message, Samar};

/// Co se u volby vybírá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pick {
    Folder,
    /// Víc složek oddělených čárkou.
    Folders,
    Note,
    Template,
    Font,
    /// Víc slovníků oddělených čárkou.
    Languages,
}

impl Pick {
    /// Vybírá se víc položek najednou?
    fn many(self) -> bool {
        matches!(self, Self::Folders | Self::Languages)
    }
}

/// Zůstane nabídka volby `key` po výběru otevřená? Zaškrtává se v ní víc položek.
pub(super) fn stays_open(key: &str) -> bool {
    pick_of(key).is_some_and(Pick::many)
}

/// Výběr pro volbu `key`; `None` = obyčejné pole.
pub(super) fn pick_of(key: &str) -> Option<Pick> {
    Some(match key {
        "new-notes.folder"
        | "attachments.folder"
        | "templates.folder"
        | "daily-notes.folder"
        | "weekly-notes.folder"
        | "monthly-notes.folder" => Pick::Folder,
        "index.exclude" => Pick::Folders,
        "homepage" => Pick::Note,
        "templates.default"
        | "daily-notes.template"
        | "weekly-notes.template"
        | "monthly-notes.template" => Pick::Template,
        "theme.font.ui" | "theme.font.editor" => Pick::Font,
        "spellcheck.languages" => Pick::Languages,
        _ => return None,
    })
}

/// Položka nabídky. Stejné jsou položky se stejnou hodnotou.
#[derive(Debug, Clone)]
pub(super) struct PickItem {
    pub(super) value: String,
    label: String,
}

impl PickItem {
    pub(super) fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }

    pub(super) fn plain(value: String) -> Self {
        Self::new(value.clone(), value)
    }
}

impl PartialEq for PickItem {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl std::fmt::Display for PickItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Z čeho se vybírá ve zvoleném vaultu.
#[derive(Debug, Default)]
pub(super) struct Catalog {
    pub(super) folders: Vec<PickItem>,
    pub(super) notes: Vec<PickItem>,
    pub(super) templates: Vec<PickItem>,
    languages: Vec<PickItem>,
    /// Soubory rozšíření bez přípony.
    pub(super) extensions: Vec<PickItem>,
    /// Příkazy, které jde dát na tlačítko lišty poznámky.
    pub(super) commands: Vec<PickItem>,
}

impl Catalog {
    fn load(vault: Option<&Vault>, templates_folder: &str) -> Self {
        let items = |names: Vec<String>| names.into_iter().map(PickItem::plain).collect();
        let mut languages: Vec<PickItem> = super::spell::available()
            .into_iter()
            .map(|code| {
                let label = language_label(&code);
                PickItem::new(code, label)
            })
            .collect();
        languages.sort_by_cached_key(|item| samar_core::fold_text(&item.label));
        let Some(vault) = vault else {
            return Self {
                languages,
                ..Self::default()
            };
        };
        let notes = vault.list_notes().unwrap_or_default();
        Self {
            folders: items(vault.list_folders().unwrap_or_default()),
            notes: items(
                notes
                    .iter()
                    .map(|note| without_md(note).to_owned())
                    .collect(),
            ),
            templates: items(samar_core::template_names(vault, templates_folder)),
            languages,
            extensions: items(
                super::extensions::extension_files(vault)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect(),
            ),
            commands: Vec::new(),
        }
    }
}

/// Jazyk pro nabídku: „Čeština (cs_CZ)“, neznámý jen kódem.
fn language_label(code: &str) -> String {
    match super::spell::language_name(code) {
        name if name == code => name,
        name => format!("{name} ({code})"),
    }
}

/// Cesta poznámky bez přípony; ta se v nastavení psát nemusí.
pub(super) fn without_md(path: &str) -> &str {
    match path.len().checked_sub(3) {
        Some(end) if path.is_char_boundary(end) && path[end..].eq_ignore_ascii_case(".md") => {
            &path[..end]
        }
        _ => path,
    }
}

/// Seznam oddělený čárkou.
fn parts(value: &str) -> Vec<&str> {
    let parts = value.split(',').map(str::trim);
    parts.filter(|part| !part.is_empty()).collect()
}

/// Seznam s položkou `name` přidanou, nebo odebranou.
fn toggled(value: &str, name: &str) -> String {
    let mut list = parts(value);
    match list.iter().position(|part| *part == name) {
        Some(index) => {
            list.remove(index);
        }
        None => list.push(name),
    }
    list.join(", ")
}

/// Názvy písem v systému pro nabídku, bez vnitřního písma ikon a přibaleného výchozího.
fn font_names() -> Vec<String> {
    let mut names = crate::fonts::family_names();
    names.retain(|name| name != crate::fonts::DEFAULT_FAMILY && !name.starts_with('.'));
    names.sort_by_cached_key(|name| samar_core::fold_text(name));
    names.dedup();
    names
}

impl Samar {
    /// Znovu přečte složky, poznámky, šablony a slovníky pro nabídky: po otevření Nastavení,
    /// změně „Platí pro“ a složky šablon.
    pub(super) fn refresh_catalog(&mut self) {
        let schema = self.schema();
        let Some(window) = &self.settings else {
            return;
        };
        let folder = schema
            .iter()
            .find(|setting| setting.key == "templates.folder")
            .map(|setting| self.option_state(setting, &window.scope).value.as_text())
            .unwrap_or_default();
        let vault = match &window.scope {
            Scope::Other(_) => window.other.as_ref().map(|other| &other.vault),
            Scope::Vault | Scope::Global => self.workspace.as_ref().map(|ws| ws.vault()),
        };
        let mut catalog = Catalog::load(vault, folder.trim().trim_matches('/'));
        catalog.commands = self.command_items();
        if let Some(window) = &mut self.settings {
            window.catalog = catalog;
        }
    }

    /// Příkazy s popiskem z palety, podle abecedy.
    fn command_items(&self) -> Vec<PickItem> {
        let mut items: Vec<PickItem> = super::keys::DEFAULTS
            .iter()
            .filter(|(action, _)| super::keys::message(action).is_some())
            .map(|(action, _)| PickItem::new(*action, self.action_label(action)))
            .collect();
        items.sort_by_cached_key(|item| samar_core::fold_text(&item.label));
        items
    }

    /// Přečte názvy písem na pozadí, jednou za běh aplikace.
    pub(super) fn load_font_names(&self) -> iced::Task<Message> {
        if self.settings_memory.fonts.is_some() {
            return iced::Task::none();
        }
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("samar-fonts".into())
            .spawn(move || {
                // Příjemce zanikl s aplikací, pak je odeslání zbytečné.
                let _ = tx.send(font_names());
            });
        iced::Task::perform(rx, |names| {
            Message::Settings(SettingsMessage::Fonts(names.unwrap_or_default()))
        })
    }

    pub(super) fn fonts_loaded(&mut self, names: Vec<String>) {
        self.settings_memory.fonts = Some(names.into_iter().map(PickItem::plain).collect());
    }

    /// Nabídka volby `setting` s hodnotou `value`.
    pub(super) fn pick_control<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        pick: Pick,
        value: &Value,
    ) -> Element<'a, Message> {
        debug_assert!(setting.kind == Kind::Text);
        let (key, label) = (setting.key, setting.label);
        let mut value = value.as_text();
        if pick == Pick::Languages {
            // Slovníky jde v souboru oddělit i mezerou.
            value = super::spell::dictionaries(&value);
        }
        let (head, more, selected) = self.pick_items(window, setting, pick, &value);
        let shown = selected.to_string();
        let current = selected.value.clone();
        let listed = value.clone();
        let list = self.search_select(
            field_id(key),
            window.menu_epoch,
            head,
            more,
            Some(selected),
            move |query| {
                Some(match pick {
                    Pick::Folder => {
                        let folder = query.trim_matches('/');
                        // „/“ a „./…“ mají u příloh vlastní význam.
                        let special = key == "attachments.folder" && query.starts_with(['/', '.']);
                        let folder = if special { query } else { folder };
                        PickItem::new(folder, format!("Nová složka „{folder}“"))
                    }
                    _ if pick.many() => {
                        PickItem::new(toggled(&listed, query), format!("Přidat „{query}“"))
                    }
                    _ => PickItem::new(query, format!("Použít „{query}“")),
                })
            },
            move |item: PickItem| {
                Message::Settings(if item.value == current {
                    SettingsMessage::Menu(false)
                } else if item.value.is_empty() {
                    SettingsMessage::Reset(key)
                } else {
                    SettingsMessage::Set(key, Value::Text(item.value))
                })
            },
            pick.many(),
        );
        let how = if pick.many() {
            "kliknutím přidat nebo odebrat"
        } else {
            "kliknutím vybrat, psaním hledat"
        };
        self.with_tip(list, format!("{label}: {shown} ({how})"))
    }

    /// Zvláštní položky na začátku nabídky, ostatní položky a ta vybraná.
    fn pick_items<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        pick: Pick,
        value: &str,
    ) -> (Vec<PickItem>, &'a [PickItem], PickItem) {
        let catalog = &window.catalog;
        let fonts = self.settings_memory.fonts.as_deref();
        let more: &[PickItem] = match pick {
            Pick::Folder | Pick::Folders => &catalog.folders,
            Pick::Note => &catalog.notes,
            Pick::Template => &catalog.templates,
            Pick::Font => fonts.unwrap_or_default(),
            Pick::Languages => &catalog.languages,
        };
        if pick.many() {
            let chosen = parts(value);
            let known = more.iter().map(|item| item.value.as_str());
            let languages = pick == Pick::Languages;
            let name_of = |value: &str| {
                if languages {
                    language_label(value)
                } else {
                    value.to_owned()
                }
            };
            let lost = if languages {
                "slovník chybí"
            } else {
                "neexistuje"
            };
            let missing = chosen
                .iter()
                .filter(|name| known.clone().all(|k| k != **name));
            let mut head = vec![PickItem::new(
                value,
                if chosen.is_empty() {
                    "Žádné".to_owned()
                } else {
                    let names = chosen.iter().map(|value| {
                        let gone = languages && known.clone().all(|k| k != *value);
                        let name = if languages {
                            super::spell::language_name(value)
                        } else {
                            (*value).to_owned()
                        };
                        if gone {
                            format!("{name} ({lost})")
                        } else {
                            name
                        }
                    });
                    names.collect::<Vec<_>>().join(", ")
                },
            )];
            head.extend(missing.map(|name| {
                let label = format!("✓ {} ({lost})", name_of(name));
                PickItem::new(toggled(value, name), label)
            }));
            head.extend(known.clone().map(|name| {
                let mark = if chosen.contains(&name) { "✓ " } else { "" };
                PickItem::new(toggled(value, name), format!("{mark}{}", name_of(name)))
            }));
            let selected = head[0].clone();
            return (head, &[], selected);
        }
        let empty = |label: &str| PickItem::new("", label);
        let mut head = match (pick, setting.key) {
            (_, "attachments.folder") => vec![
                empty("Podle Obsidianu, jinak Přílohy"),
                PickItem::new("/", "Kořen vaultu"),
                PickItem::new("./", "Složka poznámky"),
            ],
            (_, "templates.folder") => vec![empty("Výchozí (.samar/templates)")],
            (Pick::Note, _) => vec![empty("Žádná")],
            (Pick::Template, _) => vec![empty("Bez šablony")],
            (Pick::Font, _) => vec![empty("Výchozí (Figtree)")],
            _ => vec![empty("Kořen vaultu")],
        };
        // Zápis v nabídce: bez přípony a krajních lomítek, písmo Figtree je výchozí.
        let plain = match pick {
            Pick::Note => without_md(value.trim()),
            _ if setting.key == "templates.folder"
                && Value::Text(value.to_owned()) == setting.default =>
            {
                ""
            }
            Pick::Folder if setting.key != "attachments.folder" => value.trim().trim_matches('/'),
            Pick::Font if Value::Text(value.to_owned()) == setting.default => "",
            _ => value.trim(),
        };
        let found = head.iter().chain(more).find(|item| item.value == plain);
        let selected = found.cloned().unwrap_or_else(|| {
            // „Všechny vaulty“ nemají jeden vault, kde by se složka hledala, písma se ještě
            // čtou a podsložka poznámky je u každé jiná.
            let unknown = match pick {
                Pick::Font => fonts.is_none(),
                _ => window.scope == Scope::Global || plain.starts_with("./"),
            };
            let item = if unknown {
                PickItem::plain(plain.to_owned())
            } else {
                PickItem::new(plain, format!("{plain} (neexistuje)"))
            };
            head.insert(0, item.clone());
            item
        });
        (head, more, selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn items(app: &Samar, key: &str) -> (Vec<String>, String) {
        let window = app.settings.as_ref().unwrap();
        let schema = app.schema();
        let setting = schema.iter().find(|s| s.key == key).unwrap();
        let value = app.option_state(setting, &window.scope).value.as_text();
        let (head, more, selected) = app.pick_items(window, setting, pick_of(key).unwrap(), &value);
        let labels = head.iter().chain(more).map(ToString::to_string).collect();
        (labels, selected.to_string())
    }

    fn set(app: &mut Samar, key: &'static str, value: &str) {
        let value = Value::Text(value.to_owned());
        app.settings_message(SettingsMessage::Set(key, value));
    }

    #[test]
    fn folders_notes_and_templates_come_from_the_shown_vault() {
        let dir = vault_dir(&[
            ("Domov.md", "x"),
            ("Projekty/Plán.md", "x"),
            ("Šablony/Deník.md", "x"),
        ]);
        let other = vault_dir(&[("Jinde/a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(other.path());
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        let (labels, selected) = items(&app, "daily-notes.folder");
        assert_eq!(labels, ["Kořen vaultu", "Projekty", "Šablony"]);
        assert_eq!(selected, "Kořen vaultu");
        let (labels, selected) = items(&app, "homepage");
        assert_eq!(selected, "Žádná");
        assert!(labels.contains(&"Projekty/Plán".to_owned()), "{labels:?}");
        let (labels, selected) = items(&app, "templates.folder");
        assert_eq!(selected, "Výchozí (.samar/templates)");
        assert_eq!(labels[1..], ["Projekty", "Šablony"]);
        set(&mut app, "templates.folder", "Šablony");
        assert_eq!(
            items(&app, "daily-notes.template").0,
            ["Bez šablony", "Deník"]
        );
        // Přípona ani lomítka navíc nevadí, chybějící složka zůstane a řekne to.
        set(&mut app, "homepage", "Domov.md");
        assert_eq!(items(&app, "homepage").1, "Domov");
        set(&mut app, "daily-notes.folder", "/Projekty/");
        assert_eq!(items(&app, "daily-notes.folder").1, "Projekty");
        set(&mut app, "daily-notes.folder", "Deník");
        assert_eq!(items(&app, "daily-notes.folder").1, "Deník (neexistuje)");
        // Jiná složka šablon: jiné šablony.
        set(&mut app, "templates.folder", "Projekty");
        assert_eq!(
            items(&app, "daily-notes.template").0,
            ["Bez šablony", "Plán"]
        );
        let path = app.recent.paths()[1].clone();
        app.settings_message(SettingsMessage::Scope(Scope::Other(path)));
        assert_eq!(
            items(&app, "daily-notes.folder").0,
            ["Kořen vaultu", "Jinde"]
        );
    }

    #[test]
    fn several_folders_and_languages_are_ticked() {
        assert_eq!(toggled("cs_CZ, en_US", "cs_CZ"), "en_US");
        assert_eq!(toggled("cs_CZ", "de_DE"), "cs_CZ, de_DE");
        let dir = vault_dir(&[("A/a.md", "x"), ("B/b.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        set(&mut app, "index.exclude", "A, Pryč");
        let (labels, selected) = items(&app, "index.exclude");
        assert_eq!(selected, "A, Pryč");
        assert_eq!(labels, ["A, Pryč", "✓ Pryč (neexistuje)", "✓ A", "B"]);
        let (labels, _) = items(&app, "spellcheck.languages");
        assert!(
            labels.contains(&"✓ Čeština (cs_CZ)".to_owned()),
            "{labels:?}"
        );
    }

    #[test]
    fn fonts_are_offered_once_they_are_read() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        set(&mut app, "theme.font.ui", "Nějaké Písmo");
        assert_eq!(items(&app, "theme.font.ui").1, "Nějaké Písmo");
        app.settings_message(SettingsMessage::Fonts(vec!["Jiné".into()]));
        let (labels, selected) = items(&app, "theme.font.ui");
        assert_eq!(selected, "Nějaké Písmo (neexistuje)");
        assert_eq!(labels[1..], ["Výchozí (Figtree)", "Jiné"]);
        assert_eq!(items(&app, "theme.font.editor").1, "Výchozí (Figtree)");
        let names = font_names();
        assert!(names.contains(&crate::fonts::FALLBACK_FAMILY.to_owned()));
        assert!(!names.iter().any(|name| name == "Iced-Icons"), "{names:?}");
    }
}
