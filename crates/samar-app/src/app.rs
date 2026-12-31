//! Stav aplikace a jeho aktualizace: tři panely (soubory | editor | postranní panel)
//! s měnitelnou šířkou, téma z `theme.toml` s živým přenačtením a otevřený vault
//! s automatickým ukládáním. Vykreslení je ve `view.rs`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::widget::{column, container, pane_grid, stack};
use iced::{Element, Length, Settings, Size, Subscription, Task, Theme, stream, window};
use samar_core::{Autosave, EditorMode, Keymap, RecentVaults, Shortcut, VaultEvent};
use samar_index::{IndexEvent, Indexer, Progress};
use samar_theme::ThemeError;

use crate::editor_view::{Action, EditorState, ImageLoader};
use crate::fonts::{self, Resolved, SystemFonts};
use crate::workspace::{Resolution, Saved, SplitDirection, Workspace};
use crate::{icon, style};

use keyring::PlainAnswer;

mod attachments;
mod bars;
mod board;
mod bulk;
mod caldav;
mod closing;
mod completion;
mod conflict;
mod daily;
mod deleted;
mod diagram;
mod docs;
mod docs_view;
mod editor_menu;
mod export;
mod extensions;
#[cfg(test)]
mod field_audit;
mod find;
pub(crate) mod focus_ring;
mod format;
mod gpu;
mod graph;
mod held;
mod hidden_text;
mod home;
mod home_view;
mod importer;
mod integrations;
mod integrations_view;
mod keyring;
mod keyring_cleanup;
pub(crate) mod keys;
mod leave;
mod links;
mod list_form;
mod list_view;
pub(crate) mod look;
mod maintenance;
mod meta;
mod meta_edit;
mod mobile;
mod modules;
pub(crate) mod notice;
pub(crate) mod palette;
mod panel;
mod pickers;
mod prefs;
mod preview;
mod repeat;
mod rescue;
mod restore;
mod scripts;
mod search_panel;
mod settings;
mod settings_view;
mod shifted;
pub(crate) mod sidebar;
mod spell;
mod sync;
mod sync_connections;
mod table;
mod task_dialog;
mod tasks;
mod templates;
mod time;
#[cfg(test)]
mod tip_audit;
mod toolbar;
mod touch_bar;
pub(crate) mod tree;
#[cfg(test)]
mod ui_flows;
mod unit_field;
mod vault_replace;
pub(crate) mod vaults;
mod views;
mod welcome;
mod zoom;

pub(crate) use bars::plural;

const TITLE: &str = "Samar";
/// Proměnná prostředí s cestou k vlastnímu `theme.toml` (jinak `~/.config/samar/theme.toml`).
const THEME_ENV: &str = "SAMAR_THEME";

const LEFT_RATIO: f32 = 0.2;
/// Poměr dělení zbytku (editor | pravý panel) po odečtení levého panelu.
const EDITOR_RATIO: f32 = 0.75;
const MIN_PANEL_WIDTH: f32 = 120.0;
const SPLIT_GRAB_LEEWAY: f32 = 6.0;

/// Po jaké době bez úprav se poznámka uloží sama.
const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);
/// Jak často se kontroluje, zda je čas uložit (jen když je co ukládat).
const AUTOSAVE_POLL: Duration = Duration::from_millis(250);
/// Takt odpočtu Pomodora a měření času.
const CLOCK_TICK: Duration = Duration::from_secs(1);

/// Nastavení okna specifické pro platformu: identifikátor aplikace (Wayland, X11).
#[cfg(not(target_os = "android"))]
fn platform_specific() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        application_id: "samar".into(),
        ..Default::default()
    }
}

#[cfg(target_os = "android")]
fn platform_specific() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific
}

pub fn run() -> iced::Result {
    rescue::install_panic_hook();
    let start = prefs::Startup::load();
    // Vestavěné fonty registruje `SystemFonts::load` bez kopie na haldu (#272).
    iced::application(Samar::new, Samar::update, Samar::view)
        .title(Samar::title)
        .theme(Samar::theme)
        .subscription(Samar::subscription)
        .default_font(fonts::default_font())
        .settings(Settings {
            antialiasing: start.antialiasing,
            ..Settings::default()
        })
        .window(window::Settings {
            // Okno se zavírá až po uložení rozpracované poznámky (viz `Message::CloseRequested`).
            exit_on_close_request: false,
            size: start.size,
            position: start.window_position(),
            min_size: Some(prefs::MIN_WINDOW),
            icon: icon::window_icon(),
            platform_specific: platform_specific(),
            ..window::Settings::default()
        })
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Area {
    LeftPanel,
    Editor,
    RightPanel,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Resized(pane_grid::ResizeEvent),
    Editor(Action),
    /// Zoom textu editoru: `1` zvětší, `-1` zmenší, `0` vrátí výchozí velikost.
    Zoom(i8),
    /// Výsledek kontroly pravopisu na pozadí.
    Spelled(spell::SpellResult),
    /// Nahradí neznámé slovo (řádek, bajty) návrhem.
    SpellFix(usize, std::ops::Range<usize>, String),
    /// Přidá slovo do osobního slovníku vaultu.
    LearnWord(String),
    /// Soubor tématu se změnil; chyba je text, aby zprávu šlo klonovat.
    ThemeReloaded(Result<samar_theme::Theme, String>),
    /// Vzhled v pohybu: snímky animací, vzhled systému, řada ikon levého panelu (ADR 0057).
    Look(look::LookMessage),
    /// Fulltext v levém panelu (UX-21).
    SideSearch(search_panel::SearchMessage),
    /// Otevře dialog pro výběr složky vaultu.
    PickVault,
    VaultPicked(Option<PathBuf>),
    OpenVault(PathBuf),
    /// Založí vault v dané složce (prázdná dostane uvítací poznámku) a otevře ho.
    CreateVault(PathBuf),
    /// Dialog pro výběr složky nového vaultu.
    PickNewVault,
    NewVaultPicked(Option<PathBuf>),
    /// Kořen sdíleného úložiště pro výběr složky nebo souboru procházením (Android); `None` =
    /// bez přístupu k úložišti.
    BrowseStorage(Option<PathBuf>, palette::BrowseFor),
    /// Rozbalí ukázkový vault do datové složky a otevře ho.
    OpenSampleVault,
    /// Okno ztratilo fokus nebo aplikace odešla do pozadí (Android): rozpracované úpravy
    /// se uloží hned, nečeká se na odpočet autosave (#124).
    FocusLost,
    /// Okno dostalo fokus: soubory rozšíření mohl mezitím změnit jiný program.
    FocusGained,
    VaultEvents(Vec<VaultEvent>),
    /// Zpráva z indexu běžícího na pozadí.
    Index(IndexEvent),
    Resolve(Resolution),
    CycleSort,
    /// Pravé tlačítko na položce stromu (`""` = kořen vaultu); otevře kontextové menu.
    ContextMenu(String),
    /// Poloha pravého kliku ve stromu; přichází před `ContextMenu`.
    MenuPointer(iced::Point),
    CloseMenu,
    /// Volba z kontextového menu nad položkou `path`.
    MenuPick(MenuItem, String),
    /// Nová poznámka (`true`) nebo složka do složky podle `[new-notes]`.
    NewEntry(bool),
    PromptInput(String),
    PromptSubmit,
    PromptCancel,
    /// „Zkusit znovu“ v dotazu na zamčenou klíčenku.
    PromptRetry,
    /// Zkopíruje cestu do schránky.
    CopyPath(String),
    SetIcon(String, Option<String>),
    SetColor(String, Option<String>),
    /// Stisk levého tlačítka na řádku stromu: začátek tažení nebo kliknutí.
    DragStart(String),
    /// Ukazatel vstoupil na řádek stromu (`""` = kořen vaultu).
    HoverEnter(String),
    HoverLeave(String),
    /// Dvojklik na poznámku ve stromu: otevře ji a klávesnici dá editoru.
    TreeEdit(String),
    /// Levé tlačítko bylo uvolněno kdekoli v okně.
    PointerReleased,
    /// Prst se dotkl obrazovky (kdekoli v okně) v bodě a čase.
    TouchStarted(iced::Point, Instant),
    /// Prst se zvedl: švihnutí přes šuplík ho zavře, dlouhý stisk na řádku stromu otevře
    /// kontextové menu, jinak jako uvolnění tlačítka (#116, #123, #125).
    TouchEnded(iced::Point, Instant),
    /// Uplynul krok kontroly automatického ukládání.
    Tick(Instant),
    CloseRequested,
    /// Zavře chybovou hlášku ve stavovém řádku (UX-23).
    DismissNotice,
    /// Přesune klávesnici do stromu souborů (UX-04).
    FocusTree,
    /// „Zpět“ v hlášce o smazání: vrátí položku z koše.
    UndoTrash(String),
    /// Vrátí naposled odebranou položku seznamu v Nastavení.
    UndoListItem,
    /// SIGTERM, SIGINT nebo SIGHUP: uložit a skončit (#222).
    Terminate,
    /// Zahodit záchrannou kopii poznámky (text zůstane v historii verzí).
    RescueDiscard(String),
    /// Otevře poznámku v novém tabu (prostřední tlačítko, menu stromu).
    OpenInNewTab(String),
    ActivateTab(usize),
    CloseTab(usize),
    /// Přepne o tab dál (+1) nebo zpět (-1).
    CycleTab(isize),
    /// Zavře aktivní tab.
    CloseActiveTab,
    /// Historie aktivního tabu: zpět a vpřed.
    HistoryBack,
    HistoryForward,
    /// Otevře (nebo zavře) Quick switcher či paletu příkazů.
    /// Ctrl+E: přepne Zdroj a Live Preview.
    ToggleEditorMode,
    ToggleReadingMode,
    /// Otevře lištu hledání; `replace` ukáže i nahrazování.
    OpenFind {
        replace: bool,
    },
    FindInput(String),
    ReplacementInput(String),
    ToggleFind(find::Toggle),
    FindNext,
    FindPrevious,
    ReplaceOne,
    ReplaceAll,
    CloseFind,
    /// Stisk klávesy, který může být zkratkou. `handled`: klávesu už zpracoval widget.
    KeyPressed {
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
        handled: bool,
    },
    /// Otevře poznámku z přehledu (nedávné, záložky) v aktivním tabu.
    OpenNote(String),
    /// Otevře plochu Domů.
    OpenHome,
    /// Zpráva plochy Domů (režim úprav, widgety).
    Home(home::HomeMessage),
    /// Rozdělí editor na dva panely.
    Split(SplitDirection),
    /// Přepne na druhý panel.
    FocusOtherGroup,
    /// Zavře aktivní panel.
    CloseGroup,
    /// Akce editoru v neaktivním panelu: klik a psaní ho nejdřív aktivují.
    OtherEditor(Action),
    /// Klik na tab, resp. křížek tabu v neaktivním panelu.
    OtherTab(usize),
    OtherCloseTab(usize),
    /// Totéž pro právě otevřenou poznámku (příkaz z palety).
    ToggleCurrentBookmark,
    OpenOverlay(palette::OverlayKind),
    OverlayInput(String),
    /// Posune výběr ve výsledcích o `delta`.
    OverlayMove(isize),
    /// Kolečko nad paletou: posun seznamu o řádky.
    OverlayScroll(isize),
    /// Text z klávesnice, který nevzal žádný prvek okna.
    Typed(String),
    /// Prvek dotazu, který dostal fokus klávesnicí; `None` = textové pole.
    PromptFocused(Option<iced::widget::Id>),
    /// Klik dal prvku dotazu fokus (`true`), nebo mu ho vzal.
    PromptPressed(iced::widget::Id, bool),
    /// Potvrdí vybraný výsledek (Enter).
    OverlayAccept,
    /// Klik na výsledek s daným pořadím.
    OverlayPick(usize),
    OverlayClose,
    /// Klik do prázdného místa okna, které se nemá zavřít.
    Noop,
    /// Tlačítko dotykové lišty (#203).
    Bar(touch_bar::BarAction),
    /// Skryje nebo ukáže levý či pravý panel širokého rozložení.
    ToggleSidePanel(Area),
    /// Položka kontextového menu editoru.
    EditorMenu(editor_menu::MenuAction),
    CloseEditorMenu,
    /// Zaměří pole až v dalším kroku, kdy už je v okně (po zavření palety by se fokus ztratil).
    Focus(iced::widget::Id),
    /// Nabídka doplňování `[[`: posun výběru, potvrzení (Enter, Tab), zavření a klik na návrh.
    CompletionMove(isize),
    CompletionAccept,
    CompletionClose,
    CompletionPick(usize),
    /// Zvýraznění nebo barva textu výběru.
    Format(format::FormatAction),
    /// Příkaz tabulky (paleta, zkratka).
    Table(table::TableAction),
    /// Příkaz úkolu na řádku kurzoru (paleta, zkratka).
    TaskCommand(tasks::TaskCommand),
    /// Zpráva dialogu úkolu.
    TaskDialog(task_dialog::DialogMessage),
    /// Otevře tab s pohledy na úkoly.
    OpenTasksView,
    OpenGraphView,
    Graph(graph::GraphMessage),
    Doc(docs::DocMessage),
    OpenAgentView,
    /// Synchronizovat vault přes WebDAV teď.
    SyncNow,
    /// Synchronizovat úkoly s kalendářem (CalDAV) teď.
    CalDavNow,
    /// Kliknutí na stav synchronizace souborů ve stavovém řádku: dotaz, který čeká na potvrzení,
    /// jinak Nastavení → Vaulty.
    SyncAsk,
    /// Totéž u stavu synchronizace úkolů.
    CalDavAsk,
    /// „Vrátit poslední hromadnou operaci“.
    UndoBulk,
    /// Zahodit index a sestavit ho znovu (paleta).
    RebuildIndex,
    /// Okno změnilo velikost (kompaktní rozložení pro telefony).
    WindowSized(Size),
    WindowMoved(iced::Point),
    /// Vysune šuplík (kompaktní rozložení), `None` ho zavře.
    Drawer(Option<mobile::Side>),
    OpenMediaView,
    /// Tab „Koš“ (smazané položky a historie verzí).
    OpenDeletedView,
    Deleted(deleted::DeletedMessage),
    AgentRewrite,
    JiraRefresh,
    Integration(integrations::IntegrationMessage),
    NewDocument(samar_core::DocumentKind),
    /// Zpráva pohledů na úkoly.
    View(views::ViewMessage),
    /// Zpráva nástěnky Kanban nad poznámkou.
    Board(board::BoardMessage),
    /// Pomodoro a měření času.
    Time(time::TimeMessage),
    /// Zapnutí nebo vypnutí modulu z palety.
    ToggleModule(modules::ModuleToggle),
    /// Otevře okno Nastavení (Ctrl+,).
    OpenSettings,
    /// Otevře Nastavení na sekci (nápověda zkratek, O aplikaci).
    SettingsSection(&'static str),
    /// Otevře uživatelskou příručku v prohlížeči.
    OpenHelp,
    /// Vložit odkaz: přečte schránku (adresa obalí výběr) a pak `Action::InsertLink`.
    InsertLink,
    /// Obrázek ze schránky (typ MIME a data), nebo důvod, proč se nevložil.
    PastedImage(Result<(String, Vec<u8>), String>),
    /// Otevře přílohu z panelu (dokument v Samaru, jiný soubor v systému).
    OpenAttachment(String),
    /// Soubor přetažený zvenku a puštěný mimo editor.
    FileDropped(PathBuf),
    /// Zpráva okna Nastavení.
    Settings(settings::SettingsMessage),
    /// Soubor nastavení se změnil na disku (ruční úprava).
    ConfigChanged,
    /// Otevře pohled „Čas“ v tabu Úkoly.
    OpenTimeView,
    /// Položka lišty poznámky (index v `[[toolbar.item]]`).
    ToolbarItem(usize),
    /// Přesun kurzoru na řádek (osnova).
    GotoLine(usize),
    /// Přepnutí obsahu pravého panelu (odkazy, osnova, vlastnosti, tagy).
    PanelTab(bars::PanelTab),
    /// Editor vlastností a panel tagů.
    Meta(meta::MetaMessage),
    /// Dialog otázek šablony.
    Template(templates::TemplateMessage),
    /// Denní, týdenní a měsíční poznámky a kalendář.
    Daily(daily::DailyMessage),
    /// Ctrl+S: uložit hned (s Linterem, je-li `[linter] on-save`).
    SaveNow,
    /// Upravit otevřenou poznámku Linterem.
    LintNote,
    /// Exportovat diagram mermaid pod kurzorem do souboru.
    ExportDiagram(diagram::DiagramFormat),
    /// Diagram se uložil (cesta), uložení se zrušilo (`None`), nebo selhalo.
    DiagramExported(Result<Option<PathBuf>, String>),
    /// Export aktivní poznámky do PDF/HTML, do schránky nebo k tisku (modul `export`).
    ExportNote(export::NoteExport),
    NoteExported(Result<export::Exported, String>),
    /// Extrahovat výběr do nové poznámky (dotaz na název).
    ExtractSelection,
    /// Dialog rychlé a hromadné úpravy vlastností.
    OpenMetaEdit,
    MetaEdit(meta_edit::MetaEditMessage),
    /// Dialog importu JSON/CSV.
    OpenImporter,
    Import(importer::ImportMessage),
    /// Dialog pole bloku `samar-js`.
    Script(scripts::ScriptMessage),
    /// Dialog „Hledat a nahradit ve vaultu“; text předvyplní hledaný dotaz.
    OpenVaultReplace(Option<String>),
    VaultReplace(vault_replace::VaultReplaceMessage),
}

/// Položky kontextového menu stromu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuItem {
    OpenInNewTab,
    ToggleBookmark,
    NewNote,
    NewFolder,
    Rename,
    Trash,
    Style,
    /// Otevře poznámku složky, nebo ji založí.
    FolderNote,
    Duplicate,
    MoveTo,
    CopyPath,
    ShowInFileManager,
}

impl MenuItem {
    /// Stálý popisek; záložku a mazání popisuje podle stavu nabídka ([`Samar::tree_menu_view`]).
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::OpenInNewTab => "Otevřít v novém tabu",
            Self::ToggleBookmark => "Přidat záložku",
            Self::NewNote => "Nová poznámka",
            Self::NewFolder => "Nová složka",
            Self::Rename => "Přejmenovat",
            Self::Trash => "Přesunout do koše",
            Self::Style => "Ikona a barva…",
            Self::FolderNote => "Poznámka složky",
            Self::Duplicate => "Duplikovat",
            Self::MoveTo => "Přesunout do…",
            Self::CopyPath => "Kopírovat cestu",
            Self::ShowInFileManager => "Ukázat ve správci souborů",
        }
    }
}

/// Dotaz pod stromem: zadání názvu, potvrzení smazání nebo výběr ikony a barvy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Prompt {
    NewNote {
        parent: String,
    },
    NewFolder {
        parent: String,
    },
    Rename {
        path: String,
    },
    ConfirmTrash {
        path: String,
        /// Soubory ve složce, které strom neukazuje (smažou se s ní).
        unlisted: usize,
    },
    /// Název nové poznámky z výběru (Note composer).
    Extract {
        folder: String,
    },
    Style {
        path: String,
    },
    /// Poznámku nejde uložit a okno se zavírá; text je v záchranné kopii.
    ConfirmClose,
    /// Po minulém ukončení zůstal neuložený text poznámky `path` (`more` dalších).
    Rescue {
        path: String,
        more: usize,
    },
    /// Plán první synchronizace, nebo mazání, které čeká na potvrzení (#220).
    ConfirmSync {
        first: bool,
        lines: Vec<String>,
        deletes: Vec<String>,
    },
    /// Plán první synchronizace úkolů s kalendářem, nebo mazání úkolů, které čeká na potvrzení.
    ConfirmTasks {
        first: bool,
        lines: Vec<String>,
        deletes: Vec<String>,
        /// Kde by čekající mazání něco změnilo; podle toho se jmenuje dotaz i tlačítko.
        side: caldav::Side,
    },
    /// Náhled hromadné operace s potvrzením (ADR 0048).
    ConfirmBulk {
        title: String,
        lines: Vec<String>,
        action: bulk::BulkAction,
        plan: samar_index::BulkPlan,
    },
    /// Vypnutí modulu `id`, na kterém závisí jiné zapnuté moduly: vypnou se s ním (ADR 0009).
    ConfirmModuleOff {
        id: &'static str,
        name: String,
        dependents: Vec<String>,
        /// Čí nastavení se mění.
        scope: settings::Scope,
    },
    /// Odebrání vaultu ze seznamu známých (Nastavení → Vaulty).
    ConfirmForgetVault {
        path: PathBuf,
    },
    /// Odpojení vaultu od WebDAV (Nastavení → Vaulty).
    ConfirmDisconnect {
        path: PathBuf,
    },
    /// Odpojení kalendáře pro úkoly od vaultu (Nastavení → Vaulty).
    ConfirmDisconnectCalendar {
        path: PathBuf,
    },
    /// Klíčenka není dostupná: smí se heslo připojení vaultu uložit čitelně do `sync.toml`?
    PlainPassword {
        path: PathBuf,
        /// Klíčenka je jen zamčená: hlavní akce je zkusit to znovu.
        locked: bool,
    },
    /// Klíčenka nepřevzala tajnou volbu Nastavení: smí se uložit čitelně do globálního
    /// `config.toml`?
    PlainOption {
        key: &'static str,
        /// Klíčenka je jen zamčená: hlavní akce je zkusit to znovu.
        locked: bool,
    },
    /// Smazání uložené tajné volby Nastavení z klíčenky i ze souboru.
    ConfirmDeleteOption {
        key: &'static str,
    },
    /// Odebrání celého seznamu z nastavení (`settings::BLOCKS`).
    ConfirmResetList {
        key: &'static str,
    },
    /// Schválení souboru rozšíření: jeho otisk se zapíše k oprávněním ve společném nastavení.
    ApproveExtension(list_form::ApproveRequest),
    /// Nevratné smazání z koše nebo z historie verzí.
    ConfirmPurge(deleted::Purge),
    /// Rozepsané údaje v Nastavení, které by akce `next` zahodila.
    UnsavedSettings {
        what: settings::Unsaved,
        next: settings::After,
    },
    /// Hledat a nahradit ve vaultu (dotaz, náhrada, volby).
    VaultReplace(vault_replace::VaultReplace),
}

/// Co udělá Enter v dotazu s tlačítky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromptEnter {
    Confirm,
    Cancel,
    /// Zkusí znovu klíčenku.
    Retry,
}

impl Prompt {
    /// Co udělá Enter v dotazu s tlačítky. Nevratnou akci (mazání bez koše i při synchronizaci,
    /// odpojení se smazáním uložených hesel, smazání tajné volby, čitelné heslo, zavření bez uložení)
    /// ani schválení rozšíření Enter nikdy nepotvrdí. `direct` = maže se bez koše. `None` = dialog s vlastním ovládáním.
    fn enter(&self, direct: bool) -> Option<PromptEnter> {
        let confirm_if = |safe: bool| {
            Some(if safe {
                PromptEnter::Confirm
            } else {
                PromptEnter::Cancel
            })
        };
        match self {
            // Hromadné operace jde vrátit, i smazaný zdroj sloučení.
            Self::ConfirmBulk { .. }
            | Self::ConfirmModuleOff { .. }
            | Self::ConfirmForgetVault { .. }
            | Self::UnsavedSettings { .. }
            | Self::Rescue { .. } => confirm_if(true),
            Self::ConfirmTrash { .. } => confirm_if(!direct),
            Self::ConfirmSync { first, deletes, .. }
            | Self::ConfirmTasks { first, deletes, .. } => confirm_if(*first && deletes.is_empty()),
            Self::PlainPassword { locked: true, .. } | Self::PlainOption { locked: true, .. } => {
                Some(PromptEnter::Retry)
            }
            Self::PlainPassword { .. }
            | Self::PlainOption { .. }
            | Self::ConfirmDisconnect { .. }
            | Self::ConfirmDisconnectCalendar { .. }
            | Self::ConfirmDeleteOption { .. }
            | Self::ConfirmResetList { .. }
            | Self::ApproveExtension(_)
            | Self::ConfirmPurge(_)
            | Self::ConfirmClose => confirm_if(false),
            Self::NewNote { .. }
            | Self::NewFolder { .. }
            | Self::Rename { .. }
            | Self::Extract { .. }
            | Self::Style { .. }
            | Self::VaultReplace(_) => None,
        }
    }
}

/// Co ukazuje stavový řádek o indexu vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IndexStatus {
    /// Bez vaultu, nebo ještě nezačal.
    Idle,
    /// Indexuje se; průběh je znám, až když se zjistí, kolik souborů se změnilo.
    Running(Option<Progress>),
    /// Hotovo, v indexu je tolik poznámek.
    Ready(usize),
    Failed(String),
}

/// Volby formátování z `[formatting]` v `config.toml` vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Formatting {
    /// Tagy mají vlastní barvu z názvu.
    pub colored_tags: bool,
    /// Název barvy z `[highlight]` pro `==zvýraznění==`.
    pub highlight: String,
    /// Po `:` se nabízejí emoji.
    pub emoji: bool,
}

impl Default for Formatting {
    fn default() -> Self {
        Self {
            colored_tags: true,
            highlight: "yellow".to_owned(),
            emoji: true,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Samar {
    panes: pane_grid::State<Area>,
    pub(crate) theme: samar_theme::Theme,
    pub(super) theme_path: Option<PathBuf>,
    /// Cesta z `SAMAR_THEME`: má přednost před tématem vaultu.
    theme_override: bool,
    /// Poslední chyba při čtení `theme.toml` (věta a pod ní podrobnosti); platí dál předchozí
    /// funkční téma.
    pub(crate) theme_error: Option<String>,
    system_fonts: SystemFonts,
    pub(crate) ui_font: Resolved,
    pub(crate) editor_font: Resolved,
    pub(crate) editor: EditorState,
    /// Násobek velikosti písma editoru z tématu (modul Zoom textu).
    zoom: f32,
    /// Soubor se stavem okna (zoom); `None` v testech, aby nesahaly na skutečný stav.
    ui_state_path: Option<PathBuf>,
    /// Čísla řádků vedle editoru (`editor.line-numbers`).
    pub(crate) line_numbers: bool,
    /// Poznámka a revize textu, které se naposledy kontrolovaly na pravopis.
    spell_checked: Option<(String, u64)>,
    /// Poslední chyba kontroly pravopisu (ohlásí se jednou).
    spell_error: Option<String>,
    /// Pořadí poslední spuštěné kontroly; dávky návrhů ze starších se zahodí.
    spell_run: u64,
    /// Výchozí režim editoru z `config.toml` vaultu (pro prázdné panely).
    editor_mode: EditorMode,
    /// Hledání obrázků ve vaultu; ukazuje je každý editor.
    images: Option<ImageLoader>,
    pub(crate) workspace: Option<Workspace>,
    pub(crate) recent: RecentVaults,
    recent_path: Option<PathBuf>,
    /// Vaulty nainstalovaného Obsidianu pro uvítací obrazovku.
    pub(crate) obsidian_vaults: Vec<PathBuf>,
    autosave: Autosave,
    /// Index vaultu na pozadí; zahozením se zastaví.
    indexer: Option<Indexer>,
    /// Volby, se kterými běží indexer (vynechané složky); změna nastavení je pošle znovu.
    index_options: samar_index::IndexOptions,
    /// Dotazy do indexu čekající na odpověď.
    lookups: links::Lookups,
    /// Úkoly vaultu z indexu (pro závislosti a pohledy).
    tasks: tasks::Tasks,
    /// Stav pohledů na úkoly (seznam, kanban, kalendář, agenda).
    views: views::Views,
    graph: graph::GraphState,
    docs: docs::DocsState,
    integ: integrations::Integrations,
    deleted: deleted::DeletedState,
    pub(crate) mobile: mobile::Mobile,
    sync: sync::SyncState,
    caldav: caldav::CalDavState,
    /// Práce s klíčenkou, která běží na pozadí.
    keyring: keyring::Keyring,
    /// Stav nástěnek Kanban (zobrazení jako Markdown, tažená karta).
    board: board::BoardState,
    /// Pomodoro a souhrn měření času.
    time: time::TimeState,
    /// Vestavěné moduly a které jsou zapnuté (ADR 0009).
    modules: samar_core::Registry,
    /// Otevřené okno Nastavení.
    pub(crate) settings: Option<settings::SettingsWindow>,
    /// Naposledy otevřená stránka Nastavení a rozbalené moduly.
    settings_memory: settings::SettingsMemory,
    /// Rozepsaný text seznamových voleb v okně Nastavení (`settings::BLOCKS`).
    pub(crate) settings_blocks: BTreeMap<&'static str, iced::widget::text_editor::Content>,
    /// Naposled odebraná položka seznamu v Nastavení.
    removed_item: Option<list_form::RemovedItem>,
    /// Globální `config.toml` (`None` v testech, aby nečetly nastavení uživatele).
    global_config: Option<PathBuf>,
    pub(crate) index_status: IndexStatus,
    /// Chyba mimo otevřenou poznámku (např. vault nejde otevřít); zůstane do zavření.
    pub(crate) notice: Option<String>,
    /// Chyba vstupu otevřeného dialogu: jen v něm, zmizí psaním i s dialogem.
    pub(crate) prompt_error: Option<String>,
    /// Informační hláška (průběh, výsledek akce); sama zmizí (UX-23).
    pub(crate) info: Option<notice::Info>,
    /// Otevřené kontextové menu (cesta položky, `""` = kořen).
    pub(crate) menu: Option<String>,
    /// Nejširší řádek editoru v pixelech (`[editor] line-width`); `None` = celá šířka.
    pub(crate) line_width: Option<f32>,
    /// Kde v okně se menu stromu otevře (poloha pravého kliku).
    pub(crate) menu_at: iced::Point,
    /// Položka stromu, pro kterou se v paletě vybírá cílová složka („Přesunout do…“).
    pub(crate) moving: Option<String>,
    /// Procházená složka při výběru vaultu bez systémového dialogu (Android).
    pub(crate) browsing: Option<palette::Browse>,
    /// Kontextové menu editoru (pravé tlačítko, dlouhý stisk).
    pub(crate) editor_menu: Option<editor_menu::EditorMenu>,
    pub(crate) prompt: Option<Prompt>,
    /// Záchranné kopie, které už se v tomto vaultu nabídly (obnovené čekají na uložení).
    rescue_offered: std::collections::BTreeSet<String>,
    pub(crate) prompt_input: String,
    /// Řádek stromu pod ukazatelem.
    pub(crate) hover: Option<String>,
    /// Položka, na které bylo stisknuto tlačítko a ještě nebylo uvolněno.
    pub(crate) drag: Option<String>,
    /// Vybraná akce uvítací obrazovky (UX-02).
    pub(crate) welcome_selected: usize,
    /// Řádek stromu s fokusem klávesnice (UX-04).
    pub(crate) tree_cursor: Option<String>,
    /// Má strom klávesnici (klik do stromu); klik do editoru ji vrátí editoru.
    tree_focus: bool,
    /// Položka pravého panelu s fokusem klávesnice; `Some` = panel má klávesnici (UX-04).
    pub(crate) panel_cursor: Option<usize>,
    /// Je otevřený rozbalovací seznam v dialogu (mimo Nastavení)? Zvýšení `form_epoch` ho zavře.
    form_menu: bool,
    /// Klávesy, které jsou dole.
    held: Rc<RefCell<held::Held>>,
    form_epoch: usize,
    /// Má klávesnici pruh konfliktu s diskem (Shift+F6)?
    conflict_focus: bool,
    /// Prvek otevřeného dotazu, který má fokus; `None` = žádný nebo textové pole.
    pub(crate) prompt_focus: Option<iced::widget::Id>,
    /// Zkratky navigace: výchozí s přepsáním z `[keys]` v `config.toml` otevřeného vaultu.
    pub(crate) keymap: Keymap,
    /// Obsah pravého panelu: zpětné odkazy, zmínky a odchozí odkazy.
    panel: panel::Panel,
    /// Co pravý panel ukazuje (odkazy, osnova).
    pub(crate) panel_tab: bars::PanelTab,
    /// Lišty a stavový řádek z `config.toml` vaultu.
    pub(crate) bars: bars::Bars,
    /// Editor vlastností a panel tagů.
    meta: meta::Meta,
    /// Náhled cíle odkazu pod myší, je-li otevřený.
    preview: Option<preview::Preview>,
    /// Prodleva náhledu odkazu po najetí myší z `config.toml` vaultu; `None` = vypnutý.
    link_preview: Option<Duration>,
    /// Volby formátování z `[formatting]` v `config.toml` vaultu.
    pub(crate) formatting: Formatting,
    /// Nabídka doplňování `[[` u kurzoru, je-li co nabídnout.
    completion: Option<completion::Completion>,
    /// Lišta hledat a nahradit, je-li otevřená.
    pub(crate) find: Option<find::Find>,
    /// Quick switcher nebo paleta příkazů, je-li otevřená.
    pub(crate) overlay: Option<palette::Overlay>,
    /// Otevřený dialog úkolu.
    pub(crate) task_dialog: Option<task_dialog::TaskDialog>,
    /// Šablona čekající na odpovědi na otázky.
    pub(crate) template_dialog: Option<templates::TemplateDialog>,
    /// Kalendář denních poznámek v pravém panelu.
    calendar: daily::Calendar,
    /// Kterým dnem začíná týden v kalendářích.
    week_start: samar_core::date::WeekStart,
    /// Velikost okna a šířky bočních panelů.
    frame: prefs::Frame,
    /// Hodnoty voleb platných až po restartu, se kterými aplikace běží.
    running: prefs::Running,
    /// Plocha Domů (ADR 0058).
    home: home::Home,
    /// Otevřený dialog úpravy vlastností (MetaEdit).
    pub(crate) meta_edit: Option<meta_edit::MetaEdit>,
    /// Otevřený dialog importu.
    pub(crate) importer: Option<importer::Importer>,
    /// Stránky vaultu a výsledky bloků `samar-js`.
    scripts: scripts::Scripts,
    /// Otevřený dialog pole bloku `samar-js`.
    pub(crate) script_input: Option<scripts::ScriptInputDialog>,
    /// Načtená Wasm rozšíření a jazyky jejich bloků.
    extensions: extensions::ExtensionState,
    /// Naposledy uložené rozložení tabů vaultu (UX-01), aby se stav okna nepsal zbytečně.
    saved_layout: Option<samar_core::VaultLayout>,
    /// Aktivní tab a počet tabů aktivní skupiny při posledním odrolování lišty tabů (UX-31).
    tab_snap: Option<(usize, usize)>,
    /// Poznámka, ke které se naposledy odroloval strom.
    tree_snap: Option<String>,
    /// Animace, volby bublin a efekty tématu (ADR 0057).
    pub(crate) look: look::Look,
    /// Zavřené překryvné okno, které ještě dobíhá, a kdy se zavřelo (ADR 0057).
    pub(crate) closing: Option<(closing::Closing, Instant)>,
    /// Zavřený tab, který ještě dobíhá.
    pub(crate) closing_tab: Option<closing::ClosingTab>,
    /// Fulltext v levém panelu místo stromu (UX-21).
    pub(crate) side_search: Option<search_panel::SideSearch>,
}

impl Samar {
    fn new() -> (Self, Task<Message>) {
        let theme_env = std::env::var_os(THEME_ENV)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        let theme_path = theme_env.clone().or_else(samar_theme::default_path);
        let (mut app, _) = Self::with_theme_path(theme_path, "");
        app.theme_override = theme_env.is_some();
        app.global_config = samar_core::settings::global_config_path();
        app.running = prefs::Running::load(app.global_config.as_deref());
        app.apply_look_settings();

        app.recent_path = RecentVaults::default_path();
        if let Some(Ok(mut recent)) = app.recent_path.as_deref().map(RecentVaults::load) {
            recent.retain_existing();
            app.recent = recent;
        }
        app.obsidian_vaults = samar_core::onboarding::obsidian_vaults();
        app.ui_state_path = samar_core::UiState::default_path();
        app.restore_ui_state();

        // `samar složka` otevře vault, `samar soubor.md` otevře složku souboru a v ní poznámku.
        // Bez argumentu se vezme `SAMAR_VAULT` (na Androidu vault v úložišti aplikace), jinak
        // poslední vault (UX-01).
        let argument = std::env::args_os()
            .nth(1)
            .or_else(|| std::env::var_os("SAMAR_VAULT").filter(|path| !path.is_empty()))
            // Android: vault v úložišti aplikace je jen výchozí; vybral-li uživatel jiný,
            // otevře se po startu ten.
            .filter(|_| !(cfg!(target_os = "android") && app.has_last_vault()));
        let task = match argument {
            Some(arg) => app.open_from_argument(Path::new(&arg)),
            None => app.open_last_vault(),
        };
        let startup = app.look_startup();
        (app, Task::batch([startup, task]))
    }

    /// Sestaví aplikaci bez vaultu; `text` je obsah odkládací plochy v editoru.
    fn with_theme_path(theme_path: Option<PathBuf>, text: &str) -> (Self, Task<Message>) {
        if let Some(dir) = theme_path.as_deref().and_then(Path::parent) {
            // Sledovaná složka musí existovat; nepovedlo-li se ji založit, sledování to nahlásí.
            let _ = fs::create_dir_all(dir);
        }

        let (theme, theme_error) = match theme_path
            .as_deref()
            .map(samar_theme::Theme::load_or_default)
        {
            Some(Ok(theme)) => (theme, None),
            Some(Err(error)) => (samar_theme::Theme::default(), Some(error.to_string())),
            None => (samar_theme::Theme::default(), None),
        };

        let system_fonts = SystemFonts::load();
        let ui_font = system_fonts.resolve(&theme.font.ui);
        let editor_font = system_fonts.resolve(&theme.font.editor);

        let mut editor = EditorState::new(text, editor_font.font, theme.font.size);
        editor.set_syntax(Some(style::syntax_colors(&theme, &Formatting::default())));

        let app = Self {
            panes: pane_grid::State::with_configuration(layout()),
            theme,
            theme_path,
            theme_override: false,
            theme_error,
            system_fonts,
            ui_font,
            editor_font,
            editor,
            editor_mode: EditorMode::default(),
            zoom: 1.0,
            ui_state_path: None,
            line_numbers: false,
            spell_checked: None,
            spell_error: None,
            spell_run: 0,
            images: None,
            workspace: None,
            recent: RecentVaults::default(),
            recent_path: None,
            obsidian_vaults: Vec::new(),
            autosave: Autosave::new(AUTOSAVE_DELAY),
            indexer: None,
            index_options: samar_index::IndexOptions::default(),
            lookups: links::Lookups::default(),
            tasks: tasks::Tasks::default(),
            views: views::Views::default(),
            graph: graph::GraphState::default(),
            docs: docs::DocsState::default(),
            integ: integrations::Integrations::default(),
            deleted: deleted::DeletedState::default(),
            mobile: mobile::Mobile::default(),
            sync: sync::SyncState::default(),
            caldav: caldav::CalDavState::default(),
            keyring: keyring::Keyring::default(),
            board: board::BoardState::default(),
            time: time::TimeState::default(),
            modules: modules::registry(),
            settings: None,
            settings_memory: settings::SettingsMemory::default(),
            settings_blocks: BTreeMap::new(),
            removed_item: None,
            global_config: None,
            index_status: IndexStatus::Idle,
            notice: None,
            prompt_error: None,
            info: None,
            menu: None,
            line_width: None,
            menu_at: iced::Point::ORIGIN,
            moving: None,
            browsing: None,
            editor_menu: None,
            prompt: None,
            rescue_offered: std::collections::BTreeSet::new(),
            prompt_input: String::new(),
            hover: None,
            drag: None,
            welcome_selected: 0,
            tree_cursor: None,
            tree_focus: false,
            conflict_focus: false,
            prompt_focus: None,
            form_menu: false,
            held: Rc::default(),
            form_epoch: 0,
            panel_cursor: None,
            overlay: None,
            task_dialog: None,
            template_dialog: None,
            calendar: daily::Calendar::default(),
            week_start: samar_core::date::WeekStart::default(),
            frame: prefs::Frame::default(),
            running: prefs::Running::default(),
            home: home::Home::default(),
            meta_edit: None,
            importer: None,
            scripts: scripts::Scripts::default(),
            script_input: None,
            extensions: extensions::ExtensionState::default(),
            saved_layout: None,
            tab_snap: None,
            tree_snap: None,
            look: look::Look::default(),
            closing: None,
            closing_tab: None,
            side_search: None,
            keymap: Keymap::build(keys::DEFAULTS, &BTreeMap::new()).0,
            find: None,
            completion: None,
            panel: panel::Panel::default(),
            panel_tab: bars::PanelTab::default(),
            bars: bars::Bars::default(),
            meta: meta::Meta::default(),
            preview: None,
            link_preview: None,
            formatting: Formatting::default(),
        };
        (app, Task::none())
    }

    fn open_from_argument(&mut self, arg: &Path) -> Task<Message> {
        let Ok(path) = fs::canonicalize(arg) else {
            self.notice = Some(format!("{} neexistuje.", arg.display()));
            return Task::none();
        };
        if path.is_dir() {
            self.open_vault(&path)
        } else if let Some(dir) = path.parent() {
            let task = self.open_vault(dir);
            let relative = self
                .workspace
                .as_ref()
                .and_then(|ws| ws.vault().relative(&path));
            if let Some(relative) = relative {
                // Obnovené taby zůstanou, poznámka z argumentu dostane vlastní tab.
                let restored = self
                    .workspace
                    .as_ref()
                    .and_then(|ws| ws.tabs().active_path())
                    .is_some_and(|path| path != crate::workspace::HOME);
                // Otevření poznámky nesmaže hlášky z otevírání vaultu (třeba o rozšířeních).
                self.keeping_notice(|app| {
                    if restored {
                        app.open_note_in_new_tab(&relative);
                    } else {
                        app.open_note(&relative);
                    }
                });
            }
            task
        } else {
            Task::none()
        }
    }

    fn title(&self) -> String {
        let Some(workspace) = &self.workspace else {
            return TITLE.to_owned();
        };
        let mut title = format!("{TITLE} — {}", workspace.vault().name());
        if let Some(note) = workspace.note() {
            let dirty = if workspace.is_dirty(&self.editor) {
                "*"
            } else {
                ""
            };
            title = format!("{title} — {}{dirty}", note.relative());
        }
        title
    }

    pub(crate) fn theme(&self) -> Theme {
        style::iced_theme(&self.theme)
    }

    /// Které stisky kláves se posílají do `update`.
    fn key_filter(&self) -> keys::KeyFilter {
        let recording = self
            .settings
            .as_ref()
            .is_some_and(|w| w.recording.is_some());
        match &self.workspace {
            _ if recording => keys::recorded_key,
            Some(_) => keys::vault_key,
            None => keys::welcome_key,
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            window::close_requests().map(|_| Message::CloseRequested),
            #[cfg(unix)]
            Subscription::run_with((), rescue::signals),
            window::resize_events().map(|(_, size)| Message::WindowSized(size)),
        ];
        subscriptions.extend(self.look_subscriptions());
        if let Some(path) = &self.theme_path {
            let files = (path.clone(), self.theme_below());
            subscriptions.push(Subscription::run_with(files, watch_theme));
        }
        if let Some(workspace) = &self.workspace {
            subscriptions.push(Subscription::run_with(
                workspace.vault().root().to_owned(),
                watch_vault,
            ));
        }
        // Klávesnici hlídá kořen okna ([`held`]).
        if self.workspace.is_some() {
            subscriptions.push(iced::event::listen_with(keys::window_event));
        }
        // Tiká i při konfliktu (automatické ukládání stojí), aby se neuložený text průběžně
        // zapisoval do záchranné kopie (#222).
        let unsaved = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.is_dirty(&self.editor));
        if self.autosave.is_pending() || unsaved {
            subscriptions.push(Subscription::run_with(AUTOSAVE_POLL, ticks));
        }
        // Ruční úprava config.toml (vaultu i globálního) se projeví hned.
        if let Some(workspace) = &self.workspace {
            let (global, vault) = workspace.config_files();
            let mut files = vec![vault];
            files.extend(global.map(ToOwned::to_owned));
            // Otevřené Nastavení ukazuje, jestli je soubor rozšíření pořád ten schválený.
            files.extend(self.shown_extension_files());
            subscriptions.push(Subscription::run_with(files, watch_config));
        }
        // Informační hláška a potvrzení kopírování zmizí samy (UX-23).
        let copied = self.settings.as_ref().is_some_and(|w| w.copied.is_some());
        if self.info.is_some() || copied {
            subscriptions.push(Subscription::run_with(notice::INFO_TICK, ticks));
        }
        // Pomodoro a měření času: odpočet ve stavovém řádku po sekundách.
        if self.time_running() {
            subscriptions.push(Subscription::run_with(CLOCK_TICK, ticks));
        }
        // Graf: animace rozložení se snímkovou frekvencí, jen dokud se uzly hýbou.
        if self.graph_animating() {
            subscriptions.push(Subscription::run_with(graph::FRAME, ticks));
        }
        // Dlouhá poznámka: zbytek zvýraznění se dopočítává po dávkách.
        if self.editor.highlight_pending() {
            subscriptions.push(Subscription::run_with(HIGHLIGHT_STEP, ticks));
        }
        // Agent: čtení výstupu běžícího podprocesu.
        if self.agent_running() {
            subscriptions.push(Subscription::run_with(integrations::POLL, ticks));
        }
        // Synchronizace souborů i úkolů: převzetí výsledku běhu a spouštění podle intervalu
        // i v nečinnosti.
        if let Some(interval) = self.sync_tick() {
            subscriptions.push(Subscription::run_with(interval, ticks));
        }
        Subscription::batch(subscriptions)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // Výběr poznámky nebo tabu zavře vysunutý šuplík.
        let tab_before = self.mobile.drawer.is_some().then(|| self.active_tab());
        // Kopie otevřeného okna a seznam tabů pro doběh zavírání (ADR 0057).
        let overlay_before = self.closing_snapshot();
        let tabs_before = self.tab_lists();
        let focus_before = self.editor.focus_epoch();
        let dialog_before = self.dialog_kind();
        let recording = |app: &Self| app.settings.as_ref().and_then(|window| window.recording);
        let recording_before = recording(self);
        let settings_before = self.settings.is_some();
        let palette_before = self.overlay.is_some();
        let picked = matches!(message, Message::OverlayAccept);
        // Vyřízený dotaz se počítá, i když za ním hned přišel další stejný.
        let answered = matches!(
            message,
            Message::PromptSubmit | Message::PromptCancel | Message::PromptRetry
        );
        let task = self.update_message(message);
        if self.prompt.is_none() {
            self.prompt_error = None;
        }
        self.track_closing(overlay_before, tabs_before);
        if let Some(before) = tab_before
            && self.active_tab() != before
        {
            self.mobile.drawer = None;
        }
        // Dokument aktivního tabu se načte (a PDF vykreslí) hned po přepnutí.
        let docs = self.sync_docs();
        let spelling = self.sync_spelling();
        let task = Task::batch([task, docs, spelling]);
        // Po každé změně textu, poznámky nebo panelu se přepočítají shody hledání.
        self.sync_find();
        // Nové bloky `samar-js` se spočítají (hotové výsledky jsou v paměti).
        self.sync_scripts();
        // Dotazy a token, o které si bloky `jira` řekly.
        let task = Task::batch([task, self.drain_jira()]);
        // Živý náhled v Nastavení převezme změněné téma, písmo a režim (#306).
        self.sync_settings_preview();
        let note = self
            .workspace
            .as_ref()
            .and_then(Workspace::note)
            .map(|note| note.relative().to_owned());
        self.editor.set_note_path(note.as_deref());
        self.persist_layout();
        self.sync_home();
        // Editor vzal klávesnici (klik do něj): strom ji tím ztrácí.
        if self.tree_focus && !self.editor.is_suspended() {
            self.tree_focus = false;
        }
        if self.panel_cursor.is_some() && !self.editor.is_suspended() {
            self.panel_cursor = None;
        }
        if self.form_menu && !self.dialog_on_top() {
            self.form_menu = false;
        }
        if self.conflict_focus && !(self.editor.is_suspended() && self.conflict().is_some()) {
            self.conflict_focus = false;
        }
        let snaps = [self.snap_tab_bar(), self.reveal_in_tree()];
        let mut task = Task::batch(std::iter::once(task).chain(snaps.into_iter().flatten()));
        // Editor dostal klávesnici: textové pole nebo tlačítko, které ji mělo, ji musí pustit.
        if self.editor.focus_epoch() != focus_before && !self.editor.is_suspended() {
            task = conflict::release_focus().chain(task);
        }
        // Jiný dotaz začíná bez fokusu, nebo s tím, který v něm prvek opravdu má.
        let dialog = self.dialog_kind();
        // Podržená klávesa patří tomu, co právě skončilo, ne tomu, co je pod ním.
        if (recording_before.is_some() && recording(self).is_none())
            || (settings_before && self.settings.is_none())
            || (palette_before && (picked || self.overlay.is_none()))
            || (dialog_before.is_some() && (answered || dialog != dialog_before))
        {
            self.held.borrow_mut().wait();
        }
        if dialog != dialog_before {
            self.prompt_focus = None;
            if dialog.is_some() {
                task = task.chain(iced::advanced::widget::operate(
                    focus_ring::DialogFocus::look_in_prompt(),
                ));
            }
        }
        task
    }

    /// Dá klávesnici editoru aktivní poloviny okna a vezme ji stromu, panelu i pruhu konfliktu.
    /// Volá ji každá cesta, která otevírá poznámku nebo mění aktivní tab či polovinu. Pod
    /// otevřeným dialogem nebo Nastavením editor klávesnici nedostane.
    pub(super) fn focus_active_editor(&mut self) {
        if self.overlay_open() || self.settings.is_some() {
            self.editor.set_suspended(true);
            return;
        }
        self.tree_focus = false;
        self.panel_cursor = None;
        self.conflict_focus = false;
        self.editor.request_focus();
    }

    /// Lišta tabů se při změně aktivního tabu odroluje tak, aby byl vidět (UX-31): poměrná
    /// poloha tabu v řadě ho drží ve viditelné části.
    fn snap_tab_bar(&mut self) -> Option<Task<Message>> {
        let tabs = self.workspace.as_ref()?.tabs();
        let now = (tabs.active_index()?, tabs.len());
        if self.tab_snap == Some(now) {
            return None;
        }
        self.tab_snap = Some(now);
        let fraction = now.0 as f32 / now.1.saturating_sub(1).max(1) as f32;
        Some(iced::widget::operation::snap_to(
            crate::view::tab_bar_id(),
            iced::widget::operation::RelativeOffset {
                x: Some(fraction),
                y: None,
            },
        ))
    }

    fn update_message(&mut self, message: Message) -> Task<Message> {
        // Po změně velikosti okna nebo panelů se lišta tabů znovu odroluje k aktivnímu tabu
        // (UX-31): poměrná poloha platí jen pro šířku, při které se spočítala.
        if matches!(
            message,
            Message::Resized(_)
                | Message::Editor(Action::Resize(_))
                | Message::OtherEditor(Action::Resize(_))
        ) {
            self.tab_snap = None;
        }
        // Výběr z rozbalovacího seznamu dialogu ho zavřel.
        if matches!(
            message,
            Message::TaskDialog(_)
                | Message::Template(_)
                | Message::MetaEdit(_)
                | Message::Import(_)
        ) {
            self.form_menu = false;
        }
        // Úprava ani hledání v textu, který uživatel nevidí (nástěnka, kresba, pohledy).
        if self.blocked_by_hidden_text(&message) {
            return Task::none();
        }
        // Přechod na jiný tab nebo poznámku mimo strom bere stromu klávesnici: Delete a F2 by
        // jinak platily pro řádek, který uživatel dávno opustil.
        if self.tree_focus
            && matches!(
                message,
                Message::ActivateTab(_)
                    | Message::OtherTab(_)
                    | Message::CycleTab(_)
                    | Message::HistoryBack
                    | Message::HistoryForward
                    | Message::OpenNote(_)
                    | Message::OpenHome
            )
        {
            self.tree_focus = false;
            self.editor.request_focus();
        }
        // Rozepsaná vlastnost se uloží, než její pole nebo poznámka zmizí. Ostatní cesty
        // k jiné poznámce hlídá `open_note` a `navigate`.
        if matches!(
            message,
            Message::OpenHome
                | Message::OpenTasksView
                | Message::OpenTimeView
                | Message::OpenGraphView
                | Message::OpenAgentView
                | Message::OpenMediaView
                | Message::OpenDeletedView
                | Message::OpenVault(_)
                | Message::VaultPicked(Some(_))
                | Message::CreateVault(_)
                | Message::NewVaultPicked(Some(_))
                | Message::OpenSampleVault
                | Message::PanelTab(_)
                | Message::ToggleSidePanel(_)
                | Message::Drawer(_)
                | Message::SaveNow
                | Message::FocusLost
                | Message::CloseRequested
                | Message::Terminate
        ) {
            self.commit_properties();
        }
        // Výběr vaultu v levém panelu se po volbě zavře.
        if matches!(message, Message::OpenVault(_) | Message::PickVault) {
            self.look.vault_menu = false;
        }
        match message {
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                self.panes.resize(split, ratio);
                self.panel_dragged(split);
            }
            Message::WindowMoved(position) => self.frame.moved(position),
            Message::Editor(Action::PasteImage) => return self.paste_image(),
            Message::Editor(Action::Zoom(delta)) => self.zoom_by_wheel(delta),
            Message::Zoom(step) => self.zoom_step(step),
            Message::Spelled(result) => return self.spelled(result),
            Message::SpellFix(line, range, with) => {
                self.editor_menu = None;
                self.editor.request_focus();
                let before = self.editor.editor().revision();
                self.replace_misspelling(line, range, &with);
                // Oprava z menu je úprava jako psaní: uloží ji autosave.
                if self.editor.editor().revision() != before
                    && self.workspace.as_ref().is_some_and(Workspace::can_autosave)
                {
                    self.autosave.touch(Instant::now());
                }
            }
            Message::LearnWord(word) => {
                self.editor_menu = None;
                self.editor.request_focus();
                self.spell_checked = None;
                return self.learn_word(&word);
            }
            Message::Editor(Action::DropFile { point, path }) => {
                return self.drop_into_note(point, path);
            }
            Message::PastedImage(image) => return self.pasted_image(image),
            Message::FileDropped(path) => self.drop_into_vault(path),
            Message::OpenAttachment(path) => {
                if samar_core::DocumentKind::of(&path).is_some() {
                    self.open_note(&path);
                } else {
                    self.open_foreign_file(&path);
                }
            }
            Message::Editor(action) => {
                let before = self.editor.editor().revision();
                let passive = matches!(
                    action,
                    Action::Resize(_)
                        | Action::Scroll(_)
                        | Action::ScrollHorizontal(_)
                        | Action::ScrollBlock { .. }
                        | Action::ScrollTo(_)
                );
                if !passive && !matches!(action, Action::Hover(_)) {
                    self.editor_menu = None;
                }
                let keeps_preview = matches!(action, Action::Hover(_) | Action::Resize(_));
                self.editor.apply(action);
                match self.editor.take_hover() {
                    Some(hover) => self.hover_changed(hover),
                    None if !keeps_preview => self.preview = None,
                    None => {}
                }
                let edited = self.editor.editor().revision() != before;
                if !passive {
                    // Doplňování otevře jen psaní; klik nebo šipky do `[[…]]` ho neotevřou,
                    // otevřenou nabídku ale přepočítají (zavřou) (UX-07).
                    if edited || self.completion.is_some() {
                        self.refresh_completion();
                    }
                    self.request_embeds();
                }
                if edited && self.workspace.as_ref().is_some_and(Workspace::can_autosave) {
                    self.autosave.touch(Instant::now());
                }
                if let Some(direction) = self.editor.take_swipe() {
                    self.mobile.swipe(direction);
                }
                if let Some(request) = self.editor.take_link_request() {
                    self.follow_link(request);
                }
                if let Some(request) = self.editor.take_context_request() {
                    self.open_editor_menu(request);
                }
                if let Some(request) = self.editor.take_task_request() {
                    self.task_request(request);
                }
                if let Some(hit) = self.editor.take_script_request() {
                    return self.script_hit(hit);
                }
            }
            Message::ThemeReloaded(theme) => self.apply_theme(theme),
            Message::Look(message) => return self.look_message(message),
            Message::PickVault if cfg!(target_os = "android") => {
                return Task::perform(crate::dialogs::storage_root(), |root| {
                    Message::BrowseStorage(root, palette::BrowseFor::OpenVault)
                });
            }
            Message::PickNewVault if cfg!(target_os = "android") => {
                return Task::perform(crate::dialogs::storage_root(), |root| {
                    Message::BrowseStorage(root, palette::BrowseFor::NewVault)
                });
            }
            Message::BrowseStorage(Some(root), purpose) => {
                return self.start_browsing(root, purpose);
            }
            Message::BrowseStorage(None, _) => {}
            Message::PickVault => {
                return Task::perform(pick_folder(), Message::VaultPicked);
            }
            Message::VaultPicked(Some(path)) | Message::OpenVault(path) => {
                if self.ask_unsaved(settings::After::Open(path.clone())) {
                    return self.settings_effects();
                }
                let task = self.open_vault(&path);
                self.vaults_open_result(&path);
                return task;
            }
            Message::VaultPicked(None) | Message::NewVaultPicked(None) => {}
            Message::PickNewVault => {
                return Task::perform(pick_new_folder(), Message::NewVaultPicked);
            }
            Message::CreateVault(path) | Message::NewVaultPicked(Some(path)) => {
                if self.ask_unsaved(settings::After::Create(path.clone())) {
                    return self.settings_effects();
                }
                return self.create_vault(&path);
            }
            Message::OpenSampleVault => {
                if self.ask_unsaved(settings::After::OpenSample) {
                    return self.settings_effects();
                }
                return self.open_sample_vault();
            }
            Message::Index(IndexEvent::Found { id, hits }) => {
                // Odpověď pro hledání v panelu dopočítá řádky se shodou na pozadí.
                if let Some(task) = self.side_search_found(id, &hits) {
                    return task;
                }
                self.search_found(id, hits);
            }
            Message::Index(event) => self.apply_index_event(event),
            Message::SideSearch(message) => return self.side_search_message(message),
            Message::VaultEvents(events) => {
                if let Some(indexer) = &self.indexer {
                    indexer.apply(&events);
                }
                self.docs_vault_events(&events);
                let suspended = self.editor.is_suspended();
                if let Some(workspace) = &mut self.workspace {
                    let half = workspace.active_second();
                    workspace.apply_events(&events, &mut self.editor);
                    // Smazaný soubor mohl zavřít tab i celou polovinu okna a vyměnit editor.
                    if suspended {
                        self.editor.set_suspended(true);
                    } else if workspace.active_second() != half {
                        self.editor.request_focus();
                    }
                    // Po reloadu z disku nebo při konfliktu už není co automaticky ukládat.
                    if !workspace.is_dirty(&self.editor) || !workspace.can_autosave() {
                        self.autosave.clear();
                    }
                }
                self.refresh_calendar();
            }
            Message::Resolve(resolution) => {
                if let Some(workspace) = &mut self.workspace {
                    workspace.resolve(resolution, &mut self.editor);
                    self.autosave.clear();
                }
                if self.conflict_focus {
                    self.editor.request_focus();
                }
            }
            Message::CycleSort => {
                if let Some(workspace) = &mut self.workspace {
                    workspace.cycle_sort();
                }
            }
            Message::ContextMenu(path) => {
                // Pravý klik dá řádku i fokus stromu: F2 a Delete pak platí pro něj (UX-04).
                if !path.is_empty() {
                    self.focus_tree(Some(path.clone()));
                }
                self.menu = Some(path);
                if self.prompt.take().is_some() {
                    self.editor.request_focus();
                }
            }
            Message::CloseMenu => self.menu = None,
            Message::MenuPointer(point) => self.menu_at = point,
            Message::MenuPick(item, path) => return self.menu_pick(item, path),
            // Enter z klávesnice Androidu nebo vložený text s koncem řádku: název se potvrdí,
            // znak nového řádku do něj nepatří.
            Message::PromptInput(text) if text.contains(['\n', '\r']) => {
                self.prompt_input = text.replace(['\n', '\r'], "");
                return self.prompt_submit();
            }
            Message::PromptInput(text) => {
                self.prompt_input = text;
                self.prompt_error = None;
            }
            Message::NewEntry(note) => return self.new_entry(note),
            Message::PromptSubmit => {
                let task = self.prompt_submit();
                if self.settings.is_none() {
                    return task;
                }
                // Dotaz nad Nastavením skončil: fokus se vrátí na prvek, ze kterého vznikl.
                return Task::batch([task, self.settings_effects()]);
            }
            Message::CopyPath(path) => {
                // Stavový řádek je pod Nastavením ztmavený, potvrdí to odkaz sám.
                match &mut self.settings {
                    Some(window) => {
                        let until = Instant::now() + settings::COPIED_FOR;
                        window.copied = Some((path.clone(), until));
                    }
                    None => self.inform(format!("Cesta zkopírována: {path}")),
                }
                return iced::clipboard::write(path);
            }
            Message::PromptRetry => {
                match self.prompt.take_if(|prompt| {
                    matches!(
                        prompt,
                        Prompt::PlainPassword { .. } | Prompt::PlainOption { .. }
                    )
                }) {
                    Some(Prompt::PlainPassword { path, .. }) => self.save_consented(&path, false),
                    Some(Prompt::PlainOption { key, .. }) => {
                        self.answer_secret_option(key, PlainAnswer::Retry);
                    }
                    _ => {}
                }
                return self.settings_effects();
            }
            Message::PromptCancel => {
                if let Some(prompt) = self.prompt.take() {
                    // Odmítnuté mazání při synchronizaci čeká dál: stav ve stavovém řádku a na
                    // kartě vaultu dotaz kdykoli otevře znovu.
                    if let Prompt::PlainPassword { path, .. } = &prompt {
                        self.decline_plain_password(path);
                    } else if let Prompt::PlainOption { key, .. } = prompt {
                        self.answer_secret_option(key, PlainAnswer::Drop);
                    } else if matches!(prompt, Prompt::ApproveExtension(_)) {
                        self.refresh_hashes();
                    } else if matches!(prompt, Prompt::ConfirmTasks { first: true, .. }) {
                        self.calendar_plan_closed();
                    }
                    // Pod dialogem může být Nastavení (vypnutí modulu): klávesy pak patří jemu.
                    // Dialog otevřený ze stromu (F2, Delete) vrací klávesnici stromu.
                    if self.settings.is_none() && !self.tree_focus {
                        self.editor.request_focus();
                    }
                }
                self.prompt_input.clear();
                return self.settings_effects();
            }
            Message::SetIcon(path, icon) => self.set_style(&path, Some(icon), None),
            Message::SetColor(path, color) => self.set_style(&path, None, Some(color)),
            Message::DragStart(path) => self.drag_start(path),
            Message::HoverEnter(path) => self.hover = Some(path),
            Message::HoverLeave(path) => {
                if self.hover.as_ref() == Some(&path) {
                    self.hover = None;
                }
            }
            Message::TreeEdit(path) => {
                // Druhé uvolnění tlačítka už klávesnici stromu nevrátí.
                self.drag = None;
                // Přílohu otevřel v systému už první klik.
                if !crate::system::is_foreign_file(&path) {
                    self.open_note(&path);
                }
                self.tree_focus = false;
                self.editor.request_focus();
            }
            Message::PointerReleased => {
                if !self.view_pointer_released()
                    && !self.board_pointer_released()
                    && !self.home_pointer_released()
                {
                    self.pointer_released();
                }
                return self.settings_pointer_released();
            }
            Message::OpenTasksView => self.open_tasks_view(),
            Message::OpenGraphView => self.open_graph_view(),
            Message::Graph(message) => self.graph_message(message),
            Message::Doc(message) => return self.doc_message(message),
            Message::WindowSized(size) => {
                // Na Androidu chodí změna okrajů (klávesnice, lišty) jako změna velikosti.
                #[cfg(target_os = "android")]
                self.mobile.set_insets(iced_winit::android_insets());
                self.mobile.resized(size);
                self.frame_resized(size);
                // Jiný monitor může mít jinou hustotu (ilustrace tématu, #303).
                return Self::scale_factor_task();
            }
            Message::Drawer(side) => self.mobile.drawer = side,
            Message::TouchStarted(point, at) => {
                self.mobile.touch = Some((point, at));
                self.mobile.touch_ui = true;
            }
            Message::Bar(action) => return self.bar_action(action),
            Message::ToggleSidePanel(area) => self.toggle_side_panel(area),
            Message::EditorMenu(action) => return self.editor_menu_action(action),
            Message::CloseEditorMenu => {
                if self.editor_menu.take().is_some() {
                    self.editor.request_focus();
                }
            }
            Message::TouchEnded(point, at) => {
                match self.mobile.touch_ended(point, at) {
                    mobile::Touch::Swipe(direction)
                        if self.mobile.drawer.is_some() || self.swipe_without_editor() =>
                    {
                        self.mobile.swipe(direction);
                        self.drag = None;
                        return Task::none();
                    }
                    mobile::Touch::LongPress => {
                        if let Some(path) = self.drag.take()
                            && self.hover.as_deref() == Some(path.as_str())
                        {
                            return self.update(Message::ContextMenu(path));
                        }
                    }
                    _ => {}
                }
                return self.update(Message::PointerReleased);
            }
            Message::OpenAgentView => self.open_agent_view(),
            Message::SyncNow => self.sync_start(true),
            Message::CalDavNow => self.caldav_start(true),
            Message::SyncAsk => return self.sync_ask(),
            Message::CalDavAsk => return self.caldav_ask(),
            Message::UndoBulk => self.undo_bulk(),
            Message::RebuildIndex => {
                if let Some(indexer) = &self.indexer {
                    indexer.rebuild();
                    self.index_status = IndexStatus::Running(None);
                }
            }
            Message::OpenMediaView => self.open_media_view(),
            Message::OpenDeletedView => self.open_deleted_view(),
            Message::Deleted(message) => {
                let shows_diff = matches!(
                    message,
                    deleted::DeletedMessage::ShowVersion(_)
                        | deleted::DeletedMessage::ShowOrphan(..)
                );
                self.deleted_message(message);
                // Rozdíl je nahoře v pohledu (UX-57).
                if shows_diff {
                    return iced::widget::operation::snap_to(
                        deleted::deleted_scroll_id(),
                        iced::widget::operation::RelativeOffset {
                            x: None,
                            y: Some(0.0),
                        },
                    );
                }
            }
            Message::AgentRewrite => self.agent_rewrite(),
            Message::JiraRefresh => self.jira_refresh(),
            Message::Integration(message) => return self.integration_message(message),
            Message::NewDocument(kind) => self.new_document(kind),
            Message::View(message) => self.view_message(message),
            Message::Board(message) => self.board_message(message),
            Message::Time(message) => self.time_message(message),
            Message::ToggleModule(toggle) => self.toggle_module(&toggle),
            Message::OpenSettings => return self.open_settings(),
            Message::SettingsSection(section) => {
                let open = self.open_settings();
                let section = self.settings_update(settings::SettingsMessage::Section(section));
                return Task::batch([open, section]);
            }
            Message::InsertLink => {
                return iced::clipboard::read()
                    .map(|text| Message::Editor(Action::InsertLink(text)));
            }
            Message::OpenHelp => {
                let guide = format!(
                    "{}/blob/main/docs/USER_GUIDE.md",
                    env!("CARGO_PKG_REPOSITORY")
                );
                if let Err(error) = crate::system::open_target(&guide) {
                    self.notice = Some(error);
                }
            }
            // Rozbalovací seznam dialogu; v Nastavení si ho hlídá okno samo.
            Message::Settings(settings::SettingsMessage::Menu(open)) if self.settings.is_none() => {
                self.form_menu = open;
                self.meta.menu = open && !self.dialog_on_top();
            }
            Message::Settings(message) => return self.settings_update(message),
            Message::ConfigChanged => self.reload_config(),
            Message::OpenTimeView => {
                self.open_tasks_view();
                self.views.show(views::ViewKind::Time);
            }
            Message::Tick(now) => {
                self.expire_info(now);
                self.editor.highlight_step();
                self.time_tick(now);
                if self.graph_animating() {
                    self.graph.tick();
                }
                self.agent_poll();
                let task = self.sync_poll(now);
                if self.autosave.is_due(now) {
                    self.autosave.clear();
                    self.save();
                }
                self.rescue_tick();
                // Skončilo ověření nebo uložení připojení: posun k chybě a klávesnice do pole.
                return Task::batch([task, self.settings_effects()]);
            }
            Message::KeyPressed {
                key,
                modifiers,
                handled,
            } => return self.key_pressed(&key, modifiers, handled),
            // Nástěnka má místo režimů dvojici Nástěnka / Markdown.
            Message::ToggleEditorMode if self.board_note().is_some() => {
                self.board_message(board::BoardMessage::Markdown(true));
            }
            Message::ToggleEditorMode if self.board_as_markdown() => {
                self.board_message(board::BoardMessage::Markdown(false));
            }
            Message::ToggleReadingMode if self.board_note().is_some() => {}
            Message::ToggleEditorMode => self.set_note_mode(self.editor.mode().toggled()),
            Message::ToggleReadingMode => {
                let back = self
                    .workspace
                    .as_ref()
                    .map_or(EditorMode::LivePreview, Workspace::edit_mode_of_note);
                self.set_note_mode(self.editor.mode().toggled_reading(back));
            }
            Message::OpenFind { replace } => return self.open_find(replace),
            Message::FindInput(query) => self.find_input(query),
            Message::ReplacementInput(text) => self.set_replacement(text),
            Message::ToggleFind(toggle) => self.toggle_find(toggle),
            Message::FindNext => self.step_find(1),
            Message::FindPrevious => self.step_find(-1),
            Message::ReplaceOne => self.replace_current(),
            Message::ReplaceAll => self.replace_all_matches(),
            Message::CloseFind => self.close_find(),
            Message::OpenNote(path) => self.open_note(&path),
            Message::OpenHome => self.open_home(),
            Message::Home(message) => return self.home_message(message),
            Message::Split(direction) => {
                let fresh = self.fresh_editor();
                self.navigate(|ws, editor| ws.split(direction, fresh, editor));
            }
            Message::FocusOtherGroup => self.navigate(Workspace::focus_other_group),
            Message::CloseGroup => self.navigate(Workspace::close_group),
            // Najetí na odkaz v druhém panelu ho neaktivuje a náhled tam nemá smysl.
            Message::OtherEditor(Action::Hover(_)) => {}
            Message::OtherEditor(action) => {
                // Změna velikosti a posun kolečkem patří panelu, ne jeho aktivaci.
                if matches!(
                    action,
                    Action::Resize(_)
                        | Action::Scroll(_)
                        | Action::ScrollHorizontal(_)
                        | Action::ScrollBlock { .. }
                        | Action::ScrollTo(_)
                        | Action::RefreshImages
                ) {
                    if let Some(editor) = self
                        .workspace
                        .as_mut()
                        .and_then(Workspace::parked_editor_mut)
                    {
                        editor.apply(action);
                    }
                } else {
                    self.navigate(Workspace::focus_other_group);
                    return self.update(Message::Editor(action));
                }
            }
            Message::OtherTab(index) => self.navigate(|ws, editor| {
                ws.focus_other_group(editor)?;
                ws.activate_tab(index, editor)
            }),
            Message::OtherCloseTab(index) => self.navigate(|ws, editor| {
                ws.focus_other_group(editor)?;
                ws.close_tab(index, editor)
            }),
            Message::ToggleCurrentBookmark => {
                let current = self
                    .workspace
                    .as_ref()
                    .and_then(|ws| ws.note())
                    .map(|note| note.relative().to_owned());
                if let Some(path) = current {
                    self.toggle_bookmark(&path);
                }
            }
            Message::OpenOverlay(kind) => return self.open_overlay(kind),
            Message::OverlayInput(query) => self.overlay_input(query),
            Message::OverlayMove(delta) => self.overlay_move(delta),
            Message::OverlayScroll(rows) => {
                if let Some(overlay) = &mut self.overlay {
                    overlay.overlay_scroll_rows(rows);
                }
            }
            Message::OverlayAccept => return self.overlay_accept(None),
            Message::OverlayPick(index) => return self.overlay_accept(Some(index)),
            Message::OverlayClose => {
                if self.overlay.take().is_some() {
                    self.editor.request_focus();
                }
            }
            Message::Noop => {}
            // Pod otevřeným Nastavením se psát nedá.
            Message::Focus(_) if self.settings.is_some() && !self.overlay_open() => {}
            Message::Focus(id) => return iced::widget::operation::focus(id),
            Message::CompletionMove(delta) => self.move_completion(delta),
            Message::CompletionAccept => self.accept_completion(None),
            Message::CompletionClose => self.close_completion(),
            Message::Format(action) => self.format_selection(action),
            Message::Table(action) => self.table_action(action),
            Message::TaskCommand(command) => return self.task_command(command),
            Message::TaskDialog(message) => {
                self.task_dialog_message(message);
                if self.task_dialog.is_none() {
                    self.editor.request_focus();
                }
            }
            Message::ToolbarItem(index) => return self.run_toolbar_item(index),
            Message::GotoLine(line) => self.goto_line(line),
            Message::PanelTab(tab) => {
                self.panel_tab = tab;
                if tab == bars::PanelTab::Tags {
                    self.refresh_tags();
                }
                self.refresh_calendar();
            }
            Message::Meta(message) => return self.meta_message(message),
            Message::Typed(text) => return self.typed(&text),
            Message::PromptFocused(id) => {
                self.prompt_focus = id.filter(|_| self.dialog_on_top());
            }
            Message::PromptPressed(id, true) => self.prompt_focus = Some(id),
            Message::PromptPressed(id, false) => {
                self.prompt_focus.take_if(|focused| *focused == id);
            }
            Message::Template(message) => self.template_message(message),
            Message::Daily(message) => return self.daily_message(message),
            Message::SaveNow => self.save_now(),
            Message::FocusLost => {
                // Uloží rozpracovaný text i bez běžícího odpočtu (např. po akci ve stromu).
                let dirty = self
                    .workspace
                    .as_ref()
                    .is_some_and(|ws| ws.is_dirty(&self.editor) && ws.can_autosave());
                if dirty || self.autosave.is_pending() {
                    self.save();
                }
            }
            Message::FocusGained => {
                if self.refresh_hashes() {
                    self.check_ring();
                    return self.settings_effects();
                }
            }
            Message::LintNote => self.lint_note_command(),
            Message::ExportDiagram(format) => return self.export_diagram(format),
            Message::DiagramExported(result) => self.diagram_exported(result),
            Message::ExportNote(kind) => return self.export_note(kind),
            Message::NoteExported(result) => self.note_exported(result),
            Message::ExtractSelection => return self.start_extract(),
            Message::OpenMetaEdit => return self.open_meta_edit(),
            Message::MetaEdit(message) => self.meta_edit_message(message),
            Message::OpenImporter => self.open_importer(),
            Message::Import(message) => return self.import_message(message),
            Message::Script(message) => self.script_message(message),
            Message::OpenVaultReplace(query) => return self.open_vault_replace(query),
            Message::VaultReplace(message) => self.vault_replace_message(message),
            Message::CompletionPick(index) => self.accept_completion(Some(index)),
            Message::OpenInNewTab(path) => self.open_note_in_new_tab(&path),
            Message::ActivateTab(index) => {
                self.navigate(|ws, editor| ws.activate_tab(index, editor))
            }
            Message::CloseTab(index) => self.navigate(|ws, editor| ws.close_tab(index, editor)),
            Message::CycleTab(delta) => self.navigate(|ws, editor| ws.cycle_tab(delta, editor)),
            Message::CloseActiveTab => self.navigate(|ws, editor| match ws.tabs().active_index() {
                Some(index) => ws.close_tab(index, editor),
                None => Ok(()),
            }),
            Message::HistoryBack => self.navigate(Workspace::go_back),
            Message::HistoryForward => self.navigate(Workspace::go_forward),
            // Rozpracovaná poznámka se uloží; nepovede-li se to (konflikt), text jde do
            // záchranné kopie a okno se zeptá.
            Message::CloseRequested => return self.close_requested(),
            Message::DismissNotice => {
                // Totéž varování se po změně jiné volby v Nastavení už neukáže.
                if let Some(notice) = self.notice.take()
                    && let Some(window) = &mut self.settings
                {
                    window.dismissed.insert(notice);
                }
                // V Nastavení s hláškou zmizí i křížek, který mohl mít fokus.
                self.check_ring();
                return self.settings_effects();
            }
            // Shift+F6 posílá klávesnici dokola: editor → (pruh konfliktu s diskem) → strom →
            // pravý panel → editor (UX-04).
            Message::FocusTree if self.conflict_focus => {
                self.conflict_focus = false;
                self.focus_tree(None);
                return conflict::release_focus();
            }
            Message::FocusTree
                if self.conflict().is_some()
                    && !self.tree_has_focus()
                    && !self.panel_has_focus() =>
            {
                return self.focus_conflict();
            }
            Message::FocusTree => {
                if self.tree_has_focus() {
                    self.tree_focus = false;
                    if self.side_panel_shown(Area::RightPanel) {
                        self.focus_panel();
                    } else {
                        self.editor.request_focus();
                    }
                } else if self.panel_has_focus() {
                    self.leave_panel();
                } else {
                    self.panel_cursor = None;
                    self.focus_tree(None);
                }
            }
            Message::UndoTrash(path) => self.undo_trash(&path),
            Message::UndoListItem => {
                self.undo_removed_item();
                return self.settings_effects();
            }
            Message::Terminate => return self.terminate(),
            Message::RescueDiscard(path) => self.discard_rescue(&path),
        }
        Task::none()
    }

    /// Použije téma z načteného `theme.toml`; rozbitý soubor nesmí shodit ani přebarvit aplikaci,
    /// jen se ohlásí a platí dál předchozí téma.
    pub(super) fn apply_theme(&mut self, theme: Result<samar_theme::Theme, String>) {
        let before = self.theme_error.take();
        match theme {
            Ok(theme) => {
                self.ui_font = self.system_fonts.resolve(&theme.font.ui);
                self.editor_font = self.system_fonts.resolve(&theme.font.editor);
                let size = theme.font.size * self.zoom;
                self.editor.set_font(self.editor_font.font, size);
                if let Some(editor) = self
                    .workspace
                    .as_mut()
                    .and_then(Workspace::parked_editor_mut)
                {
                    editor.set_font(self.editor_font.font, size);
                }
                // Text editoru má hned nové barvy, okolí se do nich prolne (ADR 0057).
                let syntax = Some(style::syntax_colors(&theme, &self.formatting));
                self.theme = self.fade_theme(theme);
                self.editor.set_syntax(syntax);
                if let Some(editor) = self
                    .workspace
                    .as_mut()
                    .and_then(Workspace::parked_editor_mut)
                {
                    editor.set_syntax(syntax);
                }
            }
            Err(error) => self.theme_error = Some(error),
        }
        // Stará chyba souboru u volby vzhledu v Nastavení už neplatí.
        if before != self.theme_error
            && let (Some(before), Some(window)) = (before, &mut self.settings)
        {
            window.errors.retain(|_, error| *error != before);
        }
    }

    /// Po akci ve stromu, na panelu nebo v dialogu: běžící odpočet automatického ukládání se
    /// nezahodí bez uložení (#222), rozpracovaná poznámka se rovnou uloží.
    pub(super) fn settle_autosave(&mut self) {
        if self.autosave.is_pending() {
            self.save();
        } else {
            self.autosave.clear();
        }
    }

    /// Uloží rozpracovanou poznámku (je-li něco k uložení).
    fn save(&mut self) -> Saved {
        self.autosave.clear();
        let saved = match &mut self.workspace {
            Some(workspace) => workspace.save(&self.editor),
            None => Saved::Nothing,
        };
        // Uložený text nesmí zůstat ve slotu: obsluha signálu by zapsala starou verzi.
        if saved != Saved::No {
            rescue::forget_slot();
        }
        saved
    }

    /// Založí (nebo jen otevře neprázdný) vault; nově založený otevře na uvítací poznámce.
    fn create_vault(&mut self, path: &Path) -> Task<Message> {
        match samar_core::onboarding::create_vault(path) {
            Ok(welcome) => {
                let task = self.open_vault(path);
                if let Some(note) = welcome
                    && self.workspace.is_some()
                {
                    self.open_note(&note);
                }
                task
            }
            Err(error) => {
                self.notice = Some(format!("Vault nejde založit: {error}"));
                Task::none()
            }
        }
    }

    fn open_sample_vault(&mut self) -> Task<Message> {
        let Some(path) = samar_core::onboarding::sample_vault_path() else {
            self.notice = Some("Není známa domovská složka (HOME), ukázku nejde rozbalit.".into());
            return Task::none();
        };
        match samar_core::onboarding::install_sample_vault(&path) {
            Ok(_) => self.open_vault(&path),
            Err(error) => {
                self.notice = Some(format!("Ukázkový vault nejde rozbalit: {error}"));
                Task::none()
            }
        }
    }

    fn open_vault(&mut self, path: &Path) -> Task<Message> {
        // Rozpracovaná poznámka starého vaultu ani rozepsané vlastnosti se nesmí ztratit.
        self.commit_properties();
        if self.save() == Saved::No {
            self.notice = Some(
                "Rozpracovanou poznámku nejde uložit, vyřeš konflikt s diskem nebo chybu ukládání."
                    .into(),
            );
            return Task::none();
        }
        // Rozepsané volby Nastavení patří tomu, pro co byly psané, ne novému vaultu.
        self.flush_drafts(None);
        self.store_property_drafts();
        match Workspace::open_with(path, self.global_config.clone()) {
            Ok(workspace) => {
                let root = workspace.vault().root().to_owned();
                // Úklid historie (staré verze, historie smazaných poznámek, strop velikosti)
                // na pozadí, aby otevření vaultu nečekalo na procházení disku (#225).
                let vault = workspace.vault().clone();
                let settings = workspace.history_settings();
                let _ = std::thread::Builder::new()
                    .name("samar-history".into())
                    .spawn(move || {
                        let now = crate::clock::now();
                        samar_core::history::prune(&vault, settings, now);
                    });
                if !self.theme_override {
                    let theme_file = workspace.vault().theme_file();
                    self.theme_path = Some(theme_file);
                }
                self.recent.add(&root);
                self.save_recent();
                self.editor.load_text("");
                let (tx, rx) = mpsc::unbounded();
                self.index_options = workspace.index_options();
                let options = self.index_options.clone();
                self.indexer = Some(Indexer::spawn_with(
                    workspace.vault(),
                    options,
                    move |event| {
                        // Příjemce zanikl s předchozím vaultem, pak je odeslání zbytečné.
                        let _ = tx.unbounded_send(event);
                    },
                ));
                self.index_status = IndexStatus::Running(None);
                self.workspace = Some(workspace);
                if !self.theme_override {
                    self.reload_theme_file();
                }
                // Rozepsané vlastnosti a tagy patří starému vaultu: do stejně pojmenované
                // poznámky nového se nesmí zapsat. Musí předcházet otevírání poznámek.
                self.meta = meta::Meta::default();
                self.load_property_drafts();
                self.notice = None;
                self.menu = None;
                if self.prompt.take().is_some() {
                    self.editor.request_focus();
                }
                self.hover = None;
                self.drag = None;
                self.apply_vault_editor_mode();
                self.apply_vault_formatting();
                self.apply_vault_images();
                self.home = home::Home::default();
                self.saved_layout = None;
                self.restore_layout();
                self.load_keymap();
                self.load_bars();
                self.load_modules();
                self.apply_prefs();
                self.apply_start_views();
                self.settings_vault_opened();
                self.tasks = tasks::Tasks::default();
                self.load_tasks();
                self.calendar = daily::Calendar::default();
                self.refresh_calendar();
                if let Some(workspace) = &self.workspace {
                    self.time
                        .pomodoro
                        .set_settings(workspace.pomodoro_settings());
                }
                self.report_config_warnings();
                self.rescue_offered.clear();
                self.offer_rescue();
                // Co se ukáže po otevření, až jsou známé moduly a obnovené taby (ADR 0058).
                let start = self.apply_startup();
                Task::batch([Task::run(rx, Message::Index), start])
            }
            Err(error) => {
                self.recent.remove(path);
                self.save_recent();
                self.notice = Some(error.to_string());
                Task::none()
            }
        }
    }

    fn apply_index_event(&mut self, event: IndexEvent) {
        match event {
            IndexEvent::Progress(progress) => {
                self.index_status = IndexStatus::Running(Some(progress));
            }
            IndexEvent::Synced(report) => {
                self.index_status =
                    IndexStatus::Ready(report.added + report.updated + report.unchanged);
                self.reload_embeds();
                self.refresh_panel();
                self.refresh_tasks();
                self.refresh_pages();
                self.refresh_graph_if_open();
                self.refresh_home();
            }
            // Dílčí aktualizace po změně souboru nezdržuje: obnoví počet, embedy a pravý panel.
            IndexEvent::Updated(files) => {
                // Po založení nebo smazání poznámky se počet ve stavovém řádku musí změnit.
                if matches!(self.index_status, IndexStatus::Ready(_)) {
                    self.index_status = IndexStatus::Ready(files);
                }
                self.reload_embeds();
                self.refresh_panel();
                self.refresh_tasks();
                self.refresh_pages();
                self.refresh_graph_if_open();
                self.refresh_home();
            }
            IndexEvent::Found { id, hits } => self.search_found(id, hits),
            IndexEvent::Answered { id, answer } => self.index_answered(id, answer),
            IndexEvent::Failed(error) => self.index_status = IndexStatus::Failed(error),
        }
    }

    pub(super) fn open_note(&mut self, relative: &str) {
        // Příloha (obrázek, zvuk…) ze stromu nebo panelu se otevře v systému.
        if crate::system::is_foreign_file(relative) {
            self.open_foreign_file(relative);
            return;
        }
        self.commit_properties();
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        self.notice = workspace.open_note(relative, &mut self.editor).err();
        self.autosave.clear();
        self.request_embeds();
        self.refresh_panel();
        self.focus_active_editor();
    }

    /// Escape a šipky ovládají okno i z pole dotazu, které je bere; ostatní zkratky platí jen
    /// tehdy, když klávesu nezpracoval widget.
    fn key_pressed(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
        handled: bool,
    ) -> Task<Message> {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;
        if let Some(window) = &mut self.settings {
            window.ring.quiet = false;
        }
        // Enter nebo mezerník, který nahrávání zkratky z klávesnice spustil, se nenahraje.
        let started = handled && modifiers.is_empty() && focus_ring::activates(key);
        if !started && self.record_key(key, modifiers) {
            return Task::none();
        }
        if let Some(task) = self.settings_prompt_key(key, modifiers, handled) {
            return task;
        }
        // Tab v Nastavení přechází mezi prvky dřív, než by ho vzal strom nebo panel.
        if let Some(task) = self.settings_tab(key, modifiers) {
            return task;
        }
        // Zkratka Nastavení ho i zavře. Pole hledání nebo volby ji stihne zpracovat jako znak.
        if self.settings.is_some()
            && self.overlay.is_none()
            && keys::shortcut_of(key, modifiers).and_then(|shortcut| self.keymap.action(&shortcut))
                == Some("settings")
        {
            return self.settings_shortcut(handled);
        }
        if let Some(task) = self.conflict_key(key, modifiers, handled) {
            return task;
        }
        if !handled && let Some(task) = self.tree_key(key, modifiers) {
            return task;
        }
        if !handled && let Some(task) = self.panel_key(key, modifiers) {
            return task;
        }
        if !handled && let Some(task) = self.welcome_key(key, modifiers) {
            return task;
        }
        if let Some(task) = self.graph_key(key, modifiers) {
            return task;
        }
        if !handled && let Some(message) = self.board_key(key, modifiers) {
            return self.update(message);
        }
        let popup = self
            .completion
            .as_ref()
            .is_some_and(completion::Completion::is_visible);
        let plain = focus_ring::plain(modifiers);
        let overlay = match key {
            Key::Named(Named::ArrowUp) if popup && !handled => Some(Message::CompletionMove(-1)),
            Key::Named(Named::ArrowDown) if popup && !handled => Some(Message::CompletionMove(1)),
            Key::Named(Named::Enter | Named::Tab) if popup && !handled => {
                Some(Message::CompletionAccept)
            }
            Key::Named(Named::Escape) if self.form_menu && self.dialog_on_top() => {
                self.form_menu = false;
                self.form_epoch += 1;
                return Task::none();
            }
            Key::Named(Named::Escape) if self.editor_menu.is_some() => {
                Some(Message::CloseEditorMenu)
            }
            Key::Named(Named::Escape) if self.menu.is_some() => Some(Message::CloseMenu),
            Key::Named(Named::Escape) if self.prompt.is_some() && self.overlay.is_none() => {
                Some(Message::PromptCancel)
            }
            // Dotaz s tlačítky: Enter = zvýrazněné tlačítko (UX-04).
            Key::Named(Named::Enter)
                if !handled
                    && self.overlay.is_none()
                    && let Some(enter) = self.prompt_enter() =>
            {
                Some(match enter {
                    PromptEnter::Confirm => Message::PromptSubmit,
                    PromptEnter::Cancel => Message::PromptCancel,
                    PromptEnter::Retry => Message::PromptRetry,
                })
            }
            // Enter mimo pole a tlačítka dialogu ho potvrdí.
            Key::Named(Named::Enter)
                if !handled
                    && plain
                    && let Some(submit) = self.dialog_submit() =>
            {
                Some(submit)
            }
            // Šipky v Nastavení přepínají oddíly navigace (#306).
            Key::Named(Named::ArrowUp) if !handled && self.settings_navigable() => Some(
                Message::Settings(settings::SettingsMessage::MoveSection(-1)),
            ),
            Key::Named(Named::ArrowDown) if !handled && self.settings_navigable() => {
                Some(Message::Settings(settings::SettingsMessage::MoveSection(1)))
            }
            Key::Named(Named::Escape) if self.settings.is_some() && self.overlay.is_none() => {
                Some(Message::Settings(settings::SettingsMessage::Escape))
            }
            Key::Named(Named::Escape) if self.script_input.is_some() => {
                Some(Message::Script(scripts::ScriptMessage::Cancel))
            }
            Key::Named(Named::Escape) if self.meta_edit.is_some() => {
                Some(Message::MetaEdit(meta_edit::MetaEditMessage::Close))
            }
            Key::Named(Named::Escape) if self.importer.is_some() => {
                Some(Message::Import(importer::ImportMessage::Close))
            }
            Key::Named(Named::Escape) if self.template_dialog.is_some() => {
                Some(Message::Template(templates::TemplateMessage::Cancel))
            }
            Key::Named(Named::Escape) if self.task_dialog.is_some() => {
                Some(Message::TaskDialog(task_dialog::DialogMessage::Cancel))
            }
            Key::Named(Named::Escape) if popup => Some(Message::CompletionClose),
            // Systémové Zpět na Androidu přichází jako Escape: nejdřív zavře šuplík (#123).
            Key::Named(Named::Escape) if self.overlay.is_none() && self.mobile.drawer.is_some() => {
                Some(Message::Drawer(None))
            }
            Key::Named(Named::Escape) if self.overlay.is_none() && self.find.is_some() => {
                Some(Message::CloseFind)
            }
            Key::Named(Named::Escape) if self.overlay.is_none() => {
                Some(Message::Editor(Action::CollapseCursors))
            }
            Key::Named(Named::Escape) => Some(Message::OverlayClose),
            Key::Named(Named::ArrowUp) if !modifiers.alt() => Some(Message::OverlayMove(-1)),
            Key::Named(Named::ArrowDown) if !modifiers.alt() => Some(Message::OverlayMove(1)),
            _ => None,
        };
        if let Some(message) = overlay {
            return self.update(message);
        }
        if handled {
            return Task::none();
        }
        let action = keys::shortcut_of(key, modifiers)
            .and_then(|shortcut| self.keymap.action(&shortcut).map(str::to_owned));
        let in_tree = self.tree_has_focus();
        let Some(action) = action else {
            if matches!(key, Key::Named(Named::Space)) && plain {
                return self.typed(" ");
            }
            return self.tree_edit(key, modifiers);
        };
        // Zkratky vypnutých modulů nefungují.
        let message = self
            .action_enabled(&action)
            .then(|| keys::message(&action))
            .flatten();
        // Úprava textu zkratkou patří editoru jen tehdy, když má vstup (ne pole hledání).
        // Ze stromu ji zkratka editoru předá, v pravém panelu poznámku neupraví (UX-04).
        let beside = in_tree || self.panel_has_focus();
        let message = message.filter(|m| {
            let edits = matches!(m, Message::Editor(_))
                || (beside
                    && matches!(
                        m,
                        Message::Format(_)
                            | Message::Table(_)
                            | Message::TaskCommand(_)
                            | Message::InsertLink
                    ));
            if edits && in_tree && self.text_takes_keys() {
                self.focus_active_editor();
            }
            !(edits && self.editor.is_suspended())
        });
        let task = message.map_or_else(Task::none, |message| self.update(message));
        // Zkratka mohla dát klávesnici poli pod Nastavením (třeba hledání v poznámce).
        if self.settings.is_some() && !self.overlay_open() {
            return task.chain(iced::advanced::widget::operate(
                focus_ring::DialogFocus::keep(),
            ));
        }
        task
    }

    fn toggle_bookmark(&mut self, path: &str) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        self.notice = workspace.toggle_bookmark(path).err();
    }

    /// Přepne režim poznámky v aktivním panelu; ostatní poznámky zůstávají ve svém režimu.
    fn set_note_mode(&mut self, mode: EditorMode) {
        self.commit_properties();
        match &mut self.workspace {
            Some(workspace) => workspace.set_note_mode(mode, &mut self.editor),
            None => self.editor.set_mode(mode),
        }
    }

    /// Nastaví výchozí režim všech editorů (aktivního i odloženého v druhém panelu).
    fn set_editor_mode(&mut self, mode: EditorMode) {
        self.editor_mode = mode;
        self.editor.set_mode(mode);
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(Workspace::parked_editor_mut)
        {
            editor.set_mode(mode);
        }
    }

    /// Při otevření vaultu začnou editory ukazovat obrázky z tohoto vaultu.
    fn apply_vault_images(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        self.images = Some(workspace.image_loader());
        // Dlaždice map: síť jen s výslovným svolením v nastavení (ADR 0035).
        // Jen z globálního nastavení uživatele: cizí (sdílený) vault si síť nezapne sám.
        let (value, _) = workspace
            .layers()
            .global_value(&modules::map_network_setting());
        let network = value == samar_core::settings::Value::Bool(true);
        crate::editor_view::configure_tiles(crate::editor_view::tiles_dir(), network);
        let (value, _) = workspace
            .layers()
            .global_value(&settings::images_network_setting());
        crate::editor_view::configure_remote_images(
            crate::editor_view::remote_images_dir(),
            value == samar_core::settings::Value::Bool(true),
        );
        self.link_preview = workspace.link_preview();
        self.editor.set_images(self.images.clone());
        self.editor.set_preview_delay(self.link_preview);
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(Workspace::parked_editor_mut)
        {
            editor.set_images(self.images.clone());
            editor.set_preview_delay(self.link_preview);
        }
    }

    /// Při otevření vaultu převezme volby formátování z jeho `config.toml` a přebarví editory.
    fn apply_vault_formatting(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        self.formatting = workspace.formatting();
        let syntax = Some(self.syntax_colors());
        self.editor.set_syntax(syntax);
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(Workspace::parked_editor_mut)
        {
            editor.set_syntax(syntax);
        }
    }

    /// Při otevření vaultu převezme výchozí režim editoru z jeho `config.toml` a volby
    /// `[editor]` (odsazení, šířka řádku, prodleva automatického uložení).
    fn apply_vault_editor_mode(&mut self) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let mode = workspace.editor_mode();
        let (indent, line_width, autosave) = workspace.editor_options();
        let wrap = workspace.wrap_lines();
        let (numbers, _) = workspace.layers().value(&settings::line_numbers_setting());
        self.line_numbers = numbers == samar_core::settings::Value::Bool(true);
        if let Some(editor) = workspace.parked_editor_mut() {
            editor.set_indent_spaces(indent);
            editor.set_wrap(wrap);
        }
        self.editor.set_indent_spaces(indent);
        self.editor.set_wrap(wrap);
        self.line_width = line_width;
        self.autosave.set_delay(autosave);
        self.set_editor_mode(mode);
        self.apply_look_settings();
    }

    /// Načte zkratky vaultu; chyby v `[keys]` ohlásí upozorněním a platí výchozí zkratky.
    fn load_keymap(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let (mut overrides, mut warnings) = workspace.key_overrides();
        // Ručně zapsaná zkratka by jinak vzala třeba kopírování.
        overrides.retain(|action, text| {
            let reason = Shortcut::parse(text).and_then(|key| keys::reserved_reason(&key));
            if let Some(reason) = &reason {
                let name = self.action_label(action);
                warnings.push(format!(
                    "Zkratky: {reason} příkazu „{name}“, platí výchozí."
                ));
            }
            reason.is_none()
        });
        let (keymap, more) =
            Keymap::build_named(keys::DEFAULTS, &overrides, |id| self.action_label(id));
        warnings.extend(more);
        self.keymap = keymap;
        if !warnings.is_empty() && self.notice.is_none() {
            self.notice = Some(warnings.join(" "));
        }
    }

    fn open_note_in_new_tab(&mut self, relative: &str) {
        if self.is_dir(relative) {
            return;
        }
        self.navigate(|ws, editor| ws.open_note_in_new_tab(relative, editor));
    }

    /// Provede přepnutí poznámky nebo tabu; chyba (např. neuložitelná poznámka) jde do upozornění.
    fn navigate(
        &mut self,
        action: impl FnOnce(&mut Workspace, &mut EditorState) -> Result<(), String>,
    ) {
        self.commit_properties();
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        self.notice = action(workspace, &mut self.editor).err();
        self.editor_menu = None;
        self.autosave.clear();
        self.close_completion();
        self.request_embeds();
        self.refresh_panel();
        self.focus_active_editor();
    }

    /// Odebere vault ze seznamu naposledy otevřených. Soubory vaultu ani jeho připojení WebDAV
    /// se nemění. Otevřený vault odebrat nejde.
    pub(crate) fn forget_vault(&mut self, path: &Path) -> Result<(), String> {
        let real = samar_core::sync_connections::real_vault_path(path);
        if self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.vault().root() == real)
        {
            return Err("Vault je otevřený. Nejdřív otevři jiný, pak ho půjde odebrat.".to_owned());
        }
        let before = self.recent.clone();
        self.recent.remove(path);
        if let Some(file) = &self.recent_path
            && let Err(error) = self.recent.save(file)
        {
            self.recent = before;
            return Err(error.to_string());
        }
        Ok(())
    }

    fn save_recent(&mut self) {
        if let Some(path) = &self.recent_path
            && let Err(error) = self.recent.save(path)
        {
            self.notice = Some(error.to_string());
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let screen = self.inset_view();
        held::Keyboard::new(screen, Rc::clone(&self.held), self.key_filter()).into()
    }

    fn inset_view(&self) -> Element<'_, Message> {
        let screen = self.screen_view();
        if self.mobile.insets == iced::Padding::ZERO {
            return screen;
        }
        // Obsah se drží mimo systémové lišty a klávesnici, okraje mají barvu panelu.
        container(screen)
            .padding(self.mobile.insets)
            .style(|_| style::panel(&self.theme))
            .into()
    }

    /// Široké rozložení: levý panel | editor | pravý panel.
    fn wide_panes(&self) -> Element<'_, Message> {
        pane_grid(&self.panes, |_, area, _| {
            // Ořez: při vysouvání panelu je obsah chvíli užší, než by se vešel.
            let content = container(self.area_view(*area))
                .width(Length::Fill)
                .height(Length::Fill)
                .clip(true);
            let area = *area;
            pane_grid::Content::new(content).style(move |_| match area {
                Area::LeftPanel | Area::RightPanel => style::side_panel(&self.theme),
                _ => style::panel(&self.theme),
            })
        })
        .spacing(1)
        // Během vysouvání panel začíná na nulové šířce.
        .min_size(if self.look.panel.is_some() {
            0.0
        } else {
            MIN_PANEL_WIDTH
        })
        .on_resize(SPLIT_GRAB_LEEWAY, Message::Resized)
        .style(|_| style::splits(&self.theme))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn screen_view(&self) -> Element<'_, Message> {
        let panes: Element<'_, Message> = if self.mobile.compact() {
            self.compact_view()
        } else if self.workspace.is_none() {
            // Bez vaultu jen uvítání: boční panely a lišty by byly prázdné (UX-02).
            self.welcome_screen()
        } else {
            // Lišta úprav je s myší nad editorem (`view`), na dotykovém displeji velká dole.
            let edit_bar = if self.touch_ui() {
                self.touch_edit_bar()
            } else {
                None
            };
            column![]
                .push(self.wide_panes())
                .push(edit_bar)
                .height(Length::Fill)
                .into()
        };
        // Překryvné okno je vždy druhá vrstva nad panely: kořen stromu widgetů zůstává stejný,
        // takže otevření nabídky nebo palety nezahodí stav panelů (posun stromu, seznamů, UX-44).
        let overlay: Option<Element<'_, Message>> = if let Some(menu) = &self.editor_menu {
            Some(self.editor_menu_view(menu))
        } else if let Some(path) = &self.menu {
            Some(self.tree_menu_view(path))
        } else if let Some(overlay) = &self.overlay {
            Some(self.overlay_view(overlay))
        } else if let Some(prompt) = &self.prompt {
            Some(self.prompt_view(prompt))
        } else if let Some(dialog) = &self.template_dialog {
            Some(self.template_dialog_view(dialog))
        } else if let Some(dialog) = &self.script_input {
            Some(self.script_input_view(dialog))
        } else if let Some(dialog) = &self.meta_edit {
            Some(self.meta_edit_view(dialog))
        } else if let Some(dialog) = &self.importer {
            Some(self.importer_view(dialog))
        } else {
            self.task_dialog
                .as_ref()
                .map(|dialog| self.task_dialog_view(dialog))
        };
        // Nabídka nebo dialog při otevření krátce dojede na své místo, zavřený ještě dobíhá
        // (ADR 0057).
        let overlay = overlay.map(|overlay| -> Element<'_, Message> {
            crate::motion::Appear::new(
                overlay,
                crate::motion::AppearStyle {
                    cover: None,
                    slide: 8.0,
                },
                self.look.short(),
            )
            .into()
        });
        let overlay = overlay.or_else(|| self.closing_view());
        // Nastavení je dialog nad ztmavenou aplikací, v malém okně ji zakryje celou (#306);
        // ostatní dialogy a nabídky jsou nad ním.
        let settings = self
            .settings
            .as_ref()
            .map(|window| self.settings_view(window));
        stack![panes].push(settings).push(overlay).into()
    }
}

/// Odstup dávek zvýraznění dlouhé poznámky.
const HIGHLIGHT_STEP: Duration = Duration::from_millis(20);

/// Pravidelné tikání pro kontrolu automatického ukládání. Iced bez `tokio` ani `smol` nemá
/// časovač, proto tiká vlastní vlákno, které skončí, jakmile subscription zanikne.
fn ticks(interval: &Duration) -> impl Stream<Item = Message> + use<> {
    let interval = *interval;
    stream::channel(1, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded();
        std::thread::spawn(move || {
            while tx.unbounded_send(Instant::now()).is_ok() {
                std::thread::sleep(interval);
            }
        });
        while let Some(now) = rx.next().await {
            if output.send(Message::Tick(now)).await.is_err() {
                break;
            }
        }
    })
}

/// Dialog pro výběr složky vaultu; `None`, když ho uživatel zavře bez výběru.
async fn pick_folder() -> Option<PathBuf> {
    crate::dialogs::pick_folder("Otevřít složku jako vault").await
}

/// Dialog pro výběr složky nového vaultu (prázdná dostane uvítací poznámku).
async fn pick_new_folder() -> Option<PathBuf> {
    crate::dialogs::pick_folder("Vybrat složku pro nový vault").await
}

/// Levý panel | editor | pravý panel (pojmy podle interního glosáře).
fn layout() -> pane_grid::Configuration<Area> {
    pane_grid::Configuration::Split {
        axis: pane_grid::Axis::Vertical,
        ratio: LEFT_RATIO,
        a: Box::new(pane_grid::Configuration::Pane(Area::LeftPanel)),
        b: Box::new(pane_grid::Configuration::Split {
            axis: pane_grid::Axis::Vertical,
            ratio: EDITOR_RATIO,
            a: Box::new(pane_grid::Configuration::Pane(Area::Editor)),
            b: Box::new(pane_grid::Configuration::Pane(Area::RightPanel)),
        }),
    }
}

/// Proud zpráv o změně souboru tématu; watcher žije, dokud běží tento stream.
fn watch_theme((own, shared): &(PathBuf, Option<PathBuf>)) -> impl Stream<Item = Message> + use<> {
    let (own, shared) = (own.clone(), shared.clone());
    stream::channel(4, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded();
        let files: Vec<PathBuf> = [own.clone()].into_iter().chain(shared.clone()).collect();
        let watcher = samar_core::watch_files(&files, move || {
            let theme = samar_theme::Theme::load_layered(shared.as_deref(), &own);
            // Příjemce zanikl spolu se subscription, pak je odeslání zbytečné.
            let _ = tx.unbounded_send(theme.map_err(|error: ThemeError| error.to_string()));
        });
        let _watcher = match watcher {
            Ok(watcher) => watcher,
            Err(error) => {
                let error = ThemeError::from(error).to_string();
                let _ = output.send(Message::ThemeReloaded(Err(error))).await;
                return;
            }
        };
        while let Some(theme) = rx.next().await {
            if output.send(Message::ThemeReloaded(theme)).await.is_err() {
                break;
            }
        }
    })
}

/// Proud změn souborů nastavení; watcher žije, dokud běží tento stream.
#[expect(
    clippy::ptr_arg,
    reason = "`Subscription::run_with` vyžaduje `fn(&D)` pro `D = Vec<PathBuf>`"
)]
fn watch_config(files: &Vec<PathBuf>) -> impl Stream<Item = Message> + use<> {
    let files = files.clone();
    stream::channel(4, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded();
        let watcher = samar_core::watch_files(&files, move || {
            let _ = tx.unbounded_send(());
        });
        let Ok(_watcher) = watcher else {
            return;
        };
        while rx.next().await.is_some() {
            if output.send(Message::ConfigChanged).await.is_err() {
                break;
            }
        }
    })
}

/// Proud změn ve vaultu z jiných programů; watcher žije, dokud běží tento stream.
#[expect(
    clippy::ptr_arg,
    reason = "`Subscription::run_with` vyžaduje `fn(&D)` pro `D = PathBuf`"
)]
fn watch_vault(root: &PathBuf) -> impl Stream<Item = Message> + use<> {
    let root = root.clone();
    stream::channel(16, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded();
        let watcher = samar_core::Vault::open(&root).and_then(|vault| {
            samar_core::watch(&vault, move |events| {
                // Příjemce zanikl spolu se subscription, pak je odeslání zbytečné.
                let _ = tx.unbounded_send(events);
            })
        });
        let _watcher = match watcher {
            Ok(watcher) => watcher,
            Err(error) => {
                log_watch_failure(&error);
                return;
            }
        };
        while let Some(events) = rx.next().await {
            if output.send(Message::VaultEvents(events)).await.is_err() {
                break;
            }
        }
    })
}

fn log_watch_failure(error: &samar_core::VaultError) {
    eprintln!("Sledování vaultu selhalo: {error}");
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const SAMPLE: &str = "# Samar\n\nPříliš žluťoučký kůň úpěl ďábelské ódy.\n\nPoznámky v Markdownu, nativně a rychle.";

    fn panels(configuration: &pane_grid::Configuration<Area>, out: &mut Vec<Area>) {
        match configuration {
            pane_grid::Configuration::Split { a, b, .. } => {
                panels(a, out);
                panels(b, out);
            }
            pane_grid::Configuration::Pane(area) => out.push(*area),
        }
    }

    #[test]
    fn layout_is_files_editor_side_in_order() {
        let mut found = Vec::new();
        panels(&layout(), &mut found);
        assert_eq!(found, [Area::LeftPanel, Area::Editor, Area::RightPanel]);
    }

    pub(crate) fn vault_dir(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    pub(crate) fn app() -> Samar {
        let mut app = Samar::with_theme_path(None, "").0;
        // Bez animací: panel se skryje hned a téma se nepřelívá, jako dřív (testy animací si
        // je zapnou samy).
        app.look.reduce_system = true;
        // Testy se serverem nemluví: plán po uložení připojení si zapne jen test, který ho zkouší.
        app.sync.quiet_save = true;
        app
    }

    #[test]
    fn a_vault_can_be_forgotten_unless_it_is_open() {
        let (open, other) = (vault_dir(&[("a.md", "A")]), vault_dir(&[("b.md", "B")]));
        let state = tempfile::tempdir().unwrap();
        let mut app = app();
        app.recent_path = Some(state.path().join("recent-vaults.toml"));
        let _ = app.update(Message::OpenVault(other.path().to_owned()));
        let _ = app.update(Message::OpenVault(open.path().to_owned()));
        assert_eq!(app.recent.paths().len(), 2);
        assert!(
            app.forget_vault(open.path())
                .unwrap_err()
                .contains("otevřený")
        );
        app.forget_vault(other.path()).unwrap();
        let open_root = fs::canonicalize(open.path()).unwrap();
        assert_eq!(app.recent.paths(), [open_root.as_path()]);
        let saved = RecentVaults::load(app.recent_path.as_deref().unwrap()).unwrap();
        assert_eq!(saved.paths(), [open_root.as_path()]);
        assert!(other.path().join("b.md").exists(), "soubory zůstanou");
    }

    fn type_text(app: &mut Samar, text: &str) {
        let _ = app.update(Message::Editor(Action::Insert(text.into())));
    }

    #[test]
    fn opening_a_vault_lists_notes_remembers_it_and_names_the_window() {
        let dir = vault_dir(&[("Úvod.md", "ahoj"), ("Projekty/Samar.md", "x")]);
        let mut app = app();
        assert_eq!(app.title(), "Samar");

        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let workspace = app.workspace.as_ref().unwrap();
        let rows: Vec<_> = workspace.rows().iter().map(|r| r.path.as_str()).collect();
        assert_eq!(rows, ["Projekty", "Úvod.md"]);
        assert_eq!(app.recent.paths().len(), 1);
        assert!(app.title().starts_with("Samar — "));

        app.open_note("Úvod.md");
        assert_eq!(app.editor.editor().text(), "ahoj");
        assert!(app.title().ends_with("— Úvod.md"));
        type_text(&mut app, "x");
        assert!(app.title().ends_with("— Úvod.md*"));
    }

    #[test]
    fn autosave_writes_only_after_the_quiet_period() {
        let dir = vault_dir(&[("a.md", "")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        let file = dir.path().join("a.md");

        type_text(&mut app, "Příliš žluťoučký kůň");
        assert!(app.autosave.is_pending());
        let _ = app.update(Message::Tick(Instant::now()));
        assert_eq!(fs::read_to_string(&file).unwrap(), "", "příliš brzy");

        let _ = app.update(Message::Tick(Instant::now() + Duration::from_secs(2)));
        assert_eq!(fs::read_to_string(&file).unwrap(), "Příliš žluťoučký kůň");
        assert!(!app.autosave.is_pending());
        assert!(!app.title().ends_with('*'));
    }

    #[test]
    fn a_spelling_fix_from_the_menu_is_autosaved() {
        let dir = vault_dir(&[("a.md", "Je to chiba.")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        let file = dir.path().join("a.md");

        let _ = app.update(Message::SpellFix(0, 6..11, "chyba".to_owned()));
        assert!(app.autosave.is_pending());
        let _ = app.update(Message::Tick(Instant::now() + Duration::from_secs(2)));
        assert_eq!(fs::read_to_string(&file).unwrap(), "Je to chyba.");
    }

    #[test]
    fn suggestions_of_an_older_spelling_run_are_dropped() {
        let dir = vault_dir(&[("a.md", "Je to chiba.")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        let old = spell::SpellResult::for_test(app.spell_run, "a.md", "Je to chiba.");
        let _ = app.update(Message::LearnWord("chiba".to_owned()));
        let _ = app.update(Message::Spelled(old));
        assert!(!app.editor.has_misspellings());

        let new = spell::SpellResult::for_test(app.spell_run, "a.md", "Je to chiba.");
        let _ = app.update(Message::Spelled(new));
        assert!(app.editor.has_misspellings());
    }

    #[test]
    fn losing_focus_saves_immediately() {
        let dir = vault_dir(&[("a.md", "")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        let file = dir.path().join("a.md");

        type_text(&mut app, "WW");
        assert!(app.autosave.is_pending());
        let _ = app.update(Message::FocusLost);
        assert_eq!(fs::read_to_string(&file).unwrap(), "WW");
        assert!(!app.autosave.is_pending());
    }

    #[test]
    fn closing_the_window_flushes_unsaved_text() {
        let dir = vault_dir(&[("a.md", "")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        type_text(&mut app, "rozepsáno");
        let _ = app.update(Message::CloseRequested);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "rozepsáno"
        );
    }

    #[test]
    fn conflict_pauses_autosave_keeps_a_rescue_copy_and_close_asks() {
        let dir = vault_dir(&[("a.md", "1")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        type_text(&mut app, "moje ");
        fs::write(dir.path().join("a.md"), "cizí").unwrap();
        let _ = app.update(Message::VaultEvents(vec![VaultEvent {
            kind: samar_core::EventKind::Modified,
            path: "a.md".into(),
        }]));

        type_text(&mut app, "víc ");
        assert!(
            !app.autosave.is_pending(),
            "konflikt nesmí spustit autosave"
        );
        // Během konfliktu se rozpracovaný text průběžně zapisuje do záchranné kopie.
        let _ = app.update(Message::Tick(Instant::now()));
        let vault = app.workspace.as_ref().unwrap().vault().clone();
        let typed = app.editor.editor().text();
        assert_eq!(
            samar_core::rescue::read(&vault, "a.md"),
            Some(typed.clone())
        );

        // Zavření se zeptá, druhé zavření text nezahodí.
        let _ = app.update(Message::CloseRequested);
        assert_eq!(app.prompt, Some(Prompt::ConfirmClose));
        let _ = app.update(Message::CloseRequested);
        assert_eq!(app.prompt, Some(Prompt::ConfirmClose));
        assert_eq!(fs::read_to_string(dir.path().join("a.md")).unwrap(), "cizí");
        let _ = app.update(Message::PromptCancel);
        assert_eq!(app.prompt, None);

        let _ = app.update(Message::Resolve(Resolution::LoadFromDisk));
        assert_eq!(app.editor.editor().text(), "cizí");
        assert!(!app.workspace.as_ref().unwrap().is_dirty(&app.editor));
    }

    #[test]
    fn overwriting_the_disk_keeps_the_foreign_version_in_history() {
        let dir = vault_dir(&[("a.md", "1")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        type_text(&mut app, "moje ");
        fs::write(dir.path().join("a.md"), "cizí verze").unwrap();
        let _ = app.update(Message::VaultEvents(vec![VaultEvent {
            kind: samar_core::EventKind::Modified,
            path: "a.md".into(),
        }]));
        let _ = app.update(Message::Resolve(Resolution::OverwriteDisk));
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            app.editor.editor().text()
        );
        let vault = app.workspace.as_ref().unwrap().vault().clone();
        let versions = samar_core::history::snapshots(&vault, "a.md");
        assert!(
            versions.iter().any(|v| v.read().unwrap() == "cizí verze"),
            "{versions:?}"
        );
    }

    #[test]
    fn a_rescue_copy_is_offered_after_opening_the_vault_and_restored() {
        let dir = vault_dir(&[("a.md", "na disku"), (".samar/rescue/a.md", "zachráněno")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert_eq!(
            app.prompt,
            Some(Prompt::Rescue {
                path: "a.md".into(),
                more: 0
            })
        );
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(app.prompt, None, "obnovená kopie se nesmí nabízet znovu");
        assert_eq!(app.editor.editor().text(), "zachráněno");
        assert!(app.workspace.as_ref().unwrap().is_dirty(&app.editor));
        // Po uložení záchranná kopie zmizí.
        let _ = app.update(Message::SaveNow);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "zachráněno"
        );
        assert!(!dir.path().join(".samar/rescue/a.md").exists());
    }

    #[test]
    fn a_stale_rescue_copy_equal_to_the_disk_is_dropped_and_a_restore_keeps_the_disk_version() {
        let dir = vault_dir(&[
            ("a.md", "stejné"),
            ("b.md", "na disku"),
            (".samar/rescue/a.md", "stejné"),
            (".samar/rescue/b.md", "zachráněno"),
        ]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(!dir.path().join(".samar/rescue/a.md").exists());
        assert_eq!(
            app.prompt,
            Some(Prompt::Rescue {
                path: "b.md".into(),
                more: 0
            })
        );
        let _ = app.update(Message::PromptSubmit);
        let vault = app.workspace.as_ref().unwrap().vault().clone();
        let versions = samar_core::history::snapshots(&vault, "b.md");
        assert!(versions.iter().any(|v| v.read().unwrap() == "na disku"));
    }

    #[cfg(unix)]
    #[test]
    fn a_rescue_copy_for_a_symlinked_note_is_ignored() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("tajne.md"), "mimo vault").unwrap();
        let dir = vault_dir(&[(".samar/rescue/odkaz.md", "x")]);
        std::os::unix::fs::symlink(outside.path().join("tajne.md"), dir.path().join("odkaz.md"))
            .unwrap();
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert_eq!(app.prompt, None);
        assert!(!dir.path().join(".samar/rescue/odkaz.md").exists());
        assert!(!dir.path().join(".samar/history").exists());
    }

    #[test]
    fn a_discarded_rescue_copy_stays_in_history() {
        let dir = vault_dir(&[("a.md", "na disku"), (".samar/rescue/a.md", "zachráněno")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::RescueDiscard("a.md".into()));
        assert_eq!(app.prompt, None);
        assert!(!dir.path().join(".samar/rescue/a.md").exists());
        let vault = app.workspace.as_ref().unwrap().vault().clone();
        let versions = samar_core::history::snapshots(&vault, "a.md");
        assert_eq!(versions[0].read().unwrap(), "zachráněno");
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "na disku"
        );
    }

    #[test]
    fn terminating_saves_the_open_note() {
        let dir = vault_dir(&[("a.md", "")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        type_text(&mut app, "před SIGTERM");
        let _ = app.update(Message::Terminate);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "před SIGTERM"
        );
    }

    #[test]
    fn focus_loss_saves_even_without_a_running_countdown() {
        let dir = vault_dir(&[("a.md", "")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("a.md");
        type_text(&mut app, "bez odpočtu");
        app.autosave.clear();
        let _ = app.update(Message::FocusLost);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "bez odpočtu"
        );
    }

    #[test]
    fn a_tree_action_saves_the_pending_text_instead_of_dropping_the_countdown() {
        let (dir, mut app) = open_vault_with(&[("a.md", ""), ("b.md", "b"), ("P/c.md", "c")]);
        app.open_note("a.md");
        type_text(&mut app, "rozepsáno");
        assert!(app.autosave.is_pending());
        drag(&mut app, "b.md", "P");
        assert!(dir.path().join("P/b.md").is_file());
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "rozepsáno"
        );
    }

    #[test]
    fn vault_theme_overrides_the_default_and_a_broken_one_is_reported() {
        let dir = vault_dir(&[(".samar/theme.toml", "[colors]\nfg = \"#123456\"\n")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert_eq!(
            app.theme.colors.fg,
            samar_theme::Rgba::rgb(0x12, 0x34, 0x56)
        );

        fs::write(
            dir.path().join(".samar/theme.toml"),
            "[colors]\nfg = \"nesmysl\"\n",
        )
        .unwrap();
        let _ = app.update(Message::ThemeReloaded(
            samar_theme::Theme::load(&dir.path().join(".samar/theme.toml"))
                .map_err(|e| e.to_string()),
        ));
        assert!(app.theme_error.is_some());
        assert_eq!(
            app.theme.colors.fg,
            samar_theme::Rgba::rgb(0x12, 0x34, 0x56)
        );
    }

    #[test]
    fn the_editor_takes_the_vault_theme_colors_even_while_the_theme_fades_in() {
        let dir = vault_dir(&[
            (".samar/theme.toml", "preset = \"ufo\"\n"),
            ("a.md", "# Nadpis\n"),
        ]);
        let mut app = app();
        // S animacemi: okolí se do tématu vaultu teprve prolíná, editor ho má mít hned.
        app.look.reduce_system = false;
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let ufo = samar_theme::Theme::preset("ufo").unwrap();
        let expected = style::syntax_colors(&ufo, &app.formatting);
        assert_eq!(app.editor.syntax(), Some(expected));
        // Nadpis nezůstal v barvě tématu Default (tmavý na tmavém pozadí UFO).
        assert_eq!(
            expected.heading,
            style::color(ufo.colors.heading),
            "nadpis UFO má sám dost kontrastu"
        );
        assert_eq!(app.fresh_editor().syntax(), Some(expected));
    }

    #[test]
    fn unusable_vault_is_reported_and_forgotten() {
        let mut app = app();
        let missing = std::env::temp_dir().join("samar-neexistuje-xyz");
        app.recent.add(&missing);
        let _ = app.update(Message::OpenVault(missing.clone()));
        assert!(app.workspace.is_none());
        assert!(app.notice.is_some());
        assert!(app.recent.paths().is_empty());
    }

    #[test]
    fn command_line_file_opens_its_folder_as_vault_and_the_note() {
        let dir = vault_dir(&[("Základy.md", "# Základy"), ("jiná.md", "")]);
        let mut app = app();
        let _ = app.open_from_argument(&dir.path().join("Základy.md"));
        assert_eq!(app.editor.editor().text(), "# Základy");
        assert_eq!(app.workspace.as_ref().unwrap().rows().len(), 2);

        let mut other = self::app();
        let _ = other.open_from_argument(dir.path());
        assert!(other.workspace.as_ref().unwrap().note().is_none());
    }

    /// Vykreslí okno s otevřeným vaultem bez displeje a uloží ho do `docs/screenshots/okno.png`
    /// (existující soubor porovná). Spuštění: `cargo test -p samar-app -- --ignored screenshot`.
    #[test]
    #[ignore = "generuje screenshot do docs/"]
    fn screenshot() {
        // Složka s čitelným názvem, ať je na snímku hezké jméno vaultu.
        let temp = vault_dir(&[("Poznámky/Základy.md", SAMPLE)]);
        let root = temp.path().join("Poznámky");
        for name in ["Denní/2026-10-23.md", "Projekty/Samar.md", "Úkoly.md"] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().expect("složka")).expect("složka");
            fs::write(path, "").expect("soubor");
        }
        let mut app = app();
        let _ = app.update(Message::OpenVault(root));
        app.open_note("Základy.md");
        let mut ui = iced_test::Simulator::with_size(
            Settings::default(),
            Size::new(1280.0, 800.0),
            app.view(),
        );
        let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/screenshots/okno.png"
        );
        fs::create_dir_all(Path::new(path).parent().expect("složka")).expect("složka");
        assert!(snapshot.matches_image(path).expect("uložení selhalo"));
    }

    /// Vykreslí poznámku s matematikou bez displeje do souboru z `SAMAR_SHOT` (soubor nesmí
    /// existovat, jinak se jen porovná). Spuštění:
    /// `SAMAR_SHOT=/cesta/snimek.png cargo test -p samar-app -- --ignored math_screenshot`.
    #[test]
    #[ignore = "ruční vizuální kontrola, píše screenshot"]
    fn math_screenshot() {
        let path = std::env::var("SAMAR_SHOT").expect("nastav SAMAR_SHOT");
        let text = include_str!("../../../fixtures/vault/Matematika.md");
        let (_dir, mut app) = open_vault_with(&[("Matematika.md", text)]);
        app.open_note("Matematika.md");
        // Okno posílá rozměr editoru při překreslení, simulátor ne.
        let _ = app.update(Message::Editor(Action::Resize(Size::new(650.0, 840.0))));
        let shot = |app: &Samar, path: &str| {
            let mut ui = iced_test::Simulator::with_size(
                Settings::default(),
                Size::new(1100.0, 900.0),
                app.view(),
            );
            let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
            assert!(snapshot.matches_image(path).expect("uložení selhalo"));
        };
        shot(&app, &path);
        // Kurzor v bloku: ukáže se zdroj `$$…$$`.
        let _ = app.update(Message::Editor(Action::GotoLine(7)));
        shot(&app, &path.replace(".png", "-zdroj.png"));
        // Kurzor na řádku s inline vzorci: ukáže se jejich zdroj.
        let _ = app.update(Message::Editor(Action::GotoLine(2)));
        shot(&app, &path.replace(".png", "-zdroj-inline.png"));
    }

    /// Vykreslí poznámku s diagramy mermaid bez displeje do souboru z `SAMAR_SHOT` (soubor nesmí
    /// existovat, jinak se jen porovná). Další snímky mají za příponou `-<číslo>`. Spuštění:
    /// `SAMAR_SHOT=/cesta/snimek.png cargo test -p samar-app -- --ignored mermaid_screenshot`.
    #[test]
    #[ignore = "ruční vizuální kontrola, píše screenshot"]
    fn mermaid_screenshot() {
        let path = std::env::var("SAMAR_SHOT").expect("nastav SAMAR_SHOT");
        let text = include_str!("../../../fixtures/vault/Mermaid.md");
        let (_dir, mut app) = open_vault_with(&[("Mermaid.md", text)]);
        app.open_note("Mermaid.md");
        let _ = app.update(Message::Editor(Action::Resize(Size::new(590.0, 900.0))));
        for (n, line) in [0usize, 18, 40, 58, 100].into_iter().enumerate() {
            let _ = app.update(Message::Editor(Action::GotoLine(line)));
            let mut ui = iced_test::Simulator::with_size(
                Settings::default(),
                Size::new(1300.0, 900.0),
                app.view(),
            );
            let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
            let target = path.replace(".png", &format!("-{}.png", n + 1));
            assert!(snapshot.matches_image(target).expect("uložení selhalo"));
        }
    }

    /// Snímky bloků `columns`, `timeline` a `statblock` (jako `mermaid_screenshot`).
    #[test]
    #[ignore = "ruční vizuální kontrola, píše screenshot"]
    fn blocks_screenshot() {
        let path = std::env::var("SAMAR_SHOT").expect("nastav SAMAR_SHOT");
        let text = include_str!("../../../fixtures/vault/Další bloky.md");
        let (_dir, mut app) = open_vault_with(&[("Další bloky.md", text)]);
        app.open_note("Další bloky.md");
        let _ = app.update(Message::Editor(Action::Resize(Size::new(760.0, 900.0))));
        for (n, line) in [0usize, 24].into_iter().enumerate() {
            let _ = app.update(Message::Editor(Action::GotoLine(line)));
            let mut ui = iced_test::Simulator::with_size(
                Settings::default(),
                Size::new(1300.0, 900.0),
                app.view(),
            );
            let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
            let target = path.replace(".png", &format!("-{}.png", n + 1));
            assert!(snapshot.matches_image(target).expect("uložení selhalo"));
        }
    }

    /// Snímky grafu a radaru (data se vloží přímo, bez indexu).
    #[test]
    #[ignore = "ruční vizuální kontrola, píše screenshot"]
    fn graph_screenshot() {
        let path = std::env::var("SAMAR_SHOT").expect("nastav SAMAR_SHOT");
        let (_dir, mut app) = open_vault_with(&[("A.md", "a")]);
        let _ = app.update(Message::OpenGraphView);
        let folders = ["Projekty", "Nápady", "Deník"];
        let tags = ["projekt", "nápad", "deník"];
        let priorities = ["high", "2", "low", ""];
        let pages: Vec<samar_index::PageInfo> = (0..48)
            .map(|i| samar_index::PageInfo {
                path: format!("{}/Poznámka {i}.md", folders[i % 3]),
                title: format!("Poznámka {i}"),
                mtime_ns: 0,
                size: 1,
                tags: vec![tags[i % 3].to_owned()],
                props: vec![("priority".to_owned(), priorities[i % 4].to_owned())],
            })
            .collect();
        let links: Vec<(String, String)> = (1..48)
            .flat_map(|i| {
                let a = pages[i].path.clone();
                [
                    (a.clone(), pages[(i * 7) % i].path.clone()),
                    (a, pages[i - 1].path.clone()),
                ]
            })
            .collect();
        app.graph.set_pages(pages);
        app.graph.set_links(links);
        for (n, mode) in [graph::Mode::Global, graph::Mode::Radar]
            .into_iter()
            .enumerate()
        {
            app.graph.update(graph::GraphMessage::Mode(mode));
            for _ in 0..200 {
                app.graph.tick();
            }
            let mut ui = iced_test::Simulator::with_size(
                Settings::default(),
                Size::new(1300.0, 900.0),
                app.view(),
            );
            let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
            let target = path.replace(".png", &format!("-{}.png", n + 1));
            assert!(snapshot.matches_image(target).expect("uložení selhalo"));
        }
    }

    /// Snímky plátna, kresby Excalidraw, diagramu draw.io, PDF a EPUBu.
    #[test]
    #[ignore = "ruční vizuální kontrola, píše screenshot"]
    fn docs_screenshot() {
        let path = std::env::var("SAMAR_SHOT").expect("nastav SAMAR_SHOT");
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vault");
        let dir = vault_dir(&[
            ("README.md", "# Samar\nPoznámkový nástroj."),
            ("Základy.md", "Základy práce."),
        ]);
        let files = [
            "Plátno.canvas",
            "Kresby/Architektura.excalidraw.md",
            "Kresby/Vývojový diagram.excalidraw.md",
            "Kresby/Diagram.drawio",
            "Dokumenty/Ukazka.pdf",
            "Dokumenty/Ukázka.epub",
        ];
        for file in files {
            let target = dir.path().join(file);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(format!("{root}/{file}"), target).unwrap();
        }
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        for (n, file) in files.iter().enumerate() {
            let _ = app.update(Message::OpenNote((*file).into()));
            if let Some(docs::Content::Pdf(state)) = app.docs.docs.get_mut(*file) {
                let page = state.pdf.render(0, 700.0).expect("strana");
                state.image = Some(docs::PdfImage {
                    page: 0,
                    zoom: 1.0,
                    size: Size::new(page.width as f32, page.height as f32),
                    handle: iced::widget::image::Handle::from_rgba(
                        page.width,
                        page.height,
                        page.rgba,
                    ),
                });
            }
            let mut ui = iced_test::Simulator::with_size(
                Settings::default(),
                Size::new(1300.0, 800.0),
                app.view(),
            );
            let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
            let target = path.replace(".png", &format!("-{}.png", n + 1));
            assert!(snapshot.matches_image(target).expect("uložení selhalo"));
        }
    }

    /// Snímky kompaktního (mobilního) rozložení: editor a vysunutý levý šuplík.
    #[test]
    #[ignore = "ruční vizuální kontrola, píše screenshot"]
    fn mobile_screenshot() {
        let path = std::env::var("SAMAR_SHOT").expect("nastav SAMAR_SHOT");
        let text = include_str!("../../../fixtures/vault/Základy.md");
        let (_dir, mut app) = open_vault_with(&[
            ("Základy.md", text),
            ("Projekty/Samar.md", "# Samar"),
            ("Nápady.md", "- jedna"),
        ]);
        app.open_note("Základy.md");
        let size = Size::new(420.0, 860.0);
        let _ = app.update(Message::WindowSized(size));
        let _ = app.update(Message::Editor(Action::Resize(Size::new(420.0, 760.0))));
        for (n, drawer) in [None, Some(mobile::Side::Left)].into_iter().enumerate() {
            let _ = app.update(Message::Drawer(drawer));
            let mut ui = iced_test::Simulator::with_size(Settings::default(), size, app.view());
            let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
            let target = path.replace(".png", &format!("-{}.png", n + 1));
            assert!(snapshot.matches_image(target).expect("uložení selhalo"));
        }
    }

    fn open_vault_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(files);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        (dir, app)
    }

    /// Stisk a uvolnění tlačítka myši na řádku `path`.
    fn click(app: &mut Samar, path: &str) {
        let _ = app.update(Message::HoverEnter(path.into()));
        let _ = app.update(Message::DragStart(path.into()));
        let _ = app.update(Message::PointerReleased);
    }

    /// Tažení z řádku `from` na řádek `to` (`""` = kořen).
    fn drag(app: &mut Samar, from: &str, to: &str) {
        let _ = app.update(Message::HoverEnter(from.into()));
        let _ = app.update(Message::DragStart(from.into()));
        let _ = app.update(Message::HoverLeave(from.into()));
        let _ = app.update(Message::HoverEnter(to.into()));
        let _ = app.update(Message::PointerReleased);
    }

    #[test]
    fn clicking_a_folder_toggles_it_and_clicking_a_note_opens_it() {
        let (_dir, mut app) = open_vault_with(&[("P/a.md", "obsah")]);
        click(&mut app, "P");
        assert!(app.workspace.as_ref().unwrap().is_expanded("P"));
        click(&mut app, "P/a.md");
        assert_eq!(app.editor.editor().text(), "obsah");
        click(&mut app, "P");
        assert!(!app.workspace.as_ref().unwrap().is_expanded("P"));
    }

    #[test]
    fn dragging_moves_into_folders_and_to_the_root_and_fixes_links() {
        let (dir, mut app) = open_vault_with(&[
            ("a.md", "viz [[Cíl/b]]"),
            ("Cíl/b.md", "x"),
            ("Jiná/c.md", "y"),
        ]);
        drag(&mut app, "a.md", "Jiná");
        assert!(dir.path().join("Jiná/a.md").is_file());
        // Puštění na soubor přesune do jeho složky.
        drag(&mut app, "Jiná/a.md", "Cíl/b.md");
        assert!(dir.path().join("Cíl/a.md").is_file());
        drag(&mut app, "Cíl/a.md", "");
        assert!(dir.path().join("a.md").is_file());
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "viz [[Cíl/b]]"
        );

        // Přesun, který přepisuje odkaz v jiné poznámce, čeká na potvrzení.
        drag(&mut app, "Cíl/b.md", "Jiná");
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmBulk { lines, .. })
                if lines.iter().any(|l| l == "a.md"))
        );
        assert!(dir.path().join("Cíl/b.md").is_file());
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "viz [[Jiná/b]]"
        );
        assert!(dir.path().join("Jiná/b.md").is_file());

        // Zrušení náhledu nic nezmění, vrácení obrátí přesun i odkaz.
        drag(&mut app, "Jiná/b.md", "");
        let _ = app.update(Message::PromptCancel);
        assert!(dir.path().join("Jiná/b.md").is_file());
        let _ = app.update(Message::UndoBulk);
        assert!(dir.path().join("Cíl/b.md").is_file());
        assert_eq!(
            fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "viz [[Cíl/b]]"
        );
        assert!(app.message().starts_with("Vráceno"), "{}", app.message());
    }

    #[test]
    fn a_bulk_rewrite_leaves_a_version_in_history_for_every_note() {
        let (dir, mut app) = open_vault_with(&[
            ("Samar.md", "x"),
            ("a.md", "[[Samar]]"),
            ("b.md", "[[Samar]] b"),
        ]);
        app.workspace.as_mut().unwrap().set_history(true);
        let _ = app.update(Message::MenuPick(MenuItem::Rename, "Samar.md".into()));
        let _ = app.update(Message::PromptInput("Projekt".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(matches!(app.prompt, Some(Prompt::ConfirmBulk { .. })));
        let _ = app.update(Message::PromptSubmit);
        assert!(dir.path().join("Projekt.md").is_file());
        let vault = app.workspace.as_ref().unwrap().vault().clone();
        for (path, before, after) in [
            ("a.md", "[[Samar]]", "[[Projekt]]"),
            ("b.md", "[[Samar]] b", "[[Projekt]] b"),
        ] {
            let versions = samar_core::history::snapshots(&vault, path);
            let texts: Vec<String> = versions.iter().map(|v| v.read().unwrap()).collect();
            assert_eq!(texts, [after, before], "{path}");
        }
        assert!(app.workspace.as_ref().unwrap().last_bulk().is_some());
        // Přejmenování bez odkazů jinde proběhne hned, bez náhledu.
        let _ = app.update(Message::MenuPick(MenuItem::Rename, "a.md".into()));
        let _ = app.update(Message::PromptInput("c".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none());
        assert!(dir.path().join("c.md").is_file());
    }

    #[test]
    fn dropping_a_folder_onto_itself_or_its_child_is_refused() {
        let (dir, mut app) = open_vault_with(&[("P/Q/a.md", "x")]);
        click(&mut app, "P");
        drag(&mut app, "P", "P/Q");
        assert!(dir.path().join("P/Q/a.md").is_file());
        assert!(app.notice.is_some());
    }

    #[test]
    fn new_note_goes_where_new_notes_location_says() {
        let (dir, mut app) = open_vault_with(&[("P/a.md", "x")]);
        // Výchozí je kořen vaultu, i když je otevřená poznámka v podsložce.
        click(&mut app, "P/a.md");
        let _ = app.update(Message::NewEntry(true));
        let _ = app.update(Message::PromptInput("Kořen".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(dir.path().join("Kořen.md").is_file());

        fs::create_dir_all(dir.path().join(".samar")).unwrap();
        fs::write(
            dir.path().join(".samar/config.toml"),
            "[new-notes]\nlocation = \"folder\"\nfolder = \"Inbox\"\n",
        )
        .unwrap();
        app.workspace.as_mut().unwrap().reload_config();
        let _ = app.update(Message::NewEntry(true));
        // Enter z klávesnice Androidu přijde jako konec řádku v textu: potvrdí název.
        let _ = app.update(Message::PromptInput("Nápad\n".into()));
        assert!(dir.path().join("Inbox/Nápad.md").is_file());
        assert!(app.prompt.is_none());
    }

    #[test]
    fn the_tree_menu_duplicates_and_moves_entries() {
        let (dir, mut app) = open_vault_with(&[("a.md", "obsah"), ("P/b.md", "x")]);
        let _ = app.update(Message::MenuPointer(iced::Point::new(40.0, 90.0)));
        let _ = app.update(Message::ContextMenu("a.md".into()));
        assert_eq!(app.menu_at, iced::Point::new(40.0, 90.0));
        let _ = app.update(Message::MenuPick(MenuItem::Duplicate, "a.md".into()));
        assert_eq!(
            fs::read_to_string(dir.path().join("a 1.md")).unwrap(),
            "obsah"
        );
        assert!(app.menu.is_none());

        let _ = app.update(Message::MenuPick(MenuItem::MoveTo, "a 1.md".into()));
        let _ = app.update(Message::OverlayInput("P".into()));
        let _ = app.update(Message::OverlayAccept);
        assert!(dir.path().join("P/a 1.md").is_file());
        assert!(!dir.path().join("a 1.md").exists());
    }

    #[test]
    fn names_with_control_characters_are_refused() {
        let (dir, mut app) = open_vault_with(&[("a.md", "x")]);
        let _ = app.update(Message::NewEntry(true));
        let _ = app.update(Message::PromptInput("a\tb".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(
            app.prompt_error
                .as_deref()
                .is_some_and(|n| n.contains("řídicí"))
        );
        assert!(!dir.path().join("a\tb.md").exists());
    }

    #[test]
    fn context_menu_prompts_create_rename_and_style() {
        let (dir, mut app) = open_vault_with(&[("P/a.md", "x")]);
        let _ = app.update(Message::ContextMenu("P".into()));
        assert_eq!(app.menu.as_deref(), Some("P"));
        let _ = app.update(Message::MenuPick(MenuItem::NewNote, "P".into()));
        assert!(app.menu.is_none());
        let _ = app.update(Message::PromptInput("Nová".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(dir.path().join("P/Nová.md").is_file());
        assert!(app.prompt.is_none());
        assert_eq!(
            app.workspace.as_ref().unwrap().note().unwrap().relative(),
            "P/Nová.md"
        );

        // Nová složka vedle souboru vznikne v jeho složce.
        let _ = app.update(Message::MenuPick(MenuItem::NewFolder, "P/a.md".into()));
        let _ = app.update(Message::PromptInput("Pod".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(dir.path().join("P/Pod").is_dir());

        // Přejmenování je předvyplněné bez přípony a chyba nechá dotaz otevřený.
        let _ = app.update(Message::MenuPick(MenuItem::Rename, "P/a.md".into()));
        assert_eq!(app.prompt_input, "a");
        let _ = app.update(Message::PromptInput("Nová".into()));
        let _ = app.update(Message::PromptSubmit);
        // Chyba patří jen do dialogu, ne do stavového řádku; psaní i Zrušit ji smaže.
        let refused = |app: &Samar| {
            app.prompt_error
                .as_deref()
                .is_some_and(|error| error.contains("už existuje"))
        };
        assert!(refused(&app) && app.notice.is_none());
        assert!(app.prompt.is_some());
        let _ = app.update(Message::PromptInput("Nov".into()));
        assert_eq!(app.prompt_error, None);
        let _ = app.update(Message::PromptInput("Nová".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(refused(&app));
        let _ = app.update(Message::PromptCancel);
        assert_eq!((&app.prompt_error, &app.notice), (&None, &None));
        let _ = app.update(Message::MenuPick(MenuItem::Rename, "P/a.md".into()));
        let _ = app.update(Message::PromptInput("b".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(dir.path().join("P/b.md").is_file());
        assert_eq!(app.notice, None);

        let _ = app.update(Message::MenuPick(MenuItem::Style, "P".into()));
        let _ = app.update(Message::SetIcon("P".into(), Some("★".into())));
        let _ = app.update(Message::SetColor("P".into(), Some("#e06c75".into())));
        let style = app.workspace.as_ref().unwrap().style();
        assert_eq!(
            (style.icon("P"), style.color("P")),
            (Some("★"), Some("#e06c75"))
        );
        let _ = app.update(Message::PromptCancel);
        assert!(app.prompt.is_none());
    }

    fn press(app: &mut Samar, key: iced::keyboard::Key, modifiers: iced::keyboard::Modifiers) {
        let _ = app.update(Message::KeyPressed {
            key,
            modifiers,
            handled: false,
        });
    }

    #[test]
    fn the_tree_takes_the_keyboard_and_gives_it_back() {
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        let dir = vault_dir(&[
            ("a.md", "A"),
            ("b.md", "B"),
            ("d/c.md", "C"),
            (".samar/config.toml", "[files]\ndelete-to = \"vault\"\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        let _ = app.update(Message::FocusTree);
        assert!(app.tree_has_focus());
        assert_eq!(app.tree_cursor.as_deref(), Some("a.md"));
        // Editor klávesy nedostane, dokud má fokus strom (UX-04).
        assert!(app.editor.is_suspended());

        let named = |app: &mut Samar, key: Named, modifiers: Modifiers| {
            press(app, Key::Named(key), modifiers);
        };
        named(&mut app, Named::ArrowDown, Modifiers::empty());
        assert_eq!(app.tree_cursor.as_deref(), Some("b.md"));
        named(&mut app, Named::Home, Modifiers::empty());
        assert_eq!(app.tree_cursor.as_deref(), Some("d"), "složky jsou nahoře");
        named(&mut app, Named::ArrowRight, Modifiers::empty());
        assert!(app.workspace.as_ref().is_some_and(|ws| ws.is_expanded("d")));
        named(&mut app, Named::ArrowRight, Modifiers::empty());
        assert_eq!(app.tree_cursor.as_deref(), Some("d/c.md"));
        named(&mut app, Named::ArrowLeft, Modifiers::empty());
        assert_eq!(
            app.tree_cursor.as_deref(),
            Some("d"),
            "vlevo na nadřazenou složku"
        );
        named(&mut app, Named::End, Modifiers::empty());
        assert_eq!(app.tree_cursor.as_deref(), Some("b.md"));

        // F2 otevře přejmenování, Escape ho zavře a strom fokus drží dál.
        named(&mut app, Named::F2, Modifiers::empty());
        assert!(matches!(app.prompt, Some(Prompt::Rename { .. })));
        let _ = app.update(Message::PromptCancel);
        assert!(app.tree_has_focus());
        // Delete maže do koše bez dotazu, Ctrl+Z vrací; klávesnice zůstává stromu.
        named(&mut app, Named::Delete, Modifiers::empty());
        assert!(app.prompt.is_none() && app.tree_has_focus());
        assert!(!dir.path().join("b.md").exists());
        press(&mut app, Key::Character("z".into()), Modifiers::CTRL);
        assert!(dir.path().join("b.md").is_file());
        assert_eq!(app.tree_cursor.as_deref(), Some("b.md"));

        // Enter otevře poznámku a vrátí klávesnici editoru.
        named(&mut app, Named::Enter, Modifiers::empty());
        assert_eq!(app.editor.editor().text(), "B");
        assert!(!app.tree_has_focus());
        assert!(!app.editor.is_suspended());

        let _ = app.update(Message::FocusTree);
        named(&mut app, Named::Escape, Modifiers::empty());
        assert!(!app.tree_has_focus());
        assert!(!app.editor.is_suspended());

        // Klik myší na poznámku ji otevře a klávesnici nechá stromu.
        drag(&mut app, "a.md", "a.md");
        assert_eq!(app.editor.editor().text(), "A");
        assert!(app.tree_has_focus());
        assert!(app.editor.is_suspended());
        // F2 a Delete platí pro řádek, na který se kliklo.
        named(&mut app, Named::F2, Modifiers::empty());
        assert!(matches!(&app.prompt, Some(Prompt::Rename { path }) if path == "a.md"));
        let _ = app.update(Message::PromptCancel);
        named(&mut app, Named::ArrowDown, Modifiers::empty());
        assert_eq!(app.tree_cursor.as_deref(), Some("b.md"));
        // Dvojklik dá klávesnici editoru, uvolnění tlačítka ji stromu nevrátí.
        let _ = app.update(Message::DragStart("b.md".into()));
        let _ = app.update(Message::TreeEdit("b.md".into()));
        let _ = app.update(Message::PointerReleased);
        assert_eq!(app.editor.editor().text(), "B");
        assert!(!app.tree_has_focus() && !app.editor.is_suspended());
        // Přechod na jiný tab nebo poznámka z přepínače také.
        drag(&mut app, "a.md", "a.md");
        let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Switcher));
        let _ = app.update(Message::OverlayInput("b".into()));
        let _ = app.update(Message::OverlayAccept);
        assert_eq!(app.editor.editor().text(), "B");
        assert!(!app.tree_has_focus() && !app.editor.is_suspended());
        drag(&mut app, "a.md", "a.md");
        assert!(app.tree_has_focus());
        let _ = app.update(Message::HistoryBack);
        assert!(!app.tree_has_focus() && !app.editor.is_suspended());

        // Klik na složku nechá klávesnici stromu a šipky pokračují od ní.
        drag(&mut app, "d", "d");
        assert!(app.tree_has_focus());
        assert!(app.editor.is_suspended());
        assert_eq!(app.tree_cursor.as_deref(), Some("d"));
        let expanded = app.workspace.as_ref().is_some_and(|ws| ws.is_expanded("d"));
        named(&mut app, Named::ArrowDown, Modifiers::empty());
        let below = if expanded { "d/c.md" } else { "a.md" };
        assert_eq!(app.tree_cursor.as_deref(), Some(below));
    }

    #[test]
    fn shift_f6_cycles_the_keyboard_through_the_tree_the_panel_and_the_editor() {
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        let dir = vault_dir(&[("a.md", "# A\n\n## B\n\ntext\n\n## C\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        let _ = app.update(Message::PanelTab(bars::PanelTab::Outline));
        assert!(app.side_panel_shown(Area::RightPanel));

        let _ = app.update(Message::FocusTree);
        assert!(app.tree_has_focus());
        let _ = app.update(Message::FocusTree);
        assert!(!app.tree_has_focus());
        assert!(app.panel_has_focus());
        assert!(app.editor.is_suspended(), "editor klávesy nedostane");
        assert_eq!(app.panel_items().len(), 3);

        let named = |app: &mut Samar, key: Named| press(app, Key::Named(key), Modifiers::empty());
        named(&mut app, Named::ArrowDown);
        named(&mut app, Named::ArrowDown);
        named(&mut app, Named::ArrowDown);
        assert_eq!(app.panel_cursor, Some(2), "za poslední položku ne");
        named(&mut app, Named::ArrowUp);
        assert_eq!(app.panel_cursor, Some(1));
        // Text poznámky se šipkami nezměnil.
        assert_eq!(app.editor.editor().text(), "# A\n\n## B\n\ntext\n\n## C\n");

        // Enter přejde na nadpis a vrátí klávesnici editoru.
        named(&mut app, Named::Enter);
        assert_eq!(app.editor.editor().cursor().line, 2);
        assert!(!app.panel_has_focus());
        assert!(!app.editor.is_suspended());

        // Šipky vlevo a vpravo přepínají záložky, Escape vrací klávesnici editoru.
        let _ = app.update(Message::FocusTree);
        let _ = app.update(Message::FocusTree);
        named(&mut app, Named::ArrowLeft);
        assert_eq!(app.panel_tab, bars::PanelTab::Links);
        assert!(app.panel_has_focus());
        named(&mut app, Named::Escape);
        assert!(!app.panel_has_focus());
        assert!(!app.editor.is_suspended());

        // Třetí Shift+F6 z panelu vrátí klávesnici editoru.
        let _ = app.update(Message::FocusTree);
        let _ = app.update(Message::FocusTree);
        let _ = app.update(Message::FocusTree);
        assert!(!app.panel_has_focus() && !app.tree_has_focus());
        assert!(!app.editor.is_suspended());
    }

    #[test]
    fn undo_in_the_trash_notice_and_ctrl_z_in_the_tree_restore_the_file() {
        use iced::keyboard::{Key, Modifiers};
        // Koš ve vaultu (`.samar/trash`) se chová stejně jako koš systému, test na něj nesahá.
        let dir = vault_dir(&[("b.md", "B"), (".samar/trash/a.md", "A")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.inform_trashed("a.md");
        assert!(app.message().starts_with("Smazáno: a.md"));
        let _ = app.update(Message::UndoTrash("a.md".into()));
        assert_eq!(fs::read_to_string(dir.path().join("a.md")).unwrap(), "A");
        assert_eq!(app.message(), "Obnoveno: a.md");

        fs::create_dir_all(dir.path().join(".samar/trash")).unwrap();
        fs::rename(
            dir.path().join("a.md"),
            dir.path().join(".samar/trash/a.md"),
        )
        .unwrap();
        let _ = app.update(Message::FocusTree);
        app.inform_trashed("a.md");
        press(&mut app, Key::Character("z".into()), Modifiers::CTRL);
        assert!(dir.path().join("a.md").is_file());
        assert!(app.tree_has_focus(), "strom má klávesnici dál");
    }

    #[test]
    fn restoring_from_the_deleted_view_moves_the_tree_focus_to_the_restored_row() {
        // Koš ve vaultu (`.samar/trash`), koše systému se test nedotkne. Stav po smazání
        // `a.md` ze stromu: rámeček je na dalším řádku.
        let dir = vault_dir(&[("b.md", "B"), ("c.md", "C"), (".samar/trash/d/a.md", "A")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::FocusTree);
        app.tree_cursor = Some("b.md".into());
        let _ = app.update(Message::OpenDeletedView);
        let index = app
            .deleted_items()
            .iter()
            .position(|path| path == "d/a.md")
            .expect("d/a.md v koši");
        let _ = app.update(Message::Deleted(deleted::DeletedMessage::Restore(index)));
        assert!(dir.path().join("d/a.md").is_file());
        // Složka `d` je sbalená: rámeček přejde na ni, ne na řádek, který tu byl předtím.
        let expanded = app.workspace.as_ref().is_some_and(|ws| ws.is_expanded("d"));
        let expected = if expanded { "d/a.md" } else { "d" };
        assert_eq!(app.tree_cursor.as_deref(), Some(expected));
    }

    #[test]
    fn shortcuts_come_from_config_and_the_palette_shows_them() {
        use iced::keyboard::{Key, Modifiers};
        let dir = vault_dir(&[
            ("a.md", "x"),
            (
                ".samar/config.toml",
                "[keys]\nquick-switcher = \"Alt+O\"\nsearch = \"Ctrl+Hm\"\n",
            ),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());

        // Přepsaná zkratka funguje, původní ne, chybná se ohlásí a platí výchozí.
        press(&mut app, Key::Character("o".into()), Modifiers::CTRL);
        assert!(app.overlay.is_none());
        press(&mut app, Key::Character("o".into()), Modifiers::ALT);
        assert!(app.overlay.is_some());
        let name = app.action_label("search");
        assert!(app.notice.as_deref().is_some_and(|n| n.contains(&name)));
        let _ = app.update(Message::OverlayClose);
        press(
            &mut app,
            Key::Character("F".into()),
            Modifiers::CTRL | Modifiers::SHIFT,
        );
        // Fulltext se na počítači otevře v levém panelu (UX-21).
        assert!(app.side_search_open());
    }

    #[test]
    fn handled_keys_do_not_trigger_shortcuts_but_escape_closes_the_overlay() {
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::KeyPressed {
            key: Key::Character("p".into()),
            modifiers: Modifiers::CTRL,
            handled: true,
        });
        assert!(app.overlay.is_none());
        press(&mut app, Key::Character("p".into()), Modifiers::CTRL);
        assert!(app.overlay.is_some());
        let _ = app.update(Message::KeyPressed {
            key: Key::Named(Named::Escape),
            modifiers: Modifiers::empty(),
            handled: true,
        });
        assert!(app.overlay.is_none());
    }

    #[test]
    fn task_commands_edit_the_task_on_the_cursor_line() {
        use crate::app::task_dialog::DialogMessage;
        use crate::app::tasks::TaskCommand;
        let (_dir, mut app) = open_with_note("- [ ] Úkol 📅 2099-01-10\ntext");
        let _ = app.update(Message::TaskCommand(TaskCommand::PriorityUp));
        let _ = app.update(Message::TaskCommand(TaskCommand::PostponeWeek));
        assert_eq!(
            app.editor.editor().text(),
            "- [ ] Úkol 🔼 📅 2099-01-17\ntext"
        );
        let _ = app.update(Message::TaskCommand(TaskCommand::Toggle));
        assert!(app.editor.editor().text().starts_with("- [x] Úkol"));
        let _ = app.update(Message::Editor(Action::Undo));
        assert!(app.editor.editor().text().starts_with("- [ ] Úkol"));

        // Na řádku bez úkolu ohlásí chybu; dialog vytvoří nový úkol pod řádkem.
        let _ = app.update(Message::Editor(Action::Move(
            crate::editor_view::state::Motion::DocEnd,
            false,
        )));
        let _ = app.update(Message::TaskCommand(TaskCommand::PriorityUp));
        assert_eq!(app.notice.as_deref(), Some("Na řádku kurzoru není úkol."));
        let _ = app.update(Message::TaskCommand(TaskCommand::Dialog));
        assert!(app.task_dialog.is_some());
        let _ = app.update(Message::TaskDialog(DialogMessage::Description(
            "Nový".into(),
        )));
        let _ = app.update(Message::TaskDialog(DialogMessage::Save));
        assert!(app.task_dialog.is_none());
        assert!(app.editor.editor().text().ends_with("text\n- [ ] Nový"));
        // Escape dialog zavře beze změny.
        let _ = app.update(Message::TaskCommand(TaskCommand::Dialog));
        let _ = app.update(Message::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            modifiers: iced::keyboard::Modifiers::empty(),
            handled: true,
        });
        assert!(app.task_dialog.is_none());
    }

    fn open_with_note(text: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", text)]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        (dir, app)
    }

    fn find_state(app: &Samar) -> (usize, Option<usize>) {
        let find = app.find.as_ref().unwrap();
        (find.count(), find.position())
    }

    #[test]
    fn editor_mode_defaults_to_live_preview_and_ctrl_e_toggles_it() {
        let (_dir, mut app) = open_with_note("**a**");
        assert_eq!(app.editor.mode(), EditorMode::LivePreview);
        let _ = app.update(Message::ToggleEditorMode);
        assert_eq!(app.editor.mode(), EditorMode::Source);
        let _ = app.update(Message::ToggleEditorMode);
        assert_eq!(app.editor.mode(), EditorMode::LivePreview);
    }

    #[test]
    fn reading_mode_toggles_back_and_blocks_typing() {
        let (_dir, mut app) = open_with_note("**a**");
        let _ = app.update(Message::ToggleEditorMode);
        assert_eq!(app.editor.mode(), EditorMode::Source);
        let _ = app.update(Message::ToggleReadingMode);
        assert_eq!(app.editor.mode(), EditorMode::Reading);
        let _ = app.update(Message::Editor(Action::Insert("x".into())));
        assert_eq!(app.editor.editor().text(), "**a**");
        // Ctrl+E vede z čtení do Live Preview, zkratka čtení zpět do režimu před čtením.
        let _ = app.update(Message::ToggleReadingMode);
        assert_eq!(app.editor.mode(), EditorMode::Source);
        let _ = app.update(Message::ToggleReadingMode);
        let _ = app.update(Message::ToggleEditorMode);
        assert_eq!(app.editor.mode(), EditorMode::LivePreview);
    }

    #[test]
    fn find_highlights_matches_steps_through_them_and_closes() {
        let (_dir, mut app) = open_with_note("kůň a Kůň a pes");
        let _ = app.update(Message::OpenFind { replace: false });
        let _ = app.update(Message::FindInput("kun".into()));
        assert_eq!(find_state(&app), (0, None));
        let _ = app.update(Message::FindInput("kůň".into()));
        assert_eq!(find_state(&app), (2, Some(1)));
        // Psaní dotazu výběr v editoru nemění (#213), až Enter nebo F3.
        assert!(app.editor.editor().selection().range().is_empty());

        let _ = app.update(Message::FindNext);
        assert_eq!(find_state(&app).1, Some(2));
        assert_eq!(app.editor.editor().selection().range(), 6..9);
        let _ = app.update(Message::FindNext);
        assert_eq!(find_state(&app).1, Some(1));
        let _ = app.update(Message::FindPrevious);
        assert_eq!(find_state(&app).1, Some(2));

        let _ = app.update(Message::ToggleFind(find::Toggle::CaseSensitive));
        assert_eq!(find_state(&app).0, 1);
        let _ = app.update(Message::CloseFind);
        assert!(app.find.is_none());
        // Zavření nechá kurzor za aktuální shodou, bez výběru (UX-12).
        assert_eq!(app.editor.editor().selection().range(), 3..3);
    }

    #[test]
    fn a_fulltext_result_jumps_to_the_match_and_f3_steps_on() {
        let (_dir, mut app) = open_with_note("úvod\n\ntext o Grafu a grafu");
        app.find_fulltext_match("\"grafu\" AND neexistuje*");
        assert_eq!(app.find.as_ref().map(|f| f.query.as_str()), Some("grafu"));
        assert_eq!(app.editor.editor().selection().range(), 13..18);
        assert!(!app.editor.is_suspended(), "klávesnice zůstává v editoru");
        let _ = app.update(Message::FindNext);
        assert_eq!(app.editor.editor().selection().range(), 21..26);
        let _ = app.update(Message::FindPrevious);
        assert_eq!(app.editor.editor().selection().range(), 13..18);
    }

    #[test]
    fn find_in_selection_and_replace_only_there() {
        let (_dir, mut app) = open_with_note("pes\npes\npes\npes");
        app.editor.select_range(4..11);
        let _ = app.update(Message::OpenFind { replace: true });
        let _ = app.update(Message::FindInput("pes".into()));
        assert_eq!(find_state(&app).0, 4);
        let _ = app.update(Message::ToggleFind(find::Toggle::InSelection));
        assert_eq!(find_state(&app).0, 2);
        let _ = app.update(Message::ReplacementInput("kočka".into()));
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.editor.editor().text(), "pes\nkočka\nkočka\npes");
        app.editor.apply(Action::Undo);
        assert_eq!(app.editor.editor().text(), "pes\npes\npes\npes");
    }

    #[test]
    fn replace_in_reading_mode_says_why_it_does_nothing() {
        let (_dir, mut app) = open_with_note("pes");
        let _ = app.update(Message::OpenFind { replace: true });
        let _ = app.update(Message::FindInput("pes".into()));
        app.editor.set_mode(EditorMode::Reading);
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.editor.editor().text(), "pes");
        assert!(app.notice.as_deref().is_some_and(|n| n.contains("čtení")));
    }

    #[test]
    fn a_custom_shortcut_wins_over_the_editor() {
        let (_dir, mut app) = open_with_note("a");
        // Ctrl+D je v mapě kláves (vybrat další výskyt), Alt+písmeno nic nevloží.
        assert_eq!(
            app.keymap.action(&Shortcut::parse("Ctrl+D").unwrap()),
            Some("select-next")
        );
        assert_eq!(
            app.keymap.action(&Shortcut::parse("Ctrl+K").unwrap()),
            Some("code-block")
        );
        let _ = app.update(Message::KeyPressed {
            key: iced::keyboard::Key::Character("k".into()),
            modifiers: iced::keyboard::Modifiers::CTRL,
            handled: false,
        });
        assert!(
            app.editor.editor().text().contains("```"),
            "{}",
            app.editor.editor().text()
        );
    }

    #[test]
    fn find_follows_edits_and_reports_a_bad_regex() {
        let (_dir, mut app) = open_with_note("a1 b22");
        let _ = app.update(Message::OpenFind { replace: false });
        let _ = app.update(Message::ToggleFind(find::Toggle::Regex));
        let _ = app.update(Message::FindInput(r"\d+".into()));
        assert_eq!(find_state(&app).0, 2);
        // Kurzor zůstal na začátku (psaní dotazu výběr nemění), nová číslice je třetí shoda.
        type_text(&mut app, "3");
        assert_eq!(find_state(&app).0, 3);
        let _ = app.update(Message::FindInput("(".into()));
        assert!(app.find.as_ref().unwrap().error.is_some());
        assert_eq!(find_state(&app), (0, None));
    }

    #[test]
    fn replace_one_and_all_edit_the_note_and_are_saved() {
        let (_dir, mut app) = open_with_note("pes a pes a pes");
        let _ = app.update(Message::OpenFind { replace: true });
        let _ = app.update(Message::FindInput("pes".into()));
        let _ = app.update(Message::ReplacementInput("kočka".into()));
        let _ = app.update(Message::ReplaceOne);
        assert_eq!(app.editor.editor().text(), "kočka a pes a pes");
        assert_eq!(find_state(&app).0, 2);
        assert!(app.autosave.is_pending());

        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.editor.editor().text(), "kočka a kočka a kočka");
        assert_eq!(find_state(&app).0, 0);
        assert!(app.save() != Saved::No);
        let on_disk = app.workspace.as_ref().unwrap().vault().root().join("a.md");
        assert_eq!(
            fs::read_to_string(on_disk).unwrap(),
            "kočka a kočka a kočka"
        );
    }

    #[test]
    fn escape_closes_find_when_no_overlay_is_open() {
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        let (_dir, mut app) = open_with_note("x");
        let _ = app.update(Message::OpenFind { replace: false });
        let _ = app.update(Message::KeyPressed {
            key: Key::Named(Named::Escape),
            modifiers: Modifiers::empty(),
            handled: true,
        });
        assert!(app.find.is_none());
    }

    #[test]
    fn find_needs_an_open_note() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenFind { replace: false });
        assert!(app.find.is_none());
    }

    #[test]
    fn ctrl_alt_digits_highlight_the_selection_and_ctrl_alt_minus_removes_it() {
        use iced::keyboard::{Key, Modifiers};
        let (_dir, mut app) = open_with_note("první druhý třetí");
        app.editor.select_range(0..5);
        let modifiers = Modifiers::CTRL | Modifiers::ALT;
        let _ = app.update(Message::KeyPressed {
            key: Key::Character("1".into()),
            modifiers,
            handled: false,
        });
        assert_eq!(
            app.editor.editor().text(),
            "<mark style=\"background: #BBFABBA6;\">první</mark> druhý třetí"
        );
        assert_eq!(app.editor.selected_text().as_deref(), Some("první"));
        assert!(app.autosave.is_pending());

        // Další barva přebarví stejné zvýraznění, minus ho odstraní; vše jde vrátit jedním undo.
        let _ = app.update(Message::KeyPressed {
            key: Key::Character("3".into()),
            modifiers,
            handled: false,
        });
        assert!(app.editor.editor().text().contains("#FF5582A6"));
        let _ = app.update(Message::KeyPressed {
            key: Key::Character("-".into()),
            modifiers,
            handled: false,
        });
        assert_eq!(app.editor.editor().text(), "první druhý třetí");
    }

    #[test]
    fn text_color_and_reading_mode_format_nothing_when_not_editable() {
        let (_dir, mut app) = open_with_note("slovo");
        app.editor.select_range(0..5);
        let _ = app.update(Message::Format(format::FormatAction::TextColor(1)));
        assert_eq!(
            app.editor.editor().text(),
            "<span style=\"color: #FF5582\">slovo</span>"
        );
        let _ = app.update(Message::Format(format::FormatAction::RemoveTextColor));
        assert_eq!(app.editor.editor().text(), "slovo");

        app.editor.set_mode(EditorMode::Reading);
        let _ = app.update(Message::Format(format::FormatAction::Highlight(1)));
        assert_eq!(app.editor.editor().text(), "slovo");
    }

    #[test]
    fn typing_a_colon_and_two_letters_offers_emoji_and_enter_inserts_one() {
        let (_dir, mut app) = open_with_note("");
        type_text(&mut app, "Ahoj :smil");
        let open = app.completion.as_ref().expect("nabídka emoji");
        assert!(open.is_visible());
        let _ = app.update(Message::CompletionAccept);
        let text = app.editor.editor().text();
        assert!(text.starts_with("Ahoj "), "{text}");
        assert!(!text.contains(':'), "{text}");
        assert!(text.chars().last().is_some_and(|c| !c.is_ascii()));
        assert!(app.completion.is_none());
    }

    #[test]
    fn colons_inside_words_times_and_short_queries_offer_no_emoji() {
        for text in ["12:30", "http://smile", "a :s", "x::smile"] {
            let (_dir, mut app) = open_with_note("");
            type_text(&mut app, text);
            assert!(app.completion.is_none(), "{text}");
        }
    }

    #[test]
    fn emoji_completion_can_be_switched_off() {
        let (_dir, mut app) = open_with_note("");
        app.formatting.emoji = false;
        type_text(&mut app, "a :smile");
        assert!(app.completion.is_none());
    }

    #[test]
    fn emoji_overlay_inserts_the_picked_emoji_at_the_cursor() {
        let (_dir, mut app) = open_with_note("před po");
        app.editor.select_range(5..5);
        let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Emoji));
        assert!(app.overlay.is_some());
        let _ = app.update(Message::OverlayInput("thumbsup".into()));
        let _ = app.update(Message::OverlayAccept);
        assert_eq!(app.editor.editor().text(), "před 👍po");
        assert!(app.overlay.is_none());
    }

    #[test]
    fn ctrl_b_and_the_selection_toolbar_toggle_markers() {
        let (_dir, mut app) = open_with_note("a slovo b");
        assert!(app.selection_toolbar().is_none(), "bez výběru lišta není");
        app.editor.select_range(2..7);
        assert!(app.selection_toolbar().is_some());
        let _ = app.update(Message::Format(format::FormatAction::Wrap(
            samar_md::Wrap::Bold,
        )));
        assert_eq!(app.editor.editor().text(), "a **slovo** b");
        assert_eq!(app.editor.selected_text().as_deref(), Some("slovo"));
        let _ = app.update(Message::Format(format::FormatAction::Wrap(
            samar_md::Wrap::Bold,
        )));
        assert_eq!(app.editor.editor().text(), "a slovo b");
        assert!(matches!(
            keys::message("format-bold"),
            Some(Message::Format(format::FormatAction::Wrap(
                samar_md::Wrap::Bold
            )))
        ));
        app.bars.selection = false;
        assert!(app.selection_toolbar().is_none());
        app.bars.selection = true;
        app.editor.set_mode(EditorMode::Reading);
        assert!(app.selection_toolbar().is_none(), "ve čtení se nepíše");
    }

    #[test]
    fn note_toolbar_items_run_actions_insert_text_and_warn_about_unknown_ones() {
        let dir = vault_dir(&[
            (
                ".samar/config.toml",
                "[[toolbar.item]]\nlabel = \"Úkol\"\ninsert = \"- [ ] \"\n\
                 [[toolbar.item]]\nlabel = \"Tabulka\"\naction = \"table-insert\"\n\
                 [[toolbar.item]]\nlabel = \"Jen projekty\"\ninsert = \"x\"\nfolder = \"Projekty\"\n\
                 [[toolbar.item]]\nlabel = \"Nic\"\naction = \"neexistuje\"\n",
            ),
            ("a.md", ""),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("neexistuje"))
        );
        app.open_note("a.md");
        assert_eq!(app.toolbar_items_for_note().len(), 3);
        assert!(app.note_toolbar().is_some());
        let _ = app.update(Message::ToolbarItem(0));
        assert_eq!(app.editor.editor().text(), "- [ ] ");
        let _ = app.update(Message::ToolbarItem(1));
        assert!(app.editor.editor().text().contains("| --- | --- |"));
    }

    #[test]
    fn status_shows_words_and_the_outline_jumps_to_headings() {
        let (_dir, mut app) = open_with_note("# Úvod\njedna dvě\n## Dál\ntři\n");
        assert_eq!(app.word_count_text().as_deref(), Some("5 slov · 24 znaků"));
        app.editor.select_range(7..12);
        assert_eq!(
            app.word_count_text().as_deref(),
            Some("výběr: 1 slovo · 5 znaků")
        );
        assert_eq!(
            app.editor.outline(),
            vec![(0, 1, "Úvod".to_owned()), (2, 2, "Dál".to_owned())]
        );
        let _ = app.update(Message::PanelTab(bars::PanelTab::Outline));
        let _ = app.update(Message::GotoLine(2));
        assert_eq!(app.editor.editor().cursor().line, 2);
        app.bars.word_count = false;
        assert_eq!(app.word_count_text(), None);
    }

    fn meta(app: &mut Samar, message: meta::MetaMessage) {
        let _ = app.update(Message::Meta(message));
    }

    #[test]
    fn property_editor_writes_typed_values_and_keeps_the_cursor() {
        let (dir, mut app) = open_with_note("---\ntitle: Ahoj\nn: 1\n---\ntext");
        app.editor.select_range(27..27);
        meta(
            &mut app,
            meta::MetaMessage::Input("title".into(), "Nazdar".into()),
        );
        meta(&mut app, meta::MetaMessage::Submit("title".into()));
        assert_eq!(
            app.editor.editor().text(),
            "---\ntitle: Nazdar\nn: 1\n---\ntext"
        );
        assert_eq!(
            app.editor.editor().selection().head,
            29,
            "kurzor zůstal v textu"
        );

        meta(&mut app, meta::MetaMessage::Input("n".into(), "x".into()));
        meta(&mut app, meta::MetaMessage::Submit("n".into()));
        // Chyba je u pole, ne ve stavovém řádku, a rozepsaný text nezmizí.
        assert_eq!(
            app.property_draft("n"),
            Some(("x", true)),
            "rozepsaná hodnota s chybou"
        );
        assert!(app.editor.editor().text().contains("\nn: 1\n"));

        meta(&mut app, meta::MetaMessage::NewKey("hotovo".into()));
        meta(&mut app, meta::MetaMessage::Add);
        meta(
            &mut app,
            meta::MetaMessage::Kind(
                "hotovo".into(),
                meta::KindChoice(samar_md::PropertyKind::Checkbox),
            ),
        );
        meta(&mut app, meta::MetaMessage::Check("hotovo".into(), true));
        assert!(app.editor.editor().text().contains("hotovo: true\n---"));
        let types = fs::read_to_string(dir.path().join(".samar/types.toml")).unwrap();
        assert!(types.contains("hotovo = \"checkbox\""), "{types}");

        meta(&mut app, meta::MetaMessage::Remove("n".into()));
        assert_eq!(
            app.editor.editor().text(),
            "---\ntitle: Nazdar\nhotovo: true\n---\ntext"
        );
        let _ = app.update(Message::Editor(Action::Undo));
        assert!(
            app.editor.editor().text().contains("n: 1"),
            "každá změna je jedno undo"
        );
    }

    #[test]
    fn renaming_a_tag_rewrites_notes_and_reloads_the_open_one() {
        let dir = vault_dir(&[
            ("a.md", "#staré text"),
            ("b.md", "---\ntags: [staré/pod]\n---\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        app.meta.selected = Some("staré".into());
        meta(&mut app, meta::MetaMessage::RenameStart);
        meta(&mut app, meta::MetaMessage::RenameInput("#nové".into()));
        meta(&mut app, meta::MetaMessage::RenameSubmit);
        // Náhled ukáže obě poznámky a zatím nic nezapíše.
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmBulk { lines, .. })
                if lines.iter().any(|l| l == "a.md, b.md"))
        );
        assert_eq!(app.editor.editor().text(), "#staré text");
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(app.editor.editor().text(), "#nové text");
        assert!(
            fs::read_to_string(dir.path().join("b.md"))
                .unwrap()
                .contains("- nové/pod")
        );
        assert!(app.message().contains("2 poznámkách"), "{}", app.message());

        app.meta.selected = Some("nové".into());
        meta(&mut app, meta::MetaMessage::RenameStart);
        meta(&mut app, meta::MetaMessage::RenameInput("1/2".into()));
        meta(&mut app, meta::MetaMessage::RenameSubmit);
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("není platný tag"))
        );
    }

    #[test]
    fn clicking_a_folder_opens_its_folder_note_which_is_hidden_in_the_tree() {
        let (_dir, mut app) = open_vault_with(&[
            ("Projekty/Projekty.md", "# Projekty"),
            ("Projekty/Samar.md", ""),
            ("Jiné/a.md", ""),
        ]);
        click(&mut app, "Projekty");
        assert_eq!(
            app.workspace
                .as_ref()
                .and_then(|ws| ws.note())
                .map(|n| n.relative().to_owned()),
            Some("Projekty/Projekty.md".to_owned())
        );
        let rows: Vec<String> = app
            .workspace
            .as_ref()
            .unwrap()
            .rows()
            .iter()
            .map(|r| r.path.clone())
            .collect();
        assert!(rows.contains(&"Projekty/Samar.md".to_owned()));
        assert!(!rows.contains(&"Projekty/Projekty.md".to_owned()));

        let _ = app.update(Message::MenuPick(MenuItem::FolderNote, "Jiné".into()));
        assert_eq!(app.editor.editor().text(), "# Jiné\n");
    }

    #[test]
    fn each_tab_keeps_its_cursor_scroll_and_undo() {
        use crate::editor_view::Action;
        let long: String = (0..300).map(|i| format!("řádek {i}\n")).collect();
        let dir = vault_dir(&[("a.md", &long), ("b.md", "druhá\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenNote("a.md".into()));
        app.editor.apply(Action::Resize(Size::new(600.0, 400.0)));
        app.editor.select_range(40..40);
        app.editor.apply(Action::Insert("X".into()));
        app.editor.apply(Action::ScrollTo(0.5));
        let scroll = app.editor.scrollbar().unwrap();
        let _ = app.update(Message::OpenInNewTab("b.md".into()));
        // Nově otevřená poznámka začíná na začátku, ne na pozici z předchozí poznámky.
        assert_eq!(app.editor.editor().selection().head, 0);
        assert_eq!(app.editor.scrollbar().map_or(0.0, |(start, _)| start), 0.0);
        let _ = app.update(Message::ActivateTab(0));
        assert_eq!(app.editor.editor().selection().head, 41);
        let restored = app.editor.scrollbar().unwrap();
        assert!(
            (restored.0 - scroll.0).abs() < 0.01,
            "{restored:?} {scroll:?}"
        );
        app.editor.apply(Action::Undo);
        assert_eq!(app.editor.editor().text(), long);
    }

    #[test]
    fn a_change_on_disk_can_be_undone() {
        use crate::editor_view::Action;
        let dir = vault_dir(&[("a.md", "jedna\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenNote("a.md".into()));
        fs::write(dir.path().join("a.md"), "jedna\ndva\n").unwrap();
        if let Some(workspace) = app.workspace.as_mut() {
            workspace.resolve(Resolution::LoadFromDisk, &mut app.editor);
        }
        assert_eq!(app.editor.editor().text(), "jedna\ndva\n");
        app.editor.apply(Action::Undo);
        assert_eq!(app.editor.editor().text(), "jedna\n");
    }

    #[test]
    fn windows_line_endings_and_bom_are_edited_cleanly_and_kept() {
        use crate::editor_view::Action;
        let raw = "\u{feff}# Nadpis\r\n- a\r\n";
        let dir = vault_dir(&[("w.md", raw)]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenNote("w.md".into()));
        assert_eq!(app.editor.editor().text(), "# Nadpis\n- a\n");
        // Konec řádku „- a“ a Enter: nová odrážka; Enter na prázdné odrážce seznam ukončí.
        app.editor.select_range(12..12);
        app.editor.apply(Action::Newline);
        app.editor.apply(Action::Newline);
        assert_eq!(app.editor.editor().text(), "# Nadpis\n- a\n\n");
        if let Some(workspace) = app.workspace.as_mut() {
            workspace.save(&app.editor);
        }
        assert_eq!(
            fs::read_to_string(dir.path().join("w.md")).unwrap(),
            "\u{feff}# Nadpis\r\n- a\r\n\r\n"
        );
    }

    /// Měření práce na stisk klávesy a snímek (#228) s hlídáním cíle (#272). Spuštění
    /// v release (v ladicím sestavení se jen měří):
    /// `cargo test --release -p samar-app -- --ignored --nocapture typing_frame_cost`.
    ///
    /// Kroky označené jako hlídané selžou, když průměr překročí cíl stisku klávesy (8 ms,
    /// `SAMAR_PERF_TARGET_MS`) krát rezervu na šum měření (1,5, `SAMAR_PERF_MARGIN`;
    /// `SAMAR_PERF_MARGIN=inf` jen měří). Do CI nepatří: sdílené stroje měří s velkým šumem.
    #[test]
    #[ignore = "měření výkonu, ne test"]
    fn typing_frame_cost() {
        use crate::editor_view::Motion;
        use iced::Point;
        use iced::advanced::graphics::text::font_system;
        use std::time::Instant;
        let env = |name: &str, default: f64| {
            std::env::var(name)
                .ok()
                .and_then(|value| value.trim().parse::<f64>().ok())
                .unwrap_or(default)
        };
        let target = env("SAMAR_PERF_TARGET_MS", 8.0);
        let margin = env("SAMAR_PERF_MARGIN", 1.5);
        let limit = target * margin;
        let mut over: Vec<String> = Vec::new();
        let lines: String = (0..10_000)
            .map(|i| match i % 10 {
                0 => format!("## Nadpis {i}\n"),
                3 => format!("- [ ] úkol {i} [[Odkaz {i}]] #tag\n"),
                5 => format!("Odstavec **tučně** a [odkaz](https://example.com/{i}) a `kód`.\n"),
                _ => format!("Běžný řádek textu číslo {i} s několika slovy navíc.\n"),
            })
            .collect();
        let paragraph = "slovo [[Odkaz]] **tučně** ".repeat(800);
        for (name, text) in [
            ("10 000 řádků", lines),
            ("odstavec 20 000 znaků", paragraph),
        ] {
            let (_dir, mut app) = open_vault_with(&[("a.md", &text)]);
            app.open_note("a.md");
            let _ = app.update(Message::Editor(Action::Resize(Size::new(800.0, 900.0))));
            while app.editor.highlight_step() {}
            let _ = app.update(Message::Editor(Action::Move(Motion::DocEnd, false)));
            let n = 50u32;
            // Stisk v odstavci o 20 000 znacích se nehlídá: každý stisk v cosmic-text 0.15 znovu
            // tvaruje celý řádek (`ShapeLine::build`: bidi a tvar každého slova, i s cache slov)
            // a rozvrhne ho. Naměřeno 2026-12-18 (release): tvar 9,2 ms s cache slov (10,3 ms
            // bez ní) + rozvržení 1,6 ms, celý stisk 16–23 ms. Bez zásahu do cosmic-text se do
            // cíle nevejde; jen se vypíše (PERFORMANCE.md, #272).
            let long_line = text.lines().any(|line| line.len() > 10_000);
            // `guarded`: krok, který proběhne při stisku klávesy nebo pohybu myši a musí se
            // vejít do cíle; ostatní se jen vypíšou.
            let mut time =
                |label: &str, guarded: bool, app: &mut Samar, f: &mut dyn FnMut(&mut Samar)| {
                    let start = Instant::now();
                    for _ in 0..n {
                        f(app);
                    }
                    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
                    let typing = label.starts_with("stisk");
                    let guarded = guarded && !(long_line && typing);
                    let note = if guarded { "" } else { " (nehlídá se)" };
                    println!("{name}: {label}: {ms:.3} ms{note}");
                    if guarded && ms > limit {
                        over.push(format!("{name}: {label}: {ms:.3} ms > {limit:.1} ms"));
                    }
                };
            time("stisk (update)", true, &mut app, &mut |app| {
                let _ = app.update(Message::Editor(Action::Insert("x".into())));
            });
            time("stisk + počet slov", true, &mut app, &mut |app| {
                let _ = app.update(Message::Editor(Action::Insert("x".into())));
                let _ = app.word_count_text();
            });
            time("osnova", true, &mut app, &mut |app| {
                let _ = app.editor.outline();
            });
            time("dekorace", true, &mut app, &mut |app| {
                let _ = app.editor.decorations();
            });
            time(
                "stisk + tvar kurzoru nad odkazem",
                true,
                &mut app,
                &mut |app| {
                    let _ = app.update(Message::Editor(Action::Insert("x".into())));
                    let _ = app
                        .editor
                        .has_parsed_link_at_point(Point::new(100.0, 100.0));
                },
            );
            time(
                "stisk + pohyb myši nad odkazem",
                true,
                &mut app,
                &mut |app| {
                    let _ = app.update(Message::Editor(Action::Insert("x".into())));
                    let _ = app.editor.link_at_point(Point::new(100.0, 100.0));
                },
            );
            // Myš nad právě upraveným místem: jeho úsek se musí rozebrat znovu (#272).
            time(
                "stisk + odkaz v upraveném úseku",
                true,
                &mut app,
                &mut |app| {
                    let _ = app.update(Message::Editor(Action::Insert("x".into())));
                    let head = app.editor.editor().selection().head;
                    let _ = app.editor.link_at(head);
                },
            );
            time("pohyb kurzoru", true, &mut app, &mut |app| {
                let _ = app.update(Message::Editor(Action::Move(Motion::Left, false)));
            });
            let _ = app.update(Message::OpenFind { replace: false });
            let _ = app.update(Message::FindInput("slovo".into()));
            time(
                "stisk s otevřeným hledáním",
                true,
                &mut app,
                &mut |app| {
                    let _ = app.update(Message::Editor(Action::Insert("x".into())));
                },
            );
            app.close_find();
            // Softwarové kreslení (tiny-skia) je horní odhad, v okně kreslí GPU: nehlídá se.
            time(
                "snímek (view + sazba + kreslení)",
                false,
                &mut app,
                &mut |app| {
                    let _ = app.update(Message::Editor(Action::Insert("x".into())));
                    let mut ui = iced_test::Simulator::with_size(
                        Settings::default(),
                        Size::new(1280.0, 900.0),
                        app.view(),
                    );
                    let _ = ui.snapshot(&app.theme());
                },
            );
            // Rozpad sazby řádku s kurzorem v cosmic-text (#272): tvar bez cache slov, tvar
            // s cache slov (jako po stisku: slova kromě psaného už jsou v cache) a rozvržení.
            let buffer = app.editor.text_layout();
            let row = app.editor.editor().cursor().line;
            let mut line = buffer.lines[row].clone();
            let font_size = buffer.metrics().font_size;
            let (width, _) = buffer.size();
            let (wrap, mono, tab) = (buffer.wrap(), buffer.monospace_width(), buffer.tab_width());
            let mut system = font_system()
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let fs = system.raw();
            let part = |label: &str, f: &mut dyn FnMut()| {
                let start = Instant::now();
                for _ in 0..n {
                    f();
                }
                let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
                println!("{name}: sazba řádku {row}: {label}: {ms:.3} ms");
            };
            part("tvar bez cache slov", &mut || {
                // Dva úklidy s nulovým stářím cache vyprázdní.
                fs.shape_run_cache.trim(0);
                fs.shape_run_cache.trim(0);
                line.reset_shaping();
                let _ = line.shape(fs, tab);
            });
            part("tvar s cache slov", &mut || {
                line.reset_shaping();
                let _ = line.shape(fs, tab);
            });
            part("rozvržení (layout)", &mut || {
                line.reset_layout();
                let _ = line.layout(fs, font_size, width, wrap, mono, tab);
            });
            // Kde je čas tvaru (#272): tentýž text bez bidi (`ShapeSpan` místo `ShapeLine`,
            // rozdíl je `BidiInfo::new` nad celým řádkem) a s výchozími atributy (rozdíl je cena
            // úseků zvýraznění v klíči cache slov).
            let text = line.text().to_owned();
            let attrs = line.attrs_list().clone();
            let plain = cosmic_text::AttrsList::new(&attrs.defaults());
            let shaped = line.shape(fs, tab).clone();
            if let Some(level) = shaped.spans.first().map(|span| span.level) {
                let mut span = cosmic_text::ShapeSpan::new(
                    fs,
                    &text,
                    &attrs,
                    0..text.len(),
                    shaped.rtl,
                    level,
                    cosmic_text::Shaping::Advanced,
                );
                part("tvar s cache slov bez bidi", &mut || {
                    span.build(
                        fs,
                        &text,
                        &attrs,
                        0..text.len(),
                        shaped.rtl,
                        level,
                        cosmic_text::Shaping::Advanced,
                    );
                });
            }
            // První průchod naplní cache slov pro výchozí atributy, měří se až další.
            let mut bare = shaped;
            bare.build(fs, &text, &plain, cosmic_text::Shaping::Advanced, tab);
            part("tvar s cache slov bez zvýraznění", &mut || {
                bare.build(fs, &text, &plain, cosmic_text::Shaping::Advanced, tab);
            });
        }
        if cfg!(debug_assertions) {
            println!("ladicí sestavení: práh {limit:.1} ms se nekontroluje (spusť s --release)");
            return;
        }
        assert!(
            over.is_empty(),
            "kroky nad prahem (cíl {target} ms × rezerva {margin}):\n{}",
            over.join("\n")
        );
    }
}
