//! Klávesové zkratky navigace: výchozí zkratky akcí, převod stisku klávesy na zkratku a akce
//! na zprávy. Uživatel je přepisuje v `[keys]` v `config.toml` (viz `samar_core::Keymap`).
//! Escape a šipky nahoru a dolů v okně (switcher, paleta) pevné zůstávají.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::mouse::Button;
use samar_core::{DocumentKind, Shortcut};
use samar_md::Wrap;

use super::Message;
use super::daily::DailyMessage;
use super::diagram::DiagramFormat;
use super::export::NoteExport;
use super::format::FormatAction;
use super::palette::OverlayKind;
use super::table::TableAction;
use super::tasks::TaskCommand;
use crate::editor_view::Action;
use crate::workspace::SplitDirection;
use samar_core::Period;

/// Akce se zkratkou a její výchozí zápis. Jména akcí jsou klíče v `[keys]`.
pub(crate) const DEFAULTS: &[(&str, &str)] = &[
    ("quick-switcher", "Ctrl+O"),
    ("settings", "Ctrl+,"),
    ("command-palette", "Ctrl+P"),
    ("search", "Ctrl+Shift+F"),
    ("home", "Ctrl+T"),
    ("close-tab", "Ctrl+W"),
    ("next-tab", "Ctrl+Tab"),
    ("previous-tab", "Ctrl+Shift+Tab"),
    ("history-back", "Alt+Left"),
    ("history-forward", "Alt+Right"),
    ("toggle-mode", "Ctrl+E"),
    ("toggle-reading", "Ctrl+Shift+E"),
    ("find", "Ctrl+F"),
    ("replace", "Ctrl+H"),
    ("find-next", "F3"),
    ("find-previous", "Shift+F3"),
    ("focus-other-group", "F6"),
    ("insert-emoji", "Ctrl+Shift+J"),
    ("template-insert", ""),
    ("save", "Ctrl+S"),
    ("lint-note", ""),
    ("history-restore", ""),
    ("mermaid-export-svg", ""),
    ("mermaid-export-png", ""),
    ("export-pdf", ""),
    ("export-html", ""),
    ("copy-html", ""),
    ("print-note", ""),
    ("note-merge", ""),
    ("note-extract", ""),
    ("meta-edit", ""),
    ("import-data", ""),
    ("daily-note", ""),
    ("weekly-note", ""),
    ("monthly-note", ""),
    // Zvýraznění výběru (Highlightr): barvy zelená, oranžová, červená, fialová.
    ("highlight-1", "Alt+Shift+1"),
    ("highlight-2", "Alt+Shift+2"),
    ("highlight-3", "Alt+Shift+3"),
    ("highlight-4", "Alt+Shift+4"),
    ("highlight-remove", "Alt+Shift+-"),
    // Značky kolem výběru (plovoucí lišta nad výběrem).
    ("format-bold", "Ctrl+B"),
    ("format-italic", "Ctrl+I"),
    ("format-strike", ""),
    ("format-highlight", ""),
    ("format-code", ""),
    ("format-link", ""),
    // Tabulky (Advanced Tables); Tab, Shift+Tab a Enter v tabulce obsluhuje editor.
    ("table-insert", ""),
    ("table-format", ""),
    ("table-row-above", ""),
    ("table-row-below", ""),
    ("table-row-delete", ""),
    ("table-row-up", ""),
    ("table-row-down", ""),
    ("table-column-left", ""),
    ("table-column-right", ""),
    ("table-column-delete", ""),
    ("table-column-move-left", ""),
    ("table-column-move-right", ""),
    ("table-align-left", ""),
    ("table-align-center", ""),
    ("table-align-right", ""),
    ("table-align-none", ""),
    ("table-formulas", ""),
    // Úkoly na řádku kurzoru.
    ("tasks-view", "Ctrl+Shift+U"),
    ("graph-view", "Ctrl+Shift+G"),
    ("agent-view", ""),
    ("sync-now", ""),
    ("ai-rewrite", ""),
    ("jira-refresh", ""),
    ("media-import", ""),
    ("new-canvas", ""),
    ("new-excalidraw", ""),
    ("new-drawio", ""),
    ("task-edit", "Ctrl+Shift+T"),
    ("task-toggle", "Ctrl+L"),
    ("task-postpone-day", ""),
    ("task-postpone-week", ""),
    ("task-priority-up", ""),
    ("task-priority-down", ""),
    ("task-track", ""),
    ("time-view", ""),
    // Bez výchozí zkratky; uživatel je navazuje v `[keys]`, jinak jsou v paletě příkazů.
    ("help-shortcuts", "F1"),
    ("user-guide", ""),
    ("about", ""),
    ("code-block", "Ctrl+K"),
    ("select-next", "Ctrl+D"),
    ("move-line-up", "Alt+Up"),
    ("move-line-down", "Alt+Down"),
    ("duplicate-line", "Ctrl+Shift+D"),
    ("delete-line", "Ctrl+Shift+K"),
    ("toggle-comment", "Ctrl+/"),
    ("insert-link", "Ctrl+Shift+L"),
    ("heading-1", "Ctrl+1"),
    ("heading-2", "Ctrl+2"),
    ("heading-3", "Ctrl+3"),
    ("heading-4", "Ctrl+4"),
    ("heading-5", "Ctrl+5"),
    ("heading-6", "Ctrl+6"),
    ("heading-remove", ""),
    ("list-bullet", ""),
    ("list-numbered", ""),
    ("list-task", ""),
    ("new-note", "Ctrl+N"),
    ("new-folder", ""),
    ("toggle-left-panel", "Ctrl+Shift+B"),
    ("toggle-right-panel", "Ctrl+Shift+R"),
    ("focus-tree", "Shift+F6"),
    ("split-right", ""),
    ("split-down", ""),
    ("close-group", ""),
    ("zoom-in", "Ctrl+="),
    ("zoom-out", "Ctrl+-"),
    ("zoom-reset", "Ctrl+0"),
    ("fold-toggle", "Alt+F"),
    ("fold-all", ""),
    ("unfold-all", ""),
    ("note-split", ""),
    ("vault-replace", "Ctrl+Shift+H"),
];

/// Zpráva, kterou akce provede.
pub(crate) fn message(action: &str) -> Option<Message> {
    Some(match action {
        "quick-switcher" => Message::OpenOverlay(OverlayKind::Switcher),
        "settings" => Message::OpenSettings,
        "command-palette" => Message::OpenOverlay(OverlayKind::Palette),
        "search" => Message::OpenOverlay(OverlayKind::Search),
        "home" => Message::OpenHome,
        "close-tab" => Message::CloseActiveTab,
        "next-tab" => Message::CycleTab(1),
        "previous-tab" => Message::CycleTab(-1),
        "history-back" => Message::HistoryBack,
        "history-forward" => Message::HistoryForward,
        "toggle-mode" => Message::ToggleEditorMode,
        "toggle-reading" => Message::ToggleReadingMode,
        "find" => Message::OpenFind { replace: false },
        "replace" => Message::OpenFind { replace: true },
        "find-next" => Message::FindNext,
        "find-previous" => Message::FindPrevious,
        "focus-other-group" => Message::FocusOtherGroup,
        "insert-emoji" => Message::OpenOverlay(OverlayKind::Emoji),
        "template-insert" => Message::OpenOverlay(OverlayKind::Template),
        "save" => Message::SaveNow,
        "lint-note" => Message::LintNote,
        "history-restore" => Message::OpenOverlay(OverlayKind::History),
        "mermaid-export-svg" => Message::ExportDiagram(DiagramFormat::Svg),
        "mermaid-export-png" => Message::ExportDiagram(DiagramFormat::Png),
        "export-pdf" => Message::ExportNote(NoteExport::Pdf),
        "export-html" => Message::ExportNote(NoteExport::Html),
        "copy-html" => Message::ExportNote(NoteExport::CopyHtml),
        "print-note" => Message::ExportNote(NoteExport::Print),
        "note-merge" => Message::OpenOverlay(OverlayKind::MergeTarget),
        "note-extract" => Message::ExtractSelection,
        "meta-edit" => Message::OpenMetaEdit,
        "import-data" => Message::OpenImporter,
        "daily-note" => Message::Daily(DailyMessage::OpenCurrent(Period::Day)),
        "weekly-note" => Message::Daily(DailyMessage::OpenCurrent(Period::Week)),
        "monthly-note" => Message::Daily(DailyMessage::OpenCurrent(Period::Month)),
        "highlight-1" => Message::Format(FormatAction::Highlight(1)),
        "highlight-2" => Message::Format(FormatAction::Highlight(2)),
        "highlight-3" => Message::Format(FormatAction::Highlight(3)),
        "highlight-4" => Message::Format(FormatAction::Highlight(4)),
        "highlight-remove" => Message::Format(FormatAction::RemoveHighlight),
        "format-bold" => Message::Format(FormatAction::Wrap(Wrap::Bold)),
        "format-italic" => Message::Format(FormatAction::Wrap(Wrap::Italic)),
        "format-strike" => Message::Format(FormatAction::Wrap(Wrap::Strike)),
        "format-highlight" => Message::Format(FormatAction::Wrap(Wrap::Highlight)),
        "format-code" => Message::Format(FormatAction::Wrap(Wrap::Code)),
        "format-link" => Message::Format(FormatAction::Wrap(Wrap::Link)),
        "help-shortcuts" => Message::SettingsSection("keys"),
        "user-guide" => Message::OpenHelp,
        "about" => Message::SettingsSection("about"),
        "code-block" => Message::Editor(Action::CodeBlock),
        "select-next" => Message::Editor(Action::SelectNext),
        "move-line-up" => Message::Editor(Action::MoveLines(true)),
        "move-line-down" => Message::Editor(Action::MoveLines(false)),
        "duplicate-line" => Message::Editor(Action::DuplicateLines),
        "delete-line" => Message::Editor(Action::DeleteLines),
        "toggle-comment" => Message::Editor(Action::ToggleComment),
        "insert-link" => Message::InsertLink,
        "heading-1" => Message::Editor(Action::Heading(1)),
        "heading-2" => Message::Editor(Action::Heading(2)),
        "heading-3" => Message::Editor(Action::Heading(3)),
        "heading-4" => Message::Editor(Action::Heading(4)),
        "heading-5" => Message::Editor(Action::Heading(5)),
        "heading-6" => Message::Editor(Action::Heading(6)),
        "heading-remove" => Message::Editor(Action::Heading(0)),
        "list-bullet" => Message::Editor(Action::List(samar_editor::ListKind::Bullet)),
        "list-numbered" => Message::Editor(Action::List(samar_editor::ListKind::Numbered)),
        "list-task" => Message::Editor(Action::List(samar_editor::ListKind::Task)),
        "new-note" => Message::NewEntry(true),
        "new-folder" => Message::NewEntry(false),
        "toggle-left-panel" => Message::ToggleSidePanel(super::Area::LeftPanel),
        "toggle-right-panel" => Message::ToggleSidePanel(super::Area::RightPanel),
        "focus-tree" => Message::FocusTree,
        "split-right" => Message::Split(SplitDirection::Right),
        "split-down" => Message::Split(SplitDirection::Down),
        "close-group" => Message::CloseGroup,
        "tasks-view" => Message::OpenTasksView,
        "graph-view" => Message::OpenGraphView,
        "agent-view" => Message::OpenAgentView,
        "sync-now" => Message::SyncNow,
        "undo-bulk" => Message::UndoBulk,
        "ai-rewrite" => Message::AgentRewrite,
        "jira-refresh" => Message::JiraRefresh,
        "media-import" => Message::OpenMediaView,
        "new-canvas" => Message::NewDocument(DocumentKind::Canvas),
        "new-excalidraw" => Message::NewDocument(DocumentKind::Excalidraw),
        "new-drawio" => Message::NewDocument(DocumentKind::DrawIo),
        "time-view" => Message::OpenTimeView,
        "zoom-in" => Message::Zoom(1),
        "zoom-out" => Message::Zoom(-1),
        "zoom-reset" => Message::Zoom(0),
        "fold-toggle" => Message::Editor(Action::FoldAtCursor),
        "fold-all" => Message::Editor(Action::FoldAll(true)),
        "unfold-all" => Message::Editor(Action::FoldAll(false)),
        "note-split" => Message::OpenOverlay(OverlayKind::SplitNote),
        "vault-replace" => Message::OpenVaultReplace(None),
        task if task.starts_with("task-") => {
            Message::TaskCommand(TaskCommand::from_shortcut_action(task)?)
        }
        table if table.starts_with("table-") => {
            Message::Table(TableAction::from_shortcut_action(table)?)
        }
        _ => return None,
    })
}

/// Stisk klávesy jako zkratka; `None` pro klávesy, které zkratkou být nemohou.
pub(crate) fn shortcut_of(key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
    let mut shift = modifiers.shift();
    let name = match key {
        // Ctrl++ (Shift+= na většině rozložení) je totéž jako Ctrl+=: `+` v zápisu zkratky
        // odděluje klávesy, takže se jinak zapsat nedá.
        Key::Character(character) if character.as_str() == "+" => {
            shift = false;
            "=".to_owned()
        }
        Key::Character(character) => character.to_lowercase(),
        Key::Named(named) => match named {
            Named::Tab => "tab",
            Named::Enter => "enter",
            Named::Space => "space",
            Named::Backspace => "backspace",
            Named::Delete => "delete",
            Named::ArrowLeft => "left",
            Named::ArrowRight => "right",
            Named::ArrowUp => "up",
            Named::ArrowDown => "down",
            Named::Home => "home",
            Named::End => "end",
            Named::PageUp => "pageup",
            Named::PageDown => "pagedown",
            Named::F1 => "f1",
            Named::F2 => "f2",
            Named::F3 => "f3",
            Named::F4 => "f4",
            Named::F5 => "f5",
            Named::F6 => "f6",
            Named::F7 => "f7",
            Named::F8 => "f8",
            Named::F9 => "f9",
            Named::F10 => "f10",
            Named::F11 => "f11",
            Named::F12 => "f12",
            _ => return None,
        }
        .to_owned(),
        Key::Unidentified => return None,
    };
    Some(Shortcut {
        ctrl: modifiers.command(),
        shift,
        alt: modifiers.alt(),
        key: name,
    })
}

/// Zkratka pro tooltip česky: šipky slovem (písmo nemá glyf `←`, UX-29), ostatní beze změny.
pub(crate) fn readable(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(|part| match part {
            "Left" => "Vlevo",
            "Right" => "Vpravo",
            "Up" => "Nahoru",
            "Down" => "Dolů",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Tooltip „popis (zkratka)“ podle aktuální mapy kláves; bez zkratky jen popis.
pub(crate) fn tip(keymap: &samar_core::Keymap, label: &str, action: &str) -> String {
    match keymap.shortcut(action) {
        Some(shortcut) => format!("{label} ({})", readable(&shortcut.to_string())),
        None => label.to_owned(),
    }
}

/// Má se stisk klávesy vůbec posílat do `update`? Prosté psaní ne, zkratky vyžadují Ctrl nebo Alt,
/// k tomu Escape, šipky a funkční klávesy.
pub(crate) fn is_candidate(key: &Key, modifiers: Modifiers) -> bool {
    modifiers.command() || modifiers.alt() || matches!(key, Key::Named(_))
}

/// Postranní tlačítka myši (button8 a button9) procházejí historii.
pub(super) fn mouse_button(button: Button) -> Option<Message> {
    match button {
        Button::Back => Some(Message::HistoryBack),
        Button::Forward => Some(Message::HistoryForward),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use samar_core::Keymap;

    use super::*;

    fn character(text: &str) -> Key {
        Key::Character(text.into())
    }

    fn keymap() -> Keymap {
        Keymap::build(DEFAULTS, &Default::default()).0
    }

    fn action(key: &Key, modifiers: Modifiers) -> Option<Message> {
        let keymap = keymap();
        let shortcut = shortcut_of(key, modifiers)?;
        keymap.action(&shortcut).and_then(message)
    }

    #[test]
    fn every_default_action_has_a_message_and_a_valid_shortcut() {
        let keymap = keymap();
        for (id, text) in DEFAULTS {
            assert!(message(id).is_some(), "{id}");
            // Prázdná výchozí zkratka = akce bez zkratky.
            assert_eq!(
                keymap.shortcut(id).is_some(),
                !text.is_empty(),
                "{id}: {text}"
            );
        }
    }

    #[test]
    fn highlight_shortcuts_follow_alt_shift_digits() {
        let modifiers = Modifiers::ALT | Modifiers::SHIFT;
        for (digit, slot) in [("1", 1), ("2", 2), ("3", 3), ("4", 4)] {
            assert!(matches!(
                action(&character(digit), modifiers),
                Some(Message::Format(FormatAction::Highlight(n))) if n == slot
            ));
        }
        assert!(matches!(
            action(&character("-"), modifiers),
            Some(Message::Format(FormatAction::RemoveHighlight))
        ));
        assert!(action(&character("1"), Modifiers::ALT).is_none());
    }

    #[test]
    fn panel_actions_are_unbound_by_default_except_focus() {
        let keymap = keymap();
        assert!(keymap.shortcut("split-right").is_none());
        assert!(keymap.shortcut("close-group").is_none());
        assert!(matches!(
            action(&Key::Named(Named::F6), Modifiers::empty()),
            Some(Message::FocusOtherGroup)
        ));
    }

    #[test]
    fn default_shortcuts_do_not_collide() {
        let mut seen = std::collections::HashSet::new();
        for (id, text) in DEFAULTS.iter().filter(|(_, text)| !text.is_empty()) {
            let shortcut = Shortcut::parse(text).unwrap();
            assert!(seen.insert(shortcut), "{id}: {text}");
        }
    }

    #[test]
    fn find_shortcuts() {
        assert!(matches!(
            action(&Key::Character("f".into()), Modifiers::CTRL),
            Some(Message::OpenFind { replace: false })
        ));
        assert!(matches!(
            action(&Key::Character("h".into()), Modifiers::CTRL),
            Some(Message::OpenFind { replace: true })
        ));
        assert!(matches!(
            action(&Key::Named(Named::F3), Modifiers::empty()),
            Some(Message::FindNext)
        ));
        assert!(matches!(
            action(&Key::Named(Named::F3), Modifiers::SHIFT),
            Some(Message::FindPrevious)
        ));
    }

    #[test]
    fn shortcuts_follow_modifiers_and_ignore_letter_case() {
        assert!(matches!(
            action(&character("O"), Modifiers::CTRL),
            Some(Message::OpenOverlay(OverlayKind::Switcher))
        ));
        assert!(matches!(
            action(&character("F"), Modifiers::CTRL | Modifiers::SHIFT),
            Some(Message::OpenOverlay(OverlayKind::Search))
        ));
        assert!(action(&character("q"), Modifiers::CTRL).is_none());
        assert!(action(&character("o"), Modifiers::empty()).is_none());
    }

    #[test]
    fn tab_and_history_shortcuts() {
        let tab = Key::Named(Named::Tab);
        assert!(matches!(
            action(&tab, Modifiers::CTRL),
            Some(Message::CycleTab(1))
        ));
        assert!(matches!(
            action(&tab, Modifiers::CTRL | Modifiers::SHIFT),
            Some(Message::CycleTab(-1))
        ));
        assert!(action(&tab, Modifiers::empty()).is_none());
        assert!(matches!(
            action(&Key::Named(Named::ArrowLeft), Modifiers::ALT),
            Some(Message::HistoryBack)
        ));
        assert!(matches!(
            action(&Key::Named(Named::ArrowRight), Modifiers::ALT),
            Some(Message::HistoryForward)
        ));
        assert!(action(&Key::Named(Named::ArrowLeft), Modifiers::empty()).is_none());
        assert!(matches!(
            action(&character("w"), Modifiers::CTRL),
            Some(Message::CloseActiveTab)
        ));
        assert!(matches!(
            action(&character("t"), Modifiers::CTRL),
            Some(Message::OpenHome)
        ));
    }

    #[test]
    fn only_possible_shortcuts_are_candidates() {
        assert!(is_candidate(&Key::Named(Named::F6), Modifiers::empty()));
        assert!(!is_candidate(&character("a"), Modifiers::empty()));
        assert!(!is_candidate(&character("A"), Modifiers::SHIFT));
        assert!(is_candidate(&character("a"), Modifiers::CTRL));
        assert!(is_candidate(&Key::Named(Named::Escape), Modifiers::empty()));
    }

    #[test]
    fn side_mouse_buttons_walk_history() {
        assert!(matches!(
            mouse_button(Button::Back),
            Some(Message::HistoryBack)
        ));
        assert!(matches!(
            mouse_button(Button::Forward),
            Some(Message::HistoryForward)
        ));
        assert!(mouse_button(Button::Left).is_none());
    }
}
