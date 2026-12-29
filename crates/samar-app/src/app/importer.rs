//! Import JSON/CSV do poznámek podle šablony (modul `importer`, jako JSON/CSV Importer):
//! každý záznam = jedna poznámka. Šablona dostane hodnoty sloupců jako `{{field:sloupec}}`
//! (a v JS jako `answers`), název poznámky je také šablona (výchozí `{{field:první sloupec}}`).
//! Bez šablony se sloupce zapíšou jako vlastnosti frontmatteru.

use std::fmt;
use std::path::PathBuf;

use iced::widget::{column, container, row, text_input};
use iced::{Element, Length, Task};
use samar_core::import::{ImportFormat, Record, parse_records, sanitize_name};
use samar_template::Context;

use super::maintenance::property_value;
use super::{Message, Samar};

/// Šablona pro import; `None` = bez šablony.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TemplateChoice(Option<String>);

impl fmt::Display for TemplateChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(name) => f.write_str(name),
            None => f.write_str("(bez šablony: sloupce jako vlastnosti)"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Importer {
    file: String,
    template: Option<String>,
    folder: String,
    name: String,
    /// Načtené záznamy, nebo chyba čtení.
    records: Option<Result<Vec<Record>, String>>,
    templates: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum ImportMessage {
    File(String),
    Browse,
    Picked(Option<PathBuf>),
    Load,
    Template(TemplateChoice),
    Folder(String),
    Name(String),
    Run,
    Close,
}

async fn pick_file() -> Option<PathBuf> {
    crate::dialogs::pick_file(
        "Soubor k importu",
        "JSON a CSV",
        &["json", "csv", "tsv", "txt"],
    )
    .await
}

/// Výchozí šablona názvu: sloupec „title“, „name“, „název“… nebo první.
fn default_name(record: &Record) -> String {
    let key = ["title", "název", "nazev", "name", "jméno", "jmeno"]
        .iter()
        .find_map(|wanted| record.keys().find(|k| k.to_lowercase() == *wanted))
        .or_else(|| record.keys().next());
    key.map(|k| format!("{{{{field:{k}}}}}"))
        .unwrap_or_default()
}

impl Samar {
    pub(super) fn open_importer(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        self.overlay = None;
        self.editor.set_suspended(true);
        self.importer = Some(Importer {
            folder: "Import".into(),
            templates: workspace.template_names(),
            ..Importer::default()
        });
    }

    pub(super) fn import_message(&mut self, message: ImportMessage) -> Task<Message> {
        let Some(dialog) = &mut self.importer else {
            return Task::none();
        };
        match message {
            ImportMessage::File(file) => {
                dialog.file = file;
                dialog.records = None;
            }
            // Na Androidu se soubor vybírá procházením úložiště přímo v aplikaci.
            ImportMessage::Browse if cfg!(target_os = "android") => {
                return Task::perform(crate::dialogs::storage_root(), |root| {
                    Message::BrowseStorage(root, super::palette::BrowseFor::ImportFile)
                });
            }
            ImportMessage::Browse => {
                return Task::perform(pick_file(), |p| Message::Import(ImportMessage::Picked(p)));
            }
            ImportMessage::Picked(Some(path)) => {
                dialog.file = path.to_string_lossy().into_owned();
                return self.import_message(ImportMessage::Load);
            }
            ImportMessage::Picked(None) => {}
            ImportMessage::Load => {
                let file = dialog.file.trim();
                // Relativní cesta se bere od kořene vaultu.
                let path = match (std::path::Path::new(file).is_absolute(), &self.workspace) {
                    (false, Some(workspace)) => workspace.vault().root().join(file),
                    _ => PathBuf::from(file),
                };
                let records = match ImportFormat::from_path(file) {
                    None => Err("Soubor musí mít příponu .json, .csv nebo .tsv.".to_owned()),
                    Some(format) => std::fs::read_to_string(&path)
                        .map_err(|e| format!("{file}: {}", samar_core::io_message(&e)))
                        .and_then(|text| parse_records(&text, format)),
                };
                if let (Ok(records), true) = (&records, dialog.name.trim().is_empty()) {
                    dialog.name = records.first().map(default_name).unwrap_or_default();
                }
                dialog.records = Some(records);
            }
            ImportMessage::Template(choice) => dialog.template = choice.0,
            ImportMessage::Folder(folder) => dialog.folder = folder,
            ImportMessage::Name(name) => dialog.name = name,
            ImportMessage::Close => {
                self.importer = None;
                self.editor.request_focus();
            }
            ImportMessage::Run => {
                if dialog.records.is_none() {
                    let _ = self.import_message(ImportMessage::Load);
                }
                if let Some(dialog) = self.importer.take() {
                    self.run_import(&dialog);
                }
                self.editor.request_focus();
            }
        }
        Task::none()
    }

    fn run_import(&mut self, dialog: &Importer) {
        let records = match &dialog.records {
            Some(Ok(records)) => records,
            Some(Err(error)) => {
                self.notice = Some(format!("Import: {error}"));
                return;
            }
            None => return,
        };
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let template = match &dialog.template {
            Some(name) => match workspace.read_template(name) {
                Ok(text) => Some(text),
                Err(error) => {
                    self.notice = Some(error);
                    return;
                }
            },
            None => None,
        };
        let folder = dialog.folder.trim().trim_matches('/');
        let now = crate::clock::now();
        let name_template = if dialog.name.trim().is_empty() {
            records.first().map(default_name).unwrap_or_default()
        } else {
            dialog.name.clone()
        };
        let (mut created, mut skipped) = (0, 0);
        let mut errors = Vec::new();
        for record in records {
            let context = Context {
                path: String::new(),
                now,
            };
            let name =
                sanitize_name(&samar_template::render(&name_template, &context, record).text);
            let path = if folder.is_empty() {
                format!("{name}.md")
            } else {
                format!("{folder}/{name}.md")
            };
            if workspace.note_exists(&path) {
                skipped += 1;
                continue;
            }
            let text = match &template {
                Some(template) => {
                    let context = Context {
                        path: path.clone(),
                        now,
                    };
                    let rendered = samar_template::render(template, &context, record);
                    errors.extend(rendered.errors);
                    rendered.text
                }
                None => {
                    let mut text = String::new();
                    for (key, value) in record {
                        let edit = samar_md::set_property(&text, key, &property_value(None, value));
                        text.replace_range(edit.range, &edit.text);
                    }
                    text
                }
            };
            let result = workspace
                .create_note_at(&path)
                .and_then(|()| workspace.write_note(&path, &text, &mut self.editor));
            match result {
                Ok(()) => created += 1,
                Err(error) => errors.push(format!("{path}: {error}")),
            }
        }
        let mut notice = format!(
            "Import: vytvořeno {}",
            super::bars::plural(created, "poznámka", "poznámky", "poznámek")
        );
        if skipped > 0 {
            notice.push_str(&format!(", přeskočeno {skipped} (už existují)"));
        }
        notice.push('.');
        if !errors.is_empty() {
            errors.dedup();
            notice.push(' ');
            notice.push_str(&errors.join(" "));
        }
        self.notice = Some(notice);
    }

    pub(crate) fn importer_view<'a>(&'a self, dialog: &'a Importer) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let msg = Message::Import;
        let field = |label: &'a str, content: Element<'a, Message>| -> Element<'a, Message> {
            row![
                container(self.label(label, colors.muted)).width(Length::Fixed(130.0)),
                content
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into()
        };
        let input = |placeholder: &str, value: &str| {
            text_input(placeholder, value)
                .style(crate::style::input(&self.theme))
                .font(font)
                .size(size)
                .padding([3, 6])
        };
        let mut body = column![self.label("Import JSON/CSV do poznámek", colors.accent)].spacing(8);
        body = body.push(field(
            "Soubor",
            row![
                input("/cesta/data.csv", &dialog.file)
                    .on_input(move |v| msg(ImportMessage::File(v)))
                    .on_submit(msg(ImportMessage::Load)),
                self.prompt_link("Vybrat…", false, msg(ImportMessage::Browse)),
                self.prompt_link("Načíst", false, msg(ImportMessage::Load)),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into(),
        ));
        match &dialog.records {
            Some(Ok(records)) => {
                let columns: Vec<&str> = records
                    .first()
                    .map(|r| r.keys().map(String::as_str).collect())
                    .unwrap_or_default();
                body = body.push(field(
                    "Načteno",
                    self.label(
                        format!(
                            "{} · sloupce: {}",
                            super::bars::plural(records.len(), "záznam", "záznamy", "záznamů"),
                            columns.join(", ")
                        ),
                        colors.fg,
                    ),
                ));
            }
            Some(Err(error)) => {
                body = body.push(field("Chyba", self.label(error.clone(), colors.error)))
            }
            None => {}
        }
        let mut choices = vec![TemplateChoice(None)];
        choices.extend(
            dialog
                .templates
                .iter()
                .cloned()
                .map(|t| TemplateChoice(Some(t))),
        );
        body = body.push(field(
            "Šablona",
            self.form_select(
                "template",
                choices,
                TemplateChoice(dialog.template.clone()),
                move |c| msg(ImportMessage::Template(c)),
            ),
        ));
        body = body.push(field(
            "Složka",
            input("Import", &dialog.folder)
                .on_input(move |v| msg(ImportMessage::Folder(v)))
                .into(),
        ));
        body = body.push(field(
            "Název poznámky",
            input("{{field:název}}", &dialog.name)
                .on_input(move |v| msg(ImportMessage::Name(v)))
                .on_submit(msg(ImportMessage::Run))
                .into(),
        ));
        body = body.push(self.label(
            "V šabloně i názvu: {{field:sloupec}}; existující poznámky se přeskočí.",
            colors.muted,
        ));
        body = body.push(self.prompt_buttons([
            (
                "Importovat",
                "Založit poznámky z načtených dat",
                msg(ImportMessage::Run),
            ),
            (
                "Zrušit",
                "Zavřít bez importu (Esc)",
                msg(ImportMessage::Close),
            ),
        ]));
        self.modal(body, 680.0, msg(ImportMessage::Close))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn csv_rows_become_notes_from_a_template_and_existing_ones_are_skipped() {
        let dir = vault_dir(&[
            (
                ".samar/templates/kniha.md",
                "# {{field:název}}\nAutor: {{field:autor}}\nCena: {{js: answers.cena * 2}}\n",
            ),
            ("Knihy/Duna.md", "stará\n"),
        ]);
        let data = dir.path().join("data.csv");
        std::fs::write(
            &data,
            "název;autor;cena\nDuna;Herbert;100\nR.U.R.: hra;Čapek;50\n",
        )
        .unwrap();
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenImporter);
        let msg = |m| Message::Import(m);
        let _ = app.update(msg(ImportMessage::File(
            data.to_string_lossy().into_owned(),
        )));
        let _ = app.update(msg(ImportMessage::Load));
        assert_eq!(app.importer.as_ref().unwrap().name, "{{field:název}}");
        let _ = app.update(msg(ImportMessage::Template(TemplateChoice(Some(
            "kniha".into(),
        )))));
        let _ = app.update(msg(ImportMessage::Folder("Knihy".into())));
        let _ = app.update(msg(ImportMessage::Run));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Knihy/R.U.R. hra.md")).unwrap(),
            "# R.U.R.: hra\nAutor: Čapek\nCena: 100\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Knihy/Duna.md")).unwrap(),
            "stará\n"
        );
        let notice = app.notice.clone().unwrap();
        assert!(
            notice.contains("vytvořeno 1 poznámka, přeskočeno 1"),
            "{notice}"
        );
    }

    #[test]
    fn json_without_a_template_writes_properties() {
        let dir = vault_dir(&[("a.md", "")]);
        let data = dir.path().join("lidé.json");
        std::fs::write(
            &data,
            r#"{"lidé": [{"jméno": "Eva", "věk": 30, "aktivní": true}]}"#,
        )
        .unwrap();
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenImporter);
        // Relativní cesta od kořene vaultu.
        assert!(data.starts_with(dir.path()));
        let _ = app.update(Message::Import(ImportMessage::File("lidé.json".into())));
        let _ = app.update(Message::Import(ImportMessage::Folder("".into())));
        let _ = app.update(Message::Import(ImportMessage::Run));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Eva.md")).unwrap(),
            "---\naktivní: true\njméno: Eva\nvěk: 30\n---\n"
        );
    }

    #[test]
    fn unsupported_or_missing_files_are_reported() {
        let dir = vault_dir(&[("a.md", "")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenImporter);
        let _ = app.update(Message::Import(ImportMessage::File(
            "/neni/data.xlsx".into(),
        )));
        let _ = app.update(Message::Import(ImportMessage::Run));
        assert!(app.notice.as_deref().unwrap().contains("příponu"));
    }
}
