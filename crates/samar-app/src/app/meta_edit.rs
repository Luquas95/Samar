//! Rychlá a hromadná úprava frontmatteru (modul `meta-edit`, jako plugin MetaEdit): nastavit,
//! přejmenovat nebo odebrat vlastnost v otevřené poznámce, ve složce, u poznámek s tagem nebo
//! v celém vaultu. Mění se jen řádky dané vlastnosti (`samar_md::set_property` a spol.).

use std::fmt;

use iced::widget::{Column, column, container, mouse_area, row, text_input};
use iced::{Element, Length, Task};

use super::maintenance::property_value;
use super::{Message, Samar};
use crate::style;
use crate::workspace::parent_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Note,
    Folder,
    Tag,
    Vault,
}

impl Scope {
    const ALL: [Self; 4] = [Self::Note, Self::Folder, Self::Tag, Self::Vault];
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Note => "Otevřená poznámka",
            Self::Folder => "Složka otevřené poznámky",
            Self::Tag => "Poznámky s tagem",
            Self::Vault => "Celý vault",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operation {
    Set,
    Rename,
    Remove,
}

impl Operation {
    const ALL: [Self; 3] = [Self::Set, Self::Rename, Self::Remove];
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Set => "Nastavit hodnotu",
            Self::Rename => "Přejmenovat klíč",
            Self::Remove => "Odebrat vlastnost",
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct MetaEdit {
    scope: Scope,
    operation: Operation,
    tag: String,
    key: String,
    value: String,
    /// Vlastnosti otevřené poznámky (klíč, hodnota) pro rychlý výběr.
    note_keys: Vec<(String, String)>,
    /// Kolik poznámek rozsah zahrnuje.
    count: usize,
}

#[derive(Debug, Clone)]
pub(crate) enum MetaEditMessage {
    Scope(Scope),
    Operation(Operation),
    Tag(String),
    Key(String),
    Value(String),
    PickKey(usize),
    Run,
    Close,
}

fn key_id() -> iced::widget::Id {
    iced::widget::Id::new("meta-edit-key")
}

/// Má poznámka tag `tag` (nebo jeho podtag)? Bez ohledu na velikost písmen.
fn has_tag(text: &str, tag: &str) -> bool {
    let tag = tag.trim().trim_start_matches('#').to_lowercase();
    !tag.is_empty()
        && samar_md::parse(text).tags.iter().any(|t| {
            let name = t.name.to_lowercase();
            name == tag || name.starts_with(&format!("{tag}/"))
        })
}

impl Samar {
    pub(super) fn open_meta_edit(&mut self) -> Task<Message> {
        let Some(workspace) = &self.workspace else {
            return Task::none();
        };
        let has_note = workspace.note().is_some();
        let note_keys = samar_md::property_entries(&self.editor.editor().text())
            .filter(|_| has_note)
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.key, e.value.as_text()))
            .collect();
        let mut dialog = MetaEdit {
            scope: if has_note { Scope::Note } else { Scope::Vault },
            operation: Operation::Set,
            tag: String::new(),
            key: String::new(),
            value: String::new(),
            note_keys,
            count: 0,
        };
        dialog.count = self.meta_targets(&dialog).len();
        self.overlay = None;
        self.meta_edit = Some(dialog);
        self.editor.set_suspended(true);
        Task::done(Message::Focus(key_id()))
    }

    /// Poznámky, kterých se úprava týká.
    fn meta_targets(&self, dialog: &MetaEdit) -> Vec<String> {
        let Some(workspace) = &self.workspace else {
            return Vec::new();
        };
        let current = workspace.note().map(|n| n.relative().to_owned());
        if dialog.scope == Scope::Note {
            return current.into_iter().collect();
        }
        let notes = workspace.vault().list_notes().unwrap_or_default();
        match dialog.scope {
            Scope::Note | Scope::Vault => notes,
            Scope::Folder => {
                let folder = current.as_deref().map_or("", parent_of);
                notes
                    .into_iter()
                    .filter(|n| folder.is_empty() || n.starts_with(&format!("{folder}/")))
                    .collect()
            }
            Scope::Tag => notes
                .into_iter()
                .filter(|n| {
                    workspace
                        .vault()
                        .resolve(n)
                        .ok()
                        .and_then(|p| std::fs::read_to_string(p).ok())
                        .is_some_and(|text| has_tag(&text, &dialog.tag))
                })
                .collect(),
        }
    }

    pub(super) fn meta_edit_message(&mut self, message: MetaEditMessage) {
        let Some(dialog) = &mut self.meta_edit else {
            return;
        };
        let mut recount = false;
        match message {
            MetaEditMessage::Scope(scope) => {
                dialog.scope = scope;
                recount = true;
            }
            MetaEditMessage::Operation(op) => dialog.operation = op,
            MetaEditMessage::Tag(tag) => {
                dialog.tag = tag;
                recount = true;
            }
            MetaEditMessage::Key(key) => dialog.key = key,
            MetaEditMessage::Value(value) => dialog.value = value,
            MetaEditMessage::PickKey(index) => {
                if let Some((key, value)) = dialog.note_keys.get(index).cloned() {
                    dialog.key = key;
                    if dialog.operation == Operation::Set {
                        dialog.value = value;
                    }
                }
            }
            MetaEditMessage::Close => {
                self.meta_edit = None;
                self.editor.request_focus();
            }
            MetaEditMessage::Run => {
                if let Some(dialog) = self.meta_edit.take() {
                    self.run_meta_edit(&dialog);
                }
                self.editor.request_focus();
            }
        }
        if recount && let Some(dialog) = self.meta_edit.clone() {
            let count = self.meta_targets(&dialog).len();
            if let Some(open) = &mut self.meta_edit {
                open.count = count;
            }
        }
    }

    fn run_meta_edit(&mut self, dialog: &MetaEdit) {
        let key = dialog.key.trim();
        if key.is_empty() {
            self.notice = Some("Vlastnosti: zadej klíč.".into());
            return;
        }
        let targets = self.meta_targets(dialog);
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if let Err(error) = workspace.save_before_bulk(&self.editor) {
            self.notice = Some(error);
            return;
        }
        let mut plan = samar_index::BulkPlan::default();
        let mut errors = Vec::new();
        for path in &targets {
            let text = match workspace
                .vault()
                .resolve(path)
                .map_err(|e| e.to_string())
                .and_then(|p| std::fs::read_to_string(p).map_err(samar_core::io_text))
            {
                Ok(text) => text,
                Err(error) => {
                    errors.push(format!("{path}: {error}"));
                    continue;
                }
            };
            let edit = match dialog.operation {
                Operation::Set => {
                    let existing = samar_md::property_entries(&text)
                        .unwrap_or_default()
                        .into_iter()
                        .find(|e| e.key == key)
                        .map(|e| e.value);
                    let value = property_value(existing.as_ref(), &dialog.value);
                    Some(samar_md::set_property(&text, key, &value))
                }
                Operation::Rename => samar_md::rename_property(&text, key, dialog.value.trim()),
                Operation::Remove => samar_md::remove_property(&text, key),
            };
            let Some(edit) = edit else {
                continue;
            };
            let mut new = text.clone();
            new.replace_range(edit.range, &edit.text);
            if new == text {
                continue;
            }
            plan.changes.push(samar_index::FileChange {
                path: path.clone(),
                before: text,
                after: new,
            });
        }
        if plan.changes.is_empty() {
            let mut notice = "Vlastnosti: žádná poznámka se nemění.".to_owned();
            for error in &errors {
                notice.push(' ');
                notice.push_str(error);
            }
            self.notice = Some(notice);
            return;
        }
        if plan.changes.len() == 1 {
            // Jedna poznámka není hromadná operace, náhled by jen zdržoval.
            self.run_bulk(super::bulk::BulkAction::Properties { errors }, plan);
            return;
        }
        self.confirm_bulk(
            "Upravit vlastnosti?",
            super::bulk::BulkAction::Properties { errors },
            plan,
        );
    }

    /// Rámeček dialogu uprostřed okna; klik mimo něj pošle `dismiss`.
    pub(crate) fn modal<'a>(
        &self,
        body: Column<'a, Message>,
        width: f32,
        dismiss: Message,
    ) -> Element<'a, Message> {
        // Tab v dotazu krouží jen mezi jeho tlačítky, stejně jako nad Nastavením.
        let panel = self
            .modal_panel(body, width)
            .id(super::focus_ring::prompt_dialog_id());
        mouse_area(
            container(mouse_area(panel).on_press(Message::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([60, 0])
                .align_x(iced::Alignment::Center),
        )
        .on_press(dismiss)
        .into()
    }

    /// Dialog uprostřed otevřeného Nastavení, které pod ním ztmavne. Kliky ani ukazatel k němu
    /// neprojdou, klik vedle pošle `dismiss`.
    pub(crate) fn modal_over_settings<'a>(
        &self,
        body: Column<'a, Message>,
        width: f32,
        dismiss: Message,
    ) -> Element<'a, Message> {
        // Podle značky krouží klávesnice (Tab) jen mezi tlačítky dialogu.
        let panel = self
            .modal_panel(body, width)
            .id(super::focus_ring::prompt_dialog_id());
        let panel = mouse_area(panel).on_press(Message::Noop);
        mouse_area(
            container(panel)
                .center(Length::Fill)
                .style(|_| style::scrim()),
        )
        .on_press(dismiss)
        .interaction(iced::mouse::Interaction::Idle)
        .into()
    }

    /// Plocha dialogu, stejná jako u Nastavení.
    fn modal_panel<'a>(
        &self,
        body: Column<'a, Message>,
        width: f32,
    ) -> container::Container<'a, Message> {
        let theme = self.theme.clone();
        container(body)
            .padding(16)
            .width(Length::Fixed(width))
            .style(move |_| style::dialog(&theme))
    }

    pub(crate) fn meta_edit_view<'a>(&'a self, dialog: &'a MetaEdit) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let msg = Message::MetaEdit;
        let field = |label: &'a str, content: Element<'a, Message>| -> Element<'a, Message> {
            row![
                container(self.label(label, colors.muted)).width(Length::Fixed(120.0)),
                content
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into()
        };
        let input = |placeholder: &str, value: &str| {
            text_input(placeholder, value)
                .style(style::input(&self.theme))
                .font(font)
                .size(size)
                .padding([3, 6])
        };
        let mut body = column![self.label("Vlastnosti (MetaEdit)", colors.accent)].spacing(8);
        body = body.push(field(
            "Rozsah",
            self.form_select("scope", Scope::ALL.to_vec(), dialog.scope, move |s| {
                msg(MetaEditMessage::Scope(s))
            }),
        ));
        if dialog.scope == Scope::Tag {
            body = body.push(field(
                "Tag",
                input("projekt/samar", &dialog.tag)
                    .on_input(move |v| msg(MetaEditMessage::Tag(v)))
                    .into(),
            ));
        }
        body = body.push(field(
            "Operace",
            self.form_select(
                "operation",
                Operation::ALL.to_vec(),
                dialog.operation,
                move |o| msg(MetaEditMessage::Operation(o)),
            ),
        ));
        body = body.push(field(
            "Klíč",
            input("stav", &dialog.key)
                .id(key_id())
                .on_input(move |v| msg(MetaEditMessage::Key(v)))
                .on_submit(msg(MetaEditMessage::Run))
                .into(),
        ));
        if !dialog.note_keys.is_empty() {
            let mut keys = row![].spacing(10);
            for (index, (key, _)) in dialog.note_keys.iter().enumerate() {
                keys = keys.push(self.prompt_link(
                    key,
                    *key == dialog.key,
                    msg(MetaEditMessage::PickKey(index)),
                ));
            }
            body = body.push(field("V poznámce", keys.wrap().into()));
        }
        match dialog.operation {
            Operation::Set => {
                body = body.push(field(
                    "Hodnota",
                    input("hodnota (seznam: a, b)", &dialog.value)
                        .on_input(move |v| msg(MetaEditMessage::Value(v)))
                        .on_submit(msg(MetaEditMessage::Run))
                        .into(),
                ));
            }
            Operation::Rename => {
                body = body.push(field(
                    "Nový klíč",
                    input("nový klíč", &dialog.value)
                        .on_input(move |v| msg(MetaEditMessage::Value(v)))
                        .on_submit(msg(MetaEditMessage::Run))
                        .into(),
                ));
            }
            Operation::Remove => {}
        }
        body = body.push(self.label(
            format!(
                "Rozsah: {}",
                super::bars::plural(dialog.count, "poznámka", "poznámky", "poznámek")
            ),
            colors.muted,
        ));
        body = body.push(self.prompt_buttons([
            (
                "Provést",
                "Změnit vlastnost v poznámkách z rozsahu",
                msg(MetaEditMessage::Run),
            ),
            (
                "Zrušit",
                "Zavřít bez změny (Esc)",
                msg(MetaEditMessage::Close),
            ),
        ]));
        self.modal(body, 600.0, msg(MetaEditMessage::Close))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn run(app: &mut Samar, messages: Vec<MetaEditMessage>) {
        let _ = app.update(Message::OpenMetaEdit);
        for message in messages {
            let _ = app.update(Message::MetaEdit(message));
        }
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Run));
        // Víc poznámek čeká na potvrzení náhledu.
        if matches!(app.prompt, Some(crate::app::Prompt::ConfirmBulk { .. })) {
            let _ = app.update(Message::PromptSubmit);
        }
    }

    #[test]
    fn quick_edit_sets_a_property_of_the_open_note() {
        let dir = vault_dir(&[("a.md", "---\nstav: nový\npočet: 1\n---\ntext\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        let _ = app.update(Message::OpenMetaEdit);
        let dialog = app.meta_edit.as_ref().unwrap();
        assert_eq!(dialog.count, 1);
        assert_eq!(dialog.note_keys.len(), 2);
        let _ = app.update(Message::MetaEdit(MetaEditMessage::PickKey(1)));
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Value("5".into())));
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Run));
        assert_eq!(
            app.editor.editor().text(),
            "---\nstav: nový\npočet: 5\n---\ntext\n"
        );
    }

    #[test]
    fn bulk_edits_by_folder_tag_and_vault() {
        let dir = vault_dir(&[
            ("P/a.md", "---\nstav: nový\n---\n#projekt\n"),
            ("P/b.md", "bez\n"),
            ("c.md", "---\ntags: [projekt/web]\nstav: x\n---\n"),
            ("d.md", "---\nstav: y\n---\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("P/a.md");
        let read = |p: &str| std::fs::read_to_string(dir.path().join(p)).unwrap();

        run(
            &mut app,
            vec![
                MetaEditMessage::Scope(Scope::Folder),
                MetaEditMessage::Key("hotovo".into()),
                MetaEditMessage::Value("false".into()),
            ],
        );
        assert_eq!(read("P/b.md"), "---\nhotovo: false\n---\nbez\n");
        assert_eq!(
            app.editor.editor().text(),
            "---\nstav: nový\nhotovo: false\n---\n#projekt\n"
        );
        assert_eq!(read("d.md"), "---\nstav: y\n---\n");

        let _ = app.update(Message::OpenMetaEdit);
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Scope(Scope::Tag)));
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Tag("#Projekt".into())));
        assert_eq!(app.meta_edit.as_ref().unwrap().count, 2);
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Operation(
            Operation::Rename,
        )));
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Key("stav".into())));
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Value("fáze".into())));
        let _ = app.update(Message::MetaEdit(MetaEditMessage::Run));
        // Dvě poznámky: náhled, pak potvrzení.
        assert_eq!(read("c.md"), "---\ntags: [projekt/web]\nstav: x\n---\n");
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(read("c.md"), "---\ntags: [projekt/web]\nfáze: x\n---\n");
        assert_eq!(read("d.md"), "---\nstav: y\n---\n");

        run(
            &mut app,
            vec![
                MetaEditMessage::Scope(Scope::Vault),
                MetaEditMessage::Operation(Operation::Remove),
                MetaEditMessage::Key("stav".into()),
            ],
        );
        assert_eq!(read("d.md"), "---\n---\n");
        let notice = app.message();
        assert!(notice.contains("upraveno 1 poznámka"), "{notice}");
    }
}
