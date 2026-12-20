//! Náhled cíle odkazu: po chvilce nad odkazem se pod ním ukáže začátek poznámky, sekce nebo
//! bloku. Obsah dodá index; popup se kreslí přes editor stejně jako nabídka doplňování.

use iced::widget::{column, container, text};
use iced::{Element, Length, Padding, Point};
use samar_index::{Answer, Lookup};

use super::links::Pending;
use super::{Message, Samar};
use crate::editor_view::{HoverLink, display_lines, drop_leading_title};
use crate::style;

const WIDTH: f32 = 420.0;

/// Náhled otevřený (nebo čekající na obsah) pod `anchor`.
#[derive(Debug)]
pub(super) struct Preview {
    anchor: Point,
    request: u64,
    content: Option<Content>,
}

#[derive(Debug)]
struct Content {
    title: String,
    text: String,
}

impl Samar {
    /// Myš najela na odkaz (`Some`) nebo ho opustila (`None`).
    pub(super) fn hover_changed(&mut self, hover: Option<HoverLink>) {
        self.preview = None;
        let Some(HoverLink { link, anchor }) = hover else {
            return;
        };
        // Odkaz mimo vault náhled nemá (#215).
        if !self.module_on(super::modules::LINK_PREVIEW) || samar_md::is_external(&link.target) {
            return;
        }
        let from = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned())
            .unwrap_or_default();
        let lookup = Lookup::Excerpt {
            from,
            target: link.target,
            heading: link.heading,
            block: link.block,
        };
        if let Some(request) = self.ask_index(lookup, Pending::Preview) {
            self.preview = Some(Preview {
                anchor,
                request,
                content: None,
            });
        }
    }

    pub(super) fn preview_answered(&mut self, id: u64, answer: Answer) {
        let (Some(preview), Answer::Excerpt(excerpt)) = (&mut self.preview, answer) else {
            return;
        };
        if preview.request != id {
            return;
        }
        match excerpt {
            Some(excerpt) => {
                preview.content = Some(Content {
                    title: excerpt.title,
                    text: excerpt.text,
                });
            }
            // Cíl, který neexistuje (nebo příloha), nemá co ukázat.
            None => self.preview = None,
        }
    }

    /// Popup s náhledem pod odkazem v aktivním editoru.
    pub(crate) fn preview_popup(&self) -> Option<Element<'_, Message>> {
        let preview = self.preview.as_ref()?;
        let content = preview.content.as_ref()?;
        let viewport = self.editor.viewport();
        let size = self.theme.font.size;
        let columns = ((WIDTH - 24.0) / (size * 0.55)) as usize;
        let mut lines = display_lines(&content.text, columns);
        drop_leading_title(&mut lines, &content.title);

        let colors = &self.theme.colors;
        let mut body = column![
            text(content.title.clone())
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..self.ui_font.font
                })
                .size(size)
                .color(style::color(colors.accent))
        ];
        for (line, bold) in &lines {
            let mut label = text(line.clone())
                .font(iced::Font {
                    weight: if *bold {
                        iced::font::Weight::Bold
                    } else {
                        iced::font::Weight::Normal
                    },
                    ..self.ui_font.font
                })
                .size(size)
                .color(style::color(colors.fg));
            if line.is_empty() {
                label = text(" ").size(size / 2.0);
            }
            body = body.push(label);
        }
        // Jak odkaz otevřít, nikde jinde v rozhraní napsané není (UX-07).
        body = body.push(
            text("Klik otevře · Ctrl+klik v novém tabu")
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(colors.muted)),
        );
        let height = (lines.len() + 2) as f32 * size * 1.4 + 20.0;
        let below = preview.anchor.y + self.editor.line_height() + 4.0;
        let top = if below + height > viewport.height {
            (preview.anchor.y - height - 4.0).max(0.0)
        } else {
            below
        };
        let left = preview.anchor.x.min((viewport.width - WIDTH).max(0.0));

        let border = style::color(colors.border);
        let background = style::color(colors.bg);
        let panel = container(body)
            .width(Length::Fixed(WIDTH))
            .padding([8, 12])
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(background)),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            });
        Some(
            container(panel)
                .padding(Padding {
                    top,
                    left,
                    right: 0.0,
                    bottom: 0.0,
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use iced::Point;
    use iced::advanced::mouse::click;
    use samar_index::Excerpt;

    use super::*;
    use crate::editor_view::Action;

    fn app_with_note(text: &str) -> (tempfile::TempDir, Samar) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Úvod.md"), text).unwrap();
        let (mut app, _) = Samar::with_theme_path(None, "");
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("Úvod.md");
        (dir, app)
    }

    fn hover(target: &str) -> Action {
        let link = samar_md::parse(&format!("[[{target}]]")).links.remove(0);
        Action::Hover(Some(HoverLink {
            link,
            anchor: Point::new(10.0, 10.0),
        }))
    }

    fn excerpt() -> Answer {
        Answer::Excerpt(Some(Excerpt {
            path: "Samar.md".into(),
            title: "Samar".into(),
            text: "# Samar\nNástroj.".into(),
            fragment_missing: false,
            line: 0,
        }))
    }

    #[test]
    fn hovering_a_link_asks_the_index_and_shows_the_preview_until_something_else_happens() {
        let (_dir, mut app) = app_with_note("[[Samar]]");
        assert!(
            app.link_preview.is_some(),
            "náhled je ve výchozím stavu zapnutý"
        );
        assert!(app.editor.preview_delay().is_some());

        let _ = app.update(Message::Editor(hover("Samar")));
        let request = app.preview.as_ref().expect("čeká na obsah").request;
        assert!(app.preview_popup().is_none(), "bez obsahu se nic nekreslí");

        // Odpověď na starší dotaz se ignoruje.
        app.preview_answered(request + 100, excerpt());
        assert!(app.preview_popup().is_none());
        app.preview_answered(request, excerpt());
        assert!(app.preview_popup().is_some());

        // Změna velikosti náhled nechá, klik ho zavře.
        let _ = app.update(Message::Editor(Action::Resize(iced::Size::new(
            500.0, 300.0,
        ))));
        assert!(app.preview.is_some());
        let _ = app.update(Message::Editor(Action::Click {
            point: Point::new(1.0, 1.0),
            kind: click::Kind::Single,
            extend: false,
        }));
        assert!(app.preview.is_none());
    }

    #[test]
    fn leaving_the_link_or_a_missing_target_removes_the_preview() {
        let (_dir, mut app) = app_with_note("[[Samar]]");
        let _ = app.update(Message::Editor(hover("Samar")));
        let _ = app.update(Message::Editor(Action::Hover(None)));
        assert!(app.preview.is_none());

        let _ = app.update(Message::Editor(hover("Nikde")));
        let request = app.preview.as_ref().unwrap().request;
        app.preview_answered(request, Answer::Excerpt(None));
        assert!(app.preview.is_none());
    }
}
