//! Lišty pro dotykové ovládání (#203): horní lišta s navigací a editační lišta pod editorem
//! (nad softwarovou klávesnicí). Na desktopu bez dotyku nejsou vidět.
//!
//! Tlačítka reagují už na položení prstu (`mouse_area`), ne až na zvednutí. Editor při dotyku
//! mimo sebe ztratí fokus; editační akce mu ho ve stejném kroku vrátí, takže klávesnice nezmizí.

use iced::widget::{Space, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, Task};
use samar_md::Wrap;

use super::format::FormatAction;
use super::mobile::Side;
use super::palette::OverlayKind;
use super::{Area, Message, Samar, keys};
use crate::editor_view::Action;
use crate::style;
use crate::workspace::SplitDirection;

/// Nejmenší plocha tlačítka pro prst (Android doporučuje 48 dp).
pub(crate) const TOUCH_TARGET: f32 = 48.0;

/// Akce tlačítka dotykové lišty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarAction {
    Tree,
    Panel,
    Back,
    Forward,
    NewNote,
    Search,
    Commands,
    Undo,
    Redo,
    Outdent,
    Indent,
    Bold,
    Italic,
    Link,
    Task,
    Heading,
    Copy,
    Cut,
    Paste,
    SelectAll,
    HideKeyboard,
    // Lišta nástrojů v širokém okně (#205).
    Settings,
    Mode(samar_core::EditorMode),
    SplitRight,
    SplitDown,
    CloseGroup,
    List,
    Code,
    Table,
}

impl BarAction {
    /// Editační akce vrací editoru fokus (a s ním klávesnici).
    pub(super) fn edits(self) -> bool {
        !matches!(
            self,
            Self::Tree
                | Self::Panel
                | Self::Back
                | Self::Forward
                | Self::NewNote
                | Self::Search
                | Self::Commands
                | Self::HideKeyboard
                | Self::Settings
                | Self::Mode(_)
                | Self::SplitRight
                | Self::SplitDown
                | Self::CloseGroup
        )
    }
}

/// Tlačítka editační lišty: popisek a akce.
const EDIT_BUTTONS: [(&str, BarAction); 14] = [
    ("Vrátit", BarAction::Undo),
    ("Znovu", BarAction::Redo),
    ("«", BarAction::Outdent),
    ("»", BarAction::Indent),
    ("B", BarAction::Bold),
    ("I", BarAction::Italic),
    ("#", BarAction::Heading),
    ("[[ ]]", BarAction::Link),
    ("[x]", BarAction::Task),
    ("Vybrat vše", BarAction::SelectAll),
    ("Kopírovat", BarAction::Copy),
    ("Vyjmout", BarAction::Cut),
    ("Vložit", BarAction::Paste),
    ("▼", BarAction::HideKeyboard),
];

impl Samar {
    /// Má se ukazovat dotykové ovládání? Na Androidu vždy, jinde po prvním dotyku.
    pub(crate) fn touch_ui(&self) -> bool {
        self.mobile.touch_ui
    }

    pub(super) fn bar_action(&mut self, action: BarAction) -> Task<Message> {
        if action.edits() {
            self.editor.request_focus();
        }
        let message = match action {
            BarAction::Tree if !self.mobile.compact() => Message::ToggleSidePanel(Area::LeftPanel),
            BarAction::Panel if !self.mobile.compact() => {
                Message::ToggleSidePanel(Area::RightPanel)
            }
            BarAction::Tree => Message::Drawer(self.toggled_drawer(Side::Left)),
            BarAction::Panel => Message::Drawer(self.toggled_drawer(Side::Right)),
            BarAction::Settings => Message::OpenSettings,
            BarAction::Mode(mode) => {
                self.set_note_mode(mode);
                return Task::none();
            }
            BarAction::SplitRight => Message::Split(SplitDirection::Right),
            BarAction::SplitDown => Message::Split(SplitDirection::Down),
            BarAction::CloseGroup => Message::CloseGroup,
            BarAction::List => return self.toggle_list(),
            BarAction::Code => Message::Format(FormatAction::Wrap(Wrap::Code)),
            BarAction::Table => match keys::message("table-insert") {
                Some(message) => message,
                None => return Task::none(),
            },
            BarAction::Back => Message::HistoryBack,
            BarAction::Forward => Message::HistoryForward,
            BarAction::NewNote => Message::NewEntry(true),
            BarAction::Search => Message::OpenOverlay(OverlayKind::Search),
            BarAction::Commands => Message::OpenOverlay(OverlayKind::Palette),
            BarAction::Undo => Message::Editor(Action::Undo),
            BarAction::Redo => Message::Editor(Action::Redo),
            BarAction::Outdent => Message::Editor(Action::Outdent),
            BarAction::Indent => Message::Editor(Action::Indent),
            BarAction::Bold => Message::Format(FormatAction::Wrap(Wrap::Bold)),
            BarAction::Italic => Message::Format(FormatAction::Wrap(Wrap::Italic)),
            BarAction::Link => Message::Format(FormatAction::Wrap(Wrap::Link)),
            BarAction::Task => return self.task_button(),
            BarAction::Heading => return self.cycle_heading(),
            BarAction::SelectAll => Message::Editor(Action::SelectAll),
            BarAction::Copy | BarAction::Cut => {
                let Some(selected) = self.editor.editor().selected_text() else {
                    return Task::none();
                };
                let write = iced::clipboard::write::<Message>(selected);
                if action == BarAction::Cut {
                    let cut = self.update(Message::Editor(Action::DeleteSelection));
                    return Task::batch([write, cut]);
                }
                return write;
            }
            BarAction::Paste => {
                return iced::clipboard::read().map(|contents| match contents {
                    Some(contents) => Message::Editor(Action::Paste(contents)),
                    None => Message::Editor(Action::PasteImage),
                });
            }
            // Klepnutí mimo editor mu už fokus vzalo; klávesnice se schová s ním.
            BarAction::HideKeyboard => return Task::none(),
        };
        self.update(message)
    }

    /// Šuplík po klepnutí na jeho tlačítko: otevřený se zavře.
    fn toggled_drawer(&self, side: Side) -> Option<Side> {
        (self.mobile.drawer != Some(side)).then_some(side)
    }

    /// Nadpis aktuálního řádku: text → `#` → `##` → … → `######` → text.
    fn cycle_heading(&mut self) -> Task<Message> {
        let editor = self.editor.editor();
        let line = editor.cursor().line;
        let text = editor.text();
        let Some(current) = text.lines().nth(line) else {
            return Task::none();
        };
        let hashes = current.chars().take_while(|c| *c == '#').count();
        let marker = if hashes > 0 && current[hashes..].starts_with(' ') {
            hashes + 1
        } else {
            0
        };
        let next = match hashes {
            _ if marker == 0 => "# ".to_owned(),
            6 => String::new(),
            n => format!("{} ", "#".repeat(n + 1)),
        };
        let mut tasks = vec![self.update(Message::Editor(Action::Move(
            crate::editor_view::Motion::LineStart,
            false,
        )))];
        for _ in 0..marker {
            tasks.push(self.update(Message::Editor(Action::Move(
                crate::editor_view::Motion::Right,
                true,
            ))));
        }
        if marker > 0 && next.is_empty() {
            tasks.push(self.update(Message::Editor(Action::DeleteSelection)));
        } else if !next.is_empty() {
            tasks.push(self.update(Message::Editor(Action::Insert(next))));
        }
        tasks.push(self.update(Message::Editor(Action::Move(
            crate::editor_view::Motion::LineEnd,
            false,
        ))));
        Task::batch(tasks)
    }

    /// Tlačítko lišty: rámeček, text uprostřed, plocha aspoň [`TOUCH_TARGET`].
    fn bar_button<'a>(
        &self,
        label: &'a str,
        action: BarAction,
        active: bool,
    ) -> Element<'a, Message> {
        let mut font = self.ui_font.font;
        match action {
            BarAction::Bold => font.weight = iced::font::Weight::Bold,
            BarAction::Italic => font.style = iced::font::Style::Italic,
            _ => {}
        }
        let colors = &self.theme.colors;
        let fg = style::color(if active { colors.accent } else { colors.fg });
        let border = style::color(if active { colors.accent } else { colors.border });
        let background = style::color(colors.bg);
        mouse_area(
            container(
                text(label)
                    .font(font)
                    .size(self.theme.font.size + 2.0)
                    .color(fg),
            )
            .center(Length::Shrink)
            .padding([0, 10])
            .width(Length::Shrink)
            .height(Length::Fixed(TOUCH_TARGET - 6.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(background.into()),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        )
        .on_press(Message::Bar(action))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
    }

    /// Obal tlačítka: drží šířku aspoň [`TOUCH_TARGET`].
    fn bar_cell<'a>(
        &self,
        label: &'a str,
        action: BarAction,
        active: bool,
    ) -> Element<'a, Message> {
        container(self.bar_button(label, action, active))
            .width(Length::Shrink)
            .height(Length::Fixed(TOUCH_TARGET))
            .center_y(Length::Fixed(TOUCH_TARGET))
            .into()
    }

    /// Horní lišta: šuplíky (jen v kompaktním rozložení), historie, nová poznámka, hledání
    /// a paleta příkazů.
    pub(crate) fn touch_top_bar(&self) -> Element<'_, Message> {
        let compact = self.mobile.compact();
        let mut bar = row![].spacing(6).align_y(Alignment::Center);
        if compact {
            bar = bar.push(self.bar_cell(
                "☰",
                BarAction::Tree,
                self.mobile.drawer == Some(Side::Left),
            ));
        }
        bar = bar
            .push(self.bar_cell("←", BarAction::Back, false))
            .push(self.bar_cell("→", BarAction::Forward, false))
            .push(self.bar_cell("+", BarAction::NewNote, false))
            .push(self.bar_cell("Hledat", BarAction::Search, false))
            .push(self.bar_cell("Příkazy", BarAction::Commands, false))
            .push(Space::new().width(Length::Fill));
        if compact {
            bar = bar.push(self.bar_cell(
                "⋮",
                BarAction::Panel,
                self.mobile.drawer == Some(Side::Right),
            ));
        }
        self.bar_frame(bar.into())
    }

    /// Editační lišta pod editorem; jen když jde psát do otevřené poznámky.
    pub(crate) fn touch_edit_bar(&self) -> Option<Element<'_, Message>> {
        // Na nástěnce zbude jen Vrátit a Znovu.
        let board = self.board_note().is_some() && self.overlay.is_none();
        if !self.module_on(super::modules::EDIT_TOOLBAR) || !(board || self.can_edit_from_bar()) {
            return None;
        }
        let mut bar = row![].spacing(6).align_y(Alignment::Center);
        for (label, action) in EDIT_BUTTONS {
            if board && !matches!(action, BarAction::Undo | BarAction::Redo) {
                continue;
            }
            bar = bar.push(self.bar_cell(label, action, false));
        }
        Some(self.bar_frame(bar.wrap().vertical_spacing(0.0).into()))
    }

    /// Jde psát do otevřené poznámky (a nic ji nepřekrývá)?
    pub(crate) fn can_edit_from_bar(&self) -> bool {
        let open = self.workspace.as_ref().is_some_and(|w| w.note().is_some());
        open && !self.text_hidden()
            && self.overlay.is_none()
            && self.editor.is_editable()
            && !self.editor.is_suspended()
    }

    fn bar_frame<'a>(&self, content: Element<'a, Message>) -> Element<'a, Message> {
        let border = style::color(self.theme.colors.border);
        let background = style::color(self.theme.colors.bg);
        container(content)
            .padding([0, 6])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(background.into()),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn with_note(text: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", text)]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        (dir, app)
    }

    #[test]
    fn the_first_touch_shows_the_touch_bars() {
        let (_dir, mut app) = with_note("A");
        app.mobile.touch_ui = false;
        let _ = app.update(Message::TouchStarted(
            iced::Point::new(10.0, 10.0),
            std::time::Instant::now(),
        ));
        assert!(app.touch_ui());
        assert!(app.touch_edit_bar().is_some());
        let _ = app.update(Message::Bar(BarAction::Commands));
        assert!(app.touch_edit_bar().is_none());
    }

    #[test]
    fn edit_buttons_give_the_editor_its_focus_back() {
        let (_dir, mut app) = with_note("slovo");
        let before = app.editor.focus_epoch();
        let _ = app.update(Message::Bar(BarAction::SelectAll));
        let _ = app.update(Message::Bar(BarAction::Bold));
        assert!(app.editor.focus_epoch() > before);
        assert_eq!(app.editor.editor().text(), "**slovo**");
        let before = app.editor.focus_epoch();
        let _ = app.update(Message::Bar(BarAction::HideKeyboard));
        assert_eq!(app.editor.focus_epoch(), before);
    }

    #[test]
    fn undo_and_redo_from_the_bar() {
        let (_dir, mut app) = with_note("");
        let _ = app.update(Message::Editor(Action::Insert("ahoj".into())));
        let _ = app.update(Message::Bar(BarAction::Undo));
        assert_eq!(app.editor.editor().text(), "");
        let _ = app.update(Message::Bar(BarAction::Redo));
        assert_eq!(app.editor.editor().text(), "ahoj");
    }

    #[test]
    fn the_heading_button_cycles_the_level() {
        let (_dir, mut app) = with_note("Text");
        let mut seen = Vec::new();
        for _ in 0..7 {
            let _ = app.update(Message::Bar(BarAction::Heading));
            seen.push(app.editor.editor().text());
        }
        assert_eq!(
            seen,
            [
                "# Text",
                "## Text",
                "### Text",
                "#### Text",
                "##### Text",
                "###### Text",
                "Text"
            ]
        );
    }

    #[test]
    fn cut_removes_the_selection() {
        let (_dir, mut app) = with_note("pryč");
        let _ = app.update(Message::Bar(BarAction::SelectAll));
        let _ = app.update(Message::Bar(BarAction::Cut));
        assert_eq!(app.editor.editor().text(), "");
    }

    #[test]
    fn drawer_buttons_open_and_close_their_drawer() {
        let (_dir, mut app) = with_note("A");
        let _ = app.update(Message::WindowSized(iced::Size::new(400.0, 800.0)));
        let _ = app.update(Message::Bar(BarAction::Tree));
        assert_eq!(app.mobile.drawer, Some(Side::Left));
        let _ = app.update(Message::Bar(BarAction::Tree));
        assert_eq!(app.mobile.drawer, None);
        let _ = app.update(Message::Bar(BarAction::Panel));
        assert_eq!(app.mobile.drawer, Some(Side::Right));
    }
}
