//! Quick switcher (Ctrl+O) a paleta příkazů (Ctrl+P): okno nad aplikací s polem pro dotaz
//! a seznamem výsledků řazených podle fuzzy shody.

use iced::widget::{Id, Space, column, container, mouse_area, operation, row, text, text_input};
use iced::{Element, Length, Task};
use samar_core::fuzzy_match;
use samar_index::SearchHit;

use super::daily::DailyMessage;
use super::diagram::DiagramFormat;
use super::export::NoteExport;
use super::format::FormatAction;
use super::modules::ModuleToggle;
use super::table::TableAction;
use super::tasks::TaskCommand;
use super::{Message, Samar};
use crate::style;
use crate::workspace::SplitDirection;
use samar_core::{DocumentKind, Period};

/// Kolik výsledků je vidět najednou.
const VISIBLE: usize = 12;
/// Kolik nejlepších výsledků se drží v paměti.
const LIMIT: usize = 200;
/// Kolik nálezů fulltextu se žádá od indexu.
const SEARCH_LIMIT: usize = 30;
/// Nejvýše tolik znaků úryvku se zobrazí (jeden řádek okna bez zalamování).
const PREVIEW_CHARS: usize = 70;

pub(crate) fn input_id() -> Id {
    Id::new("overlay-input")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverlayKind {
    Switcher,
    Palette,
    /// Fulltext přes index (Ctrl+Shift+F).
    Search,
    /// Výběr emoji, které se vloží do poznámky.
    Emoji,
    /// Výběr šablony, která se vloží do poznámky.
    Template,
    /// Verze otevřené poznámky v historii.
    History,
    /// Cíl sloučení otevřené poznámky.
    MergeTarget,
    /// Soubor, který se přidá jako karta na plátno.
    CanvasCard,
    /// Cílová složka pro „Přesunout do…“ v menu stromu.
    MoveTarget,
    /// Způsob rozdělení otevřené poznámky (Note composer).
    SplitNote,
    /// Procházení složek úložiště při výběru vaultu (Android, kde není systémový dialog).
    VaultFolder,
}

impl OverlayKind {
    fn placeholder(self) -> &'static str {
        match self {
            Self::Switcher => "Najít poznámku…",
            Self::Palette => "Spustit příkaz…",
            Self::Search => "Hledat v poznámkách…",
            Self::Emoji => "Hledat emoji (anglicky)…",
            Self::Template => "Vybrat šablonu…",
            Self::History => "Vybrat verzi k obnovení…",
            Self::MergeTarget => "Sloučit do poznámky…",
            Self::CanvasCard => "Přidat na plátno soubor…",
            Self::MoveTarget => "Přesunout do složky…",
            Self::SplitNote => "Rozdělit poznámku…",
            Self::VaultFolder => "Filtrovat nebo napsat jméno nové složky…",
        }
    }
}

/// Příkazy v paletě.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    QuickSwitcher,
    Search,
    Home,
    ToggleBookmark,
    Find,
    Replace,
    ToggleMode,
    ToggleReading,
    ToggleLeftPanel,
    ToggleRightPanel,
    FocusTree,
    SplitRight,
    SplitDown,
    FocusOtherGroup,
    CloseGroup,
    NewNote,
    NewFolder,
    NextTab,
    PreviousTab,
    CloseTab,
    Back,
    Forward,
    CycleSort,
    PickVault,
    InsertEmoji,
    InsertTemplate,
    Save,
    LintNote,
    HistoryRestore,
    ExportDiagramSvg,
    ExportDiagramPng,
    ExportPdf,
    ExportHtml,
    CopyHtml,
    PrintNote,
    MergeNote,
    UndoBulk,
    RebuildIndex,
    DeletedView,
    ExtractSelection,
    MetaEdit,
    ImportData,
    DailyNote,
    WeeklyNote,
    MonthlyNote,
    TasksView,
    TimeView,
    GraphView,
    AgentView,
    SyncNow,
    CalDavNow,
    AiRewrite,
    JiraRefresh,
    MediaImport,
    NewCanvas,
    NewExcalidraw,
    NewDrawIo,
    Settings,
    Shortcuts,
    UserGuide,
    About,
    SplitNote,
    ReplaceInVault,
}

impl Command {
    pub(crate) const ALL: [Self; 63] = [
        Self::QuickSwitcher,
        Self::Search,
        Self::Home,
        Self::ToggleBookmark,
        Self::Find,
        Self::Replace,
        Self::ToggleMode,
        Self::ToggleReading,
        Self::ToggleLeftPanel,
        Self::ToggleRightPanel,
        Self::FocusTree,
        Self::SplitRight,
        Self::SplitDown,
        Self::FocusOtherGroup,
        Self::CloseGroup,
        Self::NewNote,
        Self::NewFolder,
        Self::NextTab,
        Self::PreviousTab,
        Self::CloseTab,
        Self::Back,
        Self::Forward,
        Self::CycleSort,
        Self::PickVault,
        Self::InsertEmoji,
        Self::InsertTemplate,
        Self::Save,
        Self::LintNote,
        Self::HistoryRestore,
        Self::ExportDiagramSvg,
        Self::ExportDiagramPng,
        Self::ExportPdf,
        Self::ExportHtml,
        Self::CopyHtml,
        Self::PrintNote,
        Self::MergeNote,
        Self::UndoBulk,
        Self::RebuildIndex,
        Self::DeletedView,
        Self::ExtractSelection,
        Self::MetaEdit,
        Self::ImportData,
        Self::DailyNote,
        Self::WeeklyNote,
        Self::MonthlyNote,
        Self::TasksView,
        Self::TimeView,
        Self::GraphView,
        Self::AgentView,
        Self::SyncNow,
        Self::CalDavNow,
        Self::AiRewrite,
        Self::JiraRefresh,
        Self::MediaImport,
        Self::NewCanvas,
        Self::NewExcalidraw,
        Self::NewDrawIo,
        Self::Settings,
        Self::Shortcuts,
        Self::UserGuide,
        Self::About,
        Self::SplitNote,
        Self::ReplaceInVault,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::QuickSwitcher => "Otevřít poznámku…",
            Self::Search => "Hledat v poznámkách…",
            Self::Home => "Domů",
            Self::ToggleBookmark => "Přidat nebo odebrat záložku",
            Self::Find => "Hledat v poznámce",
            Self::Replace => "Hledat a nahradit v poznámce",
            Self::ToggleMode => "Přepnout Zdroj a Live Preview",
            Self::ToggleReading => "Přepnout režim čtení",
            Self::ToggleLeftPanel => "Skrýt nebo ukázat levý panel",
            Self::FocusTree => "Přejít do stromu / panelu / editoru",
            Self::ToggleRightPanel => "Skrýt nebo ukázat pravý panel",
            Self::SplitRight => "Rozdělit editor vedle sebe",
            Self::SplitDown => "Rozdělit editor pod sebe",
            Self::FocusOtherGroup => "Přepnout na druhý panel",
            Self::CloseGroup => "Zavřít panel",
            Self::NewNote => "Nová poznámka",
            Self::NewFolder => "Nová složka",
            Self::NextTab => "Další tab",
            Self::PreviousTab => "Předchozí tab",
            Self::CloseTab => "Zavřít tab",
            Self::Back => "Zpět v historii",
            Self::Forward => "Vpřed v historii",
            Self::CycleSort => "Změnit řazení stromu",
            Self::PickVault => "Otevřít jinou složku…",
            Self::InsertEmoji => "Vložit emoji…",
            Self::InsertTemplate => "Šablona: vložit do poznámky…",
            Self::Save => "Uložit poznámku",
            Self::LintNote => "Linter: upravit poznámku",
            Self::HistoryRestore => "Historie verzí: obnovit…",
            Self::ExportDiagramSvg => "Mermaid: exportovat diagram pod kurzorem do SVG…",
            Self::ExportDiagramPng => "Mermaid: exportovat diagram pod kurzorem do PNG…",
            Self::ExportPdf => "Export: poznámka do PDF…",
            Self::ExportHtml => "Export: poznámka do HTML…",
            Self::CopyHtml => "Export: kopírovat poznámku jako HTML",
            Self::PrintNote => "Tisk: vytisknout poznámku…",
            Self::MergeNote => "Poznámka: sloučit do jiné…",
            Self::UndoBulk => "Vrátit poslední hromadnou operaci",
            Self::RebuildIndex => "Sestavit index znovu",
            Self::DeletedView => "Koš: obnovení smazaného a historie verzí",
            Self::ExtractSelection => "Poznámka: extrahovat výběr do nové…",
            Self::MetaEdit => "Vlastnosti: rychlá a hromadná úprava…",
            Self::ImportData => "Import: JSON/CSV do poznámek…",
            Self::DailyNote => "Denní poznámka: dnes",
            Self::WeeklyNote => "Týdenní poznámka: tento týden",
            Self::MonthlyNote => "Měsíční poznámka: tento měsíc",
            Self::TasksView => "Úkoly: seznam, kanban, měsíc a agenda",
            Self::TimeView => "Čas: Pomodoro a měření času",
            Self::GraphView => "Graf: odkazy, lokální graf a radar",
            Self::AgentView => "AI agent: panel",
            Self::SyncNow => "Synchronizovat vault (WebDAV) teď",
            Self::CalDavNow => "Synchronizovat úkoly s kalendářem teď",
            Self::AiRewrite => "AI: upravit výběr agentem…",
            Self::JiraRefresh => "Jira: obnovit bloky",
            Self::MediaImport => "Import médií: film, seriál, hudba, hra…",
            Self::NewCanvas => "Nové plátno",
            Self::NewExcalidraw => "Nová kresba Excalidraw",
            Self::NewDrawIo => "Nový diagram draw.io",
            Self::Settings => "Nastavení…",
            Self::Shortcuts => "Nápověda: klávesové zkratky",
            Self::UserGuide => "Nápověda: uživatelská příručka",
            Self::About => "O aplikaci",
            Self::SplitNote => "Poznámka: rozdělit podle nadpisů nebo v místě kurzoru…",
            Self::ReplaceInVault => "Hledat a nahradit ve vaultu…",
        }
    }

    /// Akce příkazu: zkratku má v `[keys]` a paleta ji ukazuje vedle něj.
    fn action(self) -> &'static str {
        match self {
            Self::QuickSwitcher => "quick-switcher",
            Self::Search => "search",
            Self::Home => "home",
            Self::NextTab => "next-tab",
            Self::PreviousTab => "previous-tab",
            Self::CloseTab => "close-tab",
            Self::Find => "find",
            Self::Replace => "replace",
            Self::ToggleMode => "toggle-mode",
            Self::ToggleReading => "toggle-reading",
            Self::NewNote => "new-note",
            Self::NewFolder => "new-folder",
            Self::ToggleLeftPanel => "toggle-left-panel",
            Self::ToggleRightPanel => "toggle-right-panel",
            Self::FocusTree => "focus-tree",
            Self::SplitRight => "split-right",
            Self::SplitDown => "split-down",
            Self::FocusOtherGroup => "focus-other-group",
            Self::CloseGroup => "close-group",
            Self::Back => "history-back",
            Self::Forward => "history-forward",
            Self::InsertEmoji => "insert-emoji",
            Self::InsertTemplate => "template-insert",
            Self::Save => "save",
            Self::LintNote => "lint-note",
            Self::HistoryRestore => "history-restore",
            Self::ExportDiagramSvg => "mermaid-export-svg",
            Self::ExportDiagramPng => "mermaid-export-png",
            Self::ExportPdf => "export-pdf",
            Self::ExportHtml => "export-html",
            Self::CopyHtml => "copy-html",
            Self::PrintNote => "print-note",
            Self::MergeNote => "note-merge",
            Self::UndoBulk => "undo-bulk",
            Self::RebuildIndex => "index-rebuild",
            Self::DeletedView => "deleted-view",
            Self::ExtractSelection => "note-extract",
            Self::MetaEdit => "meta-edit",
            Self::ImportData => "import-data",
            Self::DailyNote => "daily-note",
            Self::WeeklyNote => "weekly-note",
            Self::MonthlyNote => "monthly-note",
            Self::TasksView => "tasks-view",
            Self::TimeView => "time-view",
            Self::GraphView => "graph-view",
            Self::AgentView => "agent-view",
            Self::SyncNow => "sync-now",
            Self::CalDavNow => "caldav-now",
            Self::AiRewrite => "ai-rewrite",
            Self::JiraRefresh => "jira-refresh",
            Self::MediaImport => "media-import",
            Self::NewCanvas => "new-canvas",
            Self::NewExcalidraw => "new-excalidraw",
            Self::NewDrawIo => "new-drawio",
            Self::Settings => "settings",
            Self::Shortcuts => "help-shortcuts",
            Self::UserGuide => "user-guide",
            Self::About => "about",
            Self::SplitNote => "note-split",
            Self::ReplaceInVault => "vault-replace",
            Self::ToggleBookmark => "toggle-bookmark",
            Self::CycleSort => "cycle-sort",
            Self::PickVault => "pick-vault",
        }
    }

    fn message(self) -> Message {
        match self {
            Self::QuickSwitcher => Message::OpenOverlay(OverlayKind::Switcher),
            Self::Search => Message::OpenOverlay(OverlayKind::Search),
            Self::Home => Message::OpenHome,
            Self::ToggleBookmark => Message::ToggleCurrentBookmark,
            Self::Find => Message::OpenFind { replace: false },
            Self::Replace => Message::OpenFind { replace: true },
            Self::ToggleMode => Message::ToggleEditorMode,
            Self::ToggleReading => Message::ToggleReadingMode,
            Self::ToggleLeftPanel => Message::ToggleSidePanel(super::Area::LeftPanel),
            Self::FocusTree => Message::FocusTree,
            Self::ToggleRightPanel => Message::ToggleSidePanel(super::Area::RightPanel),
            Self::SplitRight => Message::Split(SplitDirection::Right),
            Self::SplitDown => Message::Split(SplitDirection::Down),
            Self::FocusOtherGroup => Message::FocusOtherGroup,
            Self::CloseGroup => Message::CloseGroup,
            Self::NewNote => Message::NewEntry(true),
            Self::NewFolder => Message::NewEntry(false),
            Self::NextTab => Message::CycleTab(1),
            Self::PreviousTab => Message::CycleTab(-1),
            Self::CloseTab => Message::CloseActiveTab,
            Self::Back => Message::HistoryBack,
            Self::Forward => Message::HistoryForward,
            Self::CycleSort => Message::CycleSort,
            Self::PickVault => Message::PickVault,
            Self::InsertEmoji => Message::OpenOverlay(OverlayKind::Emoji),
            Self::InsertTemplate => Message::OpenOverlay(OverlayKind::Template),
            Self::Save => Message::SaveNow,
            Self::LintNote => Message::LintNote,
            Self::HistoryRestore => Message::OpenOverlay(OverlayKind::History),
            Self::ExportDiagramSvg => Message::ExportDiagram(DiagramFormat::Svg),
            Self::ExportDiagramPng => Message::ExportDiagram(DiagramFormat::Png),
            Self::ExportPdf => Message::ExportNote(NoteExport::Pdf),
            Self::ExportHtml => Message::ExportNote(NoteExport::Html),
            Self::CopyHtml => Message::ExportNote(NoteExport::CopyHtml),
            Self::PrintNote => Message::ExportNote(NoteExport::Print),
            Self::MergeNote => Message::OpenOverlay(OverlayKind::MergeTarget),
            Self::UndoBulk => Message::UndoBulk,
            Self::RebuildIndex => Message::RebuildIndex,
            Self::DeletedView => Message::OpenDeletedView,
            Self::ExtractSelection => Message::ExtractSelection,
            Self::MetaEdit => Message::OpenMetaEdit,
            Self::ImportData => Message::OpenImporter,
            Self::DailyNote => Message::Daily(DailyMessage::OpenCurrent(Period::Day)),
            Self::WeeklyNote => Message::Daily(DailyMessage::OpenCurrent(Period::Week)),
            Self::MonthlyNote => Message::Daily(DailyMessage::OpenCurrent(Period::Month)),
            Self::TasksView => Message::OpenTasksView,
            Self::TimeView => Message::OpenTimeView,
            Self::GraphView => Message::OpenGraphView,
            Self::AgentView => Message::OpenAgentView,
            Self::SyncNow => Message::SyncNow,
            Self::CalDavNow => Message::CalDavNow,
            Self::AiRewrite => Message::AgentRewrite,
            Self::JiraRefresh => Message::JiraRefresh,
            Self::MediaImport => Message::OpenMediaView,
            Self::NewCanvas => Message::NewDocument(DocumentKind::Canvas),
            Self::NewExcalidraw => Message::NewDocument(DocumentKind::Excalidraw),
            Self::NewDrawIo => Message::NewDocument(DocumentKind::DrawIo),
            Self::Settings => Message::OpenSettings,
            Self::Shortcuts => Message::SettingsSection("keys"),
            Self::UserGuide => Message::OpenHelp,
            Self::About => Message::SettingsSection("about"),
            Self::SplitNote => Message::OpenOverlay(OverlayKind::SplitNote),
            Self::ReplaceInVault => Message::OpenVaultReplace(None),
        }
    }
}

/// Popisek záložky podle toho, co udělá (nabídka stromu i paleta).
pub(crate) fn bookmark_label(bookmarked: bool) -> &'static str {
    if bookmarked {
        "Odebrat záložku"
    } else {
        "Přidat záložku"
    }
}

/// Popisek příkazu jádra nebo formátování podle akce (pro editor zkratek).
pub(super) fn command_label(action: &str) -> Option<String> {
    Command::ALL
        .iter()
        .find(|c| c.action() == action)
        .map(|c| c.label().to_owned())
        .or_else(|| {
            EDIT_COMMANDS
                .iter()
                .find(|(id, _)| *id == action)
                .map(|(_, label)| (*label).to_owned())
        })
        .or_else(|| {
            FORMAT_COMMANDS
                .iter()
                .find(|f| f.shortcut_action() == Some(action))
                .map(|f| f.label())
        })
}

/// Editační příkazy (#214): akce mapy kláves a popisek; vykoná je `keys::message`.
pub(crate) const EDIT_COMMANDS: [(&str, &str); 23] = [
    ("move-line-up", "Editor: přesunout řádek nahoru"),
    ("move-line-down", "Editor: přesunout řádek dolů"),
    ("duplicate-line", "Editor: duplikovat řádek"),
    ("delete-line", "Editor: smazat řádek"),
    ("toggle-comment", "Editor: přepnout komentář %% %%"),
    ("insert-link", "Editor: vložit odkaz [text](url)"),
    ("heading-1", "Nadpis 1"),
    ("heading-2", "Nadpis 2"),
    ("heading-3", "Nadpis 3"),
    ("heading-4", "Nadpis 4"),
    ("heading-5", "Nadpis 5"),
    ("heading-6", "Nadpis 6"),
    ("heading-remove", "Nadpis: odebrat"),
    ("list-bullet", "Seznam: odrážky"),
    ("list-numbered", "Seznam: číslovaný"),
    ("list-task", "Seznam: úkoly"),
    ("code-block", "Editor: blok kódu"),
    (
        "fold-toggle",
        "Skládání: sbalit nebo rozbalit nadpis či položku",
    ),
    ("fold-all", "Skládání: sbalit všechny nadpisy"),
    ("unfold-all", "Skládání: rozbalit vše"),
    ("zoom-in", "Zoom: zvětšit text"),
    ("zoom-out", "Zoom: zmenšit text"),
    ("zoom-reset", "Zoom: výchozí velikost"),
];

/// Příkazy formátování v paletě: zvýraznění, jeho odstranění a barvy textu.
const FORMAT_COMMANDS: [FormatAction; 21] = [
    FormatAction::Wrap(samar_md::Wrap::Bold),
    FormatAction::Wrap(samar_md::Wrap::Italic),
    FormatAction::Wrap(samar_md::Wrap::Strike),
    FormatAction::Wrap(samar_md::Wrap::Highlight),
    FormatAction::Wrap(samar_md::Wrap::Code),
    FormatAction::Wrap(samar_md::Wrap::Link),
    FormatAction::Highlight(1),
    FormatAction::Highlight(2),
    FormatAction::Highlight(3),
    FormatAction::Highlight(4),
    FormatAction::RemoveHighlight,
    FormatAction::TextColor(0),
    FormatAction::TextColor(1),
    FormatAction::TextColor(2),
    FormatAction::TextColor(3),
    FormatAction::TextColor(4),
    FormatAction::TextColor(5),
    FormatAction::TextColor(6),
    FormatAction::TextColor(7),
    FormatAction::TextColor(8),
    FormatAction::RemoveTextColor,
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Note(String),
    Command(Command),
    /// Editační příkaz (akce mapy kláves z `EDIT_COMMANDS`).
    Edit(&'static str),
    /// Zvýraznění nebo barva textu výběru.
    Format(FormatAction),
    /// Příkaz tabulky.
    Table(TableAction),
    Task(TaskCommand),
    /// Zapnutí nebo vypnutí modulu.
    Module(ModuleToggle),
    /// Emoji k vložení.
    Emoji(String),
    /// Šablona k vložení (název).
    Template(String),
    /// Verze z historie (soubor).
    Snapshot(std::path::PathBuf),
    /// Poznámka, do které se otevřená sloučí.
    MergeInto(String),
    /// Cílová složka přesunu (`""` = kořen vaultu).
    MoveInto(String),
    /// Soubor, který se přidá na plátno.
    CanvasCard(String),
    /// Způsob rozdělení otevřené poznámky.
    Split(samar_md::SplitAt),
    /// Složka, která se otevře (nebo založí) jako vault.
    OpenFolder(std::path::PathBuf),
    /// Složka, do které výběr vaultu vstoupí.
    BrowseFolder(std::path::PathBuf),
    /// Nová složka (jméno) v právě procházené složce.
    CreateFolder(String),
    /// Soubor vybraný procházením (import).
    PickFile(std::path::PathBuf),
    /// Nová poznámka z rychlého přepínače (název = dotaz, UX-19).
    CreateNote(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    target: Target,
    /// Text, ve kterém se hledalo.
    label: String,
    /// Doplněk vpravo (zkratka příkazu).
    detail: String,
    /// Znaky `label` trefené dotazem.
    positions: Vec<usize>,
    /// Úryvek z fulltextu s nalezenými slovy v `[hranatých závorkách]`.
    snippet: String,
}

/// O kolik se sníží skóre položek „Modul: zapnout/vypnout …“. Jsou kratší než příkaz modulu se
/// stejným názvem („Import médií: film, seriál…“), a bez penalizace by je hledání názvu modulu
/// řadilo první, takže Enter modul vypnul místo spuštění příkazu. Hledání „modul vypnout …“
/// je dál najde první, protože trefí i předponu.
const MODULE_TOGGLE_PENALTY: i32 = 10;

#[derive(Debug)]
pub(crate) struct Overlay {
    kind: OverlayKind,
    pub(crate) query: String,
    selected: usize,
    /// Zdroj pro hledání: poznámky vaultu (otevřené taby první) nebo příkazy.
    candidates: Vec<Entry>,
    results: Vec<Entry>,
    /// Číslo posledního hledání v indexu; starší odpovědi se zahodí.
    search_id: u64,
    /// Fulltext čeká na odpověď indexu.
    waiting: bool,
    /// První viditelný výsledek (kolečko myši); vybraný řádek zůstává vždy vidět.
    first: usize,
    /// Procházení složek nabízí založit složku pojmenovanou jako dotaz.
    new_folders: bool,
}

impl Overlay {
    /// Popisky nalezených položek.
    #[cfg(test)]
    pub(super) fn labels(&self) -> Vec<String> {
        self.results
            .iter()
            .map(|entry| entry.label.clone())
            .collect()
    }

    /// Kopie pro doběh zavírání (ADR 0057): jen to, co je vidět, bez kandidátů hledání.
    pub(crate) fn ghost(&self) -> Self {
        Self {
            kind: self.kind,
            query: self.query.clone(),
            selected: self.selected,
            candidates: Vec::new(),
            results: self.results.clone(),
            search_id: self.search_id,
            waiting: self.waiting,
            first: self.first,
            new_folders: self.new_folders,
        }
    }

    fn new(kind: OverlayKind, candidates: Vec<Entry>) -> Self {
        let mut overlay = Self {
            kind,
            query: String::new(),
            selected: 0,
            candidates,
            results: Vec::new(),
            search_id: 0,
            waiting: false,
            first: 0,
            new_folders: false,
        };
        overlay.refresh();
        overlay
    }

    fn refresh(&mut self) {
        if self.kind == OverlayKind::Search {
            // Výsledky fulltextu přicházejí z indexu, viz `Samar::search_found`.
            self.results.clear();
            self.selected = 0;
            return;
        }
        if self.kind == OverlayKind::Emoji {
            self.results = samar_core::search_emoji(&self.query, LIMIT)
                .into_iter()
                .map(|hit| Entry {
                    label: format!("{}  :{}:", hit.emoji, hit.shortcode),
                    target: Target::Emoji(hit.emoji.to_owned()),
                    detail: hit.name.to_owned(),
                    positions: Vec::new(),
                    snippet: String::new(),
                })
                .collect();
            self.selected = 0;
            return;
        }
        // Přepínače modulů by zahltily každé hledání: jen na vyžádání, nebo v úplném výpisu,
        // kde jsou díky penalizaci poslední.
        let modules =
            self.query.trim().is_empty() || samar_core::fold_text(&self.query).contains("modul");
        let mut found: Vec<(i32, &Entry, Vec<usize>)> = self
            .candidates
            .iter()
            .filter(|entry| modules || !matches!(entry.target, Target::Module(_)))
            .filter_map(|entry| {
                fuzzy_match(&self.query, &entry.label).map(|m| {
                    let penalty = if matches!(entry.target, Target::Module(_)) {
                        MODULE_TOGGLE_PENALTY
                    } else {
                        0
                    };
                    (m.score - penalty, entry, m.positions)
                })
            })
            .collect();
        // Řazení je stabilní, takže při stejném skóre zůstává pořadí kandidátů.
        found.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
        found.truncate(LIMIT);
        self.results = found
            .into_iter()
            .map(|(_, entry, positions)| Entry {
                positions,
                ..entry.clone()
            })
            .collect();
        // Výběr vaultu nabídne založit složku, která se jmenuje jako dotaz.
        let folder = self.query.trim();
        if self.kind == OverlayKind::VaultFolder
            && self.new_folders
            && !folder.is_empty()
            && !folder.contains(['/', '\\'])
            && !folder.starts_with('.')
            && !self.candidates.iter().any(|entry| {
                entry
                    .label
                    .trim_end_matches('/')
                    .eq_ignore_ascii_case(folder)
            })
        {
            self.results.push(Entry {
                label: format!("+ Vytvořit složku „{folder}“"),
                target: Target::CreateFolder(folder.to_owned()),
                detail: String::new(),
                positions: Vec::new(),
                snippet: String::new(),
            });
        }
        // Rychlý přepínač nabídne založit poznámku, která se jmenuje přesně jako dotaz (UX-19).
        let name = self.query.trim();
        if self.kind == OverlayKind::Switcher
            && !name.is_empty()
            && !self.candidates.iter().any(|entry| {
                let label = entry.label.to_lowercase();
                let lower = name.to_lowercase();
                label == lower || label.rsplit('/').next() == Some(lower.as_str())
            })
        {
            self.results.push(Entry {
                label: format!("+ Vytvořit poznámku „{name}“"),
                target: Target::CreateNote(name.to_owned()),
                detail: String::new(),
                positions: Vec::new(),
                snippet: String::new(),
            });
        }
        self.selected = 0;
    }

    pub(super) fn overlay_scroll_rows(&mut self, rows: isize) {
        self.scroll(rows);
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.results.len();
        if len == 0 {
            return;
        }
        let len = isize::try_from(len).unwrap_or(isize::MAX);
        let current = isize::try_from(self.selected).unwrap_or(0);
        self.selected = usize::try_from((current + delta).rem_euclid(len)).unwrap_or(0);
        self.first = self.window_start();
    }

    /// První viditelný řádek: podle posunu kolečkem, ale tak, aby vybraný řádek byl vidět.
    fn window_start(&self) -> usize {
        self.first
            .clamp((self.selected + 1).saturating_sub(VISIBLE), self.selected)
    }

    /// Posun seznamu kolečkem o `rows` řádků; výběr se posune s ním, aby zůstal vidět.
    fn scroll(&mut self, rows: isize) {
        let len = self.results.len();
        let last_first = len.saturating_sub(VISIBLE);
        let start = isize::try_from(self.window_start()).unwrap_or(0);
        let first = usize::try_from((start + rows).max(0))
            .unwrap_or(0)
            .min(last_first);
        self.first = first;
        let last_visible = (first + VISIBLE).min(len).saturating_sub(1);
        self.selected = self.selected.clamp(first, last_visible.max(first));
    }
}

/// Rozdělí úryvek z indexu na úseky; úseky v `[hranatých závorkách]` jsou nalezená slova.
pub(super) fn snippet_runs(snippet: &str) -> Vec<(String, bool)> {
    let mut runs = Vec::new();
    let mut rest = snippet.replace('\n', " ");
    while !rest.is_empty() {
        let (plain, tail) = rest.split_once('[').unwrap_or((rest.as_str(), ""));
        if !plain.is_empty() {
            runs.push((plain.to_owned(), false));
        }
        let Some((hit, after)) = tail.split_once(']') else {
            break;
        };
        runs.push((hit.to_owned(), true));
        rest = after.to_owned();
    }
    runs
}

/// Zkrátí úseky na celkem `max` znaků; ořez označí třemi tečkami.
fn clip_runs(runs: Vec<(String, bool)>, max: usize) -> Vec<(String, bool)> {
    let mut left = max;
    let mut clipped = Vec::new();
    for (run, matched) in runs {
        let length = run.chars().count();
        if length <= left {
            left -= length;
            clipped.push((run, matched));
            continue;
        }
        let kept: String = run.chars().take(left).collect();
        clipped.push((format!("{}…", kept.trim_end()), matched));
        break;
    }
    clipped
}

/// K čemu se úložiště prochází.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrowseFor {
    /// Složka se otevře jako vault.
    OpenVault,
    /// Složka se založí jako nový vault.
    NewVault,
    /// Soubor s daty pro import.
    ImportFile,
}

/// Procházená složka při výběru vaultu nebo souboru.
#[derive(Debug, Clone)]
pub(crate) struct Browse {
    pub(crate) dir: std::path::PathBuf,
    pub(crate) purpose: BrowseFor,
}

/// Přípony souborů, které nabízí výběr souboru pro import.
const IMPORT_EXTENSIONS: [&str; 4] = ["json", "csv", "tsv", "txt"];

/// Položky procházení složky `dir`: potvrzení (u výběru složky), cesta výš, podsložky podle
/// abecedy a u výběru souboru i soubory k importu. Skryté položky (s tečkou) se nenabízejí.
fn folder_entries(dir: &std::path::Path, purpose: BrowseFor) -> Vec<Entry> {
    let entry = |label: String, target: Target, detail: String| Entry {
        label,
        target,
        detail,
        positions: Vec::new(),
        snippet: String::new(),
    };
    let mut entries = Vec::new();
    let confirm = match purpose {
        BrowseFor::OpenVault => Some("✓ Otevřít tuto složku jako vault"),
        BrowseFor::NewVault => Some("✓ Založit vault v této složce"),
        BrowseFor::ImportFile => None,
    };
    if let Some(label) = confirm {
        entries.push(entry(
            label.to_owned(),
            Target::OpenFolder(dir.to_owned()),
            dir.display().to_string(),
        ));
    }
    // Nad kořen sdíleného úložiště aplikace nevidí.
    let root = std::env::var_os("EXTERNAL_STORAGE").map(std::path::PathBuf::from);
    let at_root = root.as_deref().is_some_and(|root| same_folder(root, dir));
    if let Some(parent) = dir.parent().filter(|_| !at_root) {
        entries.push(entry(
            "↑ O úroveň výš".to_owned(),
            Target::BrowseFolder(parent.to_owned()),
            String::new(),
        ));
    }
    let mut items: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().to_str()?.to_owned();
            (!name.starts_with('.')).then(|| (name, item.path()))
        })
        .collect();
    items.sort_by_key(|(name, _)| name.to_lowercase());
    let (folders, files): (Vec<_>, Vec<_>) = items.into_iter().partition(|(_, path)| path.is_dir());
    entries.extend(folders.into_iter().map(|(name, path)| {
        entry(
            format!("{name}/"),
            Target::BrowseFolder(path),
            String::new(),
        )
    }));
    if purpose == BrowseFor::ImportFile {
        entries.extend(
            files
                .into_iter()
                .filter(|(_, path)| {
                    path.extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| {
                            IMPORT_EXTENSIONS
                                .iter()
                                .any(|known| known.eq_ignore_ascii_case(extension))
                        })
                })
                .map(|(name, path)| entry(name, Target::PickFile(path), String::new())),
        );
    }
    entries
}

/// Je to tatáž složka (i přes symbolický odkaz, např. `/sdcard`)?
fn same_folder(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

fn note_label(path: &str) -> String {
    path.strip_suffix(".md").unwrap_or(path).to_owned()
}

/// Umí aplikace soubor otevřít (poznámka, dokument, nebo příloha ve výchozím programu)?
fn opens(path: &str) -> bool {
    !crate::system::is_foreign_file(path) || crate::system::opens(path)
}

/// Popisek souboru v rychlém přepínači: poznámka bez přípony, ostatní soubory s ní.
fn file_label(path: &str) -> String {
    if DocumentKind::of(path).is_some() {
        path.to_owned()
    } else {
        note_label(path)
    }
}

/// Kolikátým znakem začíná přípona souboru (i dvojitá, `.excalidraw.md`); `None` = není.
fn extension_start(path: &str) -> Option<usize> {
    let name_at = path.rfind('/').map_or(0, |slash| slash + 1);
    let name = path[name_at..].to_lowercase();
    // Malá písmena můžou mít jinou délku v bajtech, počítá se od konce ve znacích.
    let extension = [".excalidraw.md", ".drawio.svg"]
        .into_iter()
        .find(|double| name.ends_with(double))
        .map(|double| double.chars().count())
        .or_else(|| {
            let dot = name.rfind('.').filter(|dot| *dot > 0)?;
            Some(name[dot..].chars().count())
        })?;
    path.chars().count().checked_sub(extension)
}

impl Samar {
    /// Výzva v poli překryvného okna; u „Přesunout do…“ i s tím, co se přesouvá.
    fn overlay_placeholder(&self, kind: OverlayKind) -> String {
        match (kind, &self.moving) {
            (OverlayKind::MoveTarget, Some(path)) => {
                let name = path.rsplit('/').next().unwrap_or(path);
                format!("Přesunout „{name}“ do složky…")
            }
            (OverlayKind::VaultFolder, _)
                if self
                    .browsing
                    .as_ref()
                    .is_some_and(|browse| browse.purpose == BrowseFor::ImportFile) =>
            {
                "Vybrat soubor k importu…".to_owned()
            }
            (OverlayKind::MergeTarget, _) => {
                match self.workspace.as_ref().and_then(|ws| ws.note()) {
                    Some(note) => {
                        let path = note.relative();
                        let name = path.rsplit('/').next().unwrap_or(path);
                        let name = name.strip_suffix(".md").unwrap_or(name);
                        format!("Sloučit „{name}“ do poznámky…")
                    }
                    None => kind.placeholder().to_owned(),
                }
            }
            _ => kind.placeholder().to_owned(),
        }
    }

    /// Otevře okno, nebo ho zavře, když už je otevřené stejného druhu.
    pub(super) fn open_overlay(&mut self, kind: OverlayKind) -> Task<Message> {
        // Fulltext má na počítači místo v levém panelu, výsledky tam zůstanou (UX-21).
        if kind == OverlayKind::Search
            && let Some(focus) = self.open_side_search()
        {
            self.overlay = None;
            return focus;
        }
        if self.overlay.as_ref().is_some_and(|o| o.kind == kind) {
            self.overlay = None;
            return Task::none();
        }
        let candidates = match kind {
            OverlayKind::Switcher => {
                let Some(workspace) = &self.workspace else {
                    return Task::none();
                };
                // Pořadí kandidátů je pořadí při stejné shodě: otevřené taby, nedávné, ostatní.
                // Pohledy aplikace (Úkoly, Graf…) nejsou soubory, otevírá je paleta příkazů.
                let file = |path: &str| !path.is_empty() && !crate::workspace::is_view(path);
                let mut open: Vec<&str> = workspace.tabs().paths().filter(|p| file(p)).collect();
                for path in workspace.recent() {
                    if file(path) && !open.contains(&path.as_str()) {
                        open.push(path);
                    }
                }
                let notes = match workspace.vault().list_files() {
                    Ok(notes) => notes,
                    Err(error) => {
                        self.notice = Some(error.to_string());
                        return Task::none();
                    }
                };
                open.iter()
                    .map(|path| (*path).to_owned())
                    .chain(
                        notes
                            .into_iter()
                            .filter(|path| opens(path) && !open.contains(&path.as_str())),
                    )
                    .map(|path| Entry {
                        label: file_label(&path),
                        target: Target::Note(path),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    })
                    .collect()
            }
            OverlayKind::Search => {
                if self.indexer.is_none() {
                    return Task::none();
                }
                Vec::new()
            }
            OverlayKind::Emoji => Vec::new(),
            OverlayKind::History => {
                let Some(workspace) = &self.workspace else {
                    return Task::none();
                };
                let Some(note) = workspace.note() else {
                    return Task::none();
                };
                let versions = samar_core::history::snapshots(workspace.vault(), note.relative());
                if versions.is_empty() {
                    self.inform("Poznámka zatím nemá uložené verze.");
                    return Task::none();
                }
                // Každá verze řekne, čím se liší od aktuálního textu (UX-26).
                let current = self.editor.editor().text();
                versions
                    .into_iter()
                    .map(|snapshot| {
                        let detail = snapshot
                            .read()
                            .map(|t| {
                                format!(
                                    "{} · {}",
                                    super::bars::plural(
                                        t.chars().count(),
                                        "znak",
                                        "znaky",
                                        "znaků"
                                    ),
                                    version_change(&t, &current)
                                )
                            })
                            .unwrap_or_default();
                        Entry {
                            label: snapshot.time.strftime("%Y-%m-%d %H:%M:%S").to_string(),
                            target: Target::Snapshot(snapshot.file),
                            detail,
                            positions: Vec::new(),
                            snippet: String::new(),
                        }
                    })
                    .collect()
            }
            OverlayKind::MergeTarget => {
                let Some(workspace) = &self.workspace else {
                    return Task::none();
                };
                let Some(current) = workspace.note().map(|n| n.relative().to_owned()) else {
                    return Task::none();
                };
                workspace
                    .vault()
                    .list_notes()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|path| *path != current)
                    .map(|path| Entry {
                        label: note_label(&path),
                        target: Target::MergeInto(path),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    })
                    .collect()
            }
            OverlayKind::MoveTarget => {
                let Some(workspace) = &self.workspace else {
                    return Task::none();
                };
                let moving = self.moving.clone().unwrap_or_default();
                let current = crate::workspace::parent_of(&moving).to_owned();
                let mut folders = vec![String::new()];
                folders.extend(workspace.vault().list_folders().unwrap_or_default());
                folders
                    .into_iter()
                    .filter(|folder| {
                        *folder != current
                            && *folder != moving
                            && !folder.starts_with(&format!("{moving}/"))
                    })
                    .map(|folder| Entry {
                        label: if folder.is_empty() {
                            "/ (kořen vaultu)".to_owned()
                        } else {
                            folder.clone()
                        },
                        target: Target::MoveInto(folder),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    })
                    .collect()
            }
            OverlayKind::VaultFolder => {
                let Some(browse) = &self.browsing else {
                    return Task::none();
                };
                folder_entries(&browse.dir, browse.purpose)
            }
            OverlayKind::CanvasCard => {
                let Some(workspace) = &self.workspace else {
                    return Task::none();
                };
                workspace
                    .vault()
                    .list_files()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|path| {
                        let lower = path.to_lowercase();
                        lower.ends_with(".md")
                            || lower.ends_with(".png")
                            || lower.ends_with(".jpg")
                            || lower.ends_with(".jpeg")
                            || lower.ends_with(".pdf")
                    })
                    .map(|path| Entry {
                        label: path.clone(),
                        target: Target::CanvasCard(path),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    })
                    .collect()
            }
            OverlayKind::SplitNote => {
                if self.workspace.as_ref().is_none_or(|ws| ws.note().is_none()) {
                    return Task::none();
                }
                let choices = self.split_choices();
                if choices.is_empty() {
                    self.notice = Some(
                        "Poznámka nemá nadpisy ani text za kurzorem, podle kterých by šla \
                         rozdělit."
                            .into(),
                    );
                    return Task::none();
                }
                choices
                    .into_iter()
                    .map(|(label, at)| Entry {
                        label,
                        target: Target::Split(at),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    })
                    .collect()
            }
            OverlayKind::Template => {
                let Some(workspace) = &self.workspace else {
                    return Task::none();
                };
                let names = workspace.template_names();
                if names.is_empty() {
                    // Hláška řekne, kde hledala, a poradí složku, kde šablony asi jsou (UX-25).
                    let folder = workspace.templates_folder();
                    let hint = match workspace.template_folder_guess() {
                        Some(guess) => format!(
                            " Šablony jsou asi ve složce „{guess}“: nastav ji v Nastavení → \
                             Poznámky a šablony → Šablony → Složka šablon."
                        ),
                        None => " Složku jde změnit v Nastavení → Poznámky a šablony → Šablony → Složka šablon.".into(),
                    };
                    self.notice = Some(format!(
                        "Ve složce šablon „{folder}“ nejsou žádné šablony.{hint}"
                    ));
                    return Task::none();
                }
                names
                    .into_iter()
                    .map(|name| Entry {
                        label: name.clone(),
                        target: Target::Template(name),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    })
                    .collect()
            }
            OverlayKind::Palette => Command::ALL
                .iter()
                .map(|command| Entry {
                    target: Target::Command(*command),
                    label: match command {
                        Command::ToggleBookmark => bookmark_label(self.note_bookmarked(None)),
                        _ => command.label(),
                    }
                    .to_owned(),
                    detail: self
                        .keymap
                        .shortcut(command.action())
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                    positions: Vec::new(),
                    snippet: String::new(),
                })
                .chain(TableAction::ALL.iter().map(|action| {
                    Entry {
                        target: Target::Table(*action),
                        label: action.label().to_owned(),
                        detail: action
                            .shortcut_action()
                            .and_then(|id| self.keymap.shortcut(id))
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    }
                }))
                .chain(TaskCommand::ALL.iter().map(|command| {
                    Entry {
                        target: Target::Task(*command),
                        label: command.label().to_owned(),
                        detail: self
                            .keymap
                            .shortcut(command.shortcut_action())
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    }
                }))
                .chain(EDIT_COMMANDS.iter().map(|(action, label)| {
                    Entry {
                        target: Target::Edit(action),
                        label: (*label).to_owned(),
                        detail: self
                            .keymap
                            .shortcut(action)
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    }
                }))
                .chain(FORMAT_COMMANDS.iter().map(|action| {
                    Entry {
                        target: Target::Format(*action),
                        label: action.label(),
                        detail: action
                            .shortcut_action()
                            .and_then(|id| self.keymap.shortcut(id))
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        positions: Vec::new(),
                        snippet: String::new(),
                    }
                }))
                // Příkazy vypnutých modulů v paletě nejsou, ani úpravy textu, který není vidět.
                .filter(|entry| {
                    self.palette_entry_enabled(&entry.target)
                        && !Self::target_message(&entry.target)
                            .is_some_and(|message| self.blocked_by_hidden_text(&message))
                })
                .chain(
                    self.module_commands()
                        .into_iter()
                        .map(|(label, toggle)| Entry {
                            target: Target::Module(toggle),
                            label,
                            detail: String::new(),
                            positions: Vec::new(),
                            snippet: String::new(),
                        }),
                )
                .collect(),
        };
        self.menu = None;
        self.overlay = Some(Overlay::new(kind, candidates));
        operation::focus(input_id())
    }

    /// Zpráva příkazu palety, který jde poslat rovnou.
    fn target_message(target: &Target) -> Option<Message> {
        match target {
            Target::Command(command) => Some(command.message()),
            Target::Edit(action) => super::keys::message(action),
            Target::Format(action) => Some(Message::Format(*action)),
            Target::Table(action) => Some(Message::Table(*action)),
            Target::Task(command) => Some(Message::TaskCommand(*command)),
            _ => None,
        }
    }

    /// Je položka palety dostupná se zapnutými moduly?
    fn palette_entry_enabled(&self, target: &Target) -> bool {
        match target {
            Target::Command(command) => self.action_enabled(command.action()),
            Target::Table(action) => action
                .shortcut_action()
                .is_none_or(|a| self.action_enabled(a)),
            Target::Task(command) => self.action_enabled(command.shortcut_action()),
            // Skládání a zoom patří modulům; ostatní editační příkazy jsou v jádru.
            Target::Edit(action) => self.action_enabled(action),
            Target::Format(action) => match action {
                FormatAction::Wrap(_) => true,
                _ => self.module_on(super::modules::HIGHLIGHTR),
            },
            Target::Note(_)
            | Target::Module(_)
            | Target::Emoji(_)
            | Target::Template(_)
            | Target::Snapshot(_)
            | Target::MergeInto(_)
            | Target::MoveInto(_)
            | Target::CanvasCard(_)
            | Target::Split(_)
            | Target::OpenFolder(_)
            | Target::BrowseFolder(_)
            | Target::CreateFolder(_)
            | Target::PickFile(_)
            | Target::CreateNote(_) => true,
        }
    }

    pub(super) fn overlay_input(&mut self, query: String) {
        let Some(overlay) = &mut self.overlay else {
            return;
        };
        overlay.query = query;
        overlay.refresh();
        if overlay.kind == OverlayKind::Search {
            overlay.search_id += 1;
            overlay.waiting = !overlay.query.trim().is_empty();
            if let (true, Some(indexer)) = (overlay.waiting, &self.indexer) {
                indexer.search(overlay.search_id, &overlay.query, SEARCH_LIMIT);
            }
        }
    }

    /// Odpověď indexu na fulltext; platí jen ta na poslední dotaz.
    pub(super) fn search_found(&mut self, id: u64, hits: Result<Vec<SearchHit>, String>) {
        if self.home_search_found(id, &hits) {
            return;
        }
        let Some(overlay) = &mut self.overlay else {
            return;
        };
        if overlay.kind != OverlayKind::Search || overlay.search_id != id {
            return;
        }
        overlay.waiting = false;
        overlay.selected = 0;
        match hits {
            Ok(hits) => {
                overlay.results = hits
                    .into_iter()
                    .map(|hit| Entry {
                        label: note_label(&hit.path),
                        target: Target::Note(hit.path),
                        detail: String::new(),
                        positions: Vec::new(),
                        snippet: hit.snippet,
                    })
                    .collect();
            }
            Err(error) => {
                overlay.results.clear();
                self.notice = Some(error);
            }
        }
    }

    /// Vstoupí při výběru vaultu do složky `dir` a ukáže její obsah.
    pub(super) fn browse_folder(&mut self, dir: std::path::PathBuf) -> Task<Message> {
        let purpose = self
            .browsing
            .as_ref()
            .map_or(BrowseFor::OpenVault, |browse| browse.purpose);
        self.start_browsing(dir, purpose)
    }

    /// Otevře výběr vaultu procházením složek od `dir`.
    pub(super) fn start_browsing(
        &mut self,
        dir: std::path::PathBuf,
        purpose: BrowseFor,
    ) -> Task<Message> {
        self.browsing = Some(Browse { dir, purpose });
        self.overlay = None;
        let task = self.open_overlay(OverlayKind::VaultFolder);
        if let Some(overlay) = &mut self.overlay {
            overlay.new_folders = purpose != BrowseFor::ImportFile;
            overlay.refresh();
        }
        task
    }

    pub(super) fn overlay_move(&mut self, delta: isize) {
        if let Some(overlay) = &mut self.overlay {
            overlay.move_selection(delta);
        }
    }

    /// Provede výsledek `index` (nebo vybraný, když není zadán) a okno zavře.
    pub(super) fn overlay_accept(&mut self, index: Option<usize>) -> Task<Message> {
        let Some(overlay) = self.overlay.take() else {
            return Task::none();
        };
        self.editor.request_focus();
        let index = index.unwrap_or(overlay.selected);
        match overlay.results.get(index).map(|entry| &entry.target) {
            Some(Target::Note(path)) => {
                self.open_note(path);
                // Výsledek fulltextu skočí na shodu, F3 na další (UX-21).
                if overlay.kind == OverlayKind::Search {
                    self.find_fulltext_match(&overlay.query);
                }
                Task::none()
            }
            Some(Target::Command(command)) => self.update(command.message()),
            Some(Target::Edit(action)) => {
                super::keys::message(action).map_or_else(Task::none, |message| self.update(message))
            }
            Some(Target::Format(action)) => self.update(Message::Format(*action)),
            Some(Target::Table(action)) => self.update(Message::Table(*action)),
            Some(Target::Task(command)) => self.update(Message::TaskCommand(*command)),
            Some(Target::Module(toggle)) => self.update(Message::ToggleModule(toggle.clone())),
            Some(Target::Snapshot(file)) => {
                let file = file.clone();
                self.restore_snapshot(&file);
                Task::none()
            }
            Some(Target::MoveInto(folder)) => {
                let folder = folder.clone();
                if let Some(path) = self.moving.take() {
                    self.move_to(&path, &folder);
                }
                Task::none()
            }
            Some(Target::MergeInto(path)) => {
                let path = path.clone();
                self.merge_into(&path);
                Task::none()
            }
            Some(Target::OpenFolder(path)) => {
                let new = self
                    .browsing
                    .take()
                    .is_some_and(|browse| browse.purpose == BrowseFor::NewVault);
                self.update(if new {
                    Message::CreateVault(path.clone())
                } else {
                    Message::OpenVault(path.clone())
                })
            }
            Some(Target::BrowseFolder(path)) => self.browse_folder(path.clone()),
            Some(Target::PickFile(path)) => {
                self.browsing = None;
                self.update(Message::Import(super::importer::ImportMessage::Picked(
                    Some(path.clone()),
                )))
            }
            Some(Target::CreateFolder(name)) => {
                let Some(dir) = self.browsing.as_ref().map(|browse| browse.dir.join(name)) else {
                    return Task::none();
                };
                if let Err(error) = std::fs::create_dir(&dir) {
                    self.notice = Some(format!(
                        "Složku se nepodařilo založit: {}",
                        samar_core::io_message(&error)
                    ));
                    return Task::none();
                }
                self.browse_folder(dir)
            }
            Some(Target::CanvasCard(path)) => {
                let path = path.clone();
                self.update(Message::Doc(super::docs::DocMessage::AddFile(path)))
            }
            Some(Target::Split(at)) => {
                self.split_note(*at);
                Task::none()
            }
            Some(Target::CreateNote(name)) => {
                let name = name.clone();
                self.create_note_named(&name)
            }
            Some(Target::Template(name)) => {
                let name = name.clone();
                self.start_template(
                    &name,
                    super::templates::TemplateTarget::Insert,
                    crate::clock::now(),
                )
            }
            Some(Target::Emoji(emoji)) => {
                let emoji = emoji.clone();
                self.insert_text(&emoji);
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// Popisky výsledků otevřeného okna (pro testy).
    #[cfg(test)]
    pub(crate) fn overlay_labels(&self) -> Vec<String> {
        self.overlay
            .as_ref()
            .map(|o| o.results.iter().map(|e| e.label.clone()).collect())
            .unwrap_or_default()
    }

    /// Řádek výsledku: shodné znaky v barvě `accent`, vybraný řádek s ukazatelem.
    fn overlay_row<'a>(
        &self,
        index: usize,
        entry: &'a Entry,
        selected: bool,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let base = style::color(if selected { colors.accent } else { colors.fg });
        let hit = style::color(colors.accent);
        let piece = |content: String, color| text(content).font(font).size(size).color(color);

        let mut line = row![piece(if selected { "› " } else { "  " }.to_owned(), base)];
        let chars: Vec<char> = entry.label.chars().collect();
        // Přípona kresby, plátna nebo přílohy je tlumená; poznámka ji v popisku nemá.
        let extension = match &entry.target {
            Target::Note(path) if *path == entry.label => extension_start(path),
            _ => None,
        }
        .unwrap_or(chars.len());
        let mut start = 0;
        while start < chars.len() {
            let matched = entry.positions.contains(&start);
            let muted = start >= extension;
            let end = (start..chars.len())
                .find(|i| entry.positions.contains(i) != matched || (*i >= extension) != muted)
                .unwrap_or(chars.len());
            let run: String = chars[start..end].iter().collect();
            line = line.push(if matched {
                piece(run, hit).font(font)
            } else if muted {
                piece(run, style::color(colors.muted))
            } else {
                piece(run, base)
            });
            start = end;
        }
        line = line.push(Space::new().width(Length::Fill));
        if !entry.detail.is_empty() {
            line = line.push(piece(entry.detail.clone(), style::color(colors.muted)));
        }
        let mut content = column![line];
        if !entry.snippet.is_empty() {
            let mut preview = row![piece("    ".to_owned(), base)];
            for (run, matched) in clip_runs(snippet_runs(&entry.snippet), PREVIEW_CHARS) {
                let color = if matched {
                    hit
                } else {
                    style::color(colors.muted)
                };
                preview = preview.push(piece(run, color));
            }
            content = content.push(preview);
        }
        mouse_area(container(content).padding([2, 8]).width(Length::Fill))
            .on_press(Message::OverlayPick(index))
            .into()
    }

    /// Okno nad celou aplikací; klik mimo ně ho zavře.
    pub(crate) fn overlay_view<'a>(&'a self, overlay: &'a Overlay) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;

        let mut list = column![];
        if overlay.results.is_empty() {
            let message = match (overlay.kind, overlay.waiting) {
                (OverlayKind::Search, _) if overlay.query.trim().is_empty() => "",
                (_, true) => "Hledám…",
                _ => "Nic nenalezeno",
            };
            list = list.push(container(self.label(message, colors.muted)).padding([2, 8]));
            // Hledání bez výsledků: v tématu s ilustracemi (UFO) mimozemšťan s lupou, jen když
            // okno má pod oknem hledání dost místa (okraje 2 × 80 a pole s odkazem nahoře).
            if matches!(overlay.kind, OverlayKind::Search | OverlayKind::Switcher)
                && message == "Nic nenalezeno"
                && let Some(art) = crate::art::sized(
                    self.art(samar_theme::ArtSlot::EmptySearch),
                    1.0,
                    iced::Size::new(536.0, self.mobile.window.height - 160.0 - 140.0),
                    self.look.scale,
                )
            {
                list = list.push(container(art).center_x(Length::Fill));
            }
        }
        let start = overlay.window_start();
        for (index, entry) in overlay.results.iter().enumerate().skip(start).take(VISIBLE) {
            list = list.push(self.overlay_row(index, entry, index == overlay.selected));
        }
        let total = overlay.results.len();
        if total > VISIBLE {
            let end = (start + VISIBLE).min(total);
            if self.mobile.compact() {
                // Na dotykovém displeji kolečko ani šipky nejsou: listuje se po stránkách.
                let page = isize::try_from(VISIBLE).unwrap_or(isize::MAX);
                let turn = |label: &'static str, on: bool, rows: isize| -> Element<'a, Message> {
                    let color = if on { colors.accent } else { colors.muted };
                    let item = container(self.label(label, color)).padding([6, 12]);
                    if on {
                        mouse_area(item)
                            .on_press(Message::OverlayScroll(rows))
                            .into()
                    } else {
                        item.into()
                    }
                };
                list = list.push(
                    row![
                        container(
                            self.label(format!("{}–{end} z {total}", start + 1), colors.muted)
                        )
                        .padding([6, 8]),
                        turn("Předchozí", start > 0, -page),
                        turn("Další", end < total, page),
                    ]
                    .spacing(8),
                );
            } else {
                list = list.push(
                    container(self.label(
                        format!("{}–{end} z {total} · kolečkem nebo šipkami dál", start + 1),
                        colors.muted,
                    ))
                    .padding([2, 8]),
                );
            }
        }

        // Z fulltextu jde rovnou nahradit dotaz ve všech poznámkách.
        let replace: Element<'a, Message> = if overlay.kind == OverlayKind::Search {
            let shortcut = self
                .keymap
                .shortcut("vault-replace")
                .map(|s| format!(" ({s})"))
                .unwrap_or_default();
            self.link(
                format!("Nahradit ve vaultu…{shortcut}"),
                false,
                Message::OpenVaultReplace(Some(overlay.query.clone())),
            )
        } else {
            Space::new().into()
        };
        let border = style::color(colors.border);
        let background = style::color(colors.bg);
        let panel = container(
            column![
                text_input(&self.overlay_placeholder(overlay.kind), &overlay.query)
                    .style(style::input(&self.theme))
                    .id(input_id())
                    .font(self.ui_font.font)
                    .size(size)
                    .on_input(Message::OverlayInput)
                    .on_submit(Message::OverlayAccept),
                replace,
                list,
            ]
            .spacing(8),
        )
        .padding(12)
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

        let line = self.theme.font.size * 1.6;
        mouse_area(
            container(
                mouse_area(panel)
                    .on_press(Message::Noop)
                    .on_scroll(move |delta| Message::OverlayScroll(wheel_rows(delta, line))),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([80, 0])
            .align_x(iced::Alignment::Center),
        )
        .on_press(Message::OverlayClose)
        // Kolečko mimo paletu nemá rolovat editor pod ní.
        .on_scroll(|_| Message::Noop)
        .into()
    }
}

/// Kolik řádků palety posunout za jedno otočení kolečkem (kladné = dolů).
fn wheel_rows(delta: iced::mouse::ScrollDelta, line: f32) -> isize {
    let rows = match delta {
        iced::mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
        iced::mouse::ScrollDelta::Pixels { y, .. } => -y / line.max(1.0),
    };
    // Dotyková plocha posílá malé kroky; aspoň jeden řádek, ať kolečko vždy něco udělá.
    if rows.abs() < 1.0 && rows != 0.0 {
        return if rows > 0.0 { 1 } else { -1 };
    }
    rows.round() as isize
}

/// Shrnutí rozdílu verze proti aktuálnímu textu: počty řádků a první změněný řádek.
fn version_change(version: &str, current: &str) -> String {
    use samar_core::history::DiffLine;
    let diff = samar_core::history::diff(version, current);
    let removed = diff
        .iter()
        .filter(|line| matches!(line, DiffLine::Added(_)))
        .count();
    let restored = diff
        .iter()
        .filter(|line| matches!(line, DiffLine::Removed(_)))
        .count();
    if removed == 0 && restored == 0 {
        return "stejná jako aktuální text".to_owned();
    }
    let first = diff.iter().find_map(|line| match line {
        DiffLine::Removed(text) | DiffLine::Added(text) if !text.trim().is_empty() => {
            Some(text.trim())
        }
        _ => None,
    });
    let mut summary = format!(
        "obnovení vrátí {restored} a odebere {}",
        super::bars::plural(removed, "řádek", "řádky", "řádků")
    );
    if let Some(first) = first {
        let short: String = first.chars().take(50).collect();
        let more = if short.len() < first.len() { "…" } else { "" };
        summary.push_str(&format!(" · „{short}{more}“"));
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(paths: &[&str]) -> Vec<Entry> {
        paths
            .iter()
            .map(|path| Entry {
                label: note_label(path),
                target: Target::Note((*path).to_owned()),
                detail: String::new(),
                positions: Vec::new(),
                snippet: String::new(),
            })
            .collect()
    }

    fn targets(overlay: &Overlay) -> Vec<String> {
        overlay
            .results
            .iter()
            .map(|entry| match &entry.target {
                Target::Note(path) => path.clone(),
                Target::Command(command) => command.label().to_owned(),
                Target::Edit(action) => (*action).to_owned(),
                Target::Format(action) => action.label(),
                Target::Table(action) => action.label().to_owned(),
                Target::Task(command) => command.label().to_owned(),
                Target::Module(toggle) => toggle.id.to_owned(),
                Target::Emoji(emoji)
                | Target::Template(emoji)
                | Target::MergeInto(emoji)
                | Target::MoveInto(emoji)
                | Target::CanvasCard(emoji)
                | Target::CreateNote(emoji) => emoji.clone(),
                Target::Snapshot(file)
                | Target::OpenFolder(file)
                | Target::BrowseFolder(file)
                | Target::PickFile(file) => file.display().to_string(),
                Target::CreateFolder(name) => name.clone(),
                Target::Split(at) => format!("{at:?}"),
            })
            .collect()
    }

    #[test]
    fn a_version_says_how_it_differs_from_the_current_text() {
        assert_eq!(version_change("a\nb", "a\nb"), "stejná jako aktuální text");
        assert_eq!(
            version_change("a\nstarý\n", "a\nnový\npřidaný\n"),
            "obnovení vrátí 1 a odebere 2 řádky · „starý“"
        );
    }

    #[test]
    fn the_wheel_scrolls_the_list_and_keeps_the_selection_visible() {
        let paths: Vec<String> = (0..30).map(|i| format!("n{i:02}.md")).collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let mut overlay = Overlay::new(OverlayKind::Switcher, notes(&refs));
        assert_eq!(overlay.window_start(), 0);
        overlay.scroll(5);
        assert_eq!(overlay.window_start(), 5);
        assert_eq!(overlay.selected, 5, "výběr jde s viditelnou částí");
        overlay.scroll(100);
        assert_eq!(overlay.window_start(), 30 - VISIBLE);
        overlay.scroll(-100);
        assert_eq!(overlay.window_start(), 0);
        assert!(overlay.selected < VISIBLE);
        // Šipky pod spodní okraj posunou okno.
        overlay.selected = VISIBLE - 1;
        overlay.move_selection(1);
        assert_eq!(overlay.window_start(), 1);
    }

    #[test]
    fn the_switcher_offers_drawings_and_attachments_but_no_views() {
        let dir = crate::app::tests::vault_dir(&[
            ("Kresby/Mapa sítě.excalidraw.md", "x"),
            ("Plán.canvas", "{}"),
            ("foto.png", ""),
            ("skript.sh", ""),
            ("poznámka.md", "x"),
        ]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenDeletedView);
        let _ = app.update(Message::OpenTasksView);
        let _ = app.update(Message::OpenOverlay(OverlayKind::Switcher));
        let labels = app.overlay_labels();
        for label in [
            "Kresby/Mapa sítě.excalidraw.md",
            "Plán.canvas",
            "foto.png",
            "poznámka",
        ] {
            assert!(labels.iter().any(|l| l == label), "{label}: {labels:?}");
        }
        assert_eq!(labels.len(), 4, "pohledy ani skripty ne: {labels:?}");

        // Shoda je první a vybraná, založení poznámky poslední.
        let _ = app.update(Message::OverlayInput("mapa".into()));
        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(overlay.selected, 0);
        assert_eq!(targets(overlay), ["Kresby/Mapa sítě.excalidraw.md", "mapa"]);
        let _ = app.update(Message::OverlayAccept);
        let tabs = app.workspace.as_ref().unwrap().tabs();
        assert_eq!(tabs.active_path(), Some("Kresby/Mapa sítě.excalidraw.md"));
    }

    #[test]
    fn the_muted_extension_starts_after_the_name() {
        assert_eq!(extension_start("a/Mapa.excalidraw.md"), Some(6));
        assert_eq!(extension_start("Plán.canvas"), Some(4));
        assert_eq!(extension_start("a.b/bez"), None);
    }

    #[test]
    fn empty_query_lists_everything_in_candidate_order() {
        let overlay = Overlay::new(OverlayKind::Switcher, notes(&["b.md", "a.md"]));
        assert_eq!(targets(&overlay), ["b.md", "a.md"]);
    }

    #[test]
    fn query_filters_and_ranks() {
        let mut overlay = Overlay::new(
            OverlayKind::Switcher,
            notes(&["Projekty/Plán.md", "Denní/2026-10-24.md", "Úvod.md"]),
        );
        overlay.query = "uvod".into();
        overlay.refresh();
        // Bez přesné shody nabídne na konci i založení poznámky (UX-19).
        assert_eq!(targets(&overlay), ["Úvod.md", "uvod"]);
        assert_eq!(overlay.results[0].positions, [0, 1, 2, 3]);

        overlay.query = "plan".into();
        overlay.refresh();
        assert_eq!(targets(&overlay), ["Projekty/Plán.md", "plan"]);

        overlay.query = "úvod".into();
        overlay.refresh();
        assert_eq!(targets(&overlay), ["Úvod.md"], "přesná shoda nic nezakládá");
    }

    #[test]
    fn a_module_command_ranks_above_toggling_the_module() {
        let entry = |label: &str, target: Target| Entry {
            label: label.to_owned(),
            target,
            detail: String::new(),
            positions: Vec::new(),
            snippet: String::new(),
        };
        let toggle = |enable| {
            Target::Module(ModuleToggle {
                id: "media-import",
                enable,
            })
        };
        let mut overlay = Overlay::new(
            OverlayKind::Palette,
            vec![
                entry("Modul: vypnout Import médií", toggle(false)),
                entry(
                    "Import médií: film, seriál, hudba, hra…",
                    Target::Template("import".into()),
                ),
            ],
        );
        // Bez dotazu jsou přepínače na konci, v hledání jen se slovem „modul“.
        assert_eq!(targets(&overlay), ["import", "media-import"]);
        overlay.query = "Import médií".into();
        overlay.refresh();
        assert_eq!(targets(&overlay), ["import"]);
        overlay.query = "MODUL import".into();
        overlay.refresh();
        assert_eq!(targets(&overlay), ["media-import"]);

        overlay.query = "modul vypnout import".into();
        overlay.refresh();
        assert_eq!(targets(&overlay), ["media-import"]);
    }

    #[test]
    fn selection_wraps_and_resets_on_new_query() {
        let mut overlay = Overlay::new(OverlayKind::Switcher, notes(&["a.md", "b.md", "c.md"]));
        overlay.move_selection(-1);
        assert_eq!(overlay.selected, 2);
        overlay.move_selection(1);
        assert_eq!(overlay.selected, 0);
        overlay.move_selection(1);
        overlay.query = "b".into();
        overlay.refresh();
        assert_eq!(overlay.selected, 0);
    }

    #[test]
    fn snippet_is_split_into_plain_and_matched_runs() {
        assert_eq!(
            snippet_runs("…žluťoučký [kůň] úpěl\n[ódy]"),
            [
                ("…žluťoučký ".to_owned(), false),
                ("kůň".to_owned(), true),
                (" úpěl ".to_owned(), false),
                ("ódy".to_owned(), true),
            ]
        );
        assert!(snippet_runs("").is_empty());
        assert_eq!(snippet_runs("bez shody"), [("bez shody".to_owned(), false)]);
    }

    #[test]
    fn clipping_keeps_runs_and_marks_the_cut() {
        let runs = vec![("abc ".to_owned(), false), ("def".to_owned(), true)];
        assert_eq!(clip_runs(runs.clone(), 10), runs);
        assert_eq!(
            clip_runs(runs, 5),
            [("abc ".to_owned(), false), ("d…".to_owned(), true)]
        );
    }

    #[test]
    fn fulltext_overlay_waits_for_the_index_instead_of_filtering() {
        let mut overlay = Overlay::new(OverlayKind::Search, Vec::new());
        overlay.query = "abc".into();
        overlay.refresh();
        assert!(overlay.results.is_empty());
    }

    #[test]
    fn every_command_has_a_label_and_a_message() {
        for command in Command::ALL {
            assert!(!command.label().is_empty());
            let _ = command.message();
        }
    }

    /// Každý příkaz palety, který nepotřebuje nic doplnit, jde přiřadit na zkratku a ta udělá
    /// totéž co příkaz.
    #[test]
    fn every_palette_command_can_have_a_shortcut() {
        let commands = Command::ALL.map(|c| (Some(c.action()), Target::Command(c)));
        let edits = EDIT_COMMANDS.map(|(action, _)| (Some(action), Target::Edit(action)));
        let formats = FORMAT_COMMANDS.map(|f| (f.shortcut_action(), Target::Format(f)));
        let tables = TableAction::ALL.map(|t| (t.shortcut_action(), Target::Table(t)));
        let tasks = TaskCommand::ALL.map(|t| (Some(t.shortcut_action()), Target::Task(t)));
        let all = commands
            .into_iter()
            .chain(edits)
            .chain(formats)
            .chain(tables)
            .chain(tasks);
        let mut seen = std::collections::HashSet::new();
        for (action, target) in all {
            let action = action.unwrap_or_else(|| panic!("{target:?} nemá akci"));
            assert!(seen.insert(action), "akce {action} patří dvěma příkazům");
            assert!(
                crate::app::keys::DEFAULTS
                    .iter()
                    .any(|(id, _)| *id == action),
                "{action} není v [keys]"
            );
            let own = Samar::target_message(&target).expect("zpráva příkazu");
            let by_key = crate::app::keys::message(action).expect("zpráva zkratky");
            assert_eq!(format!("{own:?}"), format!("{by_key:?}"), "{action}");
        }
    }

    #[test]
    fn folder_browser_lists_visible_folders_and_the_way_up() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["beta", "Alfa", ".skryta"] {
            std::fs::create_dir(dir.path().join(name)).unwrap();
        }
        std::fs::write(dir.path().join("soubor.md"), "x").unwrap();
        std::fs::write(dir.path().join("data.CSV"), "a,b").unwrap();
        let entries = folder_entries(dir.path(), BrowseFor::OpenVault);
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "✓ Otevřít tuto složku jako vault",
                "↑ O úroveň výš",
                "Alfa/",
                "beta/"
            ]
        );
        assert!(matches!(&entries[0].target, Target::OpenFolder(path) if path == dir.path()));
        assert!(matches!(&entries[2].target, Target::BrowseFolder(path) if path.ends_with("Alfa")));
        assert_eq!(
            folder_entries(dir.path(), BrowseFor::NewVault)[0].label,
            "✓ Založit vault v této složce"
        );
        // Výběr souboru: bez potvrzení složky, jen soubory se známou příponou.
        let files = folder_entries(dir.path(), BrowseFor::ImportFile);
        let labels: Vec<&str> = files.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["↑ O úroveň výš", "Alfa/", "beta/", "data.CSV"]);
        assert!(matches!(&files[3].target, Target::PickFile(_)));
    }
}
