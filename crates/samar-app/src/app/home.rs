//! Plocha Domů (ADR 0058, issue #297): úvodní obrazovka z widgetů v mřížce o 12 sloupcích.
//! Model plochy a soubor ve vaultu jsou v `samar_core::dashboard`; tady je stav plochy
//! v aplikaci (režim úprav, tažení, data widgetů) a jeho aktualizace. Vykreslení je
//! v `home_view.rs`.
//!
//! Plocha je jádro (doplněk ADR 0009): nahrazuje domovský tab. Widgety modulů se řídí
//! `module_on`. Data widgetů se čtou z indexu (nedávné poznámky, úryvky, hledání), úkoly
//! z `Tasks::all`; těžší věci (graf, bloky) se počítají jen pro widgety na zobrazené ploše
//! a jen při otevření plochy nebo po změně indexu, nikdy v každém snímku.

use std::collections::HashMap;

use chrono::{Days, NaiveDate};
use iced::Point;
use iced::widget::text_editor;
use samar_core::Period;
use samar_core::dashboard::{self, Dashboard, FileState, Rect, WidgetKind};
use samar_core::settings::{Kind, Setting, Value, write_value};
use samar_index::{Answer, Excerpt, Lookup, RecentNote, SearchHit};
use samar_query::tasks::{Context, TaskQuery};

use super::graph::{GraphMessage, GraphState, Mode};
use super::links::Pending;
use super::{Message, Samar};
use crate::editor_view::{EditorState, ScriptResults, TaskRequest};
use crate::workspace::HOME;

/// Volba „Při spuštění otevřít“ (rozšiřuje `homepage`, ADR 0058).
pub(crate) const STARTUP_KEY: &str = "startup";
pub(crate) const STARTUP_CHOICES: &[(&str, &str)] = &[
    ("home", "Plocha Domů"),
    ("last", "Poslední poznámka"),
    ("daily", "Denní poznámka"),
    ("note", "Vybraná poznámka"),
];

/// Kolik nedávných poznámek se čte z indexu (widget i souhrn v hlavičce).
const RECENT_LIMIT: usize = 40;
/// Nejvíc výsledků uloženého dotazu ve widgetu Hledání.
const SEARCH_LIMIT: usize = 8;
/// Nejvíc kroků, než se rozložení grafu ve widgetu ustálí.
const GRAPH_STEPS: usize = 400;

pub(crate) fn startup_setting() -> Setting {
    Setting {
        key: STARTUP_KEY,
        section: "home",
        label: "Při spuštění otevřít",
        description: "Co se ukáže po otevření vaultu: plocha Domů, poslední poznámka (taby z minula), dnešní denní poznámka, nebo vybraná poznámka z volby níže. Bez nastavení platí vybraná poznámka, je-li vyplněná, jinak plocha Domů.",
        kind: Kind::Choice(STARTUP_CHOICES),
        default: Value::Text("home".to_owned()),
    }
}

/// Roh dlaždice, za který se mění velikost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Co se táhne: celá dlaždice (za hlavičku), nebo roh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grab {
    Move,
    Resize(Corner),
}

/// Zpráva plochy.
#[derive(Debug, Clone)]
pub(crate) enum HomeMessage {
    /// Zapnout (`true`, „Upravit plochu“) nebo vypnout („Hotovo“) režim úprav.
    Edit(bool),
    /// „Vrátit výchozí“: výchozí rozložení plochy.
    Reset,
    /// Přepnout na plochu (název souboru bez přípony).
    Board(String),
    /// Založit novou plochu a přepnout na ni.
    NewBoard,
    /// Stisk na hlavičce nebo rohu dlaždice.
    Grab(usize, Grab),
    /// Poloha ukazatele nad mřížkou a velikost buňky (šířka sloupce, výška řádku s mezerou).
    Pointer {
        at: Point,
        cell: (f32, f32),
    },
    Remove(usize),
    Add(WidgetKind),
    /// „Zapnout modul“ u widgetu vypnutého modulu.
    EnableModule(&'static str),
    /// Hledání v nabídce „Přidat widget“.
    Catalog(String),
    /// Ozubené kolo: otevřít nebo zavřít nastavení widgetu.
    Gear(usize),
    /// Akce editoru, který kreslí výsledek bloku (cesta, pořadí bloku): posun a velikost.
    BlockView(String, usize, crate::editor_view::Action),
    /// Změna volby widgetu (klíč, hodnota; prázdná hodnota volbu odebere).
    SetOption(usize, &'static str, String),
    /// Psaní do rychlého zápisu a jeho uložení.
    QuickEdit(usize, text_editor::Action),
    QuickSave(usize),
    /// Odškrtnutí úkolu ve widgetu.
    ToggleTask {
        path: String,
        line: usize,
        text: String,
    },
    /// Zpráva plátna grafu ve widgetu.
    Graph(GraphMessage),
    /// Volba „Při spuštění otevřít“ z nabídky „Přidat widget“.
    Startup(&'static str),
    /// Poznámka pro volbu „Vybranou…“ (`homepage`), psaná v nabídce „Přidat widget“.
    Homepage(String),
}

/// Rozpracované tažení dlaždice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Drag {
    pub index: usize,
    pub grab: Grab,
    /// Obdélník před tažením.
    pub origin: Rect,
    /// Kde ukazatel byl při stisku (první pohyb, když poloha ještě nebyla známá).
    anchor: Option<Point>,
}

/// Blok z poznámky pro widget Blok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlockSource {
    pub language: String,
    pub source: String,
}

/// Stav plochy v aplikaci.
#[derive(Debug)]
pub(crate) struct Home {
    /// Byla plocha vidět po minulé zprávě (data se načítají, když se ukáže)?
    pub shown: bool,
    /// Název souboru zobrazené plochy (bez přípony).
    pub board: String,
    pub dashboard: Dashboard,
    pub file: FileState,
    /// Plochy vaultu (soubor, název).
    pub boards: Vec<(String, String)>,
    pub editing: bool,
    /// Pravý panel schovaný na dobu úprav (místo pro nabídku „Přidat widget“).
    hid_panel: bool,
    pub drag: Option<Drag>,
    /// Plocha s taženým widgetem na místě ukazatele (náhled během tažení).
    pub preview: Option<Dashboard>,
    pointer: Option<Point>,
    /// Text hledání v nabídce „Přidat widget“.
    pub catalog: String,
    /// Widget s otevřeným nastavením (ozubené kolo).
    pub gear: Option<usize>,
    /// Rozepsaný rychlý zápis podle pořadí widgetu.
    pub quick: HashMap<usize, text_editor::Content>,
    pub recent: Vec<RecentNote>,
    recent_request: u64,
    /// Úryvky poznámek (cíl, nadpis) pro widgety Poznámka a Denní poznámka.
    pub excerpts: HashMap<(String, String), Option<Excerpt>>,
    excerpt_requests: HashMap<u64, (String, String)>,
    /// Bloky poznámek (cesta, pořadí bloku od 1); `None` = blok tam není.
    pub blocks: HashMap<(String, usize), Option<BlockSource>>,
    /// Výsledek bloku (`base`, `button`, `samar-js`…) vykreslený editorem v režimu čtení,
    /// stejně jako v poznámce; úkoly a mermaid kreslí widget sám.
    pub block_views: HashMap<(String, usize), EditorState>,
    /// Graf okolí poznámky pro widget Graf.
    pub graph: GraphState,
    graph_request: (u64, u64),
    /// Výsledky uložených dotazů widgetu Hledání.
    pub hits: HashMap<String, Vec<SearchHit>>,
    search_requests: HashMap<u64, String>,
    /// Pořadí posledního hledání plochy (čísla oddělená od hledání v paletě).
    search_seq: u64,
}

impl Default for Home {
    fn default() -> Self {
        Self {
            shown: false,
            board: dashboard::HOME.to_owned(),
            dashboard: dashboard::default_home(),
            file: FileState::Missing,
            boards: Vec::new(),
            editing: false,
            hid_panel: false,
            drag: None,
            preview: None,
            pointer: None,
            catalog: String::new(),
            gear: None,
            quick: HashMap::new(),
            recent: Vec::new(),
            recent_request: 0,
            excerpts: HashMap::new(),
            excerpt_requests: HashMap::new(),
            blocks: HashMap::new(),
            block_views: HashMap::new(),
            graph: GraphState::default(),
            graph_request: (0, 0),
            hits: HashMap::new(),
            search_requests: HashMap::new(),
            search_seq: 0,
        }
    }
}

impl Home {
    /// Plocha, jak se má ukázat: během tažení náhled, jinak uložená.
    pub fn shown(&self) -> &Dashboard {
        self.preview.as_ref().unwrap_or(&self.dashboard)
    }
}

/// Nový obdélník tažené dlaždice podle posunu ukazatele o `dx`, `dy` buněk.
fn dragged(origin: Rect, grab: Grab, dx: i32, dy: i32) -> Rect {
    let shift = |value: u16, delta: i32| -> u16 {
        u16::try_from((i32::from(value) + delta).max(0)).unwrap_or(0)
    };
    let grow = |value: u16, delta: i32| -> u16 {
        u16::try_from((i32::from(value) + delta).max(1)).unwrap_or(1)
    };
    let mut rect = origin;
    match grab {
        Grab::Move => {
            rect.x = shift(origin.x, dx);
            rect.y = shift(origin.y, dy);
        }
        Grab::Resize(corner) => {
            let (left, top) = match corner {
                Corner::TopLeft => (true, true),
                Corner::TopRight => (false, true),
                Corner::BottomLeft => (true, false),
                Corner::BottomRight => (false, false),
            };
            if left {
                // Levý okraj se hýbe, pravý zůstává: šířka nejvýš do sloupce 0.
                let dx = dx.max(-i32::from(origin.x)).min(i32::from(origin.w) - 1);
                rect.x = shift(origin.x, dx);
                rect.w = grow(origin.w, -dx);
            } else {
                rect.w = grow(origin.w, dx);
            }
            if top {
                let dy = dy.max(-i32::from(origin.y)).min(i32::from(origin.h) - 1);
                rect.y = shift(origin.y, dy);
                rect.h = grow(origin.h, -dy);
            } else {
                rect.h = grow(origin.h, dy);
            }
        }
    }
    rect
}

/// Kreslí blok jazyka `language` editor (výsledek jako v poznámce)? Úkoly a mermaid kreslí
/// widget sám.
pub(crate) fn drawn_by_editor(language: &str) -> bool {
    !matches!(language, "tasks" | "mermaid")
}

impl Samar {
    /// Editor v režimu čtení s jedním blokem `block` poznámky `path` a výsledky jeho skriptů
    /// (`samar-js`, `base`, `button`… spočítané nad poznámkou, odkud blok je).
    fn block_view(&self, path: &str, block: &BlockSource) -> EditorState {
        let mut state = self.fresh_editor();
        let fence = if block.source.contains("```") {
            "~~~~"
        } else {
            "```"
        };
        state.load_text(&format!(
            "{fence}{}\n{}\n{fence}\n",
            block.language,
            block.source.trim_end_matches('\n')
        ));
        // Widget nebere klávesnici a blok se v něm neupravuje.
        state.set_suspended(true);
        state.set_syntax(Some(self.syntax_colors()));
        state.set_mode(samar_core::EditorMode::Reading);
        state.set_wrap(true);
        let mut results = ScriptResults::new();
        for key in state.script_sources() {
            let view = self.script_output(path, &key);
            results.insert(key, view);
        }
        state.set_scripts(std::sync::Arc::new(results));
        state
    }

    /// Spočítá výsledky bloků na ploše znovu (přišly stránky nebo úkoly vaultu).
    pub(super) fn rerun_home_blocks(&mut self) {
        let updates: Vec<((String, usize), ScriptResults)> = self
            .home
            .block_views
            .iter()
            .map(|((path, number), view)| {
                let mut results = ScriptResults::new();
                for key in view.script_sources() {
                    let output = self.script_output(path, &key);
                    results.insert(key, output);
                }
                ((path.clone(), *number), results)
            })
            .collect();
        for (key, results) in updates {
            if let Some(view) = self.home.block_views.get_mut(&key) {
                view.set_scripts(std::sync::Arc::new(results));
            }
        }
    }
}

/// Dotaz na úkoly widgetu podle volby `filter` (dnes, týden, vlastní `query`).
pub(crate) fn task_filter(filter: &str, query: &str) -> String {
    match filter {
        "week" => "not done\nhappens before in 7 days".to_owned(),
        "custom" if !query.trim().is_empty() => query.replace(';', "\n"),
        _ => "not done\nhappens on or before today".to_owned(),
    }
}

/// Najde `number`. blok kódu (od 1) v textu poznámky.
pub(crate) fn find_block(text: &str, number: usize) -> Option<BlockSource> {
    let doc = samar_md::parse(text);
    let (language, range) = doc
        .blocks
        .iter()
        .filter_map(|block| match &block.kind {
            samar_md::BlockKind::CodeBlock { language } => {
                Some((language.clone().unwrap_or_default(), block.range.clone()))
            }
            _ => None,
        })
        .nth(number.checked_sub(1)?)?;
    let raw = text.get(range)?;
    // Bez řádků s plotem (```jazyk a ```); odsazený kód zůstane celý.
    let mut lines: Vec<&str> = raw.lines().collect();
    let fence = |line: &&str| {
        let line = line.trim_start();
        line.starts_with("```") || line.starts_with("~~~")
    };
    if lines.first().is_some_and(fence) {
        lines.remove(0);
        if lines.last().is_some_and(fence) {
            lines.pop();
        }
    }
    Some(BlockSource {
        language: language
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned(),
        source: lines.join("\n"),
    })
}

/// Připíše `addition` na konec textu poznámky na nový řádek.
pub(crate) fn appended(content: &str, addition: &str) -> String {
    let mut text = content.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(addition.trim_end());
    text.push('\n');
    text
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl Samar {
    /// Je plocha Domů vidět (v aktivní nebo druhé skupině editoru)?
    pub(super) fn home_visible(&self) -> bool {
        let Some(workspace) = &self.workspace else {
            return false;
        };
        let shows = |tabs: &crate::tabs::Tabs| tabs.is_empty() || tabs.active_path() == Some(HOME);
        (workspace.note().is_none() && shows(workspace.tabs()))
            || workspace
                .parked()
                .is_some_and(|group| !group.has_note() && shows(group.tabs()))
    }

    /// Načte plochu `board` ze souboru ve vaultu (bez souboru výchozí, poškozený soubor
    /// výchozí a hláška). Rozpracované úpravy se nepřepíšou.
    pub(super) fn load_home(&mut self, board: &str) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if self.home.drag.is_some() {
            return;
        }
        let vault = workspace.vault();
        let path = dashboard::path(vault, board);
        let (mut loaded, state) = dashboard::read(&path);
        if board != dashboard::HOME && state == FileState::Missing {
            loaded = Dashboard::empty(board);
        }
        if let FileState::Corrupt(error) = &state {
            self.notice = Some(format!(
                "Soubor plochy .samar/{}/{board}.toml je poškozený ({error}). Ukazuji výchozí plochu; soubor se nezmění, dokud plochu neupravíte (pak se odloží vedle).",
                dashboard::DIR
            ));
        }
        let changed = self.home.board != board || self.home.dashboard != loaded;
        self.home.boards = dashboard::list(vault);
        self.home.board = board.to_owned();
        self.home.dashboard = loaded;
        self.home.file = state;
        if changed {
            self.home.gear = None;
            self.home.quick.clear();
        }
        self.ensure_quick();
    }

    /// Každý widget Rychlý zápis má svůj rozepsaný text (vykreslení ho jen čte).
    fn ensure_quick(&mut self) {
        let indexes: Vec<usize> = self
            .home
            .dashboard
            .widgets
            .iter()
            .enumerate()
            .filter(|(_, w)| w.known() == Some(WidgetKind::QuickNote))
            .map(|(i, _)| i)
            .collect();
        self.home.quick.retain(|i, _| indexes.contains(i));
        for index in indexes {
            self.home.quick.entry(index).or_default();
        }
    }

    /// Uloží zobrazenou plochu do souboru ve vaultu.
    fn save_home(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let path = dashboard::path(workspace.vault(), &self.home.board);
        match dashboard::write(&path, &self.home.dashboard, &self.home.file) {
            Ok(backup) => {
                self.home.file = FileState::Loaded;
                if let Some(backup) = backup {
                    let name = backup
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.notice = Some(format!(
                        "Poškozený soubor plochy je odložený jako .samar/{}/{name}.",
                        dashboard::DIR
                    ));
                }
                self.home.boards = dashboard::list(workspace.vault());
            }
            Err(error) => {
                self.notice = Some(format!(
                    "Plochu nejde uložit: {}",
                    samar_core::io_message(&error)
                ))
            }
        }
    }

    /// Otevře plochu Domů (ikona Domů, příkaz); data widgetů načte [`Samar::sync_home`].
    pub(super) fn open_home(&mut self) {
        self.navigate(crate::workspace::Workspace::open_home);
    }

    /// Po každé zprávě: když se plocha právě ukázala (ikona Domů, přepnutí tabu, zavření
    /// posledního tabu), přečte soubor plochy znovu (ruční úpravy) a načte data widgetů.
    pub(super) fn sync_home(&mut self) {
        let visible = self.home_visible();
        if !visible && self.home.editing {
            // Odchod z plochy (otevřená poznámka) úpravy ukončí a vrátí pravý panel.
            let _ = self.home_message(HomeMessage::Edit(false));
        }
        if visible && !self.home.shown {
            let board = self.home.board.clone();
            self.load_home(&board);
            self.home.shown = true;
            self.refresh_home();
        }
        self.home.shown = visible;
    }

    pub(super) fn home_message(&mut self, message: HomeMessage) -> iced::Task<Message> {
        match message {
            HomeMessage::Edit(on) => {
                // Nabídka „Přidat widget“ zabere místo pravého panelu, ať mřížka zůstane
                // mřížkou; po úpravách se panel vrátí.
                let right = super::Area::RightPanel;
                if on && !self.home.editing && self.side_panel_shown(right) {
                    self.toggle_side_panel(right);
                    self.home.hid_panel = true;
                } else if !on && self.home.editing && self.home.hid_panel {
                    self.home.hid_panel = false;
                    if !self.side_panel_shown(right) {
                        self.toggle_side_panel(right);
                    }
                }
                self.home.editing = on;
                self.home.drag = None;
                self.home.preview = None;
                self.home.catalog.clear();
                if on {
                    return iced::widget::operation::focus(catalog_id());
                }
            }
            HomeMessage::Reset => {
                self.home.dashboard = if self.home.board == dashboard::HOME {
                    dashboard::default_home()
                } else {
                    Dashboard::empty(&self.home.dashboard.name)
                };
                self.home.gear = None;
                self.home.quick.clear();
                self.save_home();
                self.refresh_home();
            }
            HomeMessage::Board(board) => {
                self.load_home(&board);
                self.refresh_home();
            }
            HomeMessage::NewBoard => {
                let Some(workspace) = &self.workspace else {
                    return iced::Task::none();
                };
                let taken =
                    |n: usize| dashboard::path(workspace.vault(), &format!("plocha-{n}")).exists();
                let number = (2..).find(|n| !taken(*n)).unwrap_or(2);
                self.home.board = format!("plocha-{number}");
                self.home.dashboard = Dashboard::empty(&format!("Plocha {number}"));
                self.home.file = FileState::Missing;
                self.home.gear = None;
                self.home.quick.clear();
                self.save_home();
            }
            HomeMessage::Grab(index, grab) => {
                if !self.home.editing {
                    return iced::Task::none();
                }
                if let Some(widget) = self.home.dashboard.widgets.get(index) {
                    self.home.drag = Some(Drag {
                        index,
                        grab,
                        origin: widget.rect,
                        anchor: self.home.pointer,
                    });
                    self.home.preview = Some(self.home.dashboard.clone());
                }
            }
            HomeMessage::Pointer { at, cell } => {
                self.home.pointer = Some(at);
                self.drag_to(at, cell);
            }
            HomeMessage::Remove(index) => {
                self.home.dashboard.remove(index);
                self.home.gear = None;
                self.home.quick.clear();
                self.save_home();
            }
            HomeMessage::Add(kind) => {
                let available = kind
                    .info()
                    .module
                    .is_none_or(|module| self.module_on(module));
                if available {
                    let Some(index) = self.home.dashboard.add(kind) else {
                        self.notice = Some(format!(
                            "Plocha má nejvýš {} widgetů.",
                            dashboard::MAX_WIDGETS
                        ));
                        return iced::Task::none();
                    };
                    // Widget, který potřebuje vybrat poznámku, má rovnou otevřené nastavení.
                    if matches!(kind, WidgetKind::Note | WidgetKind::Block) {
                        self.home.gear = Some(index);
                    }
                    self.save_home();
                    self.refresh_home();
                    // Nový widget bývá pod spodním okrajem: plocha k němu odroluje.
                    if let Some(widget) = self.home.dashboard.widgets.get(index) {
                        return iced::widget::operation::scroll_to(
                            super::home_view::home_scroll_id(),
                            iced::widget::operation::AbsoluteOffset {
                                x: None,
                                y: Some(super::home_view::widget_scroll_top(widget.rect.y)),
                            },
                        );
                    }
                }
            }
            HomeMessage::EnableModule(id) => {
                return self.update(Message::ToggleModule(super::modules::ModuleToggle {
                    id,
                    enable: true,
                }));
            }
            HomeMessage::Catalog(query) => self.home.catalog = query,
            HomeMessage::BlockView(path, number, action) => {
                use crate::editor_view::Action;
                match action {
                    // Klik do výsledku (tlačítko, odkaz, pole) otevře poznámku s blokem, kde
                    // blok plně funguje.
                    Action::Script(_) | Action::FollowLink(_) | Action::QueryOpen { .. } => {
                        self.open_note(&path);
                    }
                    Action::Resize(_)
                    | Action::Scroll(_)
                    | Action::ScrollHorizontal(_)
                    | Action::ScrollBlock { .. }
                    | Action::ScrollTo(_) => {
                        if let Some(view) = self.home.block_views.get_mut(&(path, number)) {
                            view.apply(action);
                        }
                    }
                    _ => {}
                }
            }
            HomeMessage::Gear(index) => {
                self.home.gear = (self.home.gear != Some(index)).then_some(index);
            }
            HomeMessage::SetOption(index, key, value) => {
                if let Some(widget) = self.home.dashboard.widgets.get_mut(index) {
                    match value.trim().parse::<i64>() {
                        Ok(number) if matches!(key, "index" | "depth" | "count") => {
                            widget.set_int(key, number);
                        }
                        _ => widget.set_text(key, &value),
                    }
                    self.save_home();
                    self.refresh_home();
                }
            }
            HomeMessage::QuickEdit(index, action) => {
                self.home.quick.entry(index).or_default().perform(action);
            }
            HomeMessage::QuickSave(index) => self.quick_save(index),
            HomeMessage::ToggleTask { path, line, text } => {
                self.task_request(TaskRequest::Toggle { path, line, text });
            }
            HomeMessage::Graph(message) => {
                let end = matches!(message, GraphMessage::DragEnd);
                if let super::graph::GraphEffect::Open(path) = self.home.graph.update(message) {
                    self.open_note(&path);
                }
                if end {
                    self.home.graph.settle(GRAPH_STEPS);
                }
            }
            HomeMessage::Startup(value) => {
                self.set_startup(value);
            }
            HomeMessage::Homepage(note) => {
                let result = self.workspace.as_ref().map(|workspace| {
                    let value = note.trim();
                    write_value(
                        &workspace.vault().config_file(),
                        HOMEPAGE_KEY,
                        (!value.is_empty())
                            .then(|| Value::Text(value.to_owned()))
                            .as_ref(),
                    )
                });
                match result {
                    Some(Ok(())) => self.reload_config(),
                    Some(Err(error)) => self.notice = Some(error),
                    None => {}
                }
            }
        }
        self.ensure_quick();
        iced::Task::none()
    }

    /// Zapíše volbu „Při spuštění otevřít“ do `config.toml` vaultu.
    fn set_startup(&mut self, value: &str) {
        {
            let result = self.workspace.as_ref().map(|workspace| {
                write_value(
                    &workspace.vault().config_file(),
                    STARTUP_KEY,
                    Some(&Value::Text(value.to_owned())),
                )
            });
            match result {
                Some(Ok(())) => self.reload_config(),
                Some(Err(error)) => self.notice = Some(error),
                None => {}
            }
        }
    }

    /// Posun ukazatele během tažení: náhled plochy s dlaždicí na novém místě.
    fn drag_to(&mut self, at: Point, (cell_w, cell_h): (f32, f32)) {
        let Some(drag) = &mut self.home.drag else {
            return;
        };
        let anchor = *drag.anchor.get_or_insert(at);
        let cells = |delta: f32, cell: f32| (delta / cell.max(1.0)).round() as i32;
        let rect = dragged(
            drag.origin,
            drag.grab,
            cells(at.x - anchor.x, cell_w),
            cells(at.y - anchor.y, cell_h),
        );
        let index = drag.index;
        let mut preview = self.home.dashboard.clone();
        preview.place_pinned(index, rect);
        self.home.preview = Some(preview);
    }

    /// Uvolnění tlačítka: dokončí tažení dlaždice. `true`, když nějaké probíhalo.
    pub(super) fn home_pointer_released(&mut self) -> bool {
        let Some(drag) = self.home.drag.take() else {
            return false;
        };
        let preview = self.home.preview.take();
        let rect = preview
            .as_ref()
            .and_then(|board| board.widgets.get(drag.index))
            .map(|widget| widget.rect);
        if let Some(rect) = rect.filter(|rect| *rect != drag.origin) {
            self.home.dashboard.place(drag.index, rect);
            self.save_home();
        }
        true
    }

    /// Připíše rychlý zápis do cílové poznámky (dnešní denní, nebo zvolené).
    fn quick_save(&mut self, index: usize) {
        let text = self
            .home
            .quick
            .get(&index)
            .map(text_editor::Content::text)
            .unwrap_or_default();
        if text.trim().is_empty() {
            return;
        }
        let Some(target) = self.quick_target(index) else {
            self.notice = Some("Rychlý zápis nemá kam psát: zvolte poznámku v nastavení widgetu (ozubené kolo), nebo zapněte modul Denní poznámky.".to_owned());
            return;
        };
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if !workspace.note_exists(&target)
            && let Err(error) = workspace.create_note_at(&target)
        {
            self.notice = Some(error);
            return;
        }
        match workspace.edit_file(&target, &mut self.editor, |content| {
            Ok(Some(appended(content, &text)))
        }) {
            Ok(()) => {
                self.home.quick.insert(index, text_editor::Content::new());
                self.inform(format!("Zapsáno do {target}"));
                self.reload_embeds();
                self.refresh_home();
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// Kam píše rychlý zápis widgetu `index`.
    pub(crate) fn quick_target(&self, index: usize) -> Option<String> {
        let widget = self.home.dashboard.widgets.get(index)?;
        let note = widget.text("note").trim();
        if widget.text("target") == "note" && !note.is_empty() {
            return Some(note_path(note));
        }
        self.today_note_path()
    }

    /// Cesta dnešní denní poznámky (jen se zapnutým modulem Denní poznámky).
    pub(crate) fn today_note_path(&self) -> Option<String> {
        if !self.module_on(super::modules::DAILY_NOTES) {
            return None;
        }
        let workspace = self.workspace.as_ref()?;
        Some(super::daily::periodic_path(
            &workspace.periodic(Period::Day),
            Period::Day,
            today(),
        ))
    }

    /// Načte data widgetů zobrazené plochy: nedávné poznámky, úryvky, bloky, graf, hledání,
    /// kalendář. Volá se při otevření plochy a po změně indexu, jen když je plocha vidět.
    pub(super) fn refresh_home(&mut self) {
        if self.workspace.is_none() || !self.home_visible() {
            return;
        }
        if let Some(id) = self.ask_index(Lookup::Recent(RECENT_LIMIT), Pending::HomeRecent) {
            self.home.recent_request = id;
        }
        let widgets = self.home.dashboard.widgets.clone();
        self.home.excerpt_requests.clear();
        self.home.search_requests.clear();
        let mut graph_center = None;
        for widget in &widgets {
            match widget.known() {
                Some(WidgetKind::DailyNote) => {
                    if let Some(path) = self.today_note_path() {
                        self.ask_excerpt(path, String::new());
                    }
                }
                Some(WidgetKind::Note) => {
                    let note = widget.text("note").trim();
                    if !note.is_empty() {
                        self.ask_excerpt(note_path(note), widget.text("heading").to_owned());
                    }
                }
                Some(WidgetKind::Block) => {
                    let note = widget.text("note").trim();
                    if !note.is_empty() {
                        let path = note_path(note);
                        let number = usize::try_from(widget.int("index").unwrap_or(1)).unwrap_or(1);
                        let block = self
                            .workspace
                            .as_ref()
                            .and_then(|ws| ws.vault().resolve_note(&path).ok())
                            .and_then(|file| std::fs::read_to_string(file).ok())
                            .and_then(|text| find_block(&text, number));
                        match block.as_ref().filter(|b| drawn_by_editor(&b.language)) {
                            Some(block) => {
                                let view = self.block_view(&path, block);
                                self.home.block_views.insert((path.clone(), number), view);
                            }
                            None => {
                                self.home.block_views.remove(&(path.clone(), number));
                            }
                        }
                        self.home.blocks.insert((path, number), block);
                    }
                }
                Some(WidgetKind::Search) => {
                    let query = widget.text("query").trim().to_owned();
                    if !query.is_empty()
                        && let Some(indexer) = &self.indexer
                    {
                        self.home.search_seq += 1;
                        // Čísla hledání plochy jsou od čísel palety oddělená vysokým bitem.
                        let id = (1 << 62) | self.home.search_seq;
                        indexer.search(id, &query, SEARCH_LIMIT);
                        self.home.search_requests.insert(id, query);
                    }
                }
                Some(WidgetKind::Graph) if self.module_on(super::modules::GRAPH) => {
                    let note = widget.text("note").trim();
                    let center = if note.is_empty() {
                        self.workspace
                            .as_ref()
                            .and_then(|ws| ws.recent().first().cloned())
                    } else {
                        Some(note_path(note))
                    };
                    graph_center = Some((center, widget.int("depth").unwrap_or(1)));
                }
                _ => {}
            }
        }
        if let Some((center, depth)) = graph_center {
            let graph = &mut self.home.graph;
            graph.mode = Mode::Local;
            graph.center = center;
            graph.depth = usize::try_from(depth.clamp(1, 3)).unwrap_or(1);
            graph.mark_stale();
            let pages = self.ask_index(Lookup::Pages, Pending::HomeGraphPages);
            let links = self.ask_index(Lookup::LinkPairs, Pending::HomeGraphLinks);
            self.home.graph_request = (pages.unwrap_or(0), links.unwrap_or(0));
        }
        if self.home.dashboard.contains(WidgetKind::Calendar) {
            self.refresh_calendar();
        }
    }

    fn ask_excerpt(&mut self, target: String, heading: String) {
        let lookup = Lookup::Excerpt {
            from: String::new(),
            target: target.clone(),
            heading: (!heading.is_empty()).then(|| heading.clone()),
            block: None,
        };
        if let Some(id) = self.ask_index(lookup, Pending::HomeExcerpt) {
            self.home.excerpt_requests.insert(id, (target, heading));
        }
    }

    /// Odpověď indexu pro plochu.
    pub(super) fn home_answered(&mut self, id: u64, answer: Answer) {
        match answer {
            Answer::Recent(notes) if id == self.home.recent_request => self.home.recent = notes,
            Answer::Excerpt(excerpt) => {
                if let Some(key) = self.home.excerpt_requests.remove(&id) {
                    self.home.excerpts.insert(key, excerpt);
                }
            }
            Answer::Pages(pages) if id == self.home.graph_request.0 => {
                self.home.graph.set_pages(pages);
                self.home.graph.settle(GRAPH_STEPS);
            }
            Answer::LinkPairs(links) if id == self.home.graph_request.1 => {
                self.home.graph.set_links(links);
                self.home.graph.settle(GRAPH_STEPS);
            }
            _ => {}
        }
    }

    /// Výsledky hledání uloženého dotazu; `false`, když nepatří ploše.
    pub(super) fn home_search_found(
        &mut self,
        id: u64,
        hits: &Result<Vec<SearchHit>, String>,
    ) -> bool {
        let Some(query) = self.home.search_requests.remove(&id) else {
            return false;
        };
        if let Ok(hits) = hits {
            self.home.hits.insert(query, hits.clone());
        }
        true
    }

    /// Úkoly widgetu Úkoly (nebo bloku úkolů) podle dotazu: (úkol, hotový?).
    pub(crate) fn home_tasks(
        &self,
        source: &str,
    ) -> Result<Vec<&samar_index::IndexedTask>, String> {
        let settings = self.editor.tasks();
        let context = Context {
            today: today(),
            file: None,
            statuses: &settings.statuses,
        };
        let query = TaskQuery::parse(source, &context);
        if let Some(error) = query.errors.first() {
            return Err(error.clone());
        }
        let all = &self.tasks.all;
        Ok(query
            .run(all, &context)
            .groups
            .iter()
            .flat_map(|group| group.tasks.iter())
            .filter_map(|&i| all.get(i))
            .collect())
    }

    /// Souhrn pod datem: úkoly na dnešek a poznámky upravené včera.
    pub(crate) fn home_summary(&self) -> String {
        let mut parts = Vec::new();
        if self.module_on(super::modules::TASKS)
            && let Ok(tasks) = self.home_tasks(&task_filter("today", ""))
        {
            let n = tasks.len();
            let word = match n {
                1 => "úkol",
                2..=4 => "úkoly",
                _ => "úkolů",
            };
            parts.push(format!("{n} {word} na dnešek"));
        }
        let yesterday = today().checked_sub_days(Days::new(1));
        let edited = self
            .home
            .recent
            .iter()
            .filter(|note| Some(local_date(note.mtime_ns)) == yesterday)
            .count();
        let word = match edited {
            1 => "poznámka upravená",
            2..=4 => "poznámky upravené",
            _ => "poznámek upravených",
        };
        parts.push(format!("{edited} {word} včera"));
        parts.join(" · ")
    }

    /// Co otevřít po otevření vaultu podle „Při spuštění otevřít“ (po obnovení tabů).
    pub(super) fn apply_startup(&mut self) -> iced::Task<Message> {
        // Hlášky z otevírání vaultu (chybné zkratky, rozšíření) otevření startovní stránky
        // nesmaže.
        let earlier = self.notice.take();
        let task = self.open_startup();
        if self.notice.is_none() {
            self.notice = earlier;
        }
        task
    }

    fn open_startup(&mut self) -> iced::Task<Message> {
        let Some(workspace) = &self.workspace else {
            return iced::Task::none();
        };
        let setting = startup_setting();
        let (value, source) = workspace.layers().value(&setting);
        // Poznámky obnovené z minula: bez výslovné volby zůstanou, jak byly (jako dřív
        // u `homepage`); zvolená stránka se otevře nad nimi.
        let restored = workspace.tabs().paths().any(|path| path != HOME);
        if restored && source == samar_core::settings::Source::Default {
            return iced::Task::none();
        }
        let homepage = workspace.homepage_note();
        // Starší vault bez volby: vyplněná `homepage` znamená vybranou poznámku (zpětná
        // kompatibilita), jinak plocha Domů.
        let choice = match (source, homepage.is_some()) {
            (samar_core::settings::Source::Default, true) => "note".to_owned(),
            _ => value.as_text(),
        };
        match choice.as_str() {
            "last" => {
                if !restored {
                    match workspace.recent().first().cloned() {
                        Some(path) => self.open_note(&path),
                        None => self.open_home(),
                    }
                }
                iced::Task::none()
            }
            "daily" if self.module_on(super::modules::DAILY_NOTES) => {
                self.open_periodic(Period::Day, today())
            }
            "note" if homepage.is_some() => {
                if let Some(path) = homepage {
                    self.open_note(&path);
                }
                iced::Task::none()
            }
            _ => {
                self.open_home();
                iced::Task::none()
            }
        }
    }
}

/// Klíč poznámky pro volbu „Při spuštění otevřít: Vybranou…“.
pub(crate) const HOMEPAGE_KEY: &str = "homepage";

/// Cesta poznámky z volby widgetu: `.md` se smí vynechat.
pub(crate) fn note_path(note: &str) -> String {
    let note = note.trim().trim_start_matches('/');
    if note.to_lowercase().ends_with(".md") {
        note.to_owned()
    } else {
        format!("{note}.md")
    }
}

/// Místní datum z času v nanosekundách od epochy Unixu.
pub(crate) fn local_date(mtime_ns: i64) -> NaiveDate {
    use chrono::TimeZone;
    chrono::Local.timestamp_nanos(mtime_ns).date_naive()
}

/// Pole hledání v nabídce „Přidat widget“ (dostane fokus po zapnutí režimu úprav).
pub(crate) fn catalog_id() -> iced::widget::Id {
    iced::widget::Id::new("home-catalog")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_moves_or_resizes_from_the_grabbed_corner() {
        let origin = Rect::new(4, 2, 4, 3);
        assert_eq!(dragged(origin, Grab::Move, 2, -1), Rect::new(6, 1, 4, 3));
        assert_eq!(dragged(origin, Grab::Move, -9, -9), Rect::new(0, 0, 4, 3));
        assert_eq!(
            dragged(origin, Grab::Resize(Corner::BottomRight), 1, 2),
            Rect::new(4, 2, 5, 5)
        );
        assert_eq!(
            dragged(origin, Grab::Resize(Corner::TopLeft), -1, -1),
            Rect::new(3, 1, 5, 4)
        );
        // Levý horní roh nejde přetáhnout přes pravý dolní.
        assert_eq!(
            dragged(origin, Grab::Resize(Corner::TopLeft), 9, 9),
            Rect::new(7, 4, 1, 1)
        );
        assert_eq!(
            dragged(origin, Grab::Resize(Corner::BottomLeft), -9, -9),
            Rect::new(0, 2, 8, 1)
        );
    }

    #[test]
    fn blocks_are_found_by_their_order() {
        let text = "# A\n\n```mermaid\ngraph TD\nA-->B\n```\n\ntext\n\n```tasks\nnot done\n```\n";
        assert_eq!(
            find_block(text, 1),
            Some(BlockSource {
                language: "mermaid".into(),
                source: "graph TD\nA-->B".into()
            })
        );
        assert_eq!(
            find_block(text, 2).map(|b| b.language),
            Some("tasks".into())
        );
        assert_eq!(find_block(text, 3), None);
        assert_eq!(find_block(text, 0), None);
    }

    #[test]
    fn quick_notes_go_on_a_new_line() {
        assert_eq!(appended("", "ahoj"), "ahoj\n");
        assert_eq!(appended("a", "b\n\n"), "a\nb\n");
        assert_eq!(appended("a\n", "b"), "a\nb\n");
    }

    #[test]
    fn note_options_may_leave_out_the_extension() {
        assert_eq!(note_path("Projekty/Samar"), "Projekty/Samar.md");
        assert_eq!(note_path("/README.md"), "README.md");
    }
}
