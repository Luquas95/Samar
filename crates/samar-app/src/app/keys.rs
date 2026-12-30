//! Klávesové zkratky navigace: výchozí zkratky akcí, převod stisku klávesy na zkratku a akce
//! na zprávy. Uživatel je přepisuje v `[keys]` v `config.toml` (viz `samar_core::Keymap`).
//! Escape a šipky nahoru a dolů v okně (switcher, paleta) pevné zůstávají.

use std::time::Instant;

use iced::event::Status;
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::mouse::{self, Button};
use iced::{Event, touch, window};
use samar_core::{DocumentKind, Shortcut};
use samar_md::Wrap;

use super::Message;
use super::daily::DailyMessage;
use super::diagram::DiagramFormat;
use super::export::NoteExport;
use super::format::{FormatAction, TEXT_COLOR_ACTIONS};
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
    // Zvýraznění výběru (Highlightr): barvy zelená, oranžová, červená, fialová. Ctrl+Alt, ne
    // Alt+Shift jako v Highlightru: Alt+Shift na Linuxu přepíná rozložení klávesnice (UX-05).
    ("highlight-1", "Ctrl+Alt+1"),
    ("highlight-2", "Ctrl+Alt+2"),
    ("highlight-3", "Ctrl+Alt+3"),
    ("highlight-4", "Ctrl+Alt+4"),
    ("highlight-remove", "Ctrl+Alt+-"),
    ("text-color-1", ""),
    ("text-color-2", ""),
    ("text-color-3", ""),
    ("text-color-4", ""),
    ("text-color-5", ""),
    ("text-color-6", ""),
    ("text-color-7", ""),
    ("text-color-8", ""),
    ("text-color-9", ""),
    ("text-color-remove", ""),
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
    // Úkoly na řádku kurzoru. Pohled Úkoly je Ctrl+Alt+U: Ctrl+Shift+U je v IBus a GTK zadávání
    // znaku Unicode (UX-05).
    ("tasks-view", "Ctrl+Alt+U"),
    ("graph-view", "Ctrl+Shift+G"),
    ("agent-view", ""),
    ("sync-now", ""),
    ("caldav-now", ""),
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
    ("fold-toggle", "Ctrl+Alt+F"),
    ("fold-all", ""),
    ("unfold-all", ""),
    ("note-split", ""),
    ("vault-replace", "Ctrl+Shift+H"),
    ("toggle-bookmark", ""),
    ("cycle-sort", ""),
    ("pick-vault", ""),
    ("undo-bulk", ""),
    ("index-rebuild", ""),
    ("deleted-view", ""),
];

/// Akce jádra po skupinách pro oddíl Zkratky v Nastavení. Akce modulů tu nejsou: patří do
/// skupiny svého modulu (`ModuleGroup`).
pub(crate) const CORE_GROUPS: &[(&str, &[&str])] = &[
    (
        "Soubory a navigace",
        &[
            "quick-switcher",
            "home",
            "new-note",
            "new-folder",
            "save",
            "close-tab",
            "next-tab",
            "previous-tab",
            "history-back",
            "history-forward",
            "toggle-bookmark",
            "pick-vault",
            "deleted-view",
            "undo-bulk",
        ],
    ),
    (
        "Hledání",
        &[
            "search",
            "find",
            "replace",
            "find-next",
            "find-previous",
            "vault-replace",
        ],
    ),
    (
        "Editor a formátování",
        &[
            "format-bold",
            "format-italic",
            "format-strike",
            "format-highlight",
            "format-code",
            "format-link",
            "code-block",
            "select-next",
            "move-line-up",
            "move-line-down",
            "duplicate-line",
            "delete-line",
            "toggle-comment",
            "insert-link",
            "heading-1",
            "heading-2",
            "heading-3",
            "heading-4",
            "heading-5",
            "heading-6",
            "heading-remove",
            "list-bullet",
            "list-numbered",
            "list-task",
        ],
    ),
    (
        "Zobrazení a panely",
        &[
            "toggle-mode",
            "toggle-reading",
            "focus-other-group",
            "toggle-left-panel",
            "toggle-right-panel",
            "focus-tree",
            "split-right",
            "split-down",
            "close-group",
            "cycle-sort",
        ],
    ),
    (
        "Aplikace a nápověda",
        &[
            "settings",
            "command-palette",
            "index-rebuild",
            "help-shortcuts",
            "user-guide",
            "about",
        ],
    ),
];

/// Skupina akce jádra; akce modulu ani neznámá akce ji nemá.
pub(crate) fn core_group(action: &str) -> Option<&'static str> {
    CORE_GROUPS
        .iter()
        .find(|(_, actions)| actions.contains(&action))
        .map(|(name, _)| *name)
}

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
        "text-color-remove" => Message::Format(FormatAction::RemoveTextColor),
        color if color.starts_with("text-color-") => {
            let index = TEXT_COLOR_ACTIONS.iter().position(|own| *own == color)?;
            Message::Format(FormatAction::TextColor(u8::try_from(index).ok()?))
        }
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
        "caldav-now" => Message::CalDavNow,
        "undo-bulk" => Message::UndoBulk,
        "index-rebuild" => Message::RebuildIndex,
        "deleted-view" => Message::OpenDeletedView,
        "toggle-bookmark" => Message::ToggleCurrentBookmark,
        "cycle-sort" => Message::CycleSort,
        "pick-vault" => Message::PickVault,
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

/// Klávesa pro zkratku nezávisle na rozložení (UX-05). S Ctrl nebo Alt rozhoduje u řady číslic
/// fyzická klávesa: na české klávesnici je tam bez Shiftu `+ ě š č ř ž ý á í é`, takže Ctrl+1…6
/// (nadpisy), Ctrl+0 (zoom) nebo Ctrl+Alt+1…4 (zvýraznění) by jinak nefungovaly. Klávesy mínus
/// a rovná se se berou podle fyzické polohy jen tehdy, když logická klávesa není znak ASCII
/// (na české klávesnici je na místě `=` mrtvá čárka); jinak platí popisek klávesy (české `-`
/// i `=` leží jinde než na anglické).
///
/// Psaní přes AltGr zkratkou není: na Linuxu AltGr nehlásí Ctrl ani Alt (je to `ISO_Level3_Shift`)
/// a klávesa zůstane znakem. Na Windows se AltGr hlásí jako Ctrl+Alt; poznat ho jde podle toho,
/// že znak s modifikátory (`@`) je jiný než bez nich (`ě`). Takový stisk se nepřevádí.
pub(crate) fn shortcut_key(
    key: &Key,
    modified_key: &Key,
    physical: &keyboard::key::Physical,
    modifiers: Modifiers,
) -> Key {
    use iced::keyboard::key::{Code, Physical};
    if !(modifiers.command() || modifiers.alt()) || altgr_typing(key, modified_key, modifiers) {
        return key.clone();
    }
    let Physical::Code(code) = physical else {
        return key.clone();
    };
    // Numerický blok ne: bez Num Locku jsou jeho klávesy Home, End a šipky (Ctrl+Home atd.).
    let character = match code {
        Code::Minus | Code::Equal if is_ascii_character(key) => return key.clone(),
        Code::Minus => "-",
        Code::Equal => "=",
        _ => return digit_key(key, physical),
    };
    Key::Character(character.into())
}

/// Klávesa horní číselné řady jako číslice podle fyzické polohy (na české klávesnici dává bez
/// Shiftu `+ ě š č …`); ostatní klávesy beze změny. Numerický blok se zapnutým Num Lockem
/// číslici hlásí sám.
pub(crate) fn digit_key(key: &Key, physical: &keyboard::key::Physical) -> Key {
    use iced::keyboard::key::{Code, Physical};
    let Physical::Code(code) = physical else {
        return key.clone();
    };
    let digit = match code {
        Code::Digit0 => "0",
        Code::Digit1 => "1",
        Code::Digit2 => "2",
        Code::Digit3 => "3",
        Code::Digit4 => "4",
        Code::Digit5 => "5",
        Code::Digit6 => "6",
        Code::Digit7 => "7",
        Code::Digit8 => "8",
        Code::Digit9 => "9",
        _ => return key.clone(),
    };
    Key::Character(digit.into())
}

/// Ctrl+Alt bez Shiftu, který dal jiný znak než samotná klávesa: AltGr na Windows, tedy psaní.
fn altgr_typing(key: &Key, modified_key: &Key, modifiers: Modifiers) -> bool {
    modifiers.control()
        && modifiers.alt()
        && !modifiers.shift()
        && matches!(
            (key, modified_key),
            (Key::Character(plain), Key::Character(typed)) if plain.to_lowercase() != typed.to_lowercase()
        )
}

fn is_ascii_character(key: &Key) -> bool {
    matches!(key, Key::Character(c) if c.is_ascii())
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

/// Je klávesa zápisu zkratky (`f5`) funkční? Jen ty jsou zkratkou i bez Ctrl a Alt.
pub(crate) fn is_function_key(key: &str) -> bool {
    key.strip_prefix('f')
        .is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
}

/// Co dělá zkratka, kterou editor a textová pole zpracovávají napevno nebo ji má systém. Akci
/// přiřadit nejde: přestalo by jít kopírovat, vracet změny nebo se pohybovat v textu.
pub(crate) fn reserved(shortcut: &Shortcut) -> Option<&'static str> {
    let Shortcut {
        ctrl,
        shift,
        alt,
        key,
    } = shortcut;
    Some(match (ctrl, shift, alt, key.as_str()) {
        (true, false, false, "a") => "vybere celý text",
        (true, false, false, "c") => "kopíruje text",
        (true, false, false, "x") => "vyjme text",
        (true, false, false, "v") => "vloží text ze schránky",
        (true, true, false, "v") => "vloží text bez formátování",
        (true, false, false, "z") => "vrátí poslední úpravu",
        (true, true, false, "z") | (true, false, false, "y") => "zopakuje vrácenou úpravu",
        (true, _, false, "left" | "right") => "posouvá kurzor po slovech",
        (true, _, false, "home" | "end") => "skočí na začátek nebo konec textu",
        (true, _, false, "backspace" | "delete") => "smaže celé slovo",
        (true, false, true, "up" | "down") => "přidá kurzor na sousední řádek",
        (false, _, true, "tab") => "přepíná okna",
        (false, false, true, "f4") => "zavírá okno",
        _ => return None,
    })
}

/// Vysvětlení k vyhrazené zkratce ([`reserved`]) pro uživatele.
pub(crate) fn reserved_reason(shortcut: &Shortcut) -> Option<String> {
    let what = reserved(shortcut)?;
    let shown = readable(&shortcut.to_string());
    Some(format!("{shown} {what} a nejde přiřadit"))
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

/// Text bubliny ze společné tabulky (`samar_core::tips`) se zkratkou její akce, je-li.
pub(crate) fn tip_of(keymap: &samar_core::Keymap, entry: &samar_core::tips::Tip) -> String {
    if entry.action.is_empty() {
        entry.label.to_owned()
    } else {
        tip(keymap, entry.label, entry.action)
    }
}

/// Má se stisk klávesy vůbec posílat do `update`? Prosté psaní ne, zkratky vyžadují Ctrl nebo Alt,
/// k tomu Escape, šipky a funkční klávesy.
pub(crate) fn is_candidate(key: &Key, modifiers: Modifiers) -> bool {
    modifiers.command() || modifiers.alt() || matches!(key, Key::Named(_))
}

/// Události myši, dotyku a okna, které zajímají aplikaci s otevřeným vaultem.
pub(super) fn window_event(event: Event, status: Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) => Some(Message::PointerReleased),
        // Dotyk: zvednutý prst dokončí klepnutí nebo tažení jako uvolněné tlačítko (#116).
        Event::Touch(touch::Event::FingerPressed { position, .. }) => {
            Some(Message::TouchStarted(position, Instant::now()))
        }
        Event::Touch(touch::Event::FingerLifted { position, .. }) => {
            Some(Message::TouchEnded(position, Instant::now()))
        }
        Event::Touch(touch::Event::FingerLost { .. }) => Some(Message::PointerReleased),
        Event::Window(window::Event::Unfocused) => Some(Message::FocusLost),
        Event::Window(window::Event::Focused) => Some(Message::FocusGained),
        Event::Window(window::Event::Moved(position)) => Some(Message::WindowMoved(position)),
        // Puštění do editoru obstará editor sám (zachytí ho).
        Event::Window(window::Event::FileDropped(path)) if status == Status::Ignored => {
            Some(Message::FileDropped(path))
        }
        Event::Mouse(mouse::Event::ButtonPressed(button)) => mouse_button(button),
        _ => None,
    }
}

/// Převod události klávesnice a toho, jestli ji už vzal některý prvek, na zprávu.
pub(super) type KeyFilter = fn(&keyboard::Event, Status) -> Option<Message>;

/// Klávesnice s otevřeným vaultem.
pub(super) fn vault_key(event: &keyboard::Event, status: Status) -> Option<Message> {
    match event {
        keyboard::Event::KeyPressed { key, modifiers, .. } if is_candidate(key, *modifiers) => {
            recorded_key(event, status)
        }
        // Psaní, které nikdo nevzal (klávesnici má strom), dokončí editor.
        keyboard::Event::KeyPressed {
            text: Some(text), ..
        } if status == Status::Ignored
            && !text.is_empty()
            && !text.chars().any(char::is_control) =>
        {
            Some(Message::Typed(text.to_string()))
        }
        _ => None,
    }
}

/// Uvítací obrazovka se ovládá klávesnicí (UX-02).
pub(super) fn welcome_key(event: &keyboard::Event, status: Status) -> Option<Message> {
    match event {
        keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } => Some(Message::KeyPressed {
            // Číslice vybírají akci i na české klávesnici, kde je horní řada `+ ě š`.
            key: digit_key(key, physical_key),
            modifiers: *modifiers,
            handled: status == Status::Captured,
        }),
        _ => None,
    }
}

/// Stisk jako možná zkratka. Nahrávání zkratky dostane takhle každou klávesu, i písmeno, aby
/// mohlo poradit.
pub(super) fn recorded_key(event: &keyboard::Event, status: Status) -> Option<Message> {
    let keyboard::Event::KeyPressed {
        key,
        modified_key,
        physical_key,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    Some(Message::KeyPressed {
        key: shortcut_key(key, modified_key, physical_key, *modifiers),
        modifiers: *modifiers,
        // Zkratky nepřebíjejí to, co už zpracoval editor nebo textové pole.
        handled: status == Status::Captured,
    })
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
    use iced::keyboard::key::{Code, Physical};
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
    fn default_shortcuts_are_not_reserved_for_editing() {
        for (id, text) in DEFAULTS {
            if let Some(shortcut) = Shortcut::parse(text) {
                assert_eq!(reserved(&shortcut), None, "{id}: {text}");
            }
        }
        for text in ["Ctrl+C", "Ctrl+Shift+Z", "Ctrl+Left", "Ctrl+Backspace"] {
            assert!(
                reserved(&Shortcut::parse(text).unwrap()).is_some(),
                "{text}"
            );
        }
        let copy = reserved_reason(&Shortcut::parse("ctrl+c").unwrap());
        assert_eq!(
            copy.as_deref(),
            Some("Ctrl+C kopíruje text a nejde přiřadit")
        );
    }

    /// Stisk na české klávesnici: logický znak bez modifikátorů, znak s modifikátory a fyzická
    /// klávesa, jak je hlásí Iced. Vrací akci podle výchozí mapy kláves.
    fn press(plain: &str, typed: &str, code: Code, modifiers: Modifiers) -> Option<Message> {
        let key = shortcut_key(
            &character(plain),
            &character(typed),
            &Physical::Code(code),
            modifiers,
        );
        action(&key, modifiers)
    }

    #[test]
    fn system_colliding_defaults_moved_to_ctrl_alt() {
        let keymap = keymap();
        for (id, text) in [
            ("tasks-view", "Ctrl+Alt+U"),
            ("highlight-1", "Ctrl+Alt+1"),
            ("highlight-2", "Ctrl+Alt+2"),
            ("highlight-3", "Ctrl+Alt+3"),
            ("highlight-4", "Ctrl+Alt+4"),
            ("highlight-remove", "Ctrl+Alt+-"),
            ("fold-toggle", "Ctrl+Alt+F"),
        ] {
            assert_eq!(keymap.shortcut(id).cloned(), Shortcut::parse(text), "{id}");
        }
        // Žádná výchozí zkratka nesmí být Alt+Shift (přepnutí rozložení) ani Ctrl+Shift+U
        // (zadávání Unicode v IBus a GTK).
        for (id, text) in DEFAULTS.iter().filter(|(_, text)| !text.is_empty()) {
            let shortcut = Shortcut::parse(text).unwrap();
            assert!(
                !(shortcut.alt && shortcut.shift && !shortcut.ctrl),
                "{id}: {text}"
            );
            assert_ne!(Some(shortcut), Shortcut::parse("Ctrl+Shift+U"), "{id}");
        }
        // Zvyklosti z Obsidianu zůstaly.
        for (id, text) in [
            ("code-block", "Ctrl+K"),
            ("select-next", "Ctrl+D"),
            ("home", "Ctrl+T"),
            ("task-edit", "Ctrl+Shift+T"),
            ("graph-view", "Ctrl+Shift+G"),
        ] {
            assert_eq!(keymap.shortcut(id).cloned(), Shortcut::parse(text), "{id}");
        }
    }

    #[test]
    fn highlight_shortcuts_follow_ctrl_alt_digits() {
        let modifiers = Modifiers::CTRL | Modifiers::ALT;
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
        assert!(action(&character("1"), Modifiers::ALT | Modifiers::SHIFT).is_none());
        assert!(matches!(
            action(&character("u"), modifiers),
            Some(Message::OpenTasksView)
        ));
        assert!(action(&character("u"), Modifiers::CTRL | Modifiers::SHIFT).is_none());
        assert!(matches!(
            action(&character("f"), modifiers),
            Some(Message::Editor(Action::FoldAtCursor))
        ));
        assert!(action(&character("f"), Modifiers::ALT).is_none());
    }

    #[test]
    fn digits_follow_the_physical_key_on_a_czech_layout() {
        // Česká horní řada bez Shiftu: + ě š č ř ž ý á í é.
        let ctrl = Modifiers::CTRL;
        assert!(matches!(
            press("+", "+", Code::Digit1, ctrl),
            Some(Message::Editor(Action::Heading(1)))
        ));
        assert!(matches!(
            press("ě", "ě", Code::Digit2, ctrl),
            Some(Message::Editor(Action::Heading(2)))
        ));
        assert!(matches!(
            press("ž", "ž", Code::Digit6, ctrl),
            Some(Message::Editor(Action::Heading(6)))
        ));
        assert!(matches!(
            press("é", "é", Code::Digit0, ctrl),
            Some(Message::Zoom(0))
        ));
        let ctrl_alt = Modifiers::CTRL | Modifiers::ALT;
        assert!(matches!(
            press("š", "š", Code::Digit3, ctrl_alt),
            Some(Message::Format(FormatAction::Highlight(3)))
        ));
        // Česká `-` je na místě anglického `/`, `=` na místě `-`: platí popisek klávesy.
        assert!(matches!(
            press("-", "-", Code::Slash, ctrl_alt),
            Some(Message::Format(FormatAction::RemoveHighlight))
        ));
        assert!(matches!(
            press("-", "-", Code::Slash, ctrl),
            Some(Message::Zoom(-1))
        ));
        assert!(matches!(
            press("=", "=", Code::Minus, ctrl),
            Some(Message::Zoom(1))
        ));
        // Mrtvá čárka na místě anglického `=` dává zkratku podle fyzické klávesy.
        assert!(matches!(
            press("´", "´", Code::Equal, ctrl),
            Some(Message::Zoom(1))
        ));
        // Anglické rozložení: beze změny.
        assert!(matches!(
            press("2", "2", Code::Digit2, ctrl),
            Some(Message::Editor(Action::Heading(2)))
        ));
        assert!(matches!(
            press("-", "-", Code::Minus, ctrl),
            Some(Message::Zoom(-1))
        ));
        // Shift s Ctrl: číslice podle fyzické klávesy, Shift zůstává ve zkratce.
        let key = shortcut_key(
            &character("ě"),
            &character("2"),
            &Physical::Code(Code::Digit2),
            Modifiers::CTRL | Modifiers::SHIFT,
        );
        assert_eq!(key, character("2"));
    }

    #[test]
    fn plain_typing_and_numpad_keep_the_logical_key() {
        // Bez Ctrl a Alt je to obyčejný znak.
        let key = shortcut_key(
            &character("ě"),
            &character("ě"),
            &Physical::Code(Code::Digit2),
            Modifiers::empty(),
        );
        assert_eq!(key, character("ě"));
        // Numerický blok bez Num Locku jsou Home, End a šipky, ne číslice.
        let home = Key::Named(Named::Home);
        let key = shortcut_key(
            &home,
            &home,
            &Physical::Code(Code::Numpad7),
            Modifiers::CTRL,
        );
        assert_eq!(key, home);
    }

    #[test]
    fn altgr_typing_never_triggers_a_shortcut() {
        // Linux (xkb): AltGr je ISO_Level3_Shift, Iced nehlásí Ctrl ani Alt. AltGr+ě dává `@`,
        // AltGr+š `#`; klávesa zůstane znakem a zkratkou není.
        for (plain, typed, code) in [
            ("ě", "@", Code::Digit2),
            ("š", "#", Code::Digit3),
            ("ú", "[", Code::BracketLeft),
            ("v", "@", Code::KeyV),
        ] {
            let modifiers = Modifiers::empty();
            let key = shortcut_key(
                &character(plain),
                &character(typed),
                &Physical::Code(code),
                modifiers,
            );
            assert_eq!(key, character(plain), "{typed}");
            assert!(!is_candidate(&key, modifiers), "{typed}");
            assert!(action(&key, modifiers).is_none(), "{typed}");
        }
        // Windows: AltGr se hlásí jako Ctrl+Alt. Znak s modifikátory je jiný než bez nich,
        // takže jde o psaní a Ctrl+Alt+2 (zvýraznění) se nespustí.
        let ctrl_alt = Modifiers::CTRL | Modifiers::ALT;
        assert!(press("ě", "@", Code::Digit2, ctrl_alt).is_none());
        assert!(press("š", "#", Code::Digit3, ctrl_alt).is_none());
        assert!(press("´", "}", Code::Equal, ctrl_alt).is_none());
        // Skutečné Ctrl+Alt+ě na Linuxu dá stejný znak jako bez modifikátorů: zkratka.
        assert!(matches!(
            press("ě", "ě", Code::Digit2, ctrl_alt),
            Some(Message::Format(FormatAction::Highlight(2)))
        ));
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
