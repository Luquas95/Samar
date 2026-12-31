use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, PoisonError, Weak};

use iced::advanced::graphics::text::cosmic_text::{
    Attrs, AttrsList, Buffer, BufferLine, Cursor, Family, FontSystem, LayoutRun, LineEnding,
    Metrics, Scroll, Shaping, Wrap,
};
use iced::advanced::graphics::text::font_system;
use iced::advanced::mouse::click;
use iced::{Color, Font, Point, Rectangle, Size, font};
use std::ops::{Range, RangeInclusive};

use samar_core::EditorMode;
use samar_editor::{Editor, LineEdit, Movement, Position, Search};
use samar_index::IndexedTask;
use samar_md::{
    FootnoteKind, FormulaError, LineBlock, LineMarks, NewInstance, StatusKind, TableOp,
    TaskStatuses, ToggleOptions,
};

use super::embeds::{EmbedBody, EmbedKey, EmbedStore};
use super::images::{ImageLoader, LoadedImage};
use super::links::{ContextRequest, HoverLink, LinkIndex, LinkRequest, LinkSpan};
use super::syntax::ScriptResults;

mod embed_preview;
mod script_ui;

use super::syntax::{EMBED_INSET, EMBED_PAD, Env, QueryRow, Styler, SyntaxColors, TablePart};
pub use script_ui::{Align, Paint, SERIES_COLORS, ScriptHit, series_colors};

/// Výška řádku jako násobek velikosti písma.
pub(crate) const LINE_HEIGHT_FACTOR: f32 = 1.4;
const TAB_WIDTH: u16 = 4;
const CURSOR_WIDTH: f32 = 2.0;

/// Pohyb kurzoru ve widgetu. Svislé pohyby se počítají po vizuálních (zalomených) řádcích.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    LineStart,
    LineEnd,
    WordLeft,
    WordRight,
    DocStart,
    DocEnd,
}

/// Změna, kterou widget žádá po modelu. Souřadnice bodů jsou relativní k widgetu.
#[derive(Debug, Clone)]
pub enum Action {
    Insert(String),
    /// Vložení ze schránky (Ctrl+V): tabulka z tabulkového procesoru se převede na Markdown.
    Paste(String),
    /// Znak napsaný na klávesnici: párování závorek a obalení výběru.
    Type(char),
    /// Enter: pokračování seznamu, zaškrtávátka a citace.
    Newline,
    /// Tab a Shift+Tab: odsazení řádků seznamu a vybraných řádků.
    Indent,
    Outdent,
    Backspace,
    Delete,
    DeleteWordBackward,
    DeleteWordForward,
    /// Vyjmutí: smaže výběr (text do schránky už zapsal widget).
    DeleteSelection,
    Move(Motion, bool),
    SelectAll,
    Undo,
    Redo,
    Click {
        point: Point,
        kind: click::Kind,
        extend: bool,
    },
    Drag(Point),
    /// Myš chvíli stojí nad odkazem (`Some`) nebo ho opustila (`None`); pro náhled.
    Hover(Option<HoverLink>),
    /// Ctrl+klik: na odkazu ho otevře v novém tabu, jinak přidá kurzor.
    AddCursor(Point),
    /// Klepnutí prstem na vykreslený odkaz v Live Preview: otevře ho (#122).
    FollowLink(Point),
    /// Pravé tlačítko nebo dlouhý stisk: kontextové menu (#206). `point` je v editoru,
    /// `window` v okně (tam se menu ukáže).
    ContextMenu {
        point: Point,
        window: Point,
    },
    /// Ctrl+Alt+šipka: přidá kurzor o řádek výš (`-1`) nebo níž (`1`).
    AddCursorVertical(i8),
    /// Klik na zaškrtávátko úkolu: přepne stav na další (`[ ]` → `[x]` → `[ ]`, `[/]` → `[x]`…),
    /// doplní datum dokončení a u opakovaného úkolu vloží novou instanci. `index` je znak `[`.
    ToggleTask(usize),
    /// Klik na zaškrtávátko úkolu ve výsledku bloku `tasks`: úkol v poznámce `path` na řádku
    /// `line` s textem `text` (z indexu).
    QueryToggle {
        path: String,
        line: usize,
        text: String,
    },
    /// Klik na text úkolu ve výsledku bloku `tasks`: otevře jeho poznámku na řádku.
    QueryOpen {
        path: String,
        line: usize,
    },
    /// Klik na odkaz, tlačítko nebo pole ve výstupu bloku `samar-js`.
    Script(ScriptHit),
    /// Klik na hlavičku calloutu: sbalí nebo rozbalí ho. `line` je řádek hlavičky.
    ToggleFold(usize),
    /// Sbalí nebo rozbalí nadpis či položku na řádku kurzoru (jinak sekci, ve které kurzor je).
    FoldAtCursor,
    /// Sbalí všechny nadpisy (`true`), nebo všechno rozbalí.
    FoldAll(bool),
    /// Ctrl+kolečko: kladné zvětší text, záporné zmenší (obslouží aplikace).
    Zoom(f32),
    /// Ctrl+K: vloží blok kódu, s výběrem ho obalí.
    CodeBlock,
    /// Alt+↑ / Alt+↓: přesun řádků výběru (`true` nahoru).
    MoveLines(bool),
    DuplicateLines,
    DeleteLines,
    /// Přepnutí komentáře `%% %%` na řádcích výběru.
    ToggleComment,
    /// Nadpis úrovně 1–6 na řádcích výběru (0 odebere).
    Heading(usize),
    /// Přepnutí odrážek, číslování nebo úkolů na řádcích výběru.
    List(samar_editor::ListKind),
    /// Vloží odkaz `[text](url)`; `Some` je adresa ze schránky.
    InsertLink(Option<String>),
    /// Prostřední tlačítko: vloží primární výběr (Wayland, X11) v bodě.
    PastePrimary {
        point: Point,
        text: String,
    },
    /// Obrázek z internetu se stáhl: přepočítá sazbu.
    RefreshImages,
    /// Vložení bez textu ve schránce: aplikace zkusí obrázek a uloží ho jako přílohu.
    PasteImage,
    /// Soubor přetažený zvenku a puštěný v bodě; aplikace ho uloží jako přílohu a vloží odkaz.
    DropFile {
        point: Point,
        path: std::path::PathBuf,
    },
    /// Puštění přetaženého výběru v bodě: přesun, s Ctrl kopie.
    DropSelection {
        point: Point,
        copy: bool,
    },
    /// Přesune kurzor na začátek řádku a ukáže ho (osnova, položka obsahu).
    GotoLine(usize),
    /// Widget zkopíroval kód bloku, jehož úvodní ohrada je na řádku `usize`; tlačítko to ukáže.
    Copied(usize),
    /// Švihnutí prstem do strany (`1` doprava, `-1` doleva); mění panely, editor ho jen předá.
    Swipe(i8),
    /// Ctrl+D: vybere slovo, pak další výskyt vybraného textu.
    SelectNext,
    /// Escape: zruší všechny kurzory kromě primárního.
    CollapseCursors,
    /// Posun o počet pixelů, kladné číslo je dolů.
    Scroll(f32),
    /// Vodorovný posun o počet pixelů (jen bez zalamování řádků), kladné číslo je doprava.
    ScrollHorizontal(f32),
    /// Vodorovný posun jedné tabulky nebo bloku kódu na výšce `y` (při zalamování, ADR 0053).
    ScrollBlock {
        y: f32,
        pixels: f32,
    },
    /// Posuvník: začátek viditelné části jako zlomek dokumentu (0 = začátek, 1 = konec).
    ScrollTo(f32),
    Resize(Size),
}

/// Barva dekorace bloku; widget ji převede na barvu z tématu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Barva textu.
    Normal,
    Muted,
    Accent,
    Warning,
    Error,
}

/// Dekorace vykresleného bloku (souřadnice relativní k widgetu), kterou widget nakreslí
/// k sazbě: čára, orámování kódu, pruh calloutu a popisky.
#[derive(Debug, Clone, PartialEq)]
pub enum Decor {
    Rule(Rectangle),
    /// Tečka odrážky seznamu (kruh vepsaný do obdélníku).
    Dot(Rectangle),
    /// Čára mřížky tabulky (barva rámečků).
    Grid(Rectangle),
    Panel(Rectangle),
    Bar(Rectangle, Tone),
    /// Podtržení neznámého slova (kontrola pravopisu).
    Squiggle(Rectangle),
    Label {
        rect: Rectangle,
        text: String,
        tone: Tone,
        bold: bool,
        /// Řádek hlavičky sbalitelného calloutu; klik na popisek ho sbalí nebo rozbalí.
        fold: Option<usize>,
    },
    /// Položka vykresleného obsahu (` ```toc `); klik přesune kurzor na nadpis na řádku `line`.
    TocEntry {
        rect: Rectangle,
        text: String,
        line: usize,
    },
    /// Úkol ve výsledku bloku ` ```tasks `: zaškrtávátko `check` přepne úkol, klik na zbytek
    /// řádku otevře jeho poznámku.
    TaskEntry {
        rect: Rectangle,
        check: Rectangle,
        text: String,
        /// Odkud úkol je (poznámka › nadpis), kreslí se tlumeně vpravo.
        backlink: Option<String>,
        path: String,
        line: usize,
        /// Text úkolu z indexu.
        source: String,
        status: char,
        kind: StatusKind,
        blocked: bool,
    },
    /// Tlačítko „kopírovat“ v hlavičce bloku kódu; `line` je řádek úvodní ohrady.
    Copy {
        rect: Rectangle,
        text: String,
        line: usize,
        /// Kód byl právě zkopírován.
        done: bool,
    },
    /// Plocha výstupu skriptu (průběh, heatmapa, legenda grafu).
    Fill {
        rect: Rectangle,
        paint: Paint,
    },
    /// Text výstupu skriptu s měřítkem písma a zarovnáním.
    Text {
        rect: Rectangle,
        text: String,
        tone: Tone,
        scale: f32,
        bold: bool,
        align: Align,
    },
    /// Vzorec: obrázek se vysází při kreslení v barvě textu (viz `math_cache`).
    Math {
        rect: Rectangle,
        latex: String,
        display: bool,
        size: f32,
    },
    /// Diagram mermaid: obrázek se vykreslí při kreslení v barvách tématu (viz `diagram_cache`).
    Diagram {
        rect: Rectangle,
        source: String,
        /// Velikost písma, při které se diagram sází.
        size: f32,
    },
    /// Graf ze skriptu: obrázek se vykreslí při kreslení v barvách řad odvozených z motivu
    /// (`script_ui::series_colors`).
    Chart {
        rect: Rectangle,
        kind: samar_script::ChartKind,
        labels: Vec<String>,
        series: Vec<samar_script::Series>,
    },
    /// Obrázek uprostřed řádku (UX-08) nebo podklad mapy.
    Picture {
        rect: Rectangle,
        handle: iced::widget::image::Handle,
    },
    /// Dlaždice mapy oříznutá na plochu mapy (`clip`).
    Tile {
        rect: Rectangle,
        clip: Rectangle,
        handle: iced::widget::image::Handle,
    },
    /// Předěl vrstvy: další dekorace se kreslí nad vším předchozím, i nad obrázky (značky mapy
    /// nad dlaždicemi, #135).
    Layer,
    /// Klikací místo výstupu skriptu (nekreslí se).
    Hit {
        rect: Rectangle,
        hit: ScriptHit,
    },
    /// Plocha vysázeného obsahu embedu poznámky: widget do ní nakreslí náhled `key`
    /// ([`EditorState::embed_preview`]) oříznutý na `rect` (#271).
    Embed {
        rect: Rectangle,
        key: EmbedKey,
    },
}

/// Barva pruhu a titulku calloutu podle typu.
fn callout_tone(kind: &str) -> Tone {
    match kind {
        "warning" | "caution" | "attention" => Tone::Warning,
        "danger" | "error" | "bug" | "failure" | "fail" | "missing" => Tone::Error,
        "quote" | "cite" => Tone::Muted,
        _ => Tone::Accent,
    }
}

/// Šířka pruhu calloutu a odsazení titulku od něj.
const CALLOUT_BAR: f32 = 2.0;
const CALLOUT_INSET: f32 = 8.0;
/// Odsazení jazyka a tlačítka „kopírovat“ od okraje bloku kódu.
pub(crate) const CODE_INSET: f32 = 8.0;
/// Rámeček bloku kódu začíná tolik vlevo od textu, aby kód nebyl nalepený na čáru (UX-15).
/// Widget pro to kreslí dekorace i kousek vlevo od plochy textu.
pub(crate) const CODE_TEXT_PAD: f32 = 8.0;
/// Odsazení obsahu bloku `toc` od horního okraje (polovina vnitřního okraje bloku).
const TOC_PAD: f32 = 3.0;

/// Rámeček bloku kódu od `top` do `bottom`: vlevo s odstupem [`CODE_TEXT_PAD`] od textu.
fn code_panel_rect(width: f32, top: f32, bottom: f32) -> Rectangle {
    Rectangle::new(
        Point::new(0.5 - CODE_TEXT_PAD, top),
        Size::new(width - 1.0 + CODE_TEXT_PAD, bottom - top),
    )
}

/// Zaškrtávátko úkolu vykreslené v sazbě.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaskRect {
    pub rect: Rectangle,
    /// Index znaku `[` v modelu.
    pub index: usize,
    /// Znak stavu a jeho druh.
    pub status: char,
    pub kind: StatusKind,
    /// Úkol čeká na jiný otevřený úkol (`⛔ id`).
    pub blocked: bool,
}

impl TaskRect {
    /// Hotový úkol (plné zaškrtávátko).
    pub fn checked(&self) -> bool {
        self.kind == StatusKind::Done
    }
}

/// Úkoly v editoru: stavy, dokončování a ID otevřených úkolů vaultu (pro závislosti).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSettings {
    pub statuses: TaskStatuses,
    pub done_date: bool,
    pub cancelled_date: bool,
    pub new_instance: NewInstance,
    /// ID (`🆔`) otevřených úkolů vaultu; úkol s `⛔` na některé z nich je blokovaný.
    pub open_ids: HashSet<String>,
    /// Všechny úkoly vaultu z indexu (výsledky bloků `tasks`).
    pub all: Arc<Vec<IndexedTask>>,
    /// Dnešní datum pro dotazy (`due today`).
    pub today: jiff::civil::Date,
}

impl Default for TaskSettings {
    fn default() -> Self {
        Self {
            statuses: TaskStatuses::default(),
            done_date: true,
            cancelled_date: true,
            new_instance: NewInstance::Above,
            open_ids: HashSet::new(),
            all: Arc::default(),
            today: crate::clock::today(),
        }
    }
}

impl TaskSettings {
    /// Volby pro přepnutí úkolu k dnešnímu dni.
    pub(crate) fn toggle_options(&self, today: jiff::civil::Date) -> ToggleOptions {
        ToggleOptions {
            today,
            done_date: self.done_date,
            cancelled_date: self.cancelled_date,
            new_instance: self.new_instance,
        }
    }

    /// Je úkol s textem řádku `line` blokovaný otevřeným úkolem?
    pub fn is_blocked(&self, line: &str) -> bool {
        if self.open_ids.is_empty() {
            return false;
        }
        let Some(at) = line.find('⛔') else {
            return false;
        };
        let rest = line[at + '⛔'.len_utf8()..].trim_start_matches('\u{fe0f}');
        let value = rest.find(TASK_MARKERS).map_or(rest, |end| &rest[..end]);
        samar_md::dependencies(value)
            .iter()
            .any(|id| self.open_ids.contains(id))
    }
}

/// Emoji, která začínají další metadata úkolu (konec hodnoty `⛔`).
const TASK_MARKERS: [char; 13] = [
    '📅', '⏳', '🛫', '➕', '✅', '❌', '🔁', '🆔', '🔺', '⏫', '🔼', '🔽', '⏬',
];

/// Rodina písma pro sazbu; `Font::with_name` vyžaduje `'static`, takže se jen přenáší.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FamilySpec {
    Name(&'static str),
    Monospace,
}

impl From<Font> for FamilySpec {
    fn from(font: Font) -> Self {
        match font.family {
            font::Family::Name(name) => Self::Name(name),
            _ => Self::Monospace,
        }
    }
}

impl FamilySpec {
    pub(super) fn attrs(self) -> Attrs<'static> {
        Attrs::new().family(match self {
            Self::Name(name) => Family::Name(name),
            Self::Monospace => Family::Monospace,
        })
    }
}

/// Model editoru spolu se sazbou. Sazba (cosmic-text) se po každé úpravě přepočítá jen pro
/// změněné řádky podle [`LineEdit`], takže psaní nezávisí na délce dokumentu.
#[derive(Debug)]
pub struct EditorState {
    /// Ctrl+kolečko mění zoom (modul Zoom textu), jinak posouvá.
    wheel_zoom: bool,
    /// Zalamují se dlouhé řádky (`[editor] wrap`)? Bez zalamování se roluje i vodorovně.
    wrap: bool,
    /// Vodorovný posun jednotlivých tabulek a bloků kódu při zalamování (ADR 0053).
    bands: BlockScroll,
    /// Neznámá slova z kontroly pravopisu: řádek, bajty, slovo, návrhy. Po úpravě textu se
    /// kreslí jen ta, jejichž slovo na místě pořád je.
    misspellings: Vec<(usize, Range<usize>, String, Vec<String>)>,
    editor: Editor,
    buffer: Arc<Buffer>,
    family: FamilySpec,
    size: f32,
    viewport: Size,
    /// Vodorovná pozice, kterou drží svislý pohyb přes kratší řádky.
    goal_x: Option<f32>,
    /// Slovo vybrané dvojklikem nebo dlouhým stiskem: tažení po něm ho drží a rozšiřuje výběr
    /// od jeho okraje (jinak by chvění prstu výběr sbalilo).
    word_anchor: Option<Range<usize>>,
    /// Nalezené shody (hledání v poznámce) jako rozsahy znaků a ta aktuální.
    highlights: Vec<Range<usize>>,
    current_highlight: Option<usize>,
    /// Vstup patří jinému prvku (pole hledání), editor klávesy ignoruje, dokud se do něj nekliknul.
    suspended: bool,
    /// Obrázky poznámek; bez něj se řádky s obrázky ukazují jako zdroj.
    images: Option<ImageLoader>,
    /// Zvyšuje se, když má widget znovu převzít fokus (po zavření hledání).
    focus_epoch: u64,
    /// Zvýraznění Markdownu, rozbor řádků a skrývání značek v Live Preview.
    styler: Styler,
    /// Odkazy v textu pro klikání; parsují se líně a platí pro jednu revizi textu.
    links: RefCell<Option<LinkIndex>>,
    /// Odkaz, který má aplikace sledovat (klik v režimu čtení, Ctrl+klik).
    link_request: Option<LinkRequest>,
    /// Kontextové menu, které má aplikace otevřít.
    context_request: Option<ContextRequest>,
    /// Poslední švihnutí, na které aplikace ještě nereagovala.
    swipe: Option<i8>,
    /// Šipky nahoru a dolů, Enter, Tab a Escape patří otevřené nabídce, ne editoru.
    intercepts_keys: bool,
    /// Obsah embedů poznámek a ty, na které se už ptalo.
    embeds: EmbedStore,
    embeds_requested: HashSet<EmbedKey>,
    /// Vysázené náhledy embedů (vnořené editory v režimu čtení, #271) a jak se kreslí obsah
    /// každého embedu; viz `embed_preview`.
    embed_previews: HashMap<EmbedKey, embed_preview::EmbedPreview>,
    embed_bodies: Arc<HashMap<EmbedKey, EmbedBody>>,
    /// Řetěz embedů, ve kterém tento stav je (náhled embedu); prázdný u editoru poznámky.
    embed_chain: Arc<Vec<super::embeds::ChainLink>>,
    /// Cíl odkazu poznámky, kterou náhled ukazuje; embed s prázdným cílem (`![[#Nadpis]]`)
    /// v ní míří sem. U editoru poznámky prázdný (řeší ho aplikace podle otevřené poznámky).
    embed_owner: String,
    /// Poznámka, kterou náhled embedu ukazuje (cesta ve vaultu), a řádek jejího souboru, který
    /// odpovídá prvnímu řádku náhledu; podle toho se úkol v panelu přepne ve zdrojové
    /// poznámce (#281). `None` u editoru poznámky a u náhledu bez cesty z indexu.
    embed_source: Option<(String, usize)>,
    /// Prodleva před náhledem odkazu po najetí; `None` = náhled je vypnutý.
    preview_delay: Option<std::time::Duration>,
    /// První den týdne v kalendářích skriptů.
    week_start: samar_core::date::WeekStart,
    /// Poslední změna hoveru, kterou si aplikace ještě nepřevzala.
    hover_change: Option<Option<HoverLink>>,
    /// Řádek úvodní ohrady bloku kódu, jehož kód se právě zkopíroval (do další akce).
    copied: Option<usize>,
    /// Počet slov a znaků pro revizi textu (stavový řádek se kreslí často).
    stats: RefCell<Option<(u64, samar_md::TextStats)>>,
    /// Počty slov a znaků po řádcích (`None`: řádek se od posledního počítání změnil), aby
    /// se po úpravě nepočítal celý dokument znovu (#228).
    line_stats: RefCell<Vec<Option<samar_md::TextStats>>>,
    /// Vlastnosti frontmatteru pro revizi textu (panel vlastností).
    properties: RefCell<Option<(u64, Option<Vec<samar_md::PropertyEntry>>)>>,
    /// Stavy a dokončování úkolů, úkoly vaultu (bloky `tasks`) a otevřená ID úkolů.
    tasks: Arc<TaskSettings>,
    /// Cesta poznámky v editoru (pro `{{query.file.path}}` v blocích `tasks`).
    note_path: Option<Arc<str>>,
    /// Klik na úkol ve výsledku bloku `tasks`, který má vyřídit aplikace.
    task_request: Option<TaskRequest>,
    /// Klik ve výstupu bloku `samar-js`, který má vyřídit aplikace.
    script_request: Option<ScriptHit>,
    /// Viditelné řádky sazby přebarvené pro výběr (poslední použité).
    selected: RefCell<Option<SelectedLines>>,
    /// Změřené šířky textů výstupů skriptů (text, tučně).
    text_widths: RefCell<HashMap<(String, bool), f32>>,
    /// Obrázky grafů skriptů podle obsahu a velikosti.
    charts: RefCell<HashMap<u64, iced::widget::image::Handle>>,
    /// Jazyky bloků, které se vykreslují (zapnuté moduly); ostatní jsou obyčejný kód.
    blocks: Arc<BTreeSet<&'static str>>,
    /// Výsledky bloků `samar-js` podle zdroje (počítá je aplikace).
    scripts: Arc<ScriptResults>,
    /// Jazyky bloků Wasm rozšíření.
    extensions: Arc<BTreeSet<String>>,
    /// Cíle odkazů, které nikam nevedou (malými písmeny, UX-10).
    missing_links: Arc<HashSet<String>>,
}

/// Požadavek z výsledku bloku `tasks` na úkol v poznámce `path` na řádku `line`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskRequest {
    /// Přepnout stav úkolu v jiné poznámce; `text` je text úkolu z indexu (kontrola, že se
    /// řádek mezitím nezměnil).
    Toggle {
        path: String,
        line: usize,
        text: String,
    },
    /// Otevřít poznámku na řádku úkolu.
    Open { path: String, line: usize },
}

/// Viditelný (zalomený) úsek řádku: bajty v řádku a zda je první či poslední v odstavci.
struct VisualRun {
    start: usize,
    end: usize,
    first: bool,
    last: bool,
}

/// Přebarvená kopie viditelných řádků sazby a z čeho vznikla ([`EditorState::selected_text_buffer`]).
#[derive(Debug, Clone)]
struct SelectedLines {
    /// Text a atributy řádků, a jestli jsou bez zalamování (ADR 0053).
    source: Vec<(String, AttrsList, bool)>,
    scroll: Scroll,
    viewport: Size,
    size: f32,
    wrap: bool,
    color: Color,
    buffer: Arc<Buffer>,
}

/// Stav editoru tabu na pozadí (#211): text s historií undo, výběr a rolování.
#[derive(Debug)]
pub struct TabState {
    editor: Editor,
    scroll: Scroll,
}

/// Co si stav editoru přenáší při načtení jiného textu (`load_text`).
struct Carried {
    images: Option<ImageLoader>,
    tasks: Arc<TaskSettings>,
    note_path: Option<Arc<str>>,
    blocks: Arc<BTreeSet<&'static str>>,
    scripts: Arc<ScriptResults>,
    extensions: Arc<BTreeSet<String>>,
}

impl Default for Carried {
    fn default() -> Self {
        Self {
            images: None,
            tasks: Arc::default(),
            note_path: None,
            blocks: Arc::new(BTreeSet::from([
                "tasks",
                "toc",
                "samar-js",
                "query",
                "progress",
                "heatmap",
                "button",
                "base",
                "dataview",
                "dataviewjs",
                "math",
                "mermaid",
                "columns",
                "timeline",
                "statblock",
            ])),
            scripts: Arc::default(),
            extensions: Arc::default(),
        }
    }
}

impl EditorState {
    pub fn new(text: &str, font: Font, size: f32) -> Self {
        Self::with_family(
            text,
            FamilySpec::from(font),
            size,
            Styler::new(None, EditorMode::default()),
            Carried::default(),
        )
    }

    fn with_family(
        text: &str,
        family: FamilySpec,
        size: f32,
        mut styler: Styler,
        carried: Carried,
    ) -> Self {
        let Carried {
            images,
            tasks,
            note_path,
            blocks,
            scripts,
            extensions,
        } = carried;
        let viewport = Size::new(800.0, 600.0);
        let editor = Editor::new(text);

        let mut buffer = Buffer::new_empty(metrics(size));
        {
            let mut system = font_system()
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let fs = system.raw();
            buffer.set_wrap(fs, Wrap::WordOrGlyph);
            buffer.set_tab_width(fs, TAB_WIDTH);
            buffer.set_size(fs, Some(viewport.width), Some(viewport.height));
            buffer.lines = (0..editor.buffer().len_lines())
                .map(|i| line(editor.buffer().line_text(i), family))
                .collect();
            buffer.set_scroll(Scroll::default());
            styler.reset(buffer.lines.len());
            let env = Env {
                family,
                size,
                images: images.clone(),
                view: viewport,
                embeds: EmbedStore::default(),
                embed_bodies: Arc::default(),
                tasks: tasks.clone(),
                note: note_path.clone(),
                blocks: blocks.clone(),
                scripts: scripts.clone(),
                extensions: extensions.clone(),
                scroll_blocks: true,
                find_current: None,
                missing_links: Arc::default(),
            };
            styler.rehighlight_lazy(&mut buffer, &env, 0, super::syntax::FIRST_WINDOW);
            styler.align_tables(&mut buffer, fs, &env);
            buffer.shape_until_scroll(fs, false);
        }

        let mut state = Self {
            misspellings: Vec::new(),
            wheel_zoom: true,
            wrap: true,
            bands: BlockScroll::default(),
            editor,
            buffer: Arc::new(buffer),
            family,
            size,
            viewport,
            goal_x: None,
            word_anchor: None,
            highlights: Vec::new(),
            current_highlight: None,
            suspended: false,
            focus_epoch: 0,
            copied: None,
            images,
            styler,
            links: RefCell::new(None),
            link_request: None,
            context_request: None,
            swipe: None,
            intercepts_keys: false,
            embeds: EmbedStore::default(),
            embeds_requested: HashSet::new(),
            embed_previews: HashMap::new(),
            embed_bodies: Arc::default(),
            embed_chain: Arc::default(),
            embed_owner: String::new(),
            embed_source: None,
            preview_delay: None,
            week_start: samar_core::date::WeekStart::default(),
            hover_change: None,
            stats: RefCell::new(None),
            line_stats: RefCell::new(Vec::new()),
            properties: RefCell::new(None),
            tasks,
            note_path,
            task_request: None,
            script_request: None,
            selected: RefCell::new(None),
            text_widths: RefCell::new(HashMap::new()),
            charts: RefCell::new(HashMap::new()),
            blocks,
            scripts,
            extensions,
            missing_links: Arc::default(),
        };
        state.refresh_look();
        state
    }

    /// Uspí vstup z klávesnice (fokus je jinde); klik do editoru ho probudí.
    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
    }

    /// Požádá widget, aby znovu převzal fokus a probudí vstup z klávesnice.
    pub fn request_focus(&mut self) {
        // Číslo je společné všem editorům: po výměně editoru (jiný tab, druhá polovina okna)
        // tak nejde splést novou žádost se starou.
        static EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.suspended = false;
        self.focus_epoch = EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn focus_epoch(&self) -> u64 {
        self.focus_epoch
    }

    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Zapne (nebo vypne) zvýraznění Markdownu s danými barvami.
    /// Tab vloží `spaces` mezer (0 = tabulátor).
    pub fn set_indent_spaces(&mut self, spaces: usize) {
        self.editor.set_indent_spaces(spaces);
    }

    /// Barvy zvýraznění, se kterými editor právě sází (pro testy).
    #[cfg(test)]
    pub fn syntax(&self) -> Option<SyntaxColors> {
        self.styler.colors()
    }

    pub fn set_syntax(&mut self, syntax: Option<SyntaxColors>) {
        if self.styler.colors() == syntax {
            return;
        }
        self.styler.set_colors(syntax);
        self.rebuild_embed_previews();
        self.restyle();
    }

    pub fn mode(&self) -> EditorMode {
        self.styler.mode()
    }

    /// Lze do textu psát (ne v režimu čtení)?
    pub fn is_editable(&self) -> bool {
        self.styler.mode().is_editable()
    }

    /// Přepne režim (Zdroj, Live Preview, čtení).
    pub fn set_mode(&mut self, mode: EditorMode) {
        if self.styler.mode() == mode {
            return;
        }
        self.styler.set_mode(mode);
        self.restyle();
    }

    /// Nastaví hledání obrázků (po otevření vaultu); bez něj se obrázky nevykreslují.
    pub fn set_images(&mut self, images: Option<ImageLoader>) {
        self.images = images;
        self.rebuild_embed_previews();
        self.restyle();
    }

    fn env(&self) -> Env {
        Env {
            family: self.family,
            size: self.size,
            images: self.images.clone(),
            view: self.viewport,
            embeds: self.embeds.clone(),
            embed_bodies: self.embed_bodies.clone(),
            tasks: self.tasks.clone(),
            note: self.note_path.clone(),
            blocks: self.blocks.clone(),
            scripts: self.scripts.clone(),
            extensions: self.extensions.clone(),
            scroll_blocks: self.wrap,
            find_current: self.find_current(),
            missing_links: self.missing_links.clone(),
        }
    }

    /// Nastaví cíle odkazů otevřené poznámky, které nikam nevedou; v Live Preview a čtení se
    /// kreslí tlumeně (UX-10).
    pub fn set_missing_links(&mut self, missing: HashSet<String>) {
        if *self.missing_links == missing {
            return;
        }
        self.missing_links = Arc::new(missing);
        self.restyle();
    }

    /// Aktuální shoda hledání jako řádek a bajtový rozsah v něm (u shody přes víc řádků jen
    /// první řádek); její písmo dostane barvu čitelnou na plném podbarvení (#281).
    fn find_current(&self) -> Option<(usize, Range<usize>)> {
        let range = self.highlights.get(self.current_highlight?)?;
        let start = self.cursor_at(range.start);
        let end = self.cursor_at(range.end);
        let line_end = self.editor.buffer().line_text(start.line).len();
        let stop = if end.line == start.line {
            end.index
        } else {
            line_end
        };
        (start.index < stop).then_some((start.line, start.index..stop))
    }

    /// Zbývají řádky dlouhé poznámky, které se ještě nezvýraznily?
    pub fn highlight_pending(&self) -> bool {
        self.styler.is_pending()
    }

    /// Zvýrazní další dávku řádků dlouhé poznámky. Vrací `true`, když ještě něco zbývá.
    pub fn highlight_step(&mut self) -> bool {
        if !self.styler.is_pending() {
            return false;
        }
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        let mut more = false;
        self.with_buffer(|buffer, fs, _, _| {
            more = styler.highlight_step(buffer, &env, super::syntax::STEP_LINES);
            styler.align_tables(buffer, fs, &env);
        });
        self.styler = styler;
        self.relayout_blocks();
        self.refresh_look();
        more
    }

    /// Znovu obarví všechny řádky (po změně barev, písma nebo režimu).
    fn restyle(&mut self) {
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, _, _| {
            styler.restyle(buffer, &env);
            styler.align_tables(buffer, fs, &env);
            buffer.shape_until_scroll(fs, false);
        });
        self.styler = styler;
        self.relayout_blocks();
        self.refresh_look();
        self.keep_cursor_visible();
    }

    /// Řádky s kurzory nebo výběrem jako souvislé rozsahy; v Live Preview ukazují zdroj.
    fn active_lines(&self) -> Vec<RangeInclusive<usize>> {
        let text = self.editor.buffer();
        let mut ranges: Vec<RangeInclusive<usize>> = self
            .editor
            .selections()
            .into_iter()
            .map(|selection| {
                text.position(selection.start()).line..=text.position(selection.end()).line
            })
            .collect();
        ranges.sort_by_key(|range| *range.start());
        ranges
    }

    /// Po změně kurzoru nebo textu přepne řádky mezi zdrojem a vykreslením. Vrací `true`, když
    /// se změnila sazba.
    fn refresh_look(&mut self) -> bool {
        let active = self.active_lines();
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        let changed = self.with_buffer(|buffer, fs, _, _| {
            let changed = styler.set_active(buffer, &env, active);
            let changed = styler.align_tables(buffer, fs, &env) || changed;
            if changed {
                buffer.shape_until_scroll(fs, false);
            }
            changed
        });
        self.styler = styler;
        self.relayout_blocks();
        changed
    }

    /// Nahradí celý obsah (načtení jiné poznámky nebo změna z disku). Historie undo se zahodí,
    /// kurzor zůstane co nejblíž původní pozici.
    /// Stav pro jiný text se stejným písmem, režimem a nastavením; kurzor na začátku.
    fn rebuilt(&self, text: &str) -> Self {
        // Vypnuté tabulky (modul) platí už pro první rozbor nového textu.
        let mut styler = Styler::new(self.styler.colors(), self.styler.mode());
        styler.set_tables(self.styler.tables());
        let mut fresh = Self {
            goal_x: None,
            ..Self::with_family(
                text,
                self.family,
                self.size,
                styler,
                Carried {
                    images: self.images.clone(),
                    tasks: self.tasks.clone(),
                    note_path: self.note_path.clone(),
                    blocks: self.blocks.clone(),
                    scripts: self.scripts.clone(),
                    extensions: self.extensions.clone(),
                },
            )
        };
        fresh.preview_delay = self.preview_delay;
        fresh.week_start = self.week_start;
        fresh.editor.set_indent_spaces(self.editor.indent_spaces());
        // Volby modulů (skládání, zoom kolečkem) platí i pro další načtený dokument.
        fresh.wheel_zoom = self.wheel_zoom;
        if !self.wrap {
            fresh.set_wrap(false);
        }
        fresh.resize(self.viewport);
        if self.styler.folding() {
            fresh.set_folding(true);
        }
        fresh
    }

    /// Načte jiný dokument: nová historie, kurzor na začátku, rolování nahoře (#211).
    pub fn load_text(&mut self, text: &str) {
        *self = self.rebuilt(text);
    }

    /// Načte změnu téhož dokumentu (soubor se změnil na disku). Změna je jedna vratná úprava,
    /// historie undo, kurzor i rolování zůstanou.
    pub fn replace_text(&mut self, text: &str) {
        let mut editor = std::mem::take(&mut self.editor);
        editor.set_text(text);
        editor.drain_line_edits();
        let scroll = self.buffer.scroll();
        self.install(editor, scroll);
    }

    /// Odloží stav editoru tabu, který jde na pozadí; editor pak drží prázdný text.
    pub fn park(&mut self) -> TabState {
        let scroll = self.buffer.scroll();
        let editor = std::mem::take(&mut self.editor);
        self.load_text("");
        TabState { editor, scroll }
    }

    /// Vrátí do editoru odložený stav tabu (text, historii, výběr a rolování).
    pub fn restore(&mut self, tab: TabState) {
        let TabState { mut editor, scroll } = tab;
        editor.drain_line_edits();
        self.install(editor, scroll);
    }

    /// Postaví sazbu pro text `editor` a převezme ho i s historií a výběrem.
    fn install(&mut self, mut editor: Editor, scroll: Scroll) {
        let mut fresh = self.rebuilt(&editor.text());
        editor.set_indent_spaces(fresh.editor.indent_spaces());
        fresh.editor = editor;
        fresh.with_buffer(|buffer, fs, _, _| {
            buffer.set_scroll(scroll);
            clamp_scroll_line(buffer);
            buffer.shape_until_scroll(fs, false);
        });
        *self = fresh;
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn viewport(&self) -> Size {
        self.viewport
    }

    pub fn line_height(&self) -> f32 {
        self.size * LINE_HEIGHT_FACTOR
    }

    pub fn font_size(&self) -> f32 {
        self.size
    }

    /// Slabý odkaz na sazbu pro vykreslení; držet ho smí jen tento stav.
    pub fn raw_buffer(&self) -> Weak<Buffer> {
        Arc::downgrade(&self.buffer)
    }

    /// Viditelná část sazby s písmem barvy `color` pro kreslení vybraného textu: stejné rozložení,
    /// jen jiná barva (skryté značky zůstanou skryté). Kopie se znovu použije, dokud se nezmění
    /// text, jeho atributy, rolování ani velikost, takže tažení výběru nic nesází.
    pub fn selected_text_buffer(&self, color: Color) -> Weak<Buffer> {
        let mut scroll = self.buffer.scroll();
        let first = scroll.line;
        let last = visible_runs(&self.buffer)
            .last()
            .map_or(first, |run| run.line_i);
        let lines = self.buffer.lines.get(first..=last).unwrap_or_default();
        let unwrapped = |index: usize, line: &BufferLine| {
            self.wrap
                && line.layout_opt().is_some_and(|layout| layout.len() == 1)
                && self.styler.scroll_block(first + index).is_some()
        };
        let mut cached = self.selected.borrow_mut();
        if let Some(kept) = cached.as_ref()
            && kept.scroll == scroll
            && kept.viewport == self.viewport
            && kept.size == self.size
            && kept.wrap == self.wrap
            && kept.color == color
            && kept.source.len() == lines.len()
            && kept.source.iter().zip(lines).enumerate().all(
                |(index, ((text, attrs, block), line))| {
                    text == line.text()
                        && attrs == line.attrs_list()
                        && *block == unwrapped(index, line)
                },
            )
        {
            return Arc::downgrade(&kept.buffer);
        }
        let source: Vec<(String, AttrsList, bool)> = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                (
                    line.text().to_owned(),
                    line.attrs_list().clone(),
                    unwrapped(index, line),
                )
            })
            .collect();
        let mut system = font_system()
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let fs = system.raw();
        let mut buffer = Buffer::new_empty(self.buffer.metrics());
        buffer.set_wrap(fs, self.buffer.wrap());
        buffer.set_tab_width(fs, self.buffer.tab_width());
        let (width, height) = self.buffer.size();
        buffer.set_size(fs, width, height);
        buffer.lines = lines
            .iter()
            .map(|line| {
                let mut line = line.clone();
                let list = super::syntax::recolor(
                    line.attrs_list().clone(),
                    &(0..line.text().len()),
                    super::syntax::text_color(color),
                );
                line.set_attrs_list(list);
                line
            })
            .collect();
        for (index, (_, _, block)) in source.iter().enumerate() {
            if *block {
                super::syntax::unwrapped_layout(&mut buffer, fs, index);
            } else {
                buffer.lines[index].layout(
                    fs,
                    self.buffer.metrics().font_size,
                    width,
                    self.buffer.wrap(),
                    self.buffer.monospace_width(),
                    self.buffer.tab_width(),
                );
            }
        }
        let kept_scroll = scroll;
        scroll.line = 0;
        buffer.set_scroll(scroll);
        let buffer = Arc::new(buffer);
        let weak = Arc::downgrade(&buffer);
        *cached = Some(SelectedLines {
            source,
            scroll: kept_scroll,
            viewport: self.viewport,
            size: self.size,
            wrap: self.wrap,
            color,
            buffer,
        });
        weak
    }

    pub fn selected_text(&self) -> Option<String> {
        self.editor.selected_text()
    }

    /// Nastaví shody hledání ke zvýraznění (`current` je index aktuální).
    pub fn set_highlights(&mut self, ranges: Vec<Range<usize>>, current: Option<usize>) {
        let before = self.find_current().map(|(line, _)| line);
        self.highlights = ranges;
        self.current_highlight = current;
        let after = self.find_current().map(|(line, _)| line);
        // Písmo aktuální shody má jinou barvu: řádky dřívější a nové shody se přebarví.
        let lines: Vec<usize> = before.into_iter().chain(after).collect();
        if lines.is_empty() {
            return;
        }
        let styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, _, _| {
            for line in lines {
                styler.reapply(buffer, &env, line);
            }
            buffer.shape_until_scroll(fs, false);
        });
        self.styler = styler;
    }

    /// Vybere rozsah a doscrolluje k němu.
    pub fn select_range(&mut self, range: Range<usize>) {
        self.editor.set_selection(range.start, range.end);
        self.goal_x = None;
        // Řádek s novým kurzorem ukáže zdroj, ostatní se vykreslí.
        self.refresh_look();
        self.keep_cursor_visible();
    }

    /// Nahradí rozsah textem jednou úpravou a výběr nechá na stejném textu (editor vlastností
    /// mění frontmatter a kurzor nemá skočit).
    pub fn replace_keeping_selection(&mut self, range: Range<usize>, text: &str) {
        let selection = self.editor.selection();
        let delta = text.chars().count() as isize - range.len() as isize;
        let map = |position: usize| {
            if position <= range.start {
                position
            } else if position >= range.end {
                position.saturating_add_signed(delta)
            } else {
                range.start
            }
        };
        let (anchor, head) = (map(selection.anchor), map(selection.head));
        self.edit(|editor| {
            editor.replace_range(range, text);
            editor.set_selection(anchor, head);
        });
    }

    /// Vlastnosti frontmatteru (prázdné bez frontmatteru, `None` při chybě YAML); počítají se
    /// jednou pro revizi textu.
    pub fn properties(&self) -> Option<Vec<samar_md::PropertyEntry>> {
        let revision = self.editor.revision();
        if let Some((cached, entries)) = self.properties.borrow().as_ref()
            && *cached == revision
        {
            return entries.clone();
        }
        let buffer = self.editor.buffer();
        let lines = buffer.len_lines();
        let entries = if lines == 0 || buffer.line_text(0).trim_end() != "---" {
            Some(Vec::new())
        } else {
            // Stačí text frontmatteru, ne celé poznámky.
            let mut text = String::from("---\n");
            let mut closed = false;
            for line in 1..lines {
                let content = buffer.line_text(line);
                text.push_str(&content);
                text.push('\n');
                if matches!(content.trim_end(), "---" | "...") {
                    closed = true;
                    break;
                }
            }
            if closed {
                samar_md::property_entries(&text)
            } else {
                Some(Vec::new())
            }
        };
        *self.properties.borrow_mut() = Some((revision, entries.clone()));
        entries
    }

    /// Nahradí rozsah textem jednou úpravou.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str) {
        self.edit(|editor| editor.replace_range(range, text));
    }

    /// Nahradí všechny shody jednou úpravou; vrací počet nahrazení.
    pub fn replace_all(&mut self, search: &Search, template: &str) -> usize {
        let mut count = 0;
        self.edit(|editor| count = editor.replace_all(search, template));
        count
    }

    /// Změna písma nebo velikosti z přenačteného tématu.
    pub fn set_font(&mut self, font: Font, size: f32) {
        let family = FamilySpec::from(font);
        if family == self.family && (size - self.size).abs() < f32::EPSILON {
            return;
        }
        self.family = family;
        self.size = size;
        self.with_buffer(|buffer, fs, _, size| {
            buffer.set_metrics(fs, metrics(size));
        });
        self.text_widths.borrow_mut().clear();
        self.measure_script_texts();
        self.rebuild_embed_previews();
        self.restyle();
    }

    pub fn apply(&mut self, action: Action) {
        let resize = matches!(
            action,
            Action::Resize(_)
                | Action::Scroll(_)
                | Action::ScrollHorizontal(_)
                | Action::ScrollBlock { .. }
                | Action::ScrollTo(_)
        );
        if !matches!(
            action,
            Action::Copied(_)
                | Action::Hover(_)
                | Action::Resize(_)
                | Action::Scroll(_)
                | Action::ScrollHorizontal(_)
                | Action::ScrollBlock { .. }
                | Action::ScrollTo(_)
                | Action::Swipe(_)
        ) {
            self.copied = None;
        }
        self.apply_action(action);
        if !resize && self.refresh_look() {
            self.keep_cursor_visible();
        }
    }

    fn apply_action(&mut self, action: Action) {
        match action {
            Action::Insert(text) => self.edit(|editor| editor.insert(&text)),
            Action::Paste(text) => {
                if self.is_editable() {
                    self.paste(&text);
                }
            }
            Action::Type(c) => self.edit(|editor| editor.type_char(c)),
            // V tabulce Enter, Tab a Shift+Tab přecházejí mezi buňkami a tabulku zarovnají.
            Action::Newline => {
                if self.editor.selection().is_empty() && self.table_op(TableOp::NextRow) {
                    return;
                }
                self.edit(Editor::insert_newline);
            }
            Action::Indent => {
                if !self.table_op(TableOp::NextCell) {
                    self.edit(Editor::indent);
                }
            }
            Action::Outdent => {
                if !self.table_op(TableOp::PreviousCell) {
                    self.edit(Editor::outdent);
                }
            }
            Action::Backspace => self.edit(Editor::backspace),
            Action::Delete => self.edit(Editor::delete),
            Action::DeleteWordBackward => self.edit(Editor::delete_word_backward),
            Action::DeleteWordForward => self.edit(Editor::delete_word_forward),
            Action::DeleteSelection => self.edit(|editor| {
                editor.delete_selection();
            }),
            Action::Undo => self.edit(|editor| {
                editor.undo();
            }),
            Action::Redo => self.edit(|editor| {
                editor.redo();
            }),
            Action::Move(motion, extend) => self.move_cursor(motion, extend),
            Action::SelectAll => {
                self.editor.select_all();
                self.goal_x = None;
            }
            Action::Click {
                point,
                kind,
                extend,
            } => {
                self.suspended = false;
                // Odkaz ve vysázeném embedu se otevře prostým klikem v každém režimu (#271).
                if kind == click::Kind::Single
                    && !extend
                    && let Some((span, source)) = self.embed_link_at(point)
                {
                    self.link_request = Some(LinkRequest {
                        link: span.link,
                        new_tab: false,
                        source,
                    });
                    return;
                }
                // V Live Preview otevře prostý klik vykreslený odkaz mimo řádek s kurzorem;
                // zdroj odkazu se upravuje kurzorem z klávesnice nebo klikem vedle (UX-07).
                if kind == click::Kind::Single
                    && !extend
                    && let Some((span, source)) = self.tap_link(point)
                {
                    self.link_request = Some(LinkRequest {
                        link: span.link,
                        new_tab: false,
                        source,
                    });
                    return;
                }
                let index = self.index_at(point);
                // V režimu čtení se odkazy otvírají prostým klikem.
                if self.mode() == EditorMode::Reading
                    && kind == click::Kind::Single
                    && !extend
                    && self.jump_to_footnote(index)
                {
                    return;
                }
                if self.mode() == EditorMode::Reading
                    && kind == click::Kind::Single
                    && !extend
                    && let Some(span) = self.link_at(index)
                {
                    self.link_request = Some(LinkRequest {
                        link: span.link,
                        new_tab: false,
                        source: String::new(),
                    });
                    return;
                }
                let anchor = self.editor.selection().anchor;
                self.word_anchor = None;
                match kind {
                    click::Kind::Single if extend => self.editor.set_selection(anchor, index),
                    click::Kind::Single => self.editor.set_selection(index, index),
                    click::Kind::Double => {
                        let range = self.editor.word_range(index);
                        self.editor.set_selection(range.start, range.end);
                        self.word_anchor = Some(range);
                    }
                    click::Kind::Triple => {
                        let range = self.editor.line_range(index);
                        self.editor.set_selection(range.start, range.end);
                    }
                }
                self.goal_x = None;
            }
            Action::Drag(point) => {
                let index = self.index_at(point);
                // Tažení po dvojkliku rozšiřuje výběr po celých slovech (#214).
                match self.word_anchor.clone() {
                    Some(word) if index < word.start => {
                        let start = self.editor.word_range(index).start;
                        self.editor.set_selection(word.end, start);
                    }
                    Some(word) if index > word.end => {
                        let end = self.editor.word_range(index).end;
                        self.editor.set_selection(word.start, end);
                    }
                    Some(word) => self.editor.set_selection(word.start, word.end),
                    None => {
                        let anchor = self.editor.selection().anchor;
                        self.editor.set_selection(anchor, index);
                    }
                }
                self.goal_x = None;
                self.keep_cursor_visible();
            }
            Action::Hover(hover) => self.hover_change = Some(hover),
            Action::AddCursor(point) => {
                self.suspended = false;
                if let Some((span, source)) = self.embed_link_at(point) {
                    self.link_request = Some(LinkRequest {
                        link: span.link,
                        new_tab: true,
                        source,
                    });
                    return;
                }
                let index = self.index_at(point);
                if self.jump_to_footnote(index) {
                    return;
                }
                if let Some(span) = self.link_at(index) {
                    self.link_request = Some(LinkRequest {
                        link: span.link,
                        new_tab: true,
                        source: String::new(),
                    });
                    return;
                }
                self.editor.add_cursor(index);
                self.goal_x = None;
            }
            Action::ContextMenu { point, window } => {
                self.suspended = false;
                let index = self.index_at(point);
                let selection = self.editor.selection();
                // Klik mimo výběr přesune kurzor; ve výběru ho nechá (menu pracuje s výběrem).
                if selection.is_empty() || index < selection.start() || index > selection.end() {
                    self.editor.set_selection(index, index);
                    self.goal_x = None;
                }
                self.context_request = Some(ContextRequest {
                    window,
                    link: self.link_at(index).map(|span| span.link),
                });
            }
            Action::FollowLink(point) => {
                if let Some((span, source)) = self.tap_link(point) {
                    self.link_request = Some(LinkRequest {
                        link: span.link,
                        new_tab: false,
                        source,
                    });
                }
            }
            Action::AddCursorVertical(delta) => {
                self.editor.add_cursor_vertical(isize::from(delta));
                self.keep_cursor_visible();
            }
            Action::SelectNext => {
                self.editor.select_next_occurrence();
                self.goal_x = None;
                self.keep_cursor_visible();
            }
            Action::CollapseCursors => self.editor.collapse_cursors(),
            Action::ToggleFold(line) => {
                let mut styler = std::mem::take(&mut self.styler);
                let env = self.env();
                self.with_buffer(|buffer, fs, _, _| {
                    if styler.toggle_fold(buffer, &env, line) {
                        styler.align_tables(buffer, fs, &env);
                        buffer.shape_until_scroll(fs, false);
                    }
                });
                self.styler = styler;
                self.relayout_blocks();
            }
            Action::FoldAtCursor => self.fold_at_cursor(),
            Action::FoldAll(fold) => {
                let mut styler = std::mem::take(&mut self.styler);
                let env = self.env();
                self.with_buffer(|buffer, fs, _, _| {
                    if styler.fold_all(buffer, &env, fold) {
                        styler.align_tables(buffer, fs, &env);
                        buffer.shape_until_scroll(fs, false);
                    }
                });
                self.styler = styler;
                self.relayout_blocks();
            }
            Action::ToggleTask(index) => {
                let today = crate::clock::today();
                self.toggle_task(index, today);
            }
            Action::QueryToggle { path, line, text } => {
                if self.note_path.as_deref() == Some(path.as_str()) {
                    // Úkol v této poznámce se přepne tady (jedno undo), jen když řádek pořád
                    // obsahuje stejný úkol.
                    let current = self.editor.buffer().line_text(line);
                    if let Some((at, _)) = samar_md::task_status_at(&current)
                        && current.contains(text.trim())
                    {
                        let start = self.editor.buffer().line_start(line);
                        let index = start + current[..at].chars().count() - 1;
                        let today = crate::clock::today();
                        self.toggle_task(index, today);
                    }
                } else {
                    self.task_request = Some(TaskRequest::Toggle { path, line, text });
                }
            }
            Action::Script(hit) => self.script_request = Some(hit),
            Action::QueryOpen { path, line } => {
                self.task_request = Some(TaskRequest::Open { path, line });
            }
            Action::CodeBlock => self.edit(Editor::insert_code_block),
            Action::MoveLines(up) => self.edit(|editor| editor.move_lines(up)),
            Action::DuplicateLines => self.edit(Editor::duplicate_lines),
            Action::DeleteLines => self.edit(Editor::delete_lines),
            Action::ToggleComment => self.edit(Editor::toggle_comment),
            Action::Heading(level) => self.edit(|editor| editor.set_heading(level)),
            Action::List(kind) => self.edit(|editor| editor.toggle_list(kind)),
            Action::InsertLink(url) => {
                let url = url.filter(|text| samar_editor::looks_like_url(text));
                self.edit(|editor| editor.insert_link(url.as_deref()));
            }
            Action::PastePrimary { point, text } => {
                self.suspended = false;
                let index = self.index_at(point);
                self.editor.set_selection(index, index);
                self.apply(Action::Insert(text));
            }
            // Obstarává aplikace (soubory a schránka), editor sám nic nedělá.
            Action::PasteImage | Action::DropFile { .. } | Action::Zoom(_) => {}
            Action::DropSelection { point, copy } => {
                let index = self.index_at(point);
                let range = self.editor.selection().range();
                if index >= range.start && index <= range.end {
                    // Puštění uvnitř výběru je obyčejný klik.
                    self.editor.set_selection(index, index);
                } else {
                    self.edit(|editor| editor.move_selection_to(index, copy));
                }
                self.goal_x = None;
            }
            Action::GotoLine(line) => {
                let lines = self.editor.buffer().len_lines();
                let start = self
                    .editor
                    .buffer()
                    .line_start(line.min(lines.saturating_sub(1)));
                self.suspended = false;
                self.editor.set_selection(start, start);
                self.goal_x = None;
                self.refresh_look();
                self.scroll_line_to_top(line);
            }
            Action::Copied(line) => self.copied = Some(line),
            Action::Swipe(direction) => self.swipe = Some(direction),
            Action::Scroll(pixels) => self.scroll_by(pixels),
            Action::ScrollHorizontal(pixels) => self.scroll_horizontally(pixels),
            Action::ScrollBlock { y, pixels } => self.scroll_block(y, pixels),
            Action::ScrollTo(fraction) => self.scroll_to(fraction),
            Action::Resize(size) => self.resize(size),
            Action::RefreshImages => self.restyle(),
        }
    }

    /// Přepne úkol se znakem `[` na `index` na další stav jako jedno undo. Kurzor zůstane na
    /// stejném textu (posune se jen o vloženou novou instanci nad ním) a zobrazení se neposune.
    pub(super) fn toggle_task(&mut self, index: usize, today: jiff::civil::Date) {
        let line = self.editor.buffer().line_of(index);
        let options = self.tasks.toggle_options(today);
        let statuses = self.tasks.statuses.clone();
        let above = options.new_instance == NewInstance::Above;
        self.replace_line(
            line,
            |body| samar_md::toggle_task(body, &statuses, &options),
            above,
            false,
        );
    }

    /// Nahradí text řádku `line` (bez `\r`) výsledkem `change` jako jedno undo; `None` = beze
    /// změny. Výsledek může mít víc řádků; `kept_last` říká, že původní text je poslední z nich
    /// (kurzor na řádku se posune s ním). Kurzor zůstane na stejném textu. S `scroll` se
    /// zobrazení posune ke kurzoru, jinak zůstane. Vrací `true`, když se text změnil.
    pub fn replace_line(
        &mut self,
        line: usize,
        change: impl FnOnce(&str) -> Option<String>,
        kept_last: bool,
        scroll: bool,
    ) -> bool {
        let buffer = self.editor.buffer();
        if line >= buffer.len_lines() {
            return false;
        }
        let start = buffer.line_start(line);
        let text = buffer.line_text(line);
        let (body, cr) = match text.strip_suffix('\r') {
            Some(body) => (body, "\r"),
            None => (text.as_str(), ""),
        };
        let Some(new) = change(body) else {
            return false;
        };
        if new == body {
            return false;
        }
        let new = new.replace('\n', &format!("{cr}\n"));
        let old_len = body.chars().count();
        let new_len = new.chars().count();
        let before = self.editor.selection();
        let shift_inside = if kept_last {
            new.rfind('\n').map_or(0, |at| new[..=at].chars().count())
        } else {
            0
        };
        let shift = |pos: usize| {
            if pos < start {
                pos
            } else if pos <= start + old_len {
                (pos + shift_inside).min(start + new_len)
            } else {
                pos + new_len - old_len
            }
        };
        self.editor.replace_range(start..start + old_len, &new);
        self.editor
            .set_selection(shift(before.anchor), shift(before.head));
        self.sync_lines();
        self.goal_x = None;
        if scroll {
            self.keep_cursor_visible();
        } else {
            self.with_buffer(|buffer, fs, _, _| {
                clamp_scroll_line(buffer);
                buffer.shape_until_scroll(fs, false);
            });
        }
        true
    }

    /// Nahradí celý text jako jednu úpravu (undo funguje); kurzor zůstane na stejném indexu
    /// (oříznutém na délku). Vrací `true`, když se text změnil.
    pub fn replace_all_text(&mut self, text: &str) -> bool {
        if self.editor.text() == text {
            return false;
        }
        let head = self.editor.selection().head;
        let len = self.editor.buffer().len_chars();
        self.edit_always(|editor| {
            editor.replace_range(0..len, text);
            let caret = head.min(editor.buffer().len_chars());
            editor.set_selection(caret, caret);
        });
        true
    }

    /// Vloží řádek `text` za řádek `line` a dá na jeho konec kurzor (jedno undo).
    pub fn insert_line_after(&mut self, line: usize, text: &str) {
        let buffer = self.editor.buffer();
        let line = line.min(buffer.len_lines().saturating_sub(1));
        let end = buffer.line_start(line) + buffer.line_len_chars(line);
        let inserted = format!("\n{text}");
        let caret = end + inserted.chars().count();
        self.edit_always(|editor| {
            editor.replace_range(end..end, &inserted);
            editor.set_selection(caret, caret);
        });
    }

    /// Sbalí nebo rozbalí nadpis či položku u kurzoru; kurzor ze sbalené sekce přejde na její
    /// nadpis.
    fn fold_at_cursor(&mut self) {
        let line = self.cursor_line();
        let Some(target) = self.styler.fold_target(&self.buffer, line) else {
            return;
        };
        if target != line {
            let index = self.index_of(Cursor::new(target, 0));
            self.select_range(index..index);
        }
        self.apply(Action::ToggleFold(target));
    }

    /// Má Ctrl+kolečko měnit zoom (modul Zoom textu), nebo posouvat?
    pub fn set_wheel_zoom(&mut self, on: bool) {
        self.wheel_zoom = on;
    }

    pub fn wheel_zoom(&self) -> bool {
        self.wheel_zoom
    }

    /// Zapne nebo vypne zalamování dlouhých řádků. Bez zalamování je celá sazba
    /// `Wrap::None` a editor roluje i vodorovně (Shift+kolečko, touchpad, posuvník dole).
    pub fn set_wrap(&mut self, on: bool) {
        if self.wrap == on {
            return;
        }
        self.wrap = on;
        self.bands = BlockScroll::default();
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, _, _| {
            buffer.set_wrap(fs, if on { Wrap::WordOrGlyph } else { Wrap::None });
            let mut scroll = buffer.scroll();
            scroll.horizontal = 0.0;
            buffer.set_scroll(scroll);
            // Široká tabulka se při zalamování zarovná a posouvá, bez něj se zarovná jen,
            // když se vejde: zarovnání se přepočítá.
            styler.refresh_images(buffer, &env);
            styler.align_tables(buffer, fs, &env);
            buffer.shape_until_scroll(fs, false);
        });
        self.styler = styler;
        self.relayout_blocks();
        self.keep_cursor_visible();
    }

    pub fn wraps(&self) -> bool {
        self.wrap
    }

    /// O kolik pixelů je obsah posunutý doleva; při zalamování vždy 0.
    pub fn horizontal_scroll(&self) -> f32 {
        if self.wrap {
            0.0
        } else {
            self.buffer.scroll().horizontal.max(0.0)
        }
    }

    /// Šířka nejdelšího viditelného řádku v pixelech.
    fn content_width(&self) -> f32 {
        self.buffer
            .layout_runs()
            .filter(|run| run.line_top < self.viewport.height)
            .map(|run| run.line_w)
            .fold(0.0, f32::max)
    }

    /// Vodorovný posuvník: začátek a šířka viditelné části jako zlomek nejdelšího viditelného
    /// řádku. `None` při zalamování nebo když se vše vejde.
    pub fn horizontal_scrollbar(&self) -> Option<(f32, f32)> {
        if self.wrap {
            return None;
        }
        let width = self.content_width();
        let shift = self.horizontal_scroll();
        if width <= self.viewport.width && shift <= 0.0 {
            return None;
        }
        let total = width.max(shift + self.viewport.width).max(1.0);
        let start = (shift / total).clamp(0.0, 1.0);
        let size = (self.viewport.width / total).clamp(0.0, 1.0 - start);
        Some((start, size))
    }

    /// Posune obsah vodorovně, nejvýš tak, aby konec nejdelšího viditelného řádku byl u okraje.
    fn scroll_horizontally(&mut self, pixels: f32) {
        if self.wrap {
            return;
        }
        let max = (self.content_width() - self.viewport.width + CURSOR_MARGIN).max(0.0);
        self.with_buffer(|buffer, _, _, _| {
            let mut scroll = buffer.scroll();
            // Doprava nejvýš k `max`; když už je posun dál (kurzor na konci dlouhého řádku),
            // doprava se nepokračuje, doleva ano.
            let target = if pixels > 0.0 {
                (scroll.horizontal + pixels).min(max.max(scroll.horizontal))
            } else {
                (scroll.horizontal + pixels).max(0.0)
            };
            if (target - scroll.horizontal).abs() > f32::EPSILON {
                scroll.horizontal = target;
                buffer.set_scroll(scroll);
            }
        });
    }

    /// Jde u kurzoru něco sbalit? `Some(true)`, když je to už sbalené.
    pub fn fold_state_at_cursor(&self) -> Option<bool> {
        let target = self.styler.fold_target(&self.buffer, self.cursor_line())?;
        Some(self.styler.is_section_folded(target))
    }

    /// Zapne nebo vypne tabulky (modul Tabulky). Vypnuté tabulky jsou prostý text: bez mřížky,
    /// bez Tab a Enter mezi buňkami a bez převodu vložené tabulky z tabulkového procesoru.
    pub fn set_tables(&mut self, on: bool) {
        if self.styler.tables() == on {
            return;
        }
        self.styler.set_tables(on);
        self.rebuild_embed_previews();
        self.restyle();
    }

    /// Zapne nebo vypne skládání nadpisů a položek (modul Skládání).
    pub fn set_folding(&mut self, on: bool) {
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, _, _| {
            styler.set_folding(buffer, &env, on);
            buffer.shape_until_scroll(fs, false);
        });
        self.styler = styler;
        self.relayout_blocks();
    }

    /// Řádek primárního kurzoru.
    pub fn cursor_line(&self) -> usize {
        self.editor.cursor().line
    }

    /// Text řádku (bez koncového `\n`).
    pub fn line_text(&self, line: usize) -> String {
        self.editor.buffer().line_text(line)
    }

    /// Řádky tabulky s kurzorem (záhlaví až poslední řádek těla, bez vzorců) a řádek kurzoru.
    /// `None` mimo tabulku, s více kurzory a na řádku se vzorci.
    fn table_at_cursor(&self) -> Option<(RangeInclusive<usize>, usize)> {
        if self.editor.has_multiple_cursors() || self.styler.colors().is_none() {
            return None;
        }
        let line = self.editor.cursor().line;
        let extent = self.styler.table_extent(line)?;
        let header = *extent.start();
        let mut last = *extent.end();
        while last > header && self.styler.marks(last).is_some_and(|m| m.table_formula) {
            last -= 1;
        }
        (line <= last).then_some((header..=last, line))
    }

    /// Počet slov a znaků poznámky (bez frontmatteru); počítá se jednou pro každou revizi.
    pub fn text_stats(&self) -> samar_md::TextStats {
        let revision = self.editor.revision();
        let mut cache = self.stats.borrow_mut();
        match *cache {
            Some((cached, stats)) if cached == revision => stats,
            _ => {
                let stats = self.count_lines();
                *cache = Some((revision, stats));
                stats
            }
        }
    }

    /// Sečte počty po řádcích; znovu počítá jen řádky změněné od minula. Slovo konec řádku
    /// nepřekročí, takže součet odpovídá [`samar_md::text_stats`] celého textu.
    fn count_lines(&self) -> samar_md::TextStats {
        let buffer = self.editor.buffer();
        let count = buffer.len_lines();
        let mut lines = self.line_stats.borrow_mut();
        if lines.len() != count {
            lines.clear();
            lines.resize(count, None);
        }
        let mut total = samar_md::TextStats::default();
        for (i, slot) in lines.iter_mut().enumerate().skip(self.body_line()) {
            let stats =
                *slot.get_or_insert_with(|| samar_md::selection_stats(&buffer.line_text(i)));
            total.words += stats.words;
            total.characters += stats.characters;
        }
        total
    }

    /// Řádek, kde po frontmatteru začíná tělo poznámky (bez uzavřeného frontmatteru 0).
    fn body_line(&self) -> usize {
        let buffer = self.editor.buffer();
        if buffer
            .line_text(0)
            .trim_start_matches('\u{feff}')
            .trim_end()
            != "---"
        {
            return 0;
        }
        (1..buffer.len_lines())
            .find(|&i| matches!(buffer.line_text(i).trim_end(), "---" | "..."))
            .map_or(0, |i| i + 1)
    }

    /// Počet slov a znaků výběru, je-li nějaký.
    pub fn selection_stats(&self) -> Option<samar_md::TextStats> {
        self.selected_text()
            .map(|text| samar_md::selection_stats(&text))
    }

    /// Nadpisy poznámky pro osnovu: řádek, úroveň a text bez značek.
    pub fn outline(&self) -> Vec<(usize, u8, String)> {
        self.styler.headings(&self.buffer)
    }

    /// Je kurzor v tabulce (záhlaví nebo řádek těla)?
    pub fn in_table(&self) -> bool {
        self.table_at_cursor().is_some()
    }

    /// Text řádků `lines` a rozsah jejich znaků (bez koncového konce řádku).
    fn lines_text(&self, lines: &RangeInclusive<usize>) -> (Vec<String>, Range<usize>) {
        let buffer = self.editor.buffer();
        let texts = lines.clone().map(|line| buffer.line_text(line)).collect();
        let start = buffer.line_start(*lines.start());
        let end = buffer.line_start(*lines.end()) + buffer.line_len_chars(*lines.end());
        (texts, start..end)
    }

    /// Nahradí řádky `lines` novými a vybere bajty `selection` na řádku `line` nového textu.
    /// Beze změny textu jen přesune výběr (bez záznamu do historie).
    fn replace_lines(
        &mut self,
        lines: &RangeInclusive<usize>,
        new: &[String],
        line: usize,
        selection: Range<usize>,
    ) {
        let (old, chars) = self.lines_text(lines);
        let before: usize = new[..line].iter().map(|l| l.chars().count() + 1).sum();
        let char_of = |byte: usize| new[line][..byte.min(new[line].len())].chars().count();
        let anchor = chars.start + before + char_of(selection.start);
        let head = chars.start + before + char_of(selection.end);
        if old == new {
            self.editor.set_selection(anchor, head);
            self.goal_x = None;
            self.keep_cursor_visible();
            return;
        }
        let text = new.join("\n");
        self.edit(|editor| {
            editor.replace_range(chars, &text);
            editor.set_selection(anchor, head);
        });
    }

    /// Úprava tabulky s kurzorem (Tab, Enter, příkazy tabulky). Vrací `false` mimo tabulku
    /// nebo když úprava nejde (smazat záhlaví, jediný sloupec…).
    pub fn table_op(&mut self, op: TableOp) -> bool {
        if !self.is_editable() {
            return false;
        }
        let Some((lines, line)) = self.table_at_cursor() else {
            return false;
        };
        let (texts, _) = self.lines_text(&lines);
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let row = line - lines.start();
        let head = self.editor.cursor();
        let byte = refs[row]
            .char_indices()
            .nth(head.column)
            .map_or(refs[row].len(), |(index, _)| index);
        // Enter na prázdném posledním řádku tabulku opustí: řádek zmizí a kurzor je pod ní.
        if op == TableOp::NextRow
            && row + 1 == refs.len()
            && row > 1
            && samar_md::table_line(refs[row])
                .is_some_and(|parsed| parsed.cells.iter().all(|cell| cell.content.is_empty()))
        {
            let Some(edit) = samar_md::edit_table(&refs[..row], 0, 0, TableOp::Format) else {
                return false;
            };
            let mut new = edit.lines;
            new.push(String::new());
            let last = new.len() - 1;
            self.replace_lines(&lines, &new, last, 0..0);
            return true;
        }
        let Some(edit) = samar_md::edit_table(&refs, row, byte, op) else {
            return false;
        };
        self.replace_lines(&lines, &edit.lines, edit.line, edit.selection);
        true
    }

    /// Přepočítá vzorce `<!-- TBLFM: … -->` pod tabulkou s kurzorem.
    pub fn table_formulas(&mut self) -> Result<(), FormulaError> {
        let not_in_table = || FormulaError("Kurzor není v tabulce.".to_owned());
        if !self.is_editable() {
            return Err(not_in_table());
        }
        let (lines, _) = self.table_at_cursor().ok_or_else(not_in_table)?;
        let buffer = self.editor.buffer();
        let mut formulas = Vec::new();
        let mut below = lines.end() + 1;
        while self.styler.marks(below).is_some_and(|m| m.table_formula) {
            let text = buffer.line_text(below);
            formulas.extend(samar_md::formula_line(&text).map(str::to_owned));
            below += 1;
        }
        if formulas.is_empty() {
            return Err(FormulaError(
                "Pod tabulkou nejsou vzorce <!-- TBLFM: … -->.".to_owned(),
            ));
        }
        let (texts, _) = self.lines_text(&lines);
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let new = samar_md::evaluate_formulas(&refs, &formulas.join("::"))?;
        let selection = self.editor.selection();
        let (_, chars) = self.lines_text(&lines);
        // Kurzor zůstane na stejném řádku a znaku (nebo na konci kratšího řádku).
        let cursor = self.editor.buffer().position(selection.head);
        let row = cursor.line - lines.start();
        let byte = new[row]
            .char_indices()
            .nth(cursor.column)
            .map_or(new[row].len(), |(index, _)| index);
        debug_assert!(chars.start <= selection.head);
        self.replace_lines(&lines, &new, row, byte..byte);
        Ok(())
    }

    /// Vloží prázdnou tabulku (2 sloupce, 1 řádek) na prázdný řádek nebo pod aktuální řádek a
    /// kurzor dá do první buňky záhlaví. Od textu před i za ní ji oddělí prázdný řádek: jinak by
    /// se připojila k položce seznamu nad ní a text pod ní by se stal jejím dalším řádkem.
    pub fn insert_table(&mut self) {
        if !self.is_editable() {
            return;
        }
        let table = samar_md::new_table(2, 1);
        let line = self.editor.cursor().line;
        let buffer = self.editor.buffer();
        let start = buffer.line_start(line);
        let end = start + buffer.line_len_chars(line);
        let filled =
            |line: usize| line < buffer.len_lines() && !buffer.line_text(line).trim().is_empty();
        let after = if filled(line + 1) { "\n" } else { "" };
        let (range, text, caret) = if !filled(line) {
            let before = if line > 0 && filled(line - 1) {
                "\n"
            } else {
                ""
            };
            (
                start..end,
                format!("{before}{table}{after}"),
                start + before.len() + 2,
            )
        } else {
            (end..end, format!("\n\n{table}{after}"), end + 4)
        };
        self.edit(|editor| {
            editor.replace_range(range, &text);
            editor.set_selection(caret, caret);
        });
    }

    /// Vložení ze schránky: tabulka z tabulkového procesoru (řádky s tabulátory) se vloží jako
    /// Markdown tabulka, mimo blok kódu a se zapnutým modulem Tabulky. Jinak se vloží text beze
    /// změny.
    fn paste(&mut self, text: &str) {
        let line = self.editor.cursor().line;
        let in_code = self.styler.marks(line).is_some_and(|marks| {
            matches!(
                marks.block,
                Some(LineBlock::Code | LineBlock::FenceOpen | LineBlock::FenceClose)
            )
        });
        let table = (!in_code && !self.editor.has_multiple_cursors() && self.styler.tables())
            .then(|| samar_md::table_from_clipboard(text))
            .flatten();
        let Some(table) = table else {
            self.edit(|editor| editor.insert(text));
            return;
        };
        let buffer = self.editor.buffer();
        let selection = self.editor.selection();
        let start = buffer.position(selection.start());
        let end = buffer.position(selection.end());
        let before = buffer.line_text(start.line);
        let after = buffer.line_text(end.line);
        let text_before = before
            .chars()
            .take(start.column)
            .any(|c| !c.is_whitespace());
        let text_after = after.chars().skip(end.column).any(|c| !c.is_whitespace());
        let mut text = table;
        if text_before {
            text.insert_str(0, "\n\n");
        }
        if text_after {
            text.push_str("\n\n");
        }
        self.edit(|editor| editor.insert(&text));
    }

    /// Kód bloku, jehož úvodní ohrada je na řádku `line`, bez ohrad (pro tlačítko „kopírovat“).
    pub fn code_text(&self, line: usize) -> Option<String> {
        let extent = self.styler.extent(line)?;
        let start = *extent.start();
        let opens = self.styler.marks(start)?.block == Some(LineBlock::FenceOpen);
        let last = *extent.end();
        let closed = self.styler.marks(last)?.block == Some(LineBlock::FenceClose);
        if !opens || start != line {
            return None;
        }
        let end = if closed { last } else { last + 1 };
        let buffer = self.editor.buffer();
        let lines: Vec<String> = (start + 1..end).map(|i| buffer.line_text(i)).collect();
        Some(lines.join("\n"))
    }

    /// Poznámka pod čarou na znaku `index`: přeskočí na její protějšek (odkaz -> definice,
    /// definice -> první odkaz). Vrací, zda se na poznámce stálo a kurzor se přesunul.
    fn jump_to_footnote(&mut self, index: usize) -> bool {
        let at = self.cursor_at(index);
        let Some(here) = self.styler.marks(at.line).and_then(|marks| {
            marks
                .footnotes
                .iter()
                .find(|note| note.range.start <= at.index && at.index < note.range.end)
                .cloned()
        }) else {
            return false;
        };
        let wanted = match here.kind {
            FootnoteKind::Reference => FootnoteKind::Definition,
            FootnoteKind::Definition => FootnoteKind::Reference,
            FootnoteKind::Inline => return false,
        };
        let found = (0..self.editor.buffer().len_lines()).find_map(|line| {
            let note = self.styler.marks(line)?.footnotes.iter().find(|note| {
                note.kind == wanted
                    && note.id == here.id
                    && (line, note.range.start) != (at.line, here.range.start)
            })?;
            Some(self.index_of(Cursor::new(line, note.range.start)))
        });
        let Some(target) = found else {
            return false;
        };
        self.editor.set_selection(target, target);
        self.goal_x = None;
        self.refresh_look();
        self.keep_cursor_visible();
        true
    }

    /// Odkaz, jehož zápis zasahuje na znak `index`.
    pub fn link_at(&self, index: usize) -> Option<LinkSpan> {
        let revision = self.editor.revision();
        let mut cache = self.links.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.revision() != revision) {
            // Rozbor nezměněných úseků se převezme; rozebere se jen úsek pod `index` (#272).
            let previous = cache.take();
            *cache = Some(LinkIndex::build(self.editor.text(), revision, previous));
        }
        cache.as_mut()?.at(index)
    }

    /// Sazba cosmic-text (pro měření v benchmarku `typing_frame_cost`).
    #[cfg(test)]
    pub(crate) fn text_layout(&self) -> &Buffer {
        &self.buffer
    }

    /// Je pod bodem odkaz? Jen podle odkazů už rozebraných pro tuto revizi: volá se při
    /// každém překreslení (tvar kurzoru myši) a ani rozdělení textu na úseky po každém stisku
    /// nemá psaní zdržovat (#228). Po úpravě se odkazy rozeberou znovu až při pohybu myši
    /// nebo kliku.
    pub fn has_parsed_link_at_point(&self, point: Point) -> bool {
        if point.x < 0.0 || point.y < 0.0 || point.x > self.viewport.width {
            return false;
        }
        let index = self.index_at(point);
        let cache = self.links.borrow();
        cache.as_ref().is_some_and(|c| {
            c.revision() == self.editor.revision() && c.parsed_at(index) == Some(true)
        })
    }

    /// Odkaz, který klepnutí prstem v bodě otevře: jen v Live Preview a jen vykreslený, tedy
    /// mimo řádek s kurzorem (tam je vidět zdroj a klepnutí do něj patří úpravám). V režimu
    /// čtení odkazy otvírá už obyčejný klik.
    /// Vrací i poznámku, ve které odkaz je (prázdná = otevřená, jinak embed).
    pub fn tap_link(&self, point: Point) -> Option<(LinkSpan, String)> {
        if self.mode() != EditorMode::LivePreview
            || point.x < 0.0
            || point.y < 0.0
            || point.x > self.viewport.width
        {
            return None;
        }
        if let Some(found) = self.embed_link_at(point) {
            return Some(found);
        }
        let index = self.index_at(point);
        let line = self.editor.buffer().position(index).line;
        if line == self.editor.cursor().line {
            return None;
        }
        // Klik vedle odkazu na konci řádku dá index uvnitř skryté syntaxe (`]]`): odkaz se
        // otevře jen, když bod leží na jeho vykresleném textu.
        let span = self.link_at(index)?;
        self.range_rects(span.chars.start, span.chars.end)
            .iter()
            .any(|rect| rect.contains(point))
            .then_some((span, String::new()))
    }

    /// Odkaz pod bodem (relativním k widgetu).
    pub fn link_at_point(&self, point: Point) -> Option<LinkSpan> {
        if point.x < 0.0 || point.y < 0.0 || point.x > self.viewport.width {
            return None;
        }
        self.link_at(self.index_at(point))
    }

    /// Nabídka doplňování je otevřená: editor nechá její klávesy aplikaci.
    pub fn set_intercepts_keys(&mut self, intercepts: bool) {
        self.intercepts_keys = intercepts;
    }

    pub fn intercepts_keys(&self) -> bool {
        self.intercepts_keys
    }

    /// Nastaví stavy a dokončování úkolů, úkoly vaultu a otevřená ID úkolů; bloky `tasks`
    /// se přepočítají.
    pub fn set_tasks(&mut self, tasks: Arc<TaskSettings>) {
        if self.tasks == tasks {
            return;
        }
        self.tasks = tasks;
        self.refresh_task_blocks();
    }

    /// Nastaví jazyky bloků, které se vykreslují (podle zapnutých modulů), a přestyluje.
    pub fn set_blocks(&mut self, blocks: BTreeSet<&'static str>) {
        if *self.blocks == blocks {
            return;
        }
        self.blocks = Arc::new(blocks);
        self.rebuild_embed_previews();
        self.restyle();
    }

    /// Cesta poznámky v editoru (relativní k vaultu).
    pub fn set_note_path(&mut self, path: Option<&str>) {
        if self.note_path.as_deref() == path {
            return;
        }
        self.note_path = path.map(Arc::from);
        self.refresh_task_blocks();
    }

    /// Převezme klik na úkol ve výsledku bloku `tasks`.
    pub fn take_task_request(&mut self) -> Option<TaskRequest> {
        self.task_request.take()
    }

    /// Přepočítá výsledky bloků `tasks` a `samar-js` (nová data, jiná poznámka).
    fn refresh_task_blocks(&mut self) {
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, _, _| {
            let tasks = styler.refresh_task_blocks(buffer, &env);
            if styler.refresh_script_blocks(buffer, &env) || tasks {
                buffer.shape_until_scroll(fs, false);
            }
        });
        self.styler = styler;
        self.relayout_blocks();
    }

    /// Zdroje bloků `samar-js` v poznámce (bez opakování), aby je aplikace spočítala.
    pub fn script_sources(&self) -> Vec<String> {
        let mut sources: Vec<String> = self
            .styler
            .script_sources()
            .map(|(_, source)| source.to_owned())
            .collect();
        sources.sort();
        sources.dedup();
        sources
    }

    /// Řádek úvodní ohrady prvního bloku `samar-js` se zdrojem `source`.
    pub fn script_line(&self, source: &str) -> Option<usize> {
        self.styler
            .script_sources()
            .find(|(_, s)| *s == source)
            .map(|(line, _)| line)
    }

    /// Výsledky bloků `samar-js`, které editor právě má.
    #[cfg(test)]
    pub fn scripts(&self) -> &ScriptResults {
        &self.scripts
    }

    /// Výsledky bloků `samar-js` (podle zdroje); bloky se přestylují.
    pub fn set_scripts(&mut self, scripts: Arc<ScriptResults>) {
        if self.scripts == scripts {
            return;
        }
        self.scripts = scripts;
        self.measure_script_texts();
        self.refresh_task_blocks();
    }

    /// Jazyky bloků, které vykreslují načtená Wasm rozšíření; bloky se přestylují.
    pub fn set_extension_languages(&mut self, languages: Arc<BTreeSet<String>>) {
        if self.extensions == languages {
            return;
        }
        self.extensions = languages;
        self.refresh_task_blocks();
    }

    /// Převezme klik ve výstupu bloku `samar-js`.
    pub fn take_script_request(&mut self) -> Option<ScriptHit> {
        self.script_request.take()
    }

    /// Zdroj bloku `samar-js` s úvodní ohradou na řádku `line`.
    pub fn script_source(&self, line: usize) -> Option<String> {
        self.styler
            .script_sources()
            .find(|(open, _)| *open == line)
            .map(|(_, source)| source.to_owned())
    }

    pub fn tasks(&self) -> &Arc<TaskSettings> {
        &self.tasks
    }

    /// Zapne náhled odkazů po najetí myší s danou prodlevou, nebo ho vypne (`None`).
    pub fn set_preview_delay(&mut self, delay: Option<std::time::Duration>) {
        self.preview_delay = delay;
    }

    /// Kterým dnem začíná týden v kalendářích skriptů.
    pub fn set_week_start(&mut self, start: samar_core::date::WeekStart) {
        self.week_start = start;
    }

    pub fn preview_delay(&self) -> Option<std::time::Duration> {
        self.preview_delay
    }

    /// Převezme změnu hoveru nad odkazem: `Some(Some(..))` najel, `Some(None)` odjel.
    pub fn take_hover(&mut self) -> Option<Option<HoverLink>> {
        self.hover_change.take()
    }

    /// Převezme švihnutí prstem, na které má reagovat aplikace.
    pub fn take_swipe(&mut self) -> Option<i8> {
        self.swipe.take()
    }

    /// Převezme žádost o kontextové menu (pravé tlačítko, dlouhý stisk).
    pub fn take_context_request(&mut self) -> Option<ContextRequest> {
        self.context_request.take()
    }

    /// Převezme žádost o sledování odkazu, kterou vyvolal klik.
    pub fn take_link_request(&mut self) -> Option<LinkRequest> {
        self.link_request.take()
    }

    /// Přesune kurzor na nadpis nebo blok, na který míří odkaz (`[[poznámka#Nadpis]]`).
    /// Vrací `false`, když se v poznámce nenašel.
    pub fn goto_fragment(&mut self, heading: Option<&str>, block: Option<&str>) -> bool {
        let text = self.editor.text();
        let doc = samar_md::parse(&text);
        let range = match (heading, block) {
            (Some(heading), _) => samar_md::section_range(&doc, &text, heading),
            (None, Some(block)) => samar_md::block_range(&doc, &text, block),
            (None, None) => None,
        };
        let Some(range) = range else {
            return false;
        };
        let index = text[..range.start].chars().count();
        self.select_range(index..index);
        true
    }

    /// Barva a tloušťka písma na bajtu řádku sazby (pro testy zvýraznění).
    #[cfg(test)]
    pub fn style_at(&self, line: usize, byte: usize) -> (Option<(u8, u8, u8)>, bool) {
        let attrs = self.buffer.lines[line].attrs_list().get_span(byte);
        (
            attrs.color_opt.map(|c| (c.r(), c.g(), c.b())),
            attrs.weight == cosmic_text::Weight::BOLD,
        )
    }

    /// Podbarvení (`==zvýraznění==`, `<mark>`) pod bajtem řádku, je-li (pro testy kontrastu).
    #[cfg(test)]
    pub fn fill_at(&self, line: usize, byte: usize) -> Option<Color> {
        let colors = self.styler.colors()?;
        self.styler
            .marks(line)?
            .fills
            .iter()
            .find(|fill| fill.range.contains(&byte))
            .map(|fill| colors.fill(fill))
    }

    /// Počet řádků sazby (pro testy shody s modelem).
    #[cfg(test)]
    pub fn layout_line_count(&self) -> usize {
        self.buffer.lines.len()
    }

    /// Počet vizuálních řádků, na které se řádek dokumentu zalomil (pro testy zalamování).
    #[cfg(test)]
    pub fn visual_rows(&self, line: usize) -> usize {
        self.buffer
            .layout_runs()
            .filter(|run| run.line_i == line)
            .count()
    }

    /// Součet šířek všech vizuálních řádků jednoho řádku dokumentu (pro testy skrývání).
    #[cfg(test)]
    pub fn layout_line_width(&self, line: usize) -> f32 {
        self.buffer
            .layout_runs()
            .filter(|run| run.line_i == line)
            .map(|run| run.line_w)
            .sum()
    }

    /// Levý okraj glyfu na bajtu `byte` řádku `line` (pro testy zarovnání tabulek).
    #[cfg(test)]
    pub fn glyph_x(&self, line: usize, byte: usize) -> Option<f32> {
        self.buffer
            .layout_runs()
            .filter(|run| run.line_i == line)
            .flat_map(|run| run.glyphs.iter())
            .find(|glyph| glyph.start == byte)
            .map(|glyph| glyph.x)
    }

    /// Výška prvního vizuálního řádku jednoho řádku dokumentu (pro testy nadpisů).
    #[cfg(test)]
    pub fn layout_line_height(&self, line: usize) -> f32 {
        self.buffer
            .layout_runs()
            .find(|run| run.line_i == line)
            .map_or(0.0, |run| run.line_height)
    }

    #[cfg(test)]
    pub fn layout_line_text(&self, line: usize) -> &str {
        self.buffer.lines[line].text()
    }

    // ---- geometrie pro kreslení ----

    /// Horní okraj viditelného vizuálního řádku těsně nad `y` (relativně k widgetu), nebo
    /// `None`, když nad ním žádný viditelný řádek není. Plovoucí lišta nad výběrem podle něj
    /// nezakryje řádek nad výběrem (UX-12).
    pub fn row_top_above(&self, y: f32) -> Option<f32> {
        self.buffer
            .layout_runs()
            .filter(|run| run.line_height >= 1.0 && run.line_top + run.line_height <= y + 0.5)
            .map(|run| run.line_top)
            .reduce(f32::max)
    }

    /// Obdélníky výběrů (všech kurzorů) relativní k widgetu.
    pub fn selection_rects(&self) -> Vec<Rectangle> {
        self.editor
            .selections()
            .into_iter()
            .filter(|selection| !selection.is_empty())
            .flat_map(|selection| self.range_rects(selection.start(), selection.end()))
            .collect()
    }

    fn range_rects(&self, from: usize, to: usize) -> Vec<Rectangle> {
        let start = self.cursor_at(from);
        let end = self.cursor_at(to);
        let newline_width = self.size * 0.5;

        let mut rects = Vec::new();
        let mut runs = self.buffer.layout_runs().peekable();
        while let Some(run) = runs.next() {
            if run.line_i < start.line || run.line_i > end.line {
                continue;
            }
            let Some((x, width)) = run.highlight(start, end) else {
                continue;
            };
            // Označený konec řádku se ukáže jako malý přesah za posledním znakem.
            let last_of_line = runs.peek().is_none_or(|next| next.line_i != run.line_i);
            let width = if last_of_line && run.line_i < end.line {
                width + newline_width
            } else {
                width
            };
            if width > 0.0 {
                rects.push(Rectangle::new(
                    Point::new(x, run.line_top),
                    Size::new(width, run.line_height),
                ));
            }
        }
        rects
    }

    /// Kurzory všech výběrů (svislé čáry) viditelné na obrazovce.
    pub fn cursor_rects(&self) -> Vec<Rectangle> {
        if !self.styler.mode().is_editable() {
            return Vec::new();
        }
        self.editor
            .selections()
            .into_iter()
            .filter_map(|selection| {
                let (x, top, height) = self.cursor_geometry(self.cursor_at(selection.head))?;
                Some(Rectangle::new(
                    Point::new(x, top),
                    Size::new(CURSOR_WIDTH, height),
                ))
            })
            .collect()
    }

    /// Obdélníky nalezených shod relativní k widgetu; `true` je u aktuální shody. Kreslí se jen
    /// shody na viditelných řádcích.
    pub fn highlight_rects(&self) -> Vec<(Rectangle, bool)> {
        let mut rects = Vec::new();
        if self.highlights.is_empty() {
            return rects;
        }
        let cursors: Vec<(Cursor, Cursor)> = self
            .highlights
            .iter()
            .map(|range| (self.cursor_at(range.start), self.cursor_at(range.end)))
            .collect();
        for run in self.buffer.layout_runs() {
            let first = cursors.partition_point(|(_, end)| end.line < run.line_i);
            for (index, (start, end)) in cursors.iter().enumerate().skip(first) {
                if start.line > run.line_i {
                    break;
                }
                if let Some((x, width)) = run.highlight(*start, *end)
                    && width > 0.0
                {
                    rects.push((
                        Rectangle::new(
                            Point::new(x, run.line_top),
                            Size::new(width, run.line_height),
                        ),
                        self.current_highlight == Some(index),
                    ));
                }
            }
        }
        rects
    }

    /// Vykreslené obrázky na viditelných řádcích: obdélník relativní k widgetu a uchycení.
    pub fn image_rects(&self) -> Vec<(Rectangle, LoadedImage)> {
        if self.images.is_none() {
            return Vec::new();
        }
        let env = self.env();
        let mut last = None;
        visible_runs(&self.buffer)
            .filter_map(|run| {
                // Řádek s obrázkem má jeden vizuální řádek; o zalomení se nestaráme.
                if last == Some(run.line_i) {
                    return None;
                }
                last = Some(run.line_i);
                let (image, size) = self.styler.image(run.line_i, &env)?;
                Some((Rectangle::new(Point::new(0.0, run.line_top), size), image))
            })
            .collect()
    }

    /// Písmo editoru (pro popisky bloků).
    pub fn font(&self) -> Font {
        match self.family {
            FamilySpec::Name(name) => Font::with_name(name),
            FamilySpec::Monospace => Font::MONOSPACE,
        }
    }

    /// Čísla řádků pro sloupec vedle editoru (`editor.line-numbers`): pro viditelné řádky číslo
    /// od jedné a svislý střed jeho prvního vykresleného řádku vůči widgetu; k tomu počet všech
    /// řádků. Zalomený řádek má číslo jen u první části, skryté řádky (sbalené, oddělovač
    /// tabulky) a nízké řádky bez textu (uzavírací plot vykresleného bloku kódu) žádné.
    /// Vodorovný posun ani posun širokých bloků svislou polohu nemění.
    pub fn line_numbers(&self) -> (Vec<(usize, f32)>, usize) {
        let normal = self.line_height();
        let mut rows = Vec::new();
        let mut previous = None;
        for run in self.buffer.layout_runs() {
            if previous == Some(run.line_i) {
                continue;
            }
            previous = Some(run.line_i);
            // Skrytý řádek, nebo jen okraj vykresleného bloku (uzavírací plot kódu): číslo by se
            // tlačilo mezi čísla sousedních řádků.
            if run.line_height < normal * 0.5 {
                continue;
            }
            // Řádek s obrázkem nebo vykresleným blokem je vysoký; číslo patří k jeho začátku.
            let height = if run.line_height > normal * 2.5 {
                normal
            } else {
                run.line_height
            };
            rows.push((run.line_i + 1, run.line_top + height / 2.0));
        }
        (rows, self.buffer.lines.len())
    }

    /// Shrnutí frontmatteru do jednoho řádku: názvy jeho vlastností.
    fn frontmatter_summary(&self, end: usize) -> String {
        let keys: Vec<String> = (1..end)
            .map(|line| self.editor.buffer().line_text(line))
            .filter(|text| text.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
            .filter_map(|text| text.split_once(':').map(|(key, _)| key.trim().to_owned()))
            .collect();
        match keys.len() {
            0 => "Vlastnosti".to_owned(),
            1..=8 => format!("Vlastnosti: {}", keys.join(", ")),
            _ => format!("Vlastnosti: {}, …", keys[..8].join(", ")),
        }
    }

    /// Dekorace vykreslených bloků na viditelných řádcích (čára, orámování kódu, pruh a popisky
    /// calloutů, shrnutí frontmatteru).
    /// Neznámé slovo na místě, kde ho kontrola našla (po úpravě se už posunuté slovo nekreslí).
    fn live_misspelling(
        &self,
        index: usize,
    ) -> Option<&(usize, Range<usize>, String, Vec<String>)> {
        let entry = self.misspellings.get(index)?;
        let (line, range, word, _) = entry;
        let text = self.editor.buffer().line_text(*line);
        (text.get(range.clone()) == Some(word.as_str())).then_some(entry)
    }

    /// Podtržení neznámých slov ve viditelných řádcích.
    fn spelling_decorations(&self, out: &mut Vec<Decor>) {
        // V režimu čtení se neopravuje, podtržení by jen rušilo.
        if self.misspellings.is_empty() || self.mode() == EditorMode::Reading {
            return;
        }
        let mut by_line: BTreeMap<usize, Vec<Range<usize>>> = BTreeMap::new();
        for index in 0..self.misspellings.len() {
            if let Some((line, range, ..)) = self.live_misspelling(index) {
                by_line.entry(*line).or_default().push(range.clone());
            }
        }
        for run in self.buffer.layout_runs() {
            let Some(ranges) = by_line.get(&run.line_i) else {
                continue;
            };
            if run.line_height < 2.0 {
                continue;
            }
            for range in ranges {
                let glyphs = || {
                    run.glyphs
                        .iter()
                        .filter(|g| g.start >= range.start && g.end <= range.end)
                };
                let (Some(left), Some(right)) = (
                    glyphs().map(|g| g.x).reduce(f32::min),
                    glyphs().map(|g| g.x + g.w).reduce(f32::max),
                ) else {
                    continue;
                };
                let y = run.line_top + run.line_height - self.size * 0.2;
                out.push(Decor::Squiggle(Rectangle::new(
                    Point::new(left, y),
                    Size::new(right - left, 1.5),
                )));
            }
        }
    }

    /// Čára přes přeškrtnutý text (`~~…~~`, `<s>`, `<del>`) ve viditelných řádcích: písmo
    /// samo čáru nemá, barva `muted` by bez ní vypadala jako metadata (UX-09).
    fn strike_decorations(&self, out: &mut Vec<Decor>) {
        for run in self.buffer.layout_runs() {
            if run.line_height < 2.0 {
                continue;
            }
            let mut span: Option<(f32, f32)> = None;
            let y = run.line_y - self.size * 0.3;
            let mut flush = |span: &mut Option<(f32, f32)>| {
                if let Some((left, right)) = span.take()
                    && right - left > 0.5
                {
                    out.push(Decor::Rule(Rectangle::new(
                        Point::new(left, y),
                        Size::new(right - left, 1.0),
                    )));
                }
            };
            for glyph in run.glyphs {
                // Skrytá syntaxe má nepatrnou šířku, čáru nepřeruší.
                if glyph.metadata == super::syntax::STRIKE_META && glyph.font_size > 1.0 {
                    let end = glyph.x + glyph.w;
                    span = Some(span.map_or((glyph.x, end), |(left, right)| {
                        (left.min(glyph.x), right.max(end))
                    }));
                } else if glyph.font_size > 1.0 {
                    flush(&mut span);
                }
            }
            flush(&mut span);
        }
    }

    /// Výsledek kontroly pravopisu.
    pub fn set_misspellings(&mut self, found: Vec<(usize, Range<usize>, String, Vec<String>)>) {
        self.misspellings = found;
    }

    pub fn has_misspellings(&self) -> bool {
        !self.misspellings.is_empty()
    }

    /// Neznámé slovo pod kurzorem: řádek, bajty, slovo a návrhy.
    pub fn misspelling_at_cursor(&self) -> Option<(usize, Range<usize>, String, Vec<String>)> {
        let cursor = self.editor.cursor();
        let text = self.editor.buffer().line_text(cursor.line);
        let byte: usize = text.chars().take(cursor.column).map(char::len_utf8).sum();
        (0..self.misspellings.len())
            .filter_map(|index| self.live_misspelling(index))
            .find(|(line, range, ..)| {
                *line == cursor.line && range.start <= byte && byte <= range.end
            })
            .cloned()
    }

    /// Nahradí bajty `range` řádku `line` textem `with` (jedna vratná úprava).
    pub fn replace_in_line(&mut self, line: usize, range: Range<usize>, with: &str) {
        let start = self.index_of(Cursor::new(line, range.start));
        let end = self.index_of(Cursor::new(line, range.end));
        let caret = start + with.chars().count();
        let with = with.to_owned();
        self.edit(|editor| {
            editor.replace_range(start..end, &with);
            editor.set_selection(caret, caret);
        });
    }

    /// Za sbaleným nadpisem nebo položkou je `⋯`; klik na něj sbalení zruší.
    fn fold_decorations(&self, out: &mut Vec<Decor>) {
        let mut ends: BTreeMap<usize, (f32, f32, f32)> = BTreeMap::new();
        for run in self.buffer.layout_runs() {
            if self.styler.is_section_folded(run.line_i) {
                ends.insert(run.line_i, (run.line_w, run.line_top, run.line_height));
            }
        }
        for (line, (x, top, height)) in ends {
            let width = self.size * 2.0;
            out.push(Decor::Label {
                rect: Rectangle::new(
                    Point::new(x + self.size * 0.5, top),
                    Size::new(width, height),
                ),
                text: "⋯".to_owned(),
                tone: Tone::Accent,
                bold: true,
                fold: Some(line),
            });
        }
    }

    /// Dekorace z rozboru jednoho vykresleného řádku: tečka odrážky, pruhy citace a panel
    /// odsazeného kódu (rozšíří rozestavěný `panel`, nebo ho uzavře).
    fn line_marks_decorations(
        &self,
        run: &LayoutRun,
        marks: &LineMarks,
        panel: &mut Option<(f32, f32)>,
        out: &mut Vec<Decor>,
    ) {
        let (top, bottom) = (run.line_top, run.line_top + run.line_height);
        if marks.indented_code {
            match panel {
                Some((_, end)) => *end = bottom,
                None => *panel = Some((top, bottom)),
            }
        } else if let Some((panel_top, panel_bottom)) = panel.take() {
            out.push(Decor::Panel(code_panel_rect(
                self.viewport.width,
                panel_top,
                panel_bottom,
            )));
        }
        let glyph_x = |at: usize| {
            run.glyphs
                .iter()
                .find(|glyph| glyph.start == at)
                .map(|glyph| (glyph.x, glyph.w))
        };
        if let Some(bullet) = &marks.bullet
            && let Some((x, w)) = glyph_x(bullet.start)
        {
            let side = (self.size * 0.32).max(3.0);
            out.push(Decor::Dot(Rectangle::new(
                Point::new(x + (w - side) / 2.0, top + (run.line_height - side) / 2.0),
                Size::new(side, side),
            )));
        }
        if marks.quote > 0 {
            let text = run.text;
            for (index, _) in text
                .char_indices()
                .take_while(|(_, c)| matches!(c, '>' | ' ' | '\t'))
                .filter(|(_, c)| *c == '>')
            {
                if let Some((x, _)) = glyph_x(index) {
                    out.push(Decor::Bar(
                        Rectangle::new(Point::new(x, top), Size::new(CALLOUT_BAR, bottom - top)),
                        Tone::Muted,
                    ));
                }
            }
        }
    }

    /// Dekorace v souřadnicích obsahu. Bez zalamování se panely a čáry přes celou šířku a
    /// tlačítko Kopírovat drží v zorném poli: posunou se o vodorovný posun, takže pod
    /// posunutým textem zůstanou celé.
    pub fn decorations(&self) -> Vec<Decor> {
        let mut out = self.block_decorations();
        let shift = self.horizontal_scroll();
        if shift > 0.0 {
            let full = |rect: &Rectangle| rect.x <= 1.0 && rect.width >= self.viewport.width - 2.0;
            for decor in &mut out {
                match decor {
                    Decor::Panel(rect) | Decor::Rule(rect) if full(rect) => rect.x += shift,
                    Decor::Copy { rect, .. } => rect.x += shift,
                    _ => {}
                }
            }
        }
        out
    }

    fn block_decorations(&self) -> Vec<Decor> {
        let width = self.viewport.width;
        let mut out = Vec::new();
        let embed_env = self.styler.has_embeds().then(|| self.env());
        // Rozestavěný panel kódu a pruh calloutu: začátek bloku, horní a dolní okraj řádků.
        let mut panel: Option<(usize, f32, f32)> = None;
        let mut bar: Option<(usize, f32, f32, Tone)> = None;
        let flush_panel = |panel: &mut Option<(usize, f32, f32)>, out: &mut Vec<Decor>| {
            if let Some((start, top, bottom)) = panel.take() {
                // Kód má rámeček s odstupem od textu, vykreslený blok (obsah, úkoly, skript)
                // má vlastní odsazení obsahu.
                out.push(Decor::Panel(if self.styler.in_rendered_block(start) {
                    Rectangle::new(Point::new(0.5, top), Size::new(width - 1.0, bottom - top))
                } else {
                    code_panel_rect(width, top, bottom)
                }));
            }
        };
        let flush_bar = |bar: &mut Option<(usize, f32, f32, Tone)>, out: &mut Vec<Decor>| {
            if let Some((_, top, bottom, tone)) = bar.take() {
                out.push(Decor::Bar(
                    Rectangle::new(Point::new(0.0, top), Size::new(CALLOUT_BAR, bottom - top)),
                    tone,
                ));
            }
        };
        // Rozestavěný panel odsazeného kódu: horní a dolní okraj.
        let mut code_panel: Option<(f32, f32)> = None;
        let flush_code = |panel: &mut Option<(f32, f32)>, out: &mut Vec<Decor>| {
            if let Some((top, bottom)) = panel.take() {
                out.push(Decor::Panel(code_panel_rect(width, top, bottom)));
            }
        };
        let text_height = self.size * LINE_HEIGHT_FACTOR;
        let mut first_run = true;
        // Vysoký blok (panel embedu, diagram) zčásti pod spodním okrajem se kreslí oříznutý.
        for run in visible_runs(&self.buffer) {
            let line = run.line_i;
            // Vysoký výstup skriptu, jehož úvodní ohrada odjela nad okno, se kreslí dál.
            if std::mem::take(&mut first_run)
                && let Some((open, offset)) =
                    self.styler
                        .script_block_above(line, text_height, self.viewport.width)
            {
                self.script_block_decorations(open, run.line_top - offset, &mut out);
                // Rámeček bloku začíná u úvodní ohrady.
                panel = Some((open, run.line_top - offset, run.line_top));
            }
            let block = self
                .styler
                .rendered(line)
                .then(|| {
                    self.styler
                        .marks(line)
                        .and_then(|marks| marks.block.as_ref())
                })
                .flatten();
            let (top, bottom) = (run.line_top, run.line_top + run.line_height);
            let extent = block.and_then(|_| self.styler.extent(line));

            let in_code = matches!(
                block,
                Some(LineBlock::FenceOpen | LineBlock::Code | LineBlock::FenceClose)
            );
            match (&extent, in_code) {
                (Some(extent), true) => match &mut panel {
                    Some((start, _, end)) if start == extent.start() => *end = bottom,
                    _ => {
                        flush_panel(&mut panel, &mut out);
                        panel = Some((*extent.start(), top, bottom));
                    }
                },
                _ => flush_panel(&mut panel, &mut out),
            }

            let callout_kind = match block {
                Some(LineBlock::CalloutHeader { kind, .. }) => Some(kind.as_str()),
                Some(LineBlock::CalloutBody) => extent.as_ref().and_then(|e| {
                    match self.styler.marks(*e.start()).and_then(|m| m.block.as_ref()) {
                        Some(LineBlock::CalloutHeader { kind, .. }) => Some(kind.as_str()),
                        _ => None,
                    }
                }),
                _ => None,
            };
            match (&extent, callout_kind) {
                (Some(extent), Some(kind)) => match &mut bar {
                    Some((start, _, end, _)) if start == extent.start() => *end = bottom,
                    _ => {
                        flush_bar(&mut bar, &mut out);
                        bar = Some((*extent.start(), top, bottom, callout_tone(kind)));
                    }
                },
                _ => flush_bar(&mut bar, &mut out),
            }

            // Sbalený (skrytý) řádek nemá odrážku ani pruh citace.
            if self.styler.rendered(line)
                && run.line_height >= 2.0
                && let Some(marks) = self.styler.marks(line)
            {
                self.line_marks_decorations(&run, marks, &mut code_panel, &mut out);
            } else {
                flush_code(&mut code_panel, &mut out);
            }

            if let Some(view) = embed_env
                .as_ref()
                .and_then(|env| self.styler.embed_view(line, env))
            {
                let text_height = self.size * LINE_HEIGHT_FACTOR;
                out.push(Decor::Panel(Rectangle::new(
                    Point::new(0.5, top),
                    Size::new(width - 1.0, run.line_height),
                )));
                out.push(Decor::Bar(
                    Rectangle::new(
                        Point::new(0.0, top),
                        Size::new(CALLOUT_BAR, run.line_height),
                    ),
                    view.tone,
                ));
                let label = |index: usize, text: String, tone: Tone, bold: bool| Decor::Label {
                    rect: Rectangle::new(
                        Point::new(
                            EMBED_INSET,
                            top + EMBED_PAD / 2.0 + index as f32 * text_height,
                        ),
                        Size::new(width - EMBED_INSET, text_height),
                    ),
                    text,
                    tone,
                    bold,
                    fold: None,
                };
                out.push(label(0, view.title.clone(), view.tone, true));
                for (index, (text, bold)) in view.lines.iter().enumerate() {
                    out.push(label(index + 1, text.clone(), Tone::Muted, *bold));
                }
                // Vysázený obsah pod titulkem a řádky (#271), pod zkráceným obsahem „…“.
                if let Some((height, truncated)) = view.body {
                    let body_top =
                        top + EMBED_PAD / 2.0 + (1 + view.lines.len()) as f32 * text_height;
                    out.push(Decor::Embed {
                        rect: Rectangle::new(
                            Point::new(EMBED_INSET, body_top),
                            Size::new(self.embed_preview_width(), height),
                        ),
                        key: view.key.clone(),
                    });
                    if truncated {
                        out.push(Decor::Label {
                            rect: Rectangle::new(
                                Point::new(EMBED_INSET, body_top + height),
                                Size::new(width - EMBED_INSET, text_height),
                            ),
                            text: "…".to_owned(),
                            tone: Tone::Muted,
                            bold: false,
                            fold: None,
                        });
                    }
                }
            }

            match block {
                Some(LineBlock::FenceOpen) if self.styler.toc(line).is_some() => {
                    self.toc_decorations(line, top, &mut out);
                }
                Some(LineBlock::FenceOpen) if self.styler.task_block(line).is_some() => {
                    self.task_block_decorations(line, top, &mut out);
                }
                Some(LineBlock::FenceOpen) if self.styler.script_block(line).is_some() => {
                    self.script_block_decorations(line, top, &mut out);
                }
                Some(LineBlock::FenceOpen) => {
                    let text_height = run.line_height;
                    let inset = CODE_INSET;
                    // Jazyk začíná nad prvním znakem kódu.
                    let label_x = 0.0;
                    if let Some(language) = self
                        .styler
                        .marks(line)
                        .and_then(|marks| marks.code_language.clone())
                    {
                        // Blok pluginu Obsidianu ukázaný jako kód (zdroj, vypnutý modul) nese poznámku (#223).
                        let language = match samar_md::foreign_block_note(&language) {
                            Some(note) => format!("{language} · {note}"),
                            None => language,
                        };
                        out.push(Decor::Label {
                            rect: Rectangle::new(
                                Point::new(label_x, top),
                                Size::new(width / 2.0, text_height),
                            ),
                            text: language,
                            tone: Tone::Muted,
                            bold: false,
                            fold: None,
                        });
                    }
                    let done = self.copied == Some(line);
                    let text = if done { "Zkopírováno" } else { "Kopírovat" };
                    let button = text.chars().count() as f32 * self.size * 0.62 + 2.0 * inset;
                    out.push(Decor::Copy {
                        rect: Rectangle::new(
                            Point::new(width - button, top),
                            Size::new(button, text_height),
                        ),
                        text: text.to_owned(),
                        line,
                        done,
                    });
                }
                Some(LineBlock::Rule) => out.push(Decor::Rule(Rectangle::new(
                    Point::new(0.0, top + run.line_height / 2.0),
                    Size::new(width, 1.0),
                ))),
                Some(LineBlock::FrontmatterStart) => {
                    if let Some(extent) = &extent {
                        out.push(Decor::Label {
                            rect: Rectangle::new(
                                Point::new(0.0, top),
                                Size::new(width, run.line_height),
                            ),
                            text: self.frontmatter_summary(*extent.end()),
                            tone: Tone::Muted,
                            bold: false,
                            fold: None,
                        });
                    }
                }
                Some(LineBlock::CalloutHeader { kind, title, fold }) => {
                    let foldable = *fold != samar_md::Fold::None;
                    let name = if title.is_empty() {
                        let mut chars = kind.chars();
                        chars
                            .next()
                            .map(|c| c.to_uppercase().chain(chars).collect())
                            .unwrap_or_default()
                    } else {
                        title.clone()
                    };
                    let text = match (foldable, self.styler.is_folded(line)) {
                        (false, _) => name,
                        (true, true) => format!("► {name}"),
                        (true, false) => format!("▼ {name}"),
                    };
                    out.push(Decor::Label {
                        rect: Rectangle::new(
                            Point::new(CALLOUT_INSET, top),
                            Size::new(width - CALLOUT_INSET, run.line_height),
                        ),
                        text,
                        tone: callout_tone(kind),
                        bold: true,
                        fold: foldable.then_some(line),
                    });
                }
                _ => {}
            }
        }
        flush_panel(&mut panel, &mut out);
        flush_bar(&mut bar, &mut out);
        flush_code(&mut code_panel, &mut out);
        self.fold_decorations(&mut out);
        self.spelling_decorations(&mut out);
        self.strike_decorations(&mut out);
        self.table_decorations(&mut out);
        self.inline_math_decorations(&mut out);
        out
    }

    /// Inline vzorce `$…$` a obrázky uprostřed řádku (UX-08) na viditelných řádcích: obrázek
    /// se kreslí přes (průhledný) zdroj,
    /// vodorovně podle prvního glyfu a svisle na střed řádku.
    fn inline_math_decorations(&self, out: &mut Vec<Decor>) {
        let style = self.size;
        for run in self.buffer.layout_runs() {
            for math in self.styler.inline_math(run.line_i) {
                let left = run
                    .glyphs
                    .iter()
                    .filter(|g| g.start >= math.range.start && g.end <= math.range.end)
                    .map(|g| g.x)
                    .reduce(f32::min);
                let Some(left) = left else {
                    continue;
                };
                let rect = Rectangle::new(
                    Point::new(left, run.line_top + (run.line_height - math.height) / 2.0),
                    Size::new(math.width, math.height),
                );
                out.push(match &math.body {
                    super::syntax::InlineBody::Math(latex) => Decor::Math {
                        rect,
                        latex: latex.clone(),
                        display: false,
                        size: super::syntax::math_style(false, style * LINE_HEIGHT_FACTOR, [0; 3])
                            .size,
                    },
                    super::syntax::InlineBody::Image(image) => Decor::Picture {
                        rect,
                        handle: image.handle.clone(),
                    },
                });
            }
        }
    }

    /// Titulek a položky vykresleného bloku `toc` s úvodní ohradou na řádku `line`.
    fn toc_decorations(&self, line: usize, top: f32, out: &mut Vec<Decor>) {
        let Some(toc) = self.styler.toc(line) else {
            return;
        };
        let width = self.viewport.width;
        let text_height = self.size * LINE_HEIGHT_FACTOR;
        let mut y = top + TOC_PAD;
        if let Some(title) = &toc.title {
            out.push(Decor::Label {
                rect: Rectangle::new(
                    Point::new(CODE_INSET, y),
                    Size::new(width - CODE_INSET, text_height),
                ),
                text: title.clone(),
                tone: Tone::Muted,
                bold: true,
                fold: None,
            });
            y += text_height;
        }
        if toc.items.is_empty() {
            out.push(Decor::Label {
                rect: Rectangle::new(
                    Point::new(CODE_INSET, y),
                    Size::new(width - CODE_INSET, text_height),
                ),
                text: "Žádné nadpisy pro obsah.".to_owned(),
                tone: Tone::Muted,
                bold: false,
                fold: None,
            });
        }
        for item in &toc.items {
            let x = CODE_INSET + item.depth as f32 * self.size * 1.5;
            out.push(Decor::TocEntry {
                rect: Rectangle::new(Point::new(x, y), Size::new(width - x, text_height)),
                text: item.text.clone(),
                line: item.line,
            });
            y += text_height;
        }
    }

    /// Skupiny, úkoly a poznámky výsledku bloku `tasks` s úvodní ohradou na řádku `line`.
    fn task_block_decorations(&self, line: usize, top: f32, out: &mut Vec<Decor>) {
        let Some(block) = self.styler.task_block(line) else {
            return;
        };
        let width = self.viewport.width;
        let text_height = self.size * LINE_HEIGHT_FACTOR;
        let indent = self.size * 1.5;
        let side = self.size * 0.85;
        let mut y = top + TOC_PAD;
        for row in &block.rows {
            match row {
                QueryRow::Group { text, level } => {
                    let x = CODE_INSET + *level as f32 * indent;
                    out.push(Decor::Label {
                        rect: Rectangle::new(Point::new(x, y), Size::new(width - x, text_height)),
                        text: text.clone(),
                        tone: Tone::Accent,
                        bold: true,
                        fold: None,
                    });
                }
                QueryRow::Note { text, tone } => out.push(Decor::Label {
                    rect: Rectangle::new(
                        Point::new(CODE_INSET, y),
                        Size::new(width - CODE_INSET, text_height),
                    ),
                    text: text.clone(),
                    tone: *tone,
                    bold: false,
                    fold: None,
                }),
                QueryRow::Task {
                    text,
                    source,
                    path,
                    line,
                    status,
                    kind,
                    blocked,
                    backlink,
                    depth,
                } => {
                    let x = CODE_INSET + *depth as f32 * indent;
                    out.push(Decor::TaskEntry {
                        rect: Rectangle::new(
                            Point::new(x + side, y),
                            Size::new((width - x - side - CODE_INSET).max(0.0), text_height),
                        ),
                        check: Rectangle::new(
                            Point::new(x, y + (text_height - side) / 2.0),
                            Size::new(side, side),
                        ),
                        text: text.clone(),
                        backlink: backlink.clone(),
                        path: path.clone(),
                        line: *line,
                        source: source.clone(),
                        status: *status,
                        kind: *kind,
                        blocked: *blocked,
                    });
                }
            }
            y += text_height;
        }
    }

    /// Rámeček a mřížka vykreslených tabulek na viditelných řádcích.
    fn table_decorations(&self, out: &mut Vec<Decor>) {
        /// Rozkreslená tabulka: záhlaví, horní a dolní okraj, horní okraje řádků těla a čára
        /// pod záhlavím.
        struct Drawing<'a> {
            header: usize,
            borders: &'a [f32],
            top: f32,
            bottom: f32,
            rows: Vec<f32>,
            rule: Option<f32>,
        }
        let flush = |drawing: Option<Drawing>, out: &mut Vec<Decor>| {
            let Some(drawing) = drawing else {
                return;
            };
            let (Some(first), Some(last)) = (drawing.borders.first(), drawing.borders.last())
            else {
                return;
            };
            let height = drawing.bottom - drawing.top;
            out.push(Decor::Panel(Rectangle::new(
                Point::new(first + 0.5, drawing.top),
                Size::new(last - first - 1.0, height),
            )));
            for x in &drawing.borders[1..drawing.borders.len() - 1] {
                out.push(Decor::Grid(Rectangle::new(
                    Point::new(*x, drawing.top),
                    Size::new(1.0, height),
                )));
            }
            for y in drawing.rows {
                out.push(Decor::Grid(Rectangle::new(
                    Point::new(*first, y),
                    Size::new(last - first, 1.0),
                )));
            }
            if let Some(y) = drawing.rule {
                out.push(Decor::Rule(Rectangle::new(
                    Point::new(*first, y),
                    Size::new(last - first, 1.0),
                )));
            }
        };
        let mut drawing: Option<Drawing> = None;
        let mut previous_line = None;
        for run in self.buffer.layout_runs() {
            let line = run.line_i;
            let first_run = previous_line != Some(line);
            previous_line = Some(line);
            let part = self
                .styler
                .rendered(line)
                .then(|| self.styler.table_part(line))
                .flatten();
            let geometry =
                part.and_then(|(header, _)| Some((header, self.styler.table_geometry(header)?)));
            let Some(((header, geometry), (_, part))) = geometry.zip(part) else {
                flush(drawing.take(), out);
                continue;
            };
            let (top, bottom) = (run.line_top, run.line_top + run.line_height);
            if drawing.as_ref().is_none_or(|d| d.header != header) {
                flush(drawing.take(), out);
                drawing = Some(Drawing {
                    header,
                    borders: &geometry.borders,
                    // Tabulka odrolovaná nahoru: horní okraj rámečku je mimo widget.
                    top: if line == header { top } else { top - 2.0 },
                    bottom,
                    rows: Vec::new(),
                    rule: None,
                });
            }
            if let Some(drawing) = drawing.as_mut() {
                match part {
                    TablePart::Delimiter if first_run => drawing.rule = Some(top),
                    TablePart::Body if first_run && line > header + 2 => drawing.rows.push(top),
                    TablePart::Formula => continue,
                    _ => {}
                }
                drawing.bottom = bottom;
            }
        }
        flush(drawing, out);
    }

    /// Podbarvení (`==zvýraznění==`, `<mark>`) na viditelných řádcích: obdélník relativní
    /// k widgetu a barva. Pozici určují glyfy úseku, takže skryté značky šířku nepřidají.
    pub fn fill_rects(&self) -> Vec<(Rectangle, Color)> {
        let Some(colors) = self.styler.colors() else {
            return Vec::new();
        };
        let mut rects = Vec::new();
        for run in self.buffer.layout_runs() {
            let Some(marks) = self.styler.marks(run.line_i) else {
                continue;
            };
            for fill in &marks.fills {
                let glyphs = || {
                    run.glyphs
                        .iter()
                        .filter(|g| g.start >= fill.range.start && g.end <= fill.range.end)
                };
                let (Some(left), Some(right)) = (
                    glyphs().map(|g| g.x).reduce(f32::min),
                    glyphs().map(|g| g.x + g.w).reduce(f32::max),
                ) else {
                    continue;
                };
                if right - left > 0.5 {
                    rects.push((
                        Rectangle::new(
                            Point::new(left, run.line_top),
                            Size::new(right - left, run.line_height),
                        ),
                        colors.fill(fill),
                    ));
                }
            }
        }
        rects
    }

    /// Zaškrtávátka úkolů na viditelných vykreslených řádcích.
    pub fn task_boxes(&self) -> Vec<TaskRect> {
        let side = self.size * 0.85;
        self.buffer
            .layout_runs()
            // Řádek ve sbalené sekci má skoro nulovou výšku: zaškrtávátko by z něj přeteklo (#269).
            .filter(|run| !self.styler.is_fold_hidden(run.line_i))
            .filter_map(|run| {
                let task = self.styler.task_box(run.line_i)?;
                let glyphs = || {
                    run.glyphs
                        .iter()
                        .filter(|g| g.start >= task.range.start && g.end <= task.range.end)
                };
                let left = glyphs().map(|g| g.x).reduce(f32::min)?;
                let right = glyphs().map(|g| g.x + g.w).reduce(f32::max)?;
                let x = left + ((right - left) - side) / 2.0;
                let y = run.line_top + (run.line_height - side) / 2.0;
                let status = self.tasks.statuses.get(task.status);
                let blocked = status.kind.is_open()
                    && self
                        .tasks
                        .is_blocked(&self.editor.buffer().line_text(run.line_i));
                Some(TaskRect {
                    rect: Rectangle::new(Point::new(x, y), Size::new(side, side)),
                    index: self.index_of(Cursor::new(run.line_i, task.range.start)),
                    status: task.status,
                    kind: status.kind,
                    blocked,
                })
            })
            .collect()
    }

    /// Obdélník kurzoru (svislá čára) relativní k widgetu, pokud je na obrazovce.
    pub fn cursor_rect(&self) -> Option<Rectangle> {
        let cursor = self.cursor_at(self.editor.selection().head);
        let (x, top, height) = self.cursor_geometry(cursor)?;
        Some(Rectangle::new(
            Point::new(x, top),
            Size::new(CURSOR_WIDTH, height),
        ))
    }

    // ---- vnitřek ----

    fn with_buffer<R>(
        &mut self,
        f: impl FnOnce(&mut Buffer, &mut FontSystem, FamilySpec, f32) -> R,
    ) -> R {
        let mut system = font_system()
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let buffer = Arc::make_mut(&mut self.buffer);
        let out = f(buffer, system.raw(), self.family, self.size);
        unwrap_blocks(
            buffer,
            system.raw(),
            &self.styler,
            self.wrap,
            self.viewport.width,
        );
        // Cache tvarů slov (`shape-run-cache`) by bez úklidu jen rostla: zůstanou slova
        // použitá v posledních několika průchodech (psaný řádek), ostatní se zahodí.
        system.raw().shape_run_cache.trim(SHAPE_CACHE_AGES);
        out
    }

    /// Znovu rozloží viditelné řádky tabulek a kódu bez zalamování (ADR 0053). Volá se po
    /// úpravách, při kterých byl Styler vypůjčený a `with_buffer` ho neviděl.
    fn relayout_blocks(&mut self) {
        self.with_buffer(|_, _, _, _| {});
    }

    /// Úprava textu; v režimu čtení se zahazuje.
    fn edit(&mut self, change: impl FnOnce(&mut Editor)) {
        if self.styler.mode().is_editable() {
            self.edit_always(change);
        }
    }

    /// Úprava, která smí proběhnout i v režimu čtení (zaškrtnutí úkolu).
    fn edit_always(&mut self, change: impl FnOnce(&mut Editor)) {
        change(&mut self.editor);
        self.sync_lines();
        self.goal_x = None;
        self.keep_cursor_visible();
    }

    /// Přenese změněné řádky z modelu do sazby.
    fn sync_lines(&mut self) {
        let edits = self.editor.drain_line_edits();
        if edits.is_empty() {
            return;
        }
        {
            let mut stats = self.line_stats.borrow_mut();
            for edit in &edits {
                let first = edit.first_line.min(stats.len());
                let end = (first + edit.removed_lines).min(stats.len());
                stats.splice(first..end, std::iter::repeat_n(None, edit.inserted_lines));
            }
        }
        let replacements: Vec<(LineEdit, Vec<String>)> = edits
            .into_iter()
            .map(|edit| {
                let lines = (edit.first_line..edit.first_line + edit.inserted_lines)
                    .map(|i| self.editor.buffer().line_text(i))
                    .collect();
                (edit, lines)
            })
            .collect();
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, family, _| {
            for (edit, texts) in replacements {
                let first = edit.first_line.min(buffer.lines.len());
                let end = (first + edit.removed_lines).min(buffer.lines.len());
                let inserted = texts.len();
                if end - first == inserted {
                    // Stejný počet řádků (psaní uvnitř řádku): řádek sazby se přepíše na místě,
                    // takže si nechá alokace tvaru a rozvržení pro novou sazbu (#272).
                    for (slot, text) in buffer.lines[first..end].iter_mut().zip(texts) {
                        slot.set_text(text, LineEnding::None, AttrsList::new(&family.attrs()));
                    }
                } else {
                    buffer
                        .lines
                        .splice(first..end, texts.into_iter().map(|text| line(text, family)));
                }
                if buffer.lines.is_empty() {
                    buffer.lines.push(line(String::new(), family));
                }
                if styler.colors().is_some() {
                    styler.splice(first, end - first, inserted);
                    // Počet řádků po úpravě odpovídá jen u jedné úpravy; `rehighlight` si
                    // případný nesoulad opraví úplným přepočtem.
                    styler.rehighlight_lazy(buffer, &env, first, inserted);
                }
            }
            styler.align_tables(buffer, fs, &env);
        });
        self.styler = styler;
        self.relayout_blocks();
    }

    /// Odroluje tak, aby byl znak `index` vidět; výběr se nemění (hledání při psaní).
    pub fn reveal(&mut self, index: usize) {
        let cursor = self.cursor_at(index.min(self.editor.buffer().len_chars()));
        self.with_buffer(|buffer, fs, _, _| {
            clamp_scroll_line(buffer);
            buffer.shape_until_cursor(fs, cursor, false);
        });
    }

    fn keep_cursor_visible(&mut self) {
        let cursor = self.cursor_at(self.editor.selection().head);
        self.with_buffer(|buffer, fs, _, _| {
            clamp_scroll_line(buffer);
            buffer.shape_until_cursor(fs, cursor, false);
        });
        self.follow_cursor_in_band();
    }

    /// Kurzor v posouvané tabulce nebo bloku kódu: pás se posune, aby byl kurzor vidět.
    fn follow_cursor_in_band(&mut self) {
        if !self.wrap {
            return;
        }
        let Some(key) = self.styler.scroll_block(self.editor.cursor().line) else {
            return;
        };
        let cursor = self.cursor_at(self.editor.selection().head);
        let Some((x, _, _)) = self.cursor_geometry(cursor) else {
            return;
        };
        let width = self.viewport.width;
        let Some(band) = self.scroll_bands().into_iter().find(|band| band.key == key) else {
            self.bands.shift.remove(&key);
            return;
        };
        let mut shift = band.shift;
        if x - shift < band.left {
            shift = x - band.left - CURSOR_MARGIN;
        } else if x - shift > width - CURSOR_MARGIN {
            shift = x - width + CURSOR_MARGIN;
        }
        self.bands
            .shift
            .insert(key, shift.clamp(0.0, band.max_shift(width)));
    }

    /// Pásy viditelných tabulek a bloků kódu, které se při zalamování nevejdou do šířky
    /// editoru a posouvají se vodorovně každý zvlášť (ADR 0053). Souřadnice jsou jako u sazby.
    pub fn scroll_bands(&self) -> Vec<Band> {
        if !self.wrap || self.styler.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<Band> = Vec::new();
        let mut previous = None;
        for run in self.buffer.layout_runs() {
            if previous == Some(run.line_i) || run.line_height < 2.0 {
                continue;
            }
            previous = Some(run.line_i);
            let Some(key) = self.styler.scroll_block(run.line_i) else {
                continue;
            };
            let left = run.glyphs.first().map(|glyph| glyph.x.max(0.0));
            let (top, bottom) = (run.line_top, run.line_top + run.line_height);
            match out.last_mut() {
                // Řádky bloku jdou za sebou; mezi nimi může být jen skrytý řádek (oddělovač
                // tabulky), proto stačí stejný blok.
                Some(band) if band.key == key => {
                    band.bottom = bottom;
                    band.width = band.width.max(run.line_w);
                    if let Some(left) = left {
                        band.left = band.left.min(left);
                    }
                }
                _ => out.push(Band {
                    key,
                    top,
                    bottom,
                    left: left.unwrap_or(f32::MAX),
                    width: run.line_w,
                    shift: 0.0,
                }),
            }
        }
        let width = self.viewport.width;
        out.retain(|band| band.width > width + 0.5);
        for band in &mut out {
            if band.left == f32::MAX {
                band.left = 0.0;
            }
            band.shift = self
                .bands
                .shift
                .get(&band.key)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, band.max_shift(width));
        }
        out
    }

    /// Posun pásu na výšce `y` (0, když tam žádný posouvaný pás není).
    pub fn band_shift_at(&self, y: f32) -> f32 {
        self.scroll_bands()
            .iter()
            .find(|band| band.contains_y(y))
            .map_or(0.0, |band| band.shift)
    }

    /// Je na výšce `y` tabulka nebo blok kódu, který se dá posunout do strany?
    pub fn scroll_band_at(&self, y: f32) -> bool {
        self.scroll_bands().iter().any(|band| band.contains_y(y))
    }

    fn scroll_block(&mut self, y: f32, pixels: f32) {
        let width = self.viewport.width;
        if let Some(band) = self
            .scroll_bands()
            .into_iter()
            .find(|band| band.contains_y(y))
        {
            let target = (band.shift + pixels).clamp(0.0, band.max_shift(width));
            self.bands.shift.insert(band.key, target);
        }
    }

    /// Obdélník v souřadnicích sazby přenese do posunutého pásu, kterému patří (podle středu),
    /// a ořízne ho na viditelnou šířku pásu. Plochy přes celou šířku editoru (panel kódu) se
    /// neposouvají. `None`: obdélník je celý mimo viditelnou část pásu.
    pub fn place(&self, bands: &[Band], rect: Rectangle) -> Option<Rectangle> {
        let center = rect.y + rect.height / 2.0;
        let Some(band) = bands
            .iter()
            .find(|band| band.shift > 0.0 && band.contains_y(center))
        else {
            return Some(rect);
        };
        if rect.x <= 1.0 && rect.width >= self.viewport.width - 2.0 {
            return Some(rect);
        }
        let left = (rect.x - band.shift).max(band.left);
        let right = (rect.x - band.shift + rect.width).min(self.viewport.width);
        (right > left).then(|| {
            Rectangle::new(
                Point::new(left, rect.y),
                Size::new(right - left, rect.height),
            )
        })
    }

    /// Dekorace přenesená do posunutého pásu ([`Self::place`]).
    pub fn place_decor(&self, bands: &[Band], decor: Decor) -> Option<Decor> {
        if bands.iter().all(|band| band.shift <= 0.0) {
            return Some(decor);
        }
        Some(match decor {
            Decor::Grid(rect) => Decor::Grid(self.place(bands, rect)?),
            Decor::Panel(rect) => Decor::Panel(self.place(bands, rect)?),
            Decor::Rule(rect) => Decor::Rule(self.place(bands, rect)?),
            Decor::Squiggle(rect) => Decor::Squiggle(self.place(bands, rect)?),
            Decor::Dot(rect) => Decor::Dot(self.place(bands, rect)?),
            other => other,
        })
    }

    fn resize(&mut self, size: Size) {
        if size.width < 1.0 || size.height < 1.0 || size == self.viewport {
            return;
        }
        let width_changed = (size.width - self.viewport.width).abs() > f32::EPSILON;
        // Kurzor mimo pohled (uživatel odroloval kolečkem) po změně velikosti pohled nepřetáhne
        // zpátky: jinak by každé překryvné okno, které skryje lištu, odrolovalo nahoru (UX-44).
        let cursor_shown = self.viewport.height < 1.0
            || self
                .cursor_geometry(self.cursor_at(self.editor.selection().head))
                .is_some_and(|(_, top, height)| top >= 0.0 && top + height <= self.viewport.height);
        self.viewport = size;
        // Náhledy embedů mají šířku editoru; jejich výška mění výšku řádků s embedem (#271).
        if width_changed {
            self.resize_embed_previews();
        }
        let mut styler = std::mem::take(&mut self.styler);
        let env = self.env();
        self.with_buffer(|buffer, fs, _, _| {
            buffer.set_size(fs, Some(size.width), Some(size.height));
            // Šířka editoru mění velikost obrázků a to, zda se vejdou tabulky, takže se
            // přepočítá výška řádků s obrázky a zarovnání tabulek.
            if width_changed {
                styler.refresh_images(buffer, &env);
                styler.align_tables(buffer, fs, &env);
            }
            buffer.shape_until_scroll(fs, false);
        });
        self.styler = styler;
        self.relayout_blocks();
        if cursor_shown {
            self.keep_cursor_visible();
        } else {
            self.with_buffer(|buffer, fs, _, _| {
                clamp_scroll_line(buffer);
                buffer.shape_until_scroll(fs, false);
            });
        }
    }

    /// Odroluje tak, aby řádek `line` byl nahoře.
    fn scroll_line_to_top(&mut self, line: usize) {
        self.with_buffer(|buffer, fs, _, _| {
            let mut scroll = buffer.scroll();
            scroll.line = line.min(buffer.lines.len().saturating_sub(1));
            scroll.vertical = 0.0;
            buffer.set_scroll(scroll);
            clamp_scroll_line(buffer);
            buffer.shape_until_scroll(fs, false);
        });
    }

    fn scroll_by(&mut self, pixels: f32) {
        if pixels > 0.0 && self.at_document_end() {
            return;
        }
        self.with_buffer(|buffer, fs, _, _| {
            let mut scroll = buffer.scroll();
            scroll.vertical += pixels;
            buffer.set_scroll(scroll);
            clamp_scroll_line(buffer);
            buffer.shape_until_scroll(fs, false);
        });
    }

    /// Je poslední řádek dokumentu celý vidět? Pak už se dál nescrolluje.
    /// Kolik řádků modelu je vidět (aspoň částečně).
    fn visible_lines(&self) -> usize {
        let mut lines: Vec<usize> = self
            .buffer
            .layout_runs()
            .filter(|run| run.line_top < self.viewport.height)
            .map(|run| run.line_i)
            .collect();
        lines.dedup();
        lines.len().max(1)
    }

    /// Svislý posuvník: začátek a výška viditelné části jako zlomek dokumentu, počítáno po
    /// řádcích modelu. `None`, když se celý dokument vejde.
    pub fn scrollbar(&self) -> Option<(f32, f32)> {
        let total = self.buffer.lines.len();
        let scroll = self.buffer.scroll();
        if scroll.line == 0 && scroll.vertical <= 0.0 && self.at_document_end() {
            return None;
        }
        let total = total.max(1) as f32;
        let visible = self.visible_lines() as f32;
        let start = (scroll.line as f32 / total).clamp(0.0, 1.0);
        let size = (visible / total).clamp(0.0, 1.0 - start);
        Some((start, size))
    }

    /// Posuvník: první viditelný řádek podle zlomku; konec dokumentu zůstane dole.
    fn scroll_to(&mut self, fraction: f32) {
        let total = self.buffer.lines.len();
        let visible = self.visible_lines();
        let last = total
            .saturating_sub(visible.saturating_sub(1))
            .saturating_sub(1);
        let line = ((fraction.clamp(0.0, 1.0) * total as f32) as usize).min(last);
        self.with_buffer(|buffer, fs, _, _| {
            let mut scroll = buffer.scroll();
            scroll.line = line;
            scroll.vertical = 0.0;
            buffer.set_scroll(scroll);
            clamp_scroll_line(buffer);
            buffer.shape_until_scroll(fs, false);
        });
    }

    fn at_document_end(&self) -> bool {
        let last_line = self.buffer.lines.len() - 1;
        let mut runs = self.buffer.layout_runs().peekable();
        while let Some(run) = runs.next() {
            let is_last = run.line_i == last_line && runs.peek().is_none();
            if is_last {
                return run.line_top + run.line_height <= self.viewport.height;
            }
        }
        false
    }

    fn move_cursor(&mut self, motion: Motion, extend: bool) {
        // S více kurzory posune Home a End každý kurzor na začátek a konec jeho řádku
        // (zalomení se tu nebere v úvahu); jinak by se kurzory slily do jednoho.
        let multiple = self.editor.has_multiple_cursors();
        let model = match motion {
            Motion::Left => Some(Movement::Left),
            Motion::Right => Some(Movement::Right),
            Motion::LineStart if multiple => Some(Movement::LineStart),
            Motion::LineEnd if multiple => Some(Movement::LineEnd),
            Motion::LineStart => {
                self.visual_home(extend);
                self.keep_cursor_visible();
                return;
            }
            Motion::LineEnd => {
                self.visual_end(extend);
                self.keep_cursor_visible();
                return;
            }
            Motion::WordLeft => Some(Movement::WordLeft),
            Motion::WordRight => Some(Movement::WordRight),
            Motion::DocStart => Some(Movement::DocStart),
            Motion::DocEnd => Some(Movement::DocEnd),
            Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown => None,
        };
        match model {
            Some(movement) => {
                self.editor.move_cursor(movement, extend);
                self.goal_x = None;
            }
            None => self.move_vertically(motion, extend),
        }
        self.keep_cursor_visible();
    }

    /// Home: začátek viditelného (zalomeného) řádku; na prvním řádku odstavce „chytře“ první
    /// znak za odsazením, a když tam kurzor už je, úplný začátek řádku (#213).
    fn visual_home(&mut self, extend: bool) {
        self.keep_cursor_visible();
        let head = self.editor.selection().head;
        let cursor = self.cursor_at(head);
        let line_start = self.editor.buffer().index(Position {
            line: cursor.line,
            column: 0,
        });
        let target = match self.visual_bounds(cursor) {
            Some(run) if !run.first => self.index_of(Cursor::new(cursor.line, run.start)),
            _ => {
                let text = self.editor.buffer().line_text(cursor.line);
                let indent = text.chars().take_while(|c| c.is_whitespace()).count();
                if head == line_start + indent {
                    line_start
                } else {
                    line_start + indent
                }
            }
        };
        self.select_to(target, extend);
    }

    /// End: konec viditelného (zalomeného) řádku, na posledním konec řádku odstavce.
    fn visual_end(&mut self, extend: bool) {
        self.keep_cursor_visible();
        let cursor = self.cursor_at(self.editor.selection().head);
        match self.visual_bounds(cursor) {
            Some(run) if !run.last => {
                let target = self.index_of(Cursor::new(cursor.line, run.end));
                self.select_to(target, extend);
            }
            _ => self.editor.move_cursor(Movement::LineEnd, extend),
        }
        self.goal_x = None;
    }

    fn select_to(&mut self, index: usize, extend: bool) {
        let anchor = if extend {
            self.editor.selection().anchor
        } else {
            index
        };
        self.editor.set_selection(anchor, index);
        self.goal_x = None;
    }

    /// Hranice viditelného řádku s kurzorem (bajty v řádku). U zalomeného řádku je konec před
    /// posledním znakem (mezerou na zlomu), aby kurzor zůstal na tomtéž řádku.
    fn visual_bounds(&self, cursor: Cursor) -> Option<VisualRun> {
        let mut runs = self.buffer.layout_runs().peekable();
        let mut first = true;
        while let Some(run) = runs.next() {
            if run.line_i != cursor.line {
                continue;
            }
            let continues = runs.peek().is_some_and(|next| next.line_i == run.line_i);
            let (Some(head), Some(tail)) = (run.glyphs.first(), run.glyphs.last()) else {
                return Some(VisualRun {
                    start: cursor.index,
                    end: cursor.index,
                    first,
                    last: !continues,
                });
            };
            let start = run
                .glyphs
                .iter()
                .map(|g| g.start)
                .min()
                .unwrap_or(head.start);
            let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(tail.end);
            let gap_after = continues
                && runs
                    .peek()
                    .and_then(|next| next.glyphs.first())
                    .is_some_and(|next| next.start > end);
            let inside = cursor.index >= start
                && (cursor.index < end || ((!continues || gap_after) && cursor.index <= end));
            if inside {
                // Bez mezery na zlomu (dlouhé slovo) by pozice za znakem byla už na dalším řádku.
                let end = if continues && !gap_after {
                    run.glyphs.iter().map(|g| g.start).max().unwrap_or(start)
                } else {
                    end
                };
                return Some(VisualRun {
                    start,
                    end,
                    first,
                    last: !continues,
                });
            }
            first = false;
        }
        None
    }

    /// Svislý pohyb po vizuálních řádcích se zachováním vodorovné pozice.
    fn move_vertically(&mut self, motion: Motion, extend: bool) {
        let head = self.editor.selection().head;
        self.keep_cursor_visible();
        let Some((x, top, height)) = self.cursor_geometry(self.cursor_at(head)) else {
            return;
        };
        let goal_x = self.goal_x.unwrap_or(x);
        let page = (self.viewport.height - height).max(height);

        let (dy, at_edge): (f32, Movement) = match motion {
            Motion::Up => (-height * 0.5, Movement::DocStart),
            Motion::Down => (height * 1.5, Movement::DocEnd),
            Motion::PageUp => (-page, Movement::DocStart),
            _ => (page, Movement::DocEnd),
        };
        let target_y = if matches!(motion, Motion::PageUp | Motion::PageDown) {
            self.scroll_by(dy);
            // Kurzor zůstane na stejném místě obrazovky. Když se text posunul o méně než stránku
            // (poslední nebo první obrazovka), dojede kurzor zbytek sám (#213).
            match self.cursor_geometry(self.cursor_at(head)) {
                Some((_, now, _)) => now + dy + height * 0.5,
                None => top + height * 0.5,
            }
        } else {
            top + dy
        };

        let page_beyond =
            matches!(motion, Motion::PageUp | Motion::PageDown) && target_y >= self.viewport.height;
        let hit = (target_y >= 0.0 && !page_beyond)
            .then(|| self.buffer.hit(goal_x, target_y))
            .flatten();
        match hit {
            Some(cursor) => {
                let index = self.index_of(cursor);
                let anchor = self.editor.selection().anchor;
                self.editor
                    .set_selection(if extend { anchor } else { index }, index);
            }
            None => self.editor.move_cursor(at_edge, extend),
        }
        // Při pohybu na okraj dokumentu se vodorovná pozice nedrží.
        self.goal_x = hit.map(|_| goal_x);
    }

    pub(crate) fn index_at(&self, point: Point) -> usize {
        // Bod je v souřadnicích sazby: v posunutém pásu (nebo bez zalamování) může ležet
        // za pravým okrajem editoru.
        let x = point.x.max(0.0);
        let y = point.y.clamp(0.0, self.viewport.height - 1.0);
        match self.buffer.hit(x, y) {
            Some(cursor) => self.index_of(cursor),
            None if point.y <= 0.0 => 0,
            None => self.editor.buffer().len_chars(),
        }
    }

    /// Index znaku v modelu -> kurzor cosmic-textu (řádek, bajt v řádku).
    fn cursor_at(&self, index: usize) -> Cursor {
        let Position { line, column } = self.editor.buffer().position(index);
        let text = self.editor.buffer().line_text(line);
        let byte = text
            .char_indices()
            .nth(column)
            .map_or(text.len(), |(b, _)| b);
        Cursor::new(line, byte)
    }

    /// Kurzor cosmic-textu -> index znaku v modelu.
    fn index_of(&self, cursor: Cursor) -> usize {
        let text = self.editor.buffer().line_text(cursor.line);
        let mut byte = cursor.index.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        self.editor.buffer().index(Position {
            line: cursor.line,
            column: text[..byte].chars().count(),
        })
    }

    /// Vodorovná pozice, horní okraj a výška kurzoru ve vykreslených řádcích.
    fn cursor_geometry(&self, cursor: Cursor) -> Option<(f32, f32, f32)> {
        let mut runs = self.buffer.layout_runs().peekable();
        while let Some(run) = runs.next() {
            if run.line_i != cursor.line {
                continue;
            }
            let (Some(first), Some(last)) = (run.glyphs.first(), run.glyphs.last()) else {
                return Some((0.0, run.line_top, run.line_height));
            };
            let continues = runs.peek().is_some_and(|next| next.line_i == run.line_i);
            // Mezera na zlomu nemá glyf: pozice za posledním znakem patří ještě tomuto řádku.
            let gap_after = continues
                && runs
                    .peek()
                    .and_then(|next| next.glyphs.first())
                    .is_some_and(|next| next.start > last.end);
            let inside = cursor.index >= first.start
                && (cursor.index < last.end
                    || ((!continues || gap_after) && cursor.index <= last.end));
            // Kurzor na zalomení patří na začátek dalšího vizuálního řádku.
            if !inside {
                continue;
            }
            let x = run
                .glyphs
                .iter()
                .find(|glyph| cursor.index >= glyph.start && cursor.index < glyph.end)
                .map_or(last.x + last.w, |glyph| glyph.x);
            return Some((x, run.line_top, run.line_height));
        }
        None
    }
}

/// Vodorovné posuny tabulek a bloků kódu podle prvního řádku bloku (ADR 0053).
#[derive(Debug, Clone, Default)]
struct BlockScroll {
    shift: HashMap<usize, f32>,
}

/// Pás tabulky nebo bloku kódu, který se nevejde do šířky editoru (ADR 0053).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// První řádek bloku.
    pub key: usize,
    pub top: f32,
    pub bottom: f32,
    /// Kde v řádcích bloku začíná text; posunutý obsah se vlevo ořízne tady.
    pub left: f32,
    /// Šířka nejdelšího řádku bloku.
    pub width: f32,
    /// O kolik pixelů je pás posunutý doleva.
    pub shift: f32,
}

impl Band {
    pub fn contains_y(&self, y: f32) -> bool {
        y >= self.top && y < self.bottom
    }

    /// Největší posun: konec nejdelšího řádku kousek od pravého okraje editoru.
    pub fn max_shift(&self, width: f32) -> f32 {
        (self.width - width + CURSOR_MARGIN).max(0.0)
    }
}

/// Řádky sazby, které aspoň zčásti zasahují do viditelné výšky bufferu (#281).
///
/// `Buffer::layout_runs` z cosmic-textu řádek vynechá podle polohy písma: u sbaleného řádku,
/// za který se kreslí vysoký blok (panel embedu, obrázek, diagram, vzorec), je skryté písmo
/// uprostřed výšky řádku. Blok, jehož střed je pod spodním okrajem (nebo nad horním), by se tak
/// vůbec nenakreslil, i když z něj kus vidět je. Tady rozhoduje celá výška řádku, takže se
/// takový blok nakreslí oříznutý. Polohy řádků počítá stejně jako cosmic-text.
fn visible_runs(buffer: &Buffer) -> VisibleRuns<'_> {
    VisibleRuns {
        buffer,
        line_i: buffer.scroll().line,
        layout_i: 0,
        line_top: 0.0,
    }
}

struct VisibleRuns<'b> {
    buffer: &'b Buffer,
    line_i: usize,
    layout_i: usize,
    line_top: f32,
}

impl<'b> Iterator for VisibleRuns<'b> {
    type Item = LayoutRun<'b>;

    fn next(&mut self) -> Option<LayoutRun<'b>> {
        let buffer = self.buffer;
        let height = buffer.size().1;
        let scroll = buffer.scroll().vertical;
        while let Some(line) = buffer.lines.get(self.line_i) {
            let shape = line.shape_opt()?;
            let layout = line.layout_opt()?;
            while let Some(layout_line) = layout.get(self.layout_i) {
                self.layout_i += 1;
                let line_height = layout_line
                    .line_height_opt
                    .unwrap_or(buffer.metrics().line_height);
                let line_top = self.line_top - scroll;
                if height.is_some_and(|height| line_top >= height) {
                    return None;
                }
                self.line_top += line_height;
                if line_top + line_height <= 0.0 {
                    continue;
                }
                let glyph_height = layout_line.max_ascent + layout_line.max_descent;
                let centering = (line_height - glyph_height) / 2.0;
                return Some(LayoutRun {
                    line_i: self.line_i,
                    text: line.text(),
                    rtl: shape.rtl,
                    glyphs: &layout_line.glyphs,
                    line_y: line_top + centering + layout_line.max_ascent,
                    line_top,
                    line_height,
                    line_w: layout_line.w,
                });
            }
            self.line_i += 1;
            self.layout_i = 0;
        }
        None
    }
}

/// Viditelné řádky tabulek a kódu rozloží bez zalamování a řádky, které do bloku už nepatří,
/// zalomí znovu (ADR 0053). Volá se po každé úpravě sazby.
fn unwrap_blocks(
    buffer: &mut Buffer,
    fs: &mut FontSystem,
    styler: &Styler,
    wrap: bool,
    width: f32,
) {
    if !wrap || styler.is_empty() {
        return;
    }
    let mut rewrapped: HashSet<usize> = HashSet::new();
    for _ in 0..3 {
        let mut lines: Vec<(usize, bool)> = Vec::new();
        for run in buffer.layout_runs() {
            if lines.last().is_some_and(|(line, _)| *line == run.line_i) {
                continue;
            }
            lines.push((run.line_i, run.line_height < 2.0));
        }
        let mut changed = false;
        for (line, hidden) in lines {
            let Some(layout) = buffer.lines.get(line).and_then(|l| l.layout_opt()) else {
                continue;
            };
            let block = !hidden && styler.scroll_block(line).is_some();
            if block && layout.len() > 1 {
                super::syntax::unwrapped_layout(buffer, fs, line);
                changed = true;
            } else if !block
                && layout.iter().any(|row| row.w > width + 1.0)
                && rewrapped.insert(line)
            {
                buffer.lines[line].reset_layout();
                changed = true;
            }
        }
        if !changed {
            return;
        }
        buffer.shape_until_scroll(fs, false);
    }
}

fn metrics(size: f32) -> Metrics {
    Metrics::new(size, size * LINE_HEIGHT_FACTOR)
}

fn line(text: String, family: FamilySpec) -> BufferLine {
    BufferLine::new(
        text,
        LineEnding::None,
        AttrsList::new(&family.attrs()),
        Shaping::Advanced,
    )
}

/// Po mazání může `scroll.line` ukazovat za konec dokumentu.
/// Rezerva za koncem řádku při vodorovném posunu, aby byl vidět kurzor na konci.
const CURSOR_MARGIN: f32 = 16.0;

/// Kolik průchodů sazbou (`with_buffer`) přežije tvar slova v cache cosmic-text, když se
/// nepoužije. Jeden stisk klávesy jich udělá několik; slova psaného řádku se použijí při
/// každém, takže zůstanou (#272).
const SHAPE_CACHE_AGES: u64 = 32;

fn clamp_scroll_line(buffer: &mut Buffer) {
    let mut scroll = buffer.scroll();
    let last = buffer.lines.len().saturating_sub(1);
    if scroll.line > last {
        scroll.line = last;
        scroll.vertical = 0.0;
        buffer.set_scroll(scroll);
    }
}
