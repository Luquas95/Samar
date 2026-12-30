//! Kdy uživatel nevidí text editoru (nástěnka Kanban, kresby a plátna, plocha Domů, Úkoly,
//! Graf…) a co se pak nesmí spustit: zkratka, tlačítko ani příkaz palety, který mění nebo hledá
//! text u kurzoru. Kurzor není vidět, úprava by tiše přepsala řádek, o kterém uživatel neví.
//! Vrátit a Znovu fungují dál (úpravy nástěnky jsou změny textu).

use iced::keyboard::{Key, Modifiers};

use super::palette::OverlayKind;
use super::touch_bar::BarAction;
use super::{Message, Samar};
use crate::editor_view::Action;

/// Potřebuje zpráva text, který uživatel vidí?
fn needs_text(message: &Message) -> bool {
    match message {
        Message::Editor(action) => action_needs_text(action),
        Message::Bar(action) => bar_needs_text(*action),
        Message::OpenOverlay(kind) => matches!(
            kind,
            OverlayKind::Emoji | OverlayKind::Template | OverlayKind::SplitNote
        ),
        Message::TaskCommand(_)
        | Message::Format(_)
        | Message::Table(_)
        | Message::InsertLink
        | Message::PastedImage(_)
        | Message::SpellFix(..)
        | Message::OpenFind { .. }
        | Message::FindNext
        | Message::FindPrevious
        | Message::ReplaceOne
        | Message::ReplaceAll
        | Message::ExtractSelection
        | Message::ExportDiagram(_)
        | Message::AgentRewrite => true,
        _ => false,
    }
}

fn action_needs_text(action: &Action) -> bool {
    !matches!(
        action,
        Action::Undo
            | Action::Redo
            | Action::Hover(_)
            | Action::Copied(_)
            | Action::Swipe(_)
            | Action::Zoom(_)
            | Action::RefreshImages
            | Action::CollapseCursors
            | Action::Scroll(_)
            | Action::ScrollHorizontal(_)
            | Action::ScrollBlock { .. }
            | Action::ScrollTo(_)
            | Action::Resize(_)
    )
}

/// Tlačítko lišty, které pracuje s textem u kurzoru.
pub(super) fn bar_needs_text(action: BarAction) -> bool {
    action.edits() && !matches!(action, BarAction::Undo | BarAction::Redo)
}

impl Samar {
    /// Je otevřený vault, ale text editoru není vidět: poznámka se ukazuje jako nástěnka, nebo
    /// aktivní tab není poznámka?
    pub(crate) fn text_hidden(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|ws| ws.note().is_none())
            || self.board_note().is_some()
    }

    /// Má se zpráva zahodit, protože by pracovala s textem, který není vidět?
    pub(super) fn blocked_by_hidden_text(&self, message: &Message) -> bool {
        needs_text(message) && self.text_hidden()
    }

    /// Ctrl+Z, Ctrl+Shift+Z a Ctrl+Y na nástěnce. V poznámce je obsluhuje editor, který tu není.
    pub(super) fn board_key(&self, key: &Key, modifiers: Modifiers) -> Option<Message> {
        if !modifiers.command()
            || modifiers.alt()
            || self.overlay_open()
            || self.settings.is_some()
            || self.board_note().is_none()
        {
            return None;
        }
        let Key::Character(character) = key else {
            return None;
        };
        match character.to_lowercase().as_str() {
            "z" if modifiers.shift() => Some(Message::Editor(Action::Redo)),
            "z" => Some(Message::Editor(Action::Undo)),
            "y" => Some(Message::Editor(Action::Redo)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::board::BoardMessage;
    use crate::app::keys;
    use crate::app::tasks::TaskCommand;
    use crate::app::tests::{app, vault_dir};

    const BOARD: &str = "---\nkanban-plugin: basic\n---\n\n## K udělání\n\n- [ ] Jedna\n";

    fn open(files: &[(&str, &str)], path: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(files);
        let mut app = app();
        app.mobile.touch_ui = false;
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote(path.to_owned()));
        (dir, app)
    }

    /// Kurzor na nadpisu sloupce, jako kdyby tam zůstal ze zobrazení Markdownu.
    fn board() -> (tempfile::TempDir, Samar) {
        let (dir, mut app) = open(&[("n.md", BOARD)], "n.md");
        let at = BOARD.find("## K").unwrap();
        app.editor.select_range(at..at);
        assert!(app.board_note().is_some());
        (dir, app)
    }

    fn press(app: &mut Samar, key: &str, modifiers: Modifiers) {
        let _ = app.update(Message::KeyPressed {
            key: Key::Character(key.into()),
            modifiers,
            handled: false,
        });
    }

    #[test]
    fn the_board_ignores_every_action_that_edits_the_hidden_text() {
        let (_dir, mut app) = board();
        for (_, action, _) in crate::app::toolbar::EDIT_TOOLS {
            let _ = app.update(Message::Bar(action));
            assert_eq!(app.editor.editor().text(), BOARD, "{action:?}");
        }
        for (action, _) in keys::DEFAULTS {
            let Some(message) = keys::message(action).filter(needs_text) else {
                continue;
            };
            let _ = app.update(message);
            assert_eq!(app.editor.editor().text(), BOARD, "{action}");
            assert!(app.task_dialog.is_none(), "{action}");
            assert!(app.find.is_none(), "{action}");
        }
        press(&mut app, "k", Modifiers::CTRL | Modifiers::SHIFT);
        press(&mut app, "f", Modifiers::CTRL);
        assert_eq!(app.editor.editor().text(), BOARD);
        assert!(app.find.is_none());
    }

    #[test]
    fn the_same_actions_work_again_in_markdown() {
        let (_dir, mut app) = board();
        let _ = app.update(Message::Board(BoardMessage::Markdown(true)));
        assert!(!app.text_hidden());
        let _ = app.update(Message::Bar(BarAction::Task));
        assert!(app.editor.editor().text().contains("- [ ] ## K udělání"));
    }

    #[test]
    fn undo_and_redo_keys_work_on_the_board() {
        let (_dir, mut app) = board();
        let _ = app.update(Message::Board(BoardMessage::Toggle { lane: 0, card: 0 }));
        assert!(app.editor.editor().text().contains("- [x] Jedna"));
        press(&mut app, "z", Modifiers::CTRL);
        assert_eq!(app.editor.editor().text(), BOARD);
        press(&mut app, "z", Modifiers::CTRL | Modifiers::SHIFT);
        assert!(app.editor.editor().text().contains("- [x] Jedna"));
    }

    #[test]
    fn views_and_documents_ignore_editing_actions_too() {
        for path in ["k.canvas", "k.excalidraw", ""] {
            let (_dir, mut app) = open(&[("a.md", "A"), ("k.canvas", "{}")], path);
            if path.is_empty() {
                let _ = app.update(Message::OpenHome);
            }
            assert!(app.text_hidden(), "{path}");
            let _ = app.update(Message::OpenFind { replace: true });
            let _ = app.update(Message::TaskCommand(TaskCommand::Dialog));
            assert!(app.find.is_none() && app.task_dialog.is_none(), "{path}");
        }
    }

    #[test]
    fn the_palette_offers_no_editing_command_on_the_board() {
        let (_dir, mut app) = board();
        let _ = app.update(Message::OpenOverlay(OverlayKind::Palette));
        let _ = app.update(Message::OverlayInput("smazat řádek".into()));
        let hidden = app.overlay_labels();
        assert!(
            !hidden
                .iter()
                .any(|l| l.to_lowercase().contains("smazat řád"))
        );
        let _ = app.update(Message::OverlayClose);

        let _ = app.update(Message::Board(BoardMessage::Markdown(true)));
        let _ = app.update(Message::OpenOverlay(OverlayKind::Palette));
        let _ = app.update(Message::OverlayInput("smazat řádek".into()));
        let shown = app.overlay_labels();
        assert!(
            shown
                .iter()
                .any(|l| l.to_lowercase().contains("smazat řád")),
            "{shown:?}"
        );
    }
}
