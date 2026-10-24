//! Vykreslení: levý panel (vault, poznámky), editor se stavovým řádkem a pravý panel.

use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Color, Element, Length};
use samar_core::Conflict;

use crate::app::{Area, IndexStatus, Message, Samar};
use crate::editor_view;
use crate::style;
use crate::workspace::{Problem, Resolution};

impl Samar {
    pub(crate) fn area_view(&self, area: Area) -> Element<'_, Message> {
        match area {
            Area::LeftPanel => self.left_panel(),
            Area::Editor => self.editor_area(),
            Area::RightPanel => self.padded(self.label("Panel", self.theme.colors.muted)),
        }
    }

    fn padded<'a>(&self, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        container(content)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn label<'a>(
        &self,
        message: impl text::IntoFragment<'a>,
        color: samar_theme::Rgba,
    ) -> Element<'a, Message> {
        text(message)
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .color(style::color(color))
            .into()
    }

    /// Tlačítko jako text; `active` ho zvýrazní.
    fn link<'a>(&self, label: String, active: bool, message: Message) -> Element<'a, Message> {
        let theme = self.theme.clone();
        button(
            text(label)
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([2, 0])
        .width(Length::Fill)
        .on_press(message)
        .style(move |_, status| style::flat_button(&theme, active, status))
        .into()
    }

    fn left_panel(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let mut body = column![].spacing(4);

        match &self.workspace {
            Some(workspace) => {
                body = body.push(self.label(workspace.vault().name(), colors.accent));
                let active = workspace.note().map(|note| note.relative());
                let notes = column(workspace.notes().iter().map(|note| {
                    let title = note.strip_suffix(".md").unwrap_or(note).to_owned();
                    self.link(
                        title,
                        active == Some(note.as_str()),
                        Message::OpenNote(note.clone()),
                    )
                }));
                let theme = self.theme.clone();
                let base = self.theme();
                body = body.push(
                    scrollable(notes)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_, status| style::scroll(&theme, &base, status)),
                );
                body =
                    body.push(self.link("Otevřít jinou složku…".into(), false, Message::PickVault));
            }
            None => {
                body = body.push(self.label("Žádný vault", colors.muted));
                body = body.push(self.link("Otevřít složku…".into(), true, Message::PickVault));
                if !self.recent.paths().is_empty() {
                    body = body.push(self.label("Nedávné", colors.muted));
                    for path in self.recent.paths() {
                        let name = path.file_name().map_or_else(
                            || path.display().to_string(),
                            |n| n.to_string_lossy().into_owned(),
                        );
                        body = body.push(self.link(name, false, Message::OpenVault(path.clone())));
                    }
                }
            }
        }
        self.padded(body)
    }

    fn editor_area(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;

        // Vault je otevřený, ale žádná poznámka ne: editor by byl jen odkládací plocha.
        let main: Element<'_, Message> = if self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.note().is_none())
        {
            self.label("Vyber poznámku v levém panelu.", colors.muted)
        } else {
            editor_view::editor(
                &self.editor,
                editor_view::Colors {
                    text: style::color(colors.fg),
                    cursor: style::color(colors.accent),
                    selection: style::color(colors.selection),
                },
                Message::Editor,
            )
        };

        column![
            container(main)
                .padding(12)
                .width(Length::Fill)
                .height(Length::Fill),
            container(self.status_row())
                .padding([6, 12])
                .width(Length::Fill),
        ]
        .into()
    }

    /// Stavový řádek: pozice, stav ukládání, konflikt s tlačítky, chyby a upozornění.
    fn status_row(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let part = |message: String, color: Color| -> Element<'_, Message> {
            text(message).font(font).size(size).color(color).into()
        };
        let action = |label: &str, resolution: Resolution| -> Element<'_, Message> {
            let theme = self.theme.clone();
            button(text(label.to_owned()).font(font).size(size))
                .padding(0)
                .on_press(Message::Resolve(resolution))
                .style(move |_, status| style::flat_button(&theme, true, status))
                .into()
        };

        let cursor = self.editor.editor().cursor();
        let mut items = vec![part(
            format!("Ř {}, S {}", cursor.line + 1, cursor.column + 1),
            style::color(colors.muted),
        )];

        match &self.workspace {
            Some(workspace) => {
                if let Some(note) = workspace.note() {
                    match note.problem() {
                        Some(Problem::Conflict(Conflict::Modified)) => {
                            items.push(part(
                                "Soubor se změnil na disku, neukládám.".into(),
                                style::color(colors.warning),
                            ));
                            items.push(action("Načíst z disku", Resolution::LoadFromDisk));
                            items.push(action("Přepsat disk", Resolution::OverwriteDisk));
                        }
                        Some(Problem::Conflict(Conflict::Deleted)) => {
                            items.push(part(
                                "Soubor byl na disku smazán.".into(),
                                style::color(colors.warning),
                            ));
                            items.push(action("Uložit znovu", Resolution::OverwriteDisk));
                        }
                        Some(Problem::Failed(error)) => {
                            items.push(part(
                                format!("Uložení selhalo: {error}"),
                                style::color(colors.error),
                            ));
                        }
                        None if workspace.is_dirty(&self.editor) => {
                            items.push(part("● neuloženo".into(), style::color(colors.accent)));
                        }
                        None => items.push(part("uloženo".into(), style::color(colors.muted))),
                    }
                }
            }
            None => items.push(part(
                "Bez vaultu se text neukládá.".into(),
                style::color(colors.warning),
            )),
        }

        match &self.index_status {
            IndexStatus::Idle => {}
            IndexStatus::Running(None) => {
                items.push(part("Indexuji…".into(), style::color(colors.muted)))
            }
            IndexStatus::Running(Some(progress)) => items.push(part(
                format!("Indexuji {}/{}", progress.done, progress.total),
                style::color(colors.muted),
            )),
            IndexStatus::Ready(count) => items.push(part(
                format!("Index: {count} poznámek"),
                style::color(colors.muted),
            )),
            IndexStatus::Failed(error) => items.push(part(
                format!("Index selhal: {error}"),
                style::color(colors.error),
            )),
        }

        if let Some(notice) = &self.notice {
            items.push(part(notice.clone(), style::color(colors.error)));
        }
        if let Some(error) = &self.theme_error {
            items.push(part(
                format!("Téma se nepodařilo načíst: {error}"),
                style::color(colors.error),
            ));
        }
        let mut warned: Vec<&str> = Vec::new();
        for (resolved, name) in [
            (self.ui_font, &self.theme.font.ui),
            (self.editor_font, &self.theme.font.editor),
        ] {
            // UI i editor mívají stejný font, upozornění stačí jednou.
            if !resolved.found && !warned.contains(&name.as_str()) {
                warned.push(name);
                items.push(part(
                    format!("Font „{name}“ není nainstalovaný, používám Liberation Sans."),
                    style::color(colors.warning),
                ));
            }
        }

        row(items).spacing(16).into()
    }
}
