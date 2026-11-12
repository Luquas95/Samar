//! Šablony (modul `templates`): automatická šablona nové poznámky podle složky, vložení šablony
//! do otevřené poznámky a dialog s otázkami `{{prompt:…}}` a `{{select:…}}`.

use std::collections::BTreeMap;

use chrono::NaiveDateTime;
use iced::widget::{Id, column, container, mouse_area, pick_list, row, text_input};
use iced::{Element, Length, Task};
use samar_template::{Context, Question};

use super::{Message, Samar};
use crate::style;

/// Kam se vyplněná šablona zapíše.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TemplateTarget {
    /// Celý obsah nové (prázdné) poznámky.
    NewNote(String),
    /// Na místo kurzoru otevřené poznámky.
    Insert,
}

/// Šablona čekající na odpovědi.
#[derive(Debug, Clone)]
pub(crate) struct TemplateDialog {
    name: String,
    text: String,
    target: TemplateTarget,
    now: NaiveDateTime,
    questions: Vec<Question>,
    answers: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum TemplateMessage {
    Answer(usize, String),
    Accept,
    Cancel,
}

pub(crate) fn first_input_id() -> Id {
    Id::new("template-question-0")
}

fn input_id(index: usize) -> Id {
    if index == 0 {
        first_input_id()
    } else {
        Id::from(format!("template-question-{index}"))
    }
}

impl Samar {
    /// Nová poznámka `path` dostane šablonu podle pravidel (`[[templates.rule]]`), je-li modul
    /// zapnutý. Vrací úlohu (zaměření prvního pole dialogu).
    pub(super) fn apply_folder_template(&mut self, path: &str) -> Task<Message> {
        if !self.module_on(super::modules::TEMPLATES) {
            return Task::none();
        }
        let Some(workspace) = &self.workspace else {
            return Task::none();
        };
        let (template, warnings) = workspace.template_for(path);
        if !warnings.is_empty() {
            self.notice = Some(warnings.join(" "));
        }
        match template {
            Some(name) => self.start_template(
                &name,
                TemplateTarget::NewNote(path.to_owned()),
                chrono::Local::now().naive_local(),
            ),
            None => Task::none(),
        }
    }

    /// Načte šablonu a buď ji hned vyplní, nebo se nejdřív zeptá na odpovědi.
    pub(super) fn start_template(
        &mut self,
        name: &str,
        target: TemplateTarget,
        now: NaiveDateTime,
    ) -> Task<Message> {
        let Some(workspace) = &self.workspace else {
            return Task::none();
        };
        if target == TemplateTarget::Insert
            && (!self.editor.is_editable() || workspace.note().is_none())
        {
            self.notice =
                Some("Šablonu jde vložit jen do otevřené poznámky v režimu úprav.".into());
            return Task::none();
        }
        let text = match workspace.read_template(name) {
            Ok(text) => text,
            Err(error) => {
                self.notice = Some(error);
                return Task::none();
            }
        };
        let questions = samar_template::questions(&text);
        let answers = questions
            .iter()
            .map(|question| match question {
                Question::Prompt { .. } => String::new(),
                Question::Select { options, .. } => options.first().cloned().unwrap_or_default(),
            })
            .collect();
        let dialog = TemplateDialog {
            name: name.to_owned(),
            text,
            target,
            now,
            questions,
            answers,
        };
        if dialog.questions.is_empty() {
            self.fill_template(&dialog);
            return Task::none();
        }
        self.overlay = None;
        let focus = matches!(dialog.questions.first(), Some(Question::Prompt { .. }));
        self.template_dialog = Some(dialog);
        self.editor.set_suspended(true);
        if focus {
            Task::done(Message::Focus(first_input_id()))
        } else {
            Task::none()
        }
    }

    pub(super) fn template_message(&mut self, message: TemplateMessage) {
        let Some(dialog) = &mut self.template_dialog else {
            return;
        };
        match message {
            TemplateMessage::Answer(index, value) => {
                if let Some(answer) = dialog.answers.get_mut(index) {
                    *answer = value;
                }
            }
            TemplateMessage::Accept => {
                if let Some(dialog) = self.template_dialog.take() {
                    self.fill_template(&dialog);
                }
                self.editor.request_focus();
            }
            TemplateMessage::Cancel => {
                self.template_dialog = None;
                self.editor.request_focus();
            }
        }
    }

    /// Vyplní šablonu a zapíše ji do cíle; kurzor postaví na `{{cursor}}`.
    fn fill_template(&mut self, dialog: &TemplateDialog) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let path = match &dialog.target {
            TemplateTarget::NewNote(path) => path.clone(),
            TemplateTarget::Insert => match workspace.note() {
                Some(note) => note.relative().to_owned(),
                None => return,
            },
        };
        let answers: BTreeMap<String, String> = dialog
            .questions
            .iter()
            .zip(&dialog.answers)
            .map(|(question, answer)| (question.key().to_owned(), answer.clone()))
            .collect();
        let context = Context {
            path: path.clone(),
            now: dialog.now,
        };
        let rendered = samar_template::render(&dialog.text, &context, &answers);
        if !rendered.errors.is_empty() {
            self.notice = Some(format!(
                "Šablona „{}“: {}",
                dialog.name,
                rendered.errors.join(" ")
            ));
        }
        let cursor_chars = rendered
            .cursor
            .map(|byte| rendered.text[..byte].chars().count());
        match &dialog.target {
            TemplateTarget::NewNote(_) => {
                if let Err(error) = workspace.write_note(&path, &rendered.text, &mut self.editor) {
                    self.notice = Some(error);
                    return;
                }
                self.open_note(&path);
                let at = cursor_chars.unwrap_or(0);
                self.editor.select_range(at..at);
            }
            TemplateTarget::Insert => {
                let start = self.editor.editor().selection().start();
                self.insert_text(&rendered.text);
                if let Some(offset) = cursor_chars {
                    let at = start + offset;
                    self.editor.select_range(at..at);
                }
            }
        }
    }

    pub(crate) fn template_dialog_view<'a>(
        &'a self,
        dialog: &'a TemplateDialog,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let msg = Message::Template;
        let mut body =
            column![self.label(format!("Šablona: {}", dialog.name), colors.accent)].spacing(8);
        for (index, question) in dialog.questions.iter().enumerate() {
            let answer = dialog.answers.get(index).cloned().unwrap_or_default();
            let (label, field): (String, Element<'a, Message>) = match question {
                Question::Prompt { label } => (
                    label.clone(),
                    text_input("", &dialog.answers[index])
                        .id(input_id(index))
                        .font(font)
                        .size(size)
                        .padding([3, 6])
                        .on_input(move |v| msg(TemplateMessage::Answer(index, v)))
                        .on_submit(msg(TemplateMessage::Accept))
                        .into(),
                ),
                Question::Select { options, .. } => (
                    "Vyber".to_owned(),
                    pick_list(options.clone(), Some(answer), move |v| {
                        msg(TemplateMessage::Answer(index, v))
                    })
                    .font(font)
                    .text_size(size)
                    .padding([2, 6])
                    .into(),
                ),
            };
            body = body.push(
                row![
                    container(self.label(label, colors.muted)).width(Length::Fixed(200.0)),
                    field
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );
        }
        body = body.push(
            row![
                self.link_small("Vložit", true, msg(TemplateMessage::Accept)),
                self.link_small("Zrušit", false, msg(TemplateMessage::Cancel)),
            ]
            .spacing(16),
        );
        let border = style::color(colors.border);
        let background = style::color(colors.bg);
        let panel = container(body)
            .padding(14)
            .width(Length::Fixed(560.0))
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
                .padding([60, 0])
                .align_x(iced::Alignment::Center),
        )
        .on_press(msg(TemplateMessage::Cancel))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::palette::OverlayKind;
    use crate::app::tests::{app, vault_dir};
    use crate::app::{MenuItem, Message};

    const CONFIG: &str = "[[templates.rule]]\nfolder = \"Projekty\"\ntemplate = \"projekt\"\n";

    fn open(files: &[(&str, &str)]) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(files);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        (dir, app)
    }

    fn new_note(app: &mut Samar, parent: &str, name: &str) {
        let _ = app.update(Message::MenuPick(MenuItem::NewNote, parent.into()));
        let _ = app.update(Message::PromptInput(name.into()));
        let _ = app.update(Message::PromptSubmit);
    }

    #[test]
    fn new_note_in_a_folder_gets_its_template_with_the_cursor_inside() {
        let (dir, mut app) = open(&[
            (".samar/config.toml", CONFIG),
            (
                ".samar/templates/projekt.md",
                "# {{title}}\nSložka: {{folder}}\n\n{{cursor}}\n",
            ),
            ("Projekty/x.md", ""),
            ("Jinde/y.md", ""),
        ]);
        new_note(&mut app, "Projekty", "Web");
        let text = std::fs::read_to_string(dir.path().join("Projekty/Web.md")).unwrap();
        assert_eq!(text, "# Web\nSložka: Projekty\n\n\n");
        assert_eq!(app.editor.editor().text(), text);
        assert_eq!(app.editor.cursor_line(), 3);

        // Mimo složku s pravidlem zůstane poznámka prázdná.
        new_note(&mut app, "Jinde", "z");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Jinde/z.md")).unwrap(),
            ""
        );
    }

    #[test]
    fn prompts_are_answered_in_a_dialog_and_cancel_leaves_the_note_empty() {
        let (dir, mut app) = open(&[
            (".samar/config.toml", CONFIG),
            (
                ".samar/templates/projekt.md",
                "Klient: {{prompt:Klient}}\nPriorita: {{select:nízká|vysoká}}\n{{js: answers.Klient.length}}\n",
            ),
            ("Projekty/x.md", ""),
        ]);
        new_note(&mut app, "Projekty", "A");
        assert!(app.template_dialog.is_some());
        let _ = app.update(Message::Template(TemplateMessage::Answer(0, "ACME".into())));
        let _ = app.update(Message::Template(TemplateMessage::Answer(
            1,
            "vysoká".into(),
        )));
        let _ = app.update(Message::Template(TemplateMessage::Accept));
        assert!(app.template_dialog.is_none());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Projekty/A.md")).unwrap(),
            "Klient: ACME\nPriorita: vysoká\n4\n"
        );

        new_note(&mut app, "Projekty", "B");
        let _ = app.update(Message::Template(TemplateMessage::Cancel));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Projekty/B.md")).unwrap(),
            ""
        );
    }

    #[test]
    fn template_is_inserted_at_the_cursor_from_the_palette() {
        let (_dir, mut app) = open(&[
            (
                ".samar/templates/schůzka.md",
                "## Schůzka {{date:YYYY}}\n- {{cursor}}\n",
            ),
            (".samar/templates/Pod/jiná.md", "x"),
            ("a.md", "úvod\n"),
        ]);
        app.open_note("a.md");
        app.editor.select_range(5..5);
        let _ = app.update(Message::OpenOverlay(OverlayKind::Template));
        let labels = app.overlay_labels();
        assert_eq!(labels, vec!["Pod/jiná", "schůzka"]);
        let _ = app.update(Message::OverlayInput("schůz".into()));
        let _ = app.update(Message::OverlayAccept);
        let year = chrono::Local::now().format("%Y").to_string();
        let expected = format!("úvod\n## Schůzka {year}\n- \n");
        assert_eq!(app.editor.editor().text(), expected);
        // Kurzor stojí za „- “.
        assert_eq!(app.editor.cursor_line(), 2);
        assert_eq!(
            app.editor.editor().selection().head,
            expected.chars().count() - 1
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_out_of_the_vault_are_not_templates() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("tajné.md"), "tajné").unwrap();
        let (dir, app) = open(&[(".samar/templates/ok.md", "x")]);
        let templates = dir.path().join(".samar/templates");
        std::os::unix::fs::symlink(outside.path().join("tajné.md"), templates.join("ven.md"))
            .unwrap();
        std::os::unix::fs::symlink(outside.path(), templates.join("složka")).unwrap();
        let workspace = app.workspace.as_ref().unwrap();
        assert_eq!(workspace.template_names(), ["ok"]);
        assert!(workspace.read_template("ven").is_err());
        assert!(workspace.read_template("složka/tajné").is_err());
        assert_eq!(workspace.read_template("ok").unwrap(), "x");
    }

    #[test]
    fn disabled_module_applies_no_template() {
        let (dir, mut app) = open(&[
            (
                ".samar/config.toml",
                &format!("{CONFIG}[modules]\ntemplates = false\n"),
            ),
            (".samar/templates/projekt.md", "# {{title}}\n"),
            ("Projekty/x.md", ""),
        ]);
        assert!(!app.action_enabled("template-insert"));
        new_note(&mut app, "Projekty", "C");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Projekty/C.md")).unwrap(),
            ""
        );
    }
}
