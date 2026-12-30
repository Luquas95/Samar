//! Metadata v pravém panelu: editor vlastností frontmatteru s typy (Properties) a panel tagů se
//! stromem vnořených tagů, poznámkami s tagem a přejmenováním či sloučením tagu (Tag Wrangler).
//!
//! Vlastnosti se zapisují čistými funkcemi `samar_md::set_property` a spol. jako jedna úprava
//! editoru (jedno undo), kurzor zůstává na místě. Typ vlastnosti platí pro celý vault
//! (`.samar/types.toml`); bez něj se odhadne z hodnoty.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use iced::widget::{checkbox, column, container, row, text_input};
use iced::{Element, Length, Padding, Task};
use samar_core::{PropertyDraft, UiState};
use samar_index::{Answer, Lookup, TagCount};
use samar_md::{PropertyKind, PropertyValue, TextEdit};

use super::focus_ring::{DialogFocus, stop_id};
use super::leave::Leave;
use super::links::Pending;
use super::{Message, Samar};

/// Id pole s hodnotou vlastnosti `key`.
pub(super) fn property_id(key: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("property-{key}"))
}

/// Seznam vlastností: Tab v něm krouží mezi poli.
fn properties_id() -> iced::widget::Id {
    iced::widget::Id::new("properties")
}

/// Zaškrtávátko nebo výběr typu v panelu: Tab jde dál po vlastnostech, Escape zpět do textu.
fn stop_in_panel(content: Element<'_, Message>) -> Element<'_, Message> {
    let escape = Message::Meta(MetaMessage::Escape);
    Leave::new(content, Message::Noop, escape, |back| {
        Message::Meta(MetaMessage::Step(None, back))
    })
    .into()
}

/// Zpráva panelu metadat.
#[derive(Debug, Clone)]
pub(crate) enum MetaMessage {
    /// Psaní do pole hodnoty vlastnosti.
    Input(String, String),
    /// Opuštění pole: uloží rozepsanou hodnotu.
    Submit(String),
    /// Enter v poli: uloží hodnotu a vrátí klávesnici editoru.
    Confirm(String),
    /// Tab v poli: uloží hodnotu a přejde na další vlastnost, s `true` na předchozí.
    Step(Option<String>, bool),
    /// Escape v poli: vrátí původní hodnotu a klávesnici editoru.
    Revert(String),
    /// Escape v poli nové vlastnosti.
    LeaveNew,
    /// Escape na zaškrtávátku nebo výběru typu: zavře nabídku, jinak vrátí klávesnici editoru.
    Escape,
    Check(String, bool),
    Kind(String, KindChoice),
    Remove(String),
    NewKey(String),
    Add,
    /// Klik na tag: ukáže jeho poznámky.
    SelectTag(String),
    /// Rozbalí nebo sbalí podtagy.
    ToggleTag(String),
    RenameStart,
    RenameInput(String),
    RenameSubmit,
    RenameCancel,
}

/// Typ vlastnosti s českým názvem pro výběr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KindChoice(pub PropertyKind);

impl fmt::Display for KindChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            PropertyKind::Text => "Text",
            PropertyKind::Number => "Číslo",
            PropertyKind::Date => "Datum",
            PropertyKind::List => "Seznam",
            PropertyKind::Checkbox => "Zaškrtávátko",
        })
    }
}

const KINDS: [KindChoice; 5] = [
    KindChoice(PropertyKind::Text),
    KindChoice(PropertyKind::Number),
    KindChoice(PropertyKind::Date),
    KindChoice(PropertyKind::List),
    KindChoice(PropertyKind::Checkbox),
];

/// Hodnota typu `kind` z napsaného textu; `None`, když typu neodpovídá.
fn parse(kind: PropertyKind, input: &str) -> Option<PropertyValue> {
    let text = input.trim();
    let known = ["", "true", "false"];
    if kind == PropertyKind::Checkbox && !known.iter().any(|word| text.eq_ignore_ascii_case(word)) {
        return None;
    }
    PropertyValue::from_input(kind, text)
}

/// Hodnota z poznámky převedená na typ `kind`; `None`, když by se převodem ztratila.
fn converted(value: &PropertyValue, kind: PropertyKind) -> Option<PropertyValue> {
    match kind {
        PropertyKind::Text | PropertyKind::List => Some(value.convert(kind)),
        _ => parse(kind, &value.as_text()),
    }
}

/// Co hodnota, která neodpovídá typu, není.
fn mismatch(kind: PropertyKind) -> &'static str {
    match kind {
        PropertyKind::Date => "Není datum ve tvaru RRRR-MM-DD",
        PropertyKind::Checkbox => "Není true ani false",
        _ => "Není číslo",
    }
}

/// Rozepsaná hodnota vlastnosti a proč ji nejde uložit.
#[derive(Debug, Default)]
struct Draft {
    text: String,
    error: Option<String>,
}

/// Stav panelu metadat.
#[derive(Debug, Default)]
pub(crate) struct Meta {
    /// Rozepsané hodnoty vlastností podle poznámky a klíče. Neplatná hodnota tu čeká, i když
    /// uživatel poznámku opustí.
    drafts: BTreeMap<(String, String), Draft>,
    /// Stav aplikace drží rozepsané hodnoty tohoto vaultu.
    stored: bool,
    /// Je otevřená nabídka typu některé vlastnosti?
    pub(super) menu: bool,
    /// Název nové vlastnosti.
    new_key: String,
    /// Tagy vaultu s počtem poznámek.
    tags: Vec<TagCount>,
    tags_request: u64,
    /// Rozbalené tagy ve stromu (malými písmeny).
    expanded: BTreeSet<String>,
    /// Vybraný tag a jeho poznámky.
    pub(super) selected: Option<String>,
    files: Vec<String>,
    files_request: u64,
    /// Nový název vybraného tagu, když se přejmenovává.
    pub(super) renaming: Option<String>,
}

/// Uzel stromu tagů: celé jméno, poslední část, počet poznámek a zda má podtagy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TagNode {
    pub name: String,
    pub label: String,
    pub depth: usize,
    pub files: usize,
    pub has_children: bool,
}

/// Strom tagů z abecedního seznamu: každá úroveň vnoření je uzel (i když sama poznámky nemá).
/// Počet u rodiče je součet za podtagy (poznámka s více podtagy se počítá vícekrát).
pub(crate) fn tag_tree(tags: &[TagCount]) -> Vec<TagNode> {
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut lower_to_name: BTreeMap<String, String> = BTreeMap::new();
    for tag in tags {
        let parts: Vec<&str> = tag.name.split('/').collect();
        for depth in 1..=parts.len() {
            let name = parts[..depth].join("/");
            let key = name.to_lowercase();
            lower_to_name.entry(key.clone()).or_insert(name);
            *totals.entry(key).or_default() += tag.files;
        }
    }
    // Česky jako strom souborů: „čeština“ hned za „c…“, ne za „w…“ (UX-20); po úrovních, aby
    // podtagy zůstaly hned za rodičem.
    let mut keys: Vec<&String> = totals.keys().collect();
    keys.sort_by(|a, b| samar_core::compare_paths(a, b));
    keys.iter()
        .enumerate()
        .map(|(index, key)| {
            let name = lower_to_name[*key].clone();
            let prefix = format!("{key}/");
            TagNode {
                label: name.rsplit('/').next().unwrap_or(&name).to_owned(),
                depth: name.matches('/').count(),
                files: totals[*key],
                has_children: keys
                    .get(index + 1)
                    .is_some_and(|next| next.starts_with(&prefix)),
                name,
            }
        })
        .collect()
}

impl Samar {
    /// Zeptá se indexu na tagy (a na poznámky vybraného tagu).
    pub(super) fn refresh_tags(&mut self) {
        if let Some(id) = self.ask_index(Lookup::Tags, Pending::Tags) {
            self.meta.tags_request = id;
        }
        if let Some(tag) = self.meta.selected.clone()
            && let Some(id) = self.ask_index(Lookup::TaggedFiles(tag), Pending::TagFiles)
        {
            self.meta.files_request = id;
        }
    }

    pub(super) fn tags_answered(&mut self, id: u64, answer: Answer) {
        match answer {
            Answer::Tags(tags) if id == self.meta.tags_request => self.meta.tags = tags,
            Answer::Files(files) if id == self.meta.files_request => self.meta.files = files,
            _ => {}
        }
    }

    /// Zavře nabídku typu vlastnosti beze změny; `false` = žádná otevřená nebyla.
    fn close_kind_menu(&mut self) -> bool {
        let open = std::mem::take(&mut self.meta.menu);
        if open {
            self.form_epoch += 1;
        }
        open
    }

    pub(super) fn meta_message(&mut self, message: MetaMessage) -> Task<Message> {
        let typing = matches!(message, MetaMessage::Input(..) | MetaMessage::NewKey(_));
        let mut task = Task::none();
        match message {
            MetaMessage::Input(key, text) => {
                let draft = Draft { text, error: None };
                self.meta.drafts.insert((self.draft_note(), key), draft);
            }
            MetaMessage::Submit(key) => self.submit_property(&key),
            MetaMessage::Confirm(key) => {
                self.submit_property(&key);
                self.focus_active_editor();
            }
            MetaMessage::Step(key, back) => {
                if let Some(key) = key {
                    self.submit_property(&key);
                }
                self.close_kind_menu();
                task = iced::advanced::widget::operate(DialogFocus::step_in(properties_id(), back));
            }
            MetaMessage::LeaveNew => self.focus_active_editor(),
            MetaMessage::Escape => {
                if !self.close_kind_menu() {
                    self.focus_active_editor();
                }
            }
            MetaMessage::Revert(key) => {
                self.meta.drafts.remove(&(self.draft_note(), key));
                self.focus_active_editor();
            }
            MetaMessage::Check(key, checked) => {
                self.write_property(&key, &PropertyValue::Checkbox(checked));
            }
            MetaMessage::Kind(key, KindChoice(kind)) => {
                // Výběr nabídku zavřel.
                self.meta.menu = false;
                self.change_kind(&key, kind);
            }
            MetaMessage::Remove(key) => {
                let text = self.editor.editor().text();
                if let Some(edit) = samar_md::remove_property(&text, &key) {
                    self.apply_frontmatter_edit(&text, &edit);
                }
                self.meta.drafts.remove(&(self.draft_note(), key));
            }
            MetaMessage::NewKey(key) => self.meta.new_key = key,
            MetaMessage::Add => self.add_property(),
            MetaMessage::SelectTag(tag) => {
                self.meta.renaming = None;
                if self.meta.selected.as_deref() == Some(tag.as_str()) {
                    self.meta.selected = None;
                    self.meta.files.clear();
                } else {
                    self.meta.selected = Some(tag);
                    self.meta.files.clear();
                    self.refresh_tags();
                }
            }
            MetaMessage::ToggleTag(tag) => {
                // Tagy nerozlišují velikost písmen, rozbalení se drží malými písmeny.
                let tag = tag.to_lowercase();
                if !self.meta.expanded.remove(&tag) {
                    self.meta.expanded.insert(tag);
                }
            }
            MetaMessage::RenameStart => self.meta.renaming = self.meta.selected.clone(),
            MetaMessage::RenameInput(name) => self.meta.renaming = Some(name),
            MetaMessage::RenameCancel => self.meta.renaming = None,
            MetaMessage::RenameSubmit => self.rename_selected_tag(),
        }
        // Opravená nebo zahozená hodnota z minula se po pádu aplikace nesmí vrátit.
        if self.meta.stored && !typing {
            self.store_property_drafts();
        }
        task
    }

    /// Uloží rozepsané hodnoty vlastností do stavu aplikace (mimo vault), aby zavření okna
    /// nezahodilo tu, kterou nejde zapsat do poznámky. Nic nehlásí a na nic nečeká.
    pub(super) fn store_property_drafts(&mut self) {
        let (Some(path), Some(vault)) = (self.ui_state_path.clone(), self.layout_key()) else {
            return;
        };
        if self.meta.drafts.is_empty() && !self.meta.stored {
            return;
        }
        let drafts: Vec<PropertyDraft> = self
            .meta
            .drafts
            .iter()
            .map(|((note, key), draft)| PropertyDraft {
                note: note.clone(),
                key: key.clone(),
                text: draft.text.clone(),
                error: draft.error.clone(),
            })
            .collect();
        let mut state = UiState::load(&path);
        if state.drafts.get(&vault).map_or(&[][..], Vec::as_slice) == drafts {
            return;
        }
        self.meta.stored = !drafts.is_empty();
        if drafts.is_empty() {
            state.drafts.remove(&vault);
        } else {
            state.drafts.insert(vault, drafts);
        }
        let _ = state.save(&path);
    }

    /// Po otevření vaultu vrátí hodnoty vlastností, které minule nešlo uložit.
    pub(super) fn load_property_drafts(&mut self) {
        let (Some(path), Some(vault)) = (self.ui_state_path.clone(), self.layout_key()) else {
            return;
        };
        let Some(drafts) = UiState::load(&path).drafts.remove(&vault) else {
            return;
        };
        self.meta.stored = true;
        for draft in drafts {
            // Poznámka mezitím mohla zmizet.
            if !Path::new(&vault).join(&draft.note).is_file() {
                continue;
            }
            let (text, error) = (draft.text, draft.error);
            self.meta
                .drafts
                .insert((draft.note, draft.key), Draft { text, error });
        }
    }

    /// Poznámka, ke které patří rozepsané hodnoty panelu.
    fn draft_note(&self) -> String {
        self.workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned())
            .unwrap_or_default()
    }

    /// Rozepsaná hodnota vlastnosti otevřené poznámky a jestli u ní svítí chyba.
    #[cfg(test)]
    pub(super) fn property_draft(&self, key: &str) -> Option<(&str, bool)> {
        let slot = (self.draft_note(), key.to_owned());
        let draft = self.meta.drafts.get(&slot)?;
        Some((draft.text.as_str(), draft.error.is_some()))
    }

    /// Uloží všechny rozepsané hodnoty otevřené poznámky: volá se, než uživatel poznámku nebo
    /// panel opustí. Neplatné zůstanou rozepsané s chybou.
    pub(super) fn commit_properties(&mut self) {
        if self.meta.drafts.is_empty() {
            return;
        }
        let note = self.draft_note();
        let keys: Vec<String> = self
            .meta
            .drafts
            .keys()
            .filter(|(path, _)| *path == note)
            .map(|(_, key)| key.clone())
            .collect();
        for key in keys {
            self.submit_property(&key);
        }
    }

    /// Typ vlastnosti: z `types.toml`, jinak podle hodnoty.
    fn kind_of(&self, key: &str, value: &PropertyValue) -> PropertyKind {
        self.workspace
            .as_ref()
            .and_then(|ws| ws.property_kind(key))
            .unwrap_or_else(|| value.kind())
    }

    fn submit_property(&mut self, key: &str) {
        let slot = (self.draft_note(), key.to_owned());
        // V režimu čtení se text nemění, rozepsaná hodnota počká.
        if !self.editor.is_editable() {
            return;
        }
        let Some(input) = self.meta.drafts.get(&slot).map(|draft| draft.text.clone()) else {
            return;
        };
        // Vlastnost, která v poznámce mezitím není, rozepsaná hodnota znovu nezaloží. Novou
        // zapisuje rovnou `add_property`.
        let Some(entry) = self
            .editor
            .properties()
            .and_then(|entries| entries.into_iter().find(|e| e.key == key))
        else {
            return;
        };
        let kind = self.kind_of(key, &entry.value);
        let before = converted(&entry.value, kind);
        match parse(kind, &input) {
            Some(value) => {
                // Hodnota vrácená na původní nic nemění a nemá co přidat do historie úprav.
                if before.as_ref() != Some(&value) {
                    self.write_property(key, &value);
                }
                self.meta.drafts.remove(&slot);
            }
            None if before.is_none() && input.trim() == entry.value.as_text().trim() => {
                self.meta.drafts.remove(&slot);
            }
            None => {
                if let Some(draft) = self.meta.drafts.get_mut(&slot) {
                    draft.error = Some(format!("{}, neuloženo.", mismatch(kind)));
                }
            }
        }
    }

    fn write_property(&mut self, key: &str, value: &PropertyValue) {
        if !self.editor.is_editable() {
            return;
        }
        let text = self.editor.editor().text();
        let edit = samar_md::set_property(&text, key, value);
        self.apply_frontmatter_edit(&text, &edit);
    }

    /// Změní typ vlastnosti v celém vaultu. Hodnota, kterou na něj převést nejde, zůstane
    /// v poznámce, jak je; panel ji ukáže jako text s vysvětlením.
    fn change_kind(&mut self, key: &str, kind: PropertyKind) {
        if let Some(workspace) = &mut self.workspace
            && let Err(error) = workspace.set_property_kind(key, kind)
        {
            self.notice = Some(error);
        }
        let current = self
            .editor
            .properties()
            .and_then(|entries| entries.into_iter().find(|e| e.key == key));
        if let Some(entry) = current
            && let Some(converted) = converted(&entry.value, kind)
            && converted != entry.value
        {
            self.write_property(key, &converted);
        }
        // Rozepsaná hodnota mohla být neplatná jen pro předchozí typ.
        self.submit_property(key);
    }

    fn add_property(&mut self) {
        let key = self.meta.new_key.trim().to_owned();
        if key.is_empty() || !self.editor.is_editable() {
            return;
        }
        let exists = self
            .editor
            .properties()
            .is_some_and(|entries| entries.iter().any(|e| e.key == key));
        if exists {
            self.notice = Some(format!("Vlastnost „{key}“ už v poznámce je."));
            return;
        }
        let kind = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.property_kind(&key))
            .unwrap_or(PropertyKind::Text);
        let empty = PropertyValue::Text(String::new()).convert(kind);
        self.write_property(&key, &empty);
        self.meta.new_key.clear();
    }

    /// Použije úpravu frontmatteru jako jednu úpravu editoru; kurzor zůstane na stejném textu.
    fn apply_frontmatter_edit(&mut self, text: &str, edit: &TextEdit) {
        let chars = |byte: usize| text[..byte.min(text.len())].chars().count();
        self.editor
            .replace_keeping_selection(chars(edit.range.start)..chars(edit.range.end), &edit.text);
        self.touch_autosave();
    }

    fn rename_selected_tag(&mut self) {
        let (Some(old), Some(new)) = (self.meta.selected.clone(), self.meta.renaming.clone())
        else {
            return;
        };
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        match workspace.plan_rename_tag(&old, &new, &mut self.editor) {
            Ok(plan) => {
                let new = new.trim().trim_start_matches('#').to_owned();
                let merged = self
                    .meta
                    .tags
                    .iter()
                    .any(|tag| tag.name.eq_ignore_ascii_case(&new));
                let title = if merged {
                    format!("Sloučit tag #{old} s #{new}?")
                } else {
                    format!("Přejmenovat tag #{old} na #{new}?")
                };
                self.confirm_bulk(
                    &title,
                    super::bulk::BulkAction::RenameTag { old, new },
                    plan,
                );
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// Editor vlastností otevřené poznámky.
    pub(crate) fn properties_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let Some(entries) = self.editor.properties() else {
            return self.label(
                "Frontmatter nejde přečíst (chyba YAML), opravte ho ve zdroji.",
                colors.warning,
            );
        };
        let editable = self.editor.is_editable();
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let note = self.draft_note();
        let mut list = column![].spacing(10);
        if entries.is_empty() {
            list = list.push(self.label("Poznámka nemá vlastnosti.", colors.muted));
        }
        for entry in entries {
            let key = entry.key.clone();
            let kind = self.kind_of(&key, &entry.value);
            let value = converted(&entry.value, kind);
            let misfit = value
                .is_none()
                .then(|| format!("{}, zůstává jako text.", mismatch(kind)));
            let value = value.unwrap_or_else(|| entry.value.convert(PropertyKind::Text));
            let mut header =
                row![container(self.label(key.clone(), colors.accent)).width(Length::Fill)]
                    .spacing(6)
                    .align_y(iced::Alignment::Center);
            if editable {
                let changed = key.clone();
                let kinds = self.compact_select(
                    stop_id("kind", &key),
                    KINDS.to_vec(),
                    KindChoice(kind),
                    move |choice| Message::Meta(MetaMessage::Kind(changed.clone(), choice)),
                );
                header = header.push(stop_in_panel(kinds));
                header = header.push(self.link(
                    "×".to_owned(),
                    false,
                    Message::Meta(MetaMessage::Remove(key.clone())),
                ));
            }
            let field: Element<'_, Message> = match (&value, editable) {
                (PropertyValue::Checkbox(checked), true) => {
                    let toggled = key.clone();
                    let theme = self.theme.clone();
                    let mark = checkbox(*checked)
                        .style(move |_, status| crate::style::checkbox(&theme, status))
                        .on_toggle(move |on| {
                            Message::Meta(MetaMessage::Check(toggled.clone(), on))
                        });
                    let flip = Message::Meta(MetaMessage::Check(key.clone(), !checked));
                    let stop = self
                        .bare_stop(property_id(&key), mark)
                        .on_activate(Some(flip))
                        .untracked();
                    stop_in_panel(stop.into())
                }
                (_, false) => self.label(value.as_text(), colors.fg),
                _ => {
                    let draft = self.meta.drafts.get(&(note.clone(), key.clone()));
                    let error = draft.map_or(misfit, |draft| draft.error.clone());
                    let shown = draft.map_or_else(|| value.as_text(), |draft| draft.text.clone());
                    let placeholder = match kind {
                        PropertyKind::Date => "RRRR-MM-DD",
                        PropertyKind::Number => "číslo",
                        PropertyKind::List => "a, b, c",
                        _ => "prázdné",
                    };
                    let (input, theme) = (key.clone(), self.theme.clone());
                    let invalid = error.is_some();
                    let submit = Message::Meta(MetaMessage::Submit(key.clone()));
                    let confirm = Message::Meta(MetaMessage::Confirm(key.clone()));
                    let field = text_input(placeholder, &shown)
                        .id(property_id(&key))
                        .font(font)
                        .size(size)
                        .on_input(move |text| {
                            Message::Meta(MetaMessage::Input(input.clone(), text))
                        })
                        .on_submit(confirm)
                        .style(move |_, status| {
                            if invalid {
                                crate::style::invalid_field(&theme, status)
                            } else {
                                crate::style::field(&theme, status)
                            }
                        });
                    // Klik jinam hodnotu uloží, Escape ji vrátí, Tab jde na další vlastnost.
                    let stepped = key.clone();
                    let field = Leave::new(
                        field,
                        submit,
                        Message::Meta(MetaMessage::Revert(key.clone())),
                        move |back| Message::Meta(MetaMessage::Step(Some(stepped.clone()), back)),
                    );
                    column![field]
                        .push(error.map(|error| self.label(error, colors.error)))
                        .spacing(2)
                        .into()
                }
            };
            list = list.push(column![header, field].spacing(2));
        }
        if editable {
            let field = text_input("Nová vlastnost + Enter", &self.meta.new_key)
                .style(crate::style::input(&self.theme))
                .font(font)
                .size(size)
                .on_input(|key| Message::Meta(MetaMessage::NewKey(key)))
                .on_submit(Message::Meta(MetaMessage::Add));
            list = list.push(Leave::new(
                field,
                Message::Noop,
                Message::Meta(MetaMessage::LeaveNew),
                |back| Message::Meta(MetaMessage::Step(None, back)),
            ));
        }
        container(list).id(properties_id()).into()
    }

    /// Strom tagů vaultu, poznámky vybraného tagu a jeho přejmenování.
    pub(crate) fn tags_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        if self.meta.tags.is_empty() {
            return self.label("Ve vaultu nejsou tagy.", colors.muted);
        }
        let mut list = column![].spacing(0);
        let nodes = tag_tree(&self.meta.tags);
        // Uzel je vidět, když jsou rozbalení všichni jeho předci.
        let visible = |node: &TagNode| {
            let parts: Vec<&str> = node.name.split('/').collect();
            (1..parts.len()).all(|depth| {
                self.meta
                    .expanded
                    .contains(&parts[..depth].join("/").to_lowercase())
            })
        };
        for node in nodes.iter().filter(|node| visible(node)) {
            let arrow = if !node.has_children {
                "  "
            } else if self.meta.expanded.contains(&node.name.to_lowercase()) {
                "▾ "
            } else {
                "▸ "
            };
            let selected = self.meta.selected.as_deref() == Some(node.name.as_str());
            let mut line = row![].spacing(0);
            line = line.push(
                container(if node.has_children {
                    self.link(
                        arrow.to_owned(),
                        false,
                        Message::Meta(MetaMessage::ToggleTag(node.name.clone())),
                    )
                } else {
                    self.label(arrow, colors.muted)
                })
                .width(Length::Fixed(18.0)),
            );
            line = line.push(self.link(
                format!("#{} ({})", node.label, node.files),
                selected,
                Message::Meta(MetaMessage::SelectTag(node.name.clone())),
            ));
            list = list.push(container(line).padding(Padding {
                left: node.depth as f32 * 14.0,
                ..Padding::ZERO
            }));
        }
        if let Some(tag) = &self.meta.selected {
            let mut detail = column![].spacing(2);
            match &self.meta.renaming {
                Some(name) => {
                    detail = detail.push(self.label(
                        format!("Přejmenovat #{tag} (i podtagy; existující tag se sloučí):"),
                        colors.muted,
                    ));
                    detail = detail.push(
                        text_input("nový název", name)
                            .style(crate::style::input(&self.theme))
                            .font(self.ui_font.font)
                            .size(self.theme.font.size)
                            .on_input(|name| Message::Meta(MetaMessage::RenameInput(name)))
                            .on_submit(Message::Meta(MetaMessage::RenameSubmit)),
                    );
                    detail = detail.push(row![
                        self.link(
                            "Přejmenovat".into(),
                            true,
                            Message::Meta(MetaMessage::RenameSubmit)
                        ),
                        self.link(
                            "Zrušit".into(),
                            false,
                            Message::Meta(MetaMessage::RenameCancel)
                        ),
                    ]);
                }
                None => {
                    detail = detail.push(self.link(
                        format!("Přejmenovat nebo sloučit #{tag}…"),
                        false,
                        Message::Meta(MetaMessage::RenameStart),
                    ));
                }
            }
            detail = detail.push(self.label(format!("Poznámky s #{tag}"), colors.accent));
            for path in &self.meta.files {
                detail =
                    detail.push(self.link(path.clone(), false, Message::OpenNote(path.clone())));
            }
            list = list.push(container(detail).padding(Padding {
                top: 12.0,
                ..Padding::ZERO
            }));
        }
        list.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn drafts_stay_in_the_vault_they_were_written_in() {
        const NOTE: &str = "---\ntermin: 2026-01-01\nstav: nový\n---\ntext\n";
        let first = vault_dir(&[("a.md", NOTE)]);
        let second = vault_dir(&[("a.md", NOTE)]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(first.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let input = |app: &mut Samar, key: &str, value: &str| {
            let _ = app.update(Message::Meta(MetaMessage::Input(key.into(), value.into())));
        };
        input(&mut app, "stav", "hotový");
        input(&mut app, "termin", "nesmysl");
        assert!(app.property_draft("termin").is_some());

        let _ = app.update(Message::OpenVault(second.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let read =
            |dir: &tempfile::TempDir| std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        // Platný koncept se uložil do svého vaultu, neplatný zanikl; druhý vault je beze změny.
        assert!(read(&first).contains("stav: hotový"), "{}", read(&first));
        assert!(app.property_draft("termin").is_none() && app.property_draft("stav").is_none());
        app.commit_properties();
        assert_eq!(app.editor.editor().text(), NOTE);
        assert_eq!(read(&second), NOTE);
    }

    #[test]
    fn a_draft_does_not_bring_back_a_removed_property() {
        let dir = vault_dir(&[("a.md", "---\nstav: nový\nx: 1\n---\ntext\n")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let _ = app.update(Message::Meta(MetaMessage::Input(
            "stav".into(),
            "hotový".into(),
        )));
        app.editor.replace_text("---\nx: 1\n---\ntext\n");
        app.commit_properties();
        assert_eq!(app.editor.editor().text(), "---\nx: 1\n---\ntext\n");
    }

    fn tag(name: &str, files: usize) -> TagCount {
        TagCount {
            name: name.to_owned(),
            files,
        }
    }

    #[test]
    fn tags_differing_in_case_share_a_node() {
        let nodes = tag_tree(&[tag("Projekt", 1), tag("projekt/web", 1)]);
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["Projekt", "projekt/web"]);
        assert!(nodes[0].has_children);
    }

    #[test]
    fn nested_tags_become_a_tree_with_totals() {
        let nodes = tag_tree(&[tag("projekt/samar", 2), tag("projekt/web", 1), tag("x", 4)]);
        let shown: Vec<(&str, &str, usize, usize, bool)> = nodes
            .iter()
            .map(|n| {
                (
                    n.name.as_str(),
                    n.label.as_str(),
                    n.depth,
                    n.files,
                    n.has_children,
                )
            })
            .collect();
        assert_eq!(
            shown,
            vec![
                ("projekt", "projekt", 0, 3, true),
                ("projekt/samar", "samar", 1, 2, false),
                ("projekt/web", "web", 1, 1, false),
                ("x", "x", 0, 4, false),
            ]
        );
    }

    #[test]
    fn tags_are_sorted_the_czech_way() {
        let nodes = tag_tree(&[tag("windows", 1), tag("čeština", 1), tag("cesta", 1)]);
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["cesta", "čeština", "windows"]);
    }
}
