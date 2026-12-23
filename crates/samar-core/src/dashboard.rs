//! Plocha (ADR 0058): úvodní obrazovka složená z widgetů v mřížce o 12 sloupcích.
//!
//! Plocha je soubor TOML ve vaultu (`.samar/dashboards/<název>.toml`), zdrojem pravdy je
//! soubor. Tento modul zná jen model (typ widgetu, poloha, velikost, nastavení), čtení a zápis
//! souboru a pravidla mřížky (srážky, setřesení nahoru, poskládání pod sebe). Vykreslení widgetů
//! je věc aplikace, která model používá na počítači i na Androidu.
//!
//! Neznámý typ widgetu (třeba z novější verze) se při čtení zachová i s nastavením a při
//! zápisu se vrátí beze změny; neznámé klíče souboru i widgetu také. Poškozený soubor se nikdy
//! tiše nepřepíše: aplikace ukáže výchozí plochu a před prvním zápisem soubor odloží vedle.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::module::ids;

/// Počet sloupců mřížky.
pub const COLUMNS: u16 = 12;
/// Nejvyšší výška widgetu v řádcích mřížky (ochrana před nesmyslem z ručně upraveného souboru).
pub const MAX_ROWS: u16 = 24;
/// Nejnižší řádek, kam může widget začínat (ochrana před nesmyslem v ručně upraveném souboru).
pub const MAX_Y: u16 = 1000;
/// Nejvyšší počet widgetů na jedné ploše. Soubor s víc widgety je poškozený (ADR 0058).
pub const MAX_WIDGETS: usize = 200;
/// Nejnižší řádek, kam smí widget při setřesení dojet: `MAX_Y` plus všechny widgety pod sebou
/// v nejvyšší výšce. Při dodržení `MAX_WIDGETS` se tam vejde vždy; víc znamená chybu.
pub const MAX_BOARD_ROWS: u32 = MAX_Y as u32 + MAX_WIDGETS as u32 * MAX_ROWS as u32;
/// Verze formátu souboru plochy.
pub const VERSION: i64 = 1;
/// Název souboru (bez přípony) plochy Domů.
pub const HOME: &str = "home";
/// Složka ploch ve `.samar/` vaultu.
pub const DIR: &str = "dashboards";

/// Druhy widgetů, které Samar zná. Neznámý druh zůstane jako text v [`Widget::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetKind {
    /// Náhled dnešní denní poznámky (modul Denní poznámky).
    DailyNote,
    /// Úkoly: dnes, tento týden, nebo vlastní filtr (modul Úkoly).
    Tasks,
    /// Měsíc s denními poznámkami (modul Kalendář).
    Calendar,
    /// Poznámky podle data poslední úpravy.
    Recent,
    /// Okolí vybrané poznámky v grafu odkazů (modul Graf).
    Graph,
    /// Poznámka nebo její oddíl v režimu čtení.
    Note,
    /// Jeden blok z poznámky (`base`, úkoly, `button`, mermaid, `samar-js`).
    Block,
    /// Pole hledání nebo uložený dotaz.
    Search,
    /// Rychlý zápis na konec denní nebo zvolené poznámky.
    QuickNote,
}

/// Údaje o druhu widgetu pro nabídku „Přidat widget“.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindInfo {
    pub kind: WidgetKind,
    /// Hodnota `kind` v souboru.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Modul, bez kterého widget nemá smysl (vypnutý modul widget nenabízí).
    pub module: Option<&'static str>,
    /// Výchozí šířka a výška v buňkách mřížky.
    pub size: (u16, u16),
    /// Nejmenší šířka a výška.
    pub min: (u16, u16),
}

/// Všechny známé druhy v pořadí nabídky: nejdřív widgety modulů, pak vlastní obsah.
pub const KINDS: [KindInfo; 9] = [
    KindInfo {
        kind: WidgetKind::DailyNote,
        id: "daily-note",
        name: "Denní poznámka",
        description: "Dnešní poznámka s možností psát",
        module: Some(ids::DAILY_NOTES),
        size: (8, 4),
        min: (3, 2),
    },
    KindInfo {
        kind: WidgetKind::Tasks,
        id: "tasks",
        name: "Úkoly",
        description: "Dnes, tento týden nebo vlastní filtr",
        module: Some(ids::TASKS),
        size: (4, 4),
        min: (3, 2),
    },
    KindInfo {
        kind: WidgetKind::Calendar,
        id: "calendar",
        name: "Kalendář",
        description: "Měsíc s denními poznámkami",
        module: Some(ids::CALENDAR),
        size: (4, 5),
        min: (3, 4),
    },
    KindInfo {
        kind: WidgetKind::Recent,
        id: "recent",
        name: "Nedávné poznámky",
        description: "Naposledy upravené",
        module: None,
        size: (5, 5),
        min: (3, 2),
    },
    KindInfo {
        kind: WidgetKind::Graph,
        id: "graph",
        name: "Graf",
        description: "Okolí vybrané poznámky",
        module: Some(ids::GRAPH),
        size: (4, 4),
        min: (3, 3),
    },
    KindInfo {
        kind: WidgetKind::Note,
        id: "note",
        name: "Poznámka",
        description: "Libovolná poznámka nebo její oddíl",
        module: None,
        size: (6, 3),
        min: (2, 2),
    },
    KindInfo {
        kind: WidgetKind::Block,
        id: "block",
        name: "Blok",
        description: "base, úkoly, button, mermaid nebo samar-js",
        module: None,
        size: (5, 3),
        min: (3, 2),
    },
    KindInfo {
        kind: WidgetKind::Search,
        id: "search",
        name: "Hledání",
        description: "Pole hledání nebo uložený dotaz",
        module: None,
        size: (4, 3),
        min: (3, 1),
    },
    KindInfo {
        kind: WidgetKind::QuickNote,
        id: "quick-note",
        name: "Rychlý zápis",
        description: "Připíše text do zvolené poznámky",
        module: None,
        size: (3, 5),
        min: (2, 2),
    },
];

impl WidgetKind {
    /// Druh podle hodnoty `kind` v souboru.
    pub fn from_id(id: &str) -> Option<Self> {
        KINDS
            .iter()
            .find(|info| info.id == id)
            .map(|info| info.kind)
    }

    pub fn info(self) -> &'static KindInfo {
        // Každý druh v `KINDS` je; pořadí výčtu odpovídá pořadí pole.
        &KINDS[self as usize]
    }

    pub fn id(self) -> &'static str {
        self.info().id
    }
}

/// Obdélník v mřížce: sloupec a řádek levého horního rohu (od 0), šířka a výška v buňkách.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Rect {
    pub fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }

    /// Překrývají se dva obdélníky?
    pub fn overlaps(&self, other: &Rect) -> bool {
        self.columns_overlap(other)
            && u32::from(self.y) < other.bottom()
            && u32::from(other.y) < self.bottom()
    }

    /// Řádek pod spodním okrajem (počítáno v `u32`, aby součet nepřetekl).
    pub fn bottom(&self) -> u32 {
        u32::from(self.y) + u32::from(self.h)
    }

    /// Sloupec za pravým okrajem (počítáno v `u32`, aby součet nepřetekl).
    pub fn right(&self) -> u32 {
        u32::from(self.x) + u32::from(self.w)
    }

    /// Mají obdélníky společný aspoň jeden sloupec?
    fn columns_overlap(&self, other: &Rect) -> bool {
        u32::from(self.x) < other.right() && u32::from(other.x) < self.right()
    }

    /// Obdélník posunutý a zmenšený tak, aby se vešel do mřížky a měl aspoň `min`.
    pub fn clamped(self, min: (u16, u16)) -> Self {
        let min_w = min.0.clamp(1, COLUMNS);
        let w = self.w.clamp(min_w, COLUMNS);
        let x = self.x.min(COLUMNS.saturating_sub(w));
        let h = self.h.clamp(min.1.clamp(1, MAX_ROWS), MAX_ROWS);
        Self {
            x,
            y: self.y.min(MAX_Y),
            w,
            h,
        }
    }
}

/// Jeden widget plochy.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    /// Hodnota `kind` ze souboru; neznámý druh zůstane, jak byl.
    pub kind: String,
    pub rect: Rect,
    /// Nastavení widgetu (`[widget.options]`), u neznámého druhu beze změny.
    pub options: Table,
    /// Klíče widgetu, kterým Samar nerozumí; při zápisu se vrátí.
    extra: Table,
}

impl Widget {
    /// Nový widget známého druhu ve výchozí velikosti na místě `x`, `y`.
    pub fn new(kind: WidgetKind, x: u16, y: u16) -> Self {
        let info = kind.info();
        Self {
            kind: info.id.to_owned(),
            rect: Rect::new(x, y, info.size.0, info.size.1).clamped(info.min),
            options: Table::new(),
            extra: Table::new(),
        }
    }

    /// Známý druh, nebo `None` u widgetu z jiné verze.
    pub fn known(&self) -> Option<WidgetKind> {
        WidgetKind::from_id(&self.kind)
    }

    /// Nejmenší velikost: u známého druhu podle něj, u neznámého 1 × 1.
    pub fn min_size(&self) -> (u16, u16) {
        self.known().map_or((1, 1), |kind| kind.info().min)
    }

    /// Textová volba (prázdný text, když chybí nebo není text).
    pub fn text(&self, key: &str) -> &str {
        self.options
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    /// Celočíselná volba.
    pub fn int(&self, key: &str) -> Option<i64> {
        self.options.get(key).and_then(Value::as_integer)
    }

    /// Nastaví textovou volbu; prázdný text ji odebere.
    pub fn set_text(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.options.remove(key);
        } else {
            self.options
                .insert(key.to_owned(), Value::String(value.to_owned()));
        }
    }

    pub fn set_int(&mut self, key: &str, value: i64) {
        self.options.insert(key.to_owned(), Value::Integer(value));
    }

    /// Nastaví volbu z textu, jak ji zadal uživatel: číselné volby (`index`, `depth`, `count`)
    /// jako číslo, ostatní jako text (prázdný text volbu odebere).
    pub fn set_option(&mut self, key: &str, value: &str) {
        match value.trim().parse::<i64>() {
            Ok(number) if NUMBER_OPTIONS.contains(&key) => self.set_int(key, number),
            _ => self.set_text(key, value),
        }
    }

    /// Cesta poznámky z volby `note` (`.md` se smí vynechat), `None`, když volba chybí.
    pub fn note_path(&self) -> Option<String> {
        let note = self.text("note").trim();
        (!note.is_empty()).then(|| note_path(note))
    }

    /// Dotaz `tasks` widgetu Úkoly podle voleb `filter` a `query`.
    pub fn task_query(&self) -> String {
        task_query(self.text("filter"), self.text("query"))
    }

    /// Titulek dlaždice podle druhu a voleb. Údaje, které závisí na obsahu (jazyk bloku,
    /// střed grafu), doplní aplikace.
    pub fn title(&self) -> String {
        let Some(kind) = self.known() else {
            return format!("Neznámý widget „{}“", self.kind);
        };
        let note = self.text("note").trim();
        match kind {
            WidgetKind::Tasks => match self.text("filter") {
                "week" => "Úkoly na týden".to_owned(),
                "custom" => "Úkoly".to_owned(),
                _ => "Úkoly dnes".to_owned(),
            },
            WidgetKind::Note if !note.is_empty() => {
                let heading = self.text("heading").trim();
                if heading.is_empty() {
                    format!("Poznámka · {}", note_name(note))
                } else {
                    format!("Poznámka · {} › {heading}", note_name(note))
                }
            }
            WidgetKind::Search if !self.text("query").trim().is_empty() => {
                format!("Hledání · {}", self.text("query").trim())
            }
            _ => kind.info().name.to_owned(),
        }
    }
}

/// Volby widgetů, které jsou číslo (pořadí bloku, hloubka grafu, počet poznámek).
pub const NUMBER_OPTIONS: [&str; 3] = ["index", "depth", "count"];

/// Dotaz na úkoly widgetu podle volby `filter` (dnes, týden, vlastní `query` s řádky
/// oddělenými středníkem).
pub fn task_query(filter: &str, query: &str) -> String {
    match filter {
        "week" => "not done\nhappens before in 7 days".to_owned(),
        "custom" if !query.trim().is_empty() => query.replace(';', "\n"),
        _ => "not done\nhappens on or before today".to_owned(),
    }
}

/// Cesta poznámky z volby widgetu: `.md` se smí vynechat, úvodní `/` se zahodí.
pub fn note_path(note: &str) -> String {
    let note = note.trim().trim_start_matches('/');
    if note.to_lowercase().ends_with(".md") {
        note.to_owned()
    } else {
        format!("{note}.md")
    }
}

/// Název poznámky z cesty (bez složky a `.md`).
pub fn note_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// Připíše `addition` (rychlý zápis) na konec textu poznámky na nový řádek.
pub fn appended(content: &str, addition: &str) -> String {
    let mut text = content.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(addition.trim_end());
    text.push('\n');
    text
}

/// Plocha: název a widgety.
#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    pub name: String,
    pub widgets: Vec<Widget>,
    /// Klíče souboru, kterým Samar nerozumí.
    extra: Table,
}

/// Výchozí plocha Domů podle návrhu: denní poznámka a úkoly nahoře, pod nimi nedávné
/// poznámky, kalendář a rychlý zápis.
pub fn default_home() -> Dashboard {
    let widget = |kind: WidgetKind, x, y, w, h| Widget {
        rect: Rect::new(x, y, w, h),
        ..Widget::new(kind, x, y)
    };
    let mut tasks = widget(WidgetKind::Tasks, 8, 0, 4, 4);
    tasks.set_text("filter", "today");
    Dashboard {
        name: "Domů".to_owned(),
        widgets: vec![
            widget(WidgetKind::DailyNote, 0, 0, 8, 4),
            tasks,
            widget(WidgetKind::Recent, 0, 4, 5, 5),
            widget(WidgetKind::Calendar, 5, 4, 4, 5),
            widget(WidgetKind::QuickNote, 9, 4, 3, 5),
        ],
        extra: Table::new(),
    }
}

/// Stav souboru plochy po čtení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileState {
    /// Soubor není: platí výchozí plocha, soubor vznikne až při první úpravě.
    Missing,
    /// Soubor se přečetl.
    Loaded,
    /// Soubor nejde přečíst nebo rozebrat (důvod); platí výchozí plocha, soubor se nepřepíše
    /// bez odložení.
    Corrupt(String),
}

/// Cesta souboru plochy `name` ve vaultu.
pub fn path(vault: &crate::Vault, name: &str) -> PathBuf {
    vault.samar_dir().join(DIR).join(format!("{name}.toml"))
}

/// Plochy vaultu: názvy souborů bez přípony a názvy ploch. Domů je vždy první (i bez souboru).
pub fn list(vault: &crate::Vault) -> Vec<(String, String)> {
    let mut boards: Vec<(String, String)> = fs::read_dir(vault.samar_dir().join(DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                return None;
            }
            let stem = path.file_stem()?.to_str()?.to_owned();
            if stem.starts_with('.') || stem == HOME {
                return None;
            }
            let name = fs::read_to_string(&path)
                .ok()
                .and_then(|text| parse(&text).ok())
                .map_or_else(|| stem.clone(), |board| board.name);
            Some((stem, name))
        })
        .collect();
    boards.sort_by(|a, b| crate::compare_names(&a.1, &b.1));
    let home = read(&path(vault, HOME)).0.name;
    boards.insert(0, (HOME.to_owned(), home));
    boards
}

/// Přečte soubor plochy. Bez souboru nebo s poškozeným vrátí výchozí plochu Domů a stav.
pub fn read(path: &Path) -> (Dashboard, FileState) {
    match fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(board) => (board, FileState::Loaded),
            Err(error) => (default_home(), FileState::Corrupt(error)),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            (default_home(), FileState::Missing)
        }
        Err(error) => (
            default_home(),
            FileState::Corrupt(crate::io_message(&error)),
        ),
    }
}

/// Zapíše plochu atomicky (složku založí). Je-li `state` poškozený soubor, nejdřív ho odloží
/// vedle s příponou `.poskozeny` (s pořadím, kdyby už byl) a vrátí cestu odložené kopie.
pub fn write(path: &Path, board: &Dashboard, state: &FileState) -> io::Result<Option<PathBuf>> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut backup = None;
    if matches!(state, FileState::Corrupt(_)) && path.exists() {
        let mut target = path.with_extension("toml.poskozeny");
        let mut n = 2;
        while target.exists() {
            target = path.with_extension(format!("toml.poskozeny-{n}"));
            n += 1;
        }
        fs::rename(path, &target)?;
        backup = Some(target);
    }
    crate::write_atomic(path, board.to_toml().as_bytes())?;
    Ok(backup)
}

/// Rozebere text souboru plochy. Chyba je česky a říká, kde je problém.
pub fn parse(text: &str) -> Result<Dashboard, String> {
    let mut table: Table = text
        .parse()
        .map_err(|error: toml::de::Error| format!("chyba TOML: {}", error.message()))?;
    let version = match table.remove("version") {
        None => VERSION,
        Some(Value::Integer(n)) => n,
        Some(_) => return Err("„version“ musí být číslo".to_owned()),
    };
    if version > VERSION {
        return Err(format!(
            "soubor má verzi {version}, tato verze Samaru zná nejvýš {VERSION}"
        ));
    }
    let name = match table.remove("name") {
        None => "Plocha".to_owned(),
        Some(Value::String(name)) => name,
        Some(_) => return Err("„name“ musí být text".to_owned()),
    };
    let widgets = match table.remove("widget") {
        None => Vec::new(),
        Some(Value::Array(items)) if items.len() > MAX_WIDGETS => {
            return Err(format!(
                "plocha má {} widgetů, nejvýš jde {MAX_WIDGETS}",
                items.len()
            ));
        }
        Some(Value::Array(items)) => items
            .into_iter()
            .enumerate()
            .map(|(i, item)| parse_widget(item).map_err(|e| format!("widget č. {}: {e}", i + 1)))
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("„widget“ musí být seznam [[widget]]".to_owned()),
    };
    let mut board = Dashboard {
        name,
        widgets,
        extra: table,
    };
    board.settle(None)?;
    Ok(board)
}

fn parse_widget(item: Value) -> Result<Widget, String> {
    let Value::Table(mut table) = item else {
        return Err("není tabulka".to_owned());
    };
    let kind = match table.remove("kind") {
        Some(Value::String(kind)) if !kind.trim().is_empty() => kind,
        _ => return Err("chybí „kind“ (druh widgetu)".to_owned()),
    };
    // Čísla mimo mřížku (záporná, obří) se bezpečně oříznou do mezí, viz `Rect::clamped`.
    let mut number = |key: &str, default: u16| -> Result<u16, String> {
        match table.remove(key) {
            None => Ok(default),
            Some(Value::Integer(n)) => {
                Ok(u16::try_from(n.clamp(0, i64::from(MAX_Y))).unwrap_or(MAX_Y))
            }
            Some(_) => Err(format!("„{key}“ musí být celé číslo")),
        }
    };
    let (default_w, default_h) = WidgetKind::from_id(&kind).map_or((4, 3), |k| k.info().size);
    let rect = Rect::new(
        number("x", 0)?,
        number("y", 0)?,
        number("w", default_w)?,
        number("h", default_h)?,
    );
    let options = match table.remove("options") {
        None => Table::new(),
        Some(Value::Table(options)) => options,
        Some(_) => return Err("„options“ musí být tabulka".to_owned()),
    };
    let mut widget = Widget {
        kind,
        rect,
        options,
        extra: table,
    };
    widget.rect = widget.rect.clamped(widget.min_size());
    Ok(widget)
}

impl Dashboard {
    /// Prázdná plocha s názvem.
    pub fn empty(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            widgets: Vec::new(),
            extra: Table::new(),
        }
    }

    /// Text souboru: hlavička s popisem formátu, pak widgety v pořadí čtení.
    pub fn to_toml(&self) -> String {
        let mut table = self.extra.clone();
        table.insert("version".to_owned(), Value::Integer(VERSION));
        table.insert("name".to_owned(), Value::String(self.name.clone()));
        let widgets = self
            .order()
            .into_iter()
            .filter_map(|i| self.widgets.get(i))
            .map(|widget| {
                let mut item = Table::new();
                item.insert("kind".to_owned(), Value::String(widget.kind.clone()));
                for (key, value) in [
                    ("x", widget.rect.x),
                    ("y", widget.rect.y),
                    ("w", widget.rect.w),
                    ("h", widget.rect.h),
                ] {
                    item.insert(key.to_owned(), Value::Integer(i64::from(value)));
                }
                for (key, value) in &widget.extra {
                    item.insert(key.clone(), value.clone());
                }
                if !widget.options.is_empty() {
                    item.insert("options".to_owned(), Value::Table(widget.options.clone()));
                }
                Value::Table(item)
            })
            .collect();
        table.insert("widget".to_owned(), Value::Array(widgets));
        let body = toml::to_string(&table).unwrap_or_default();
        format!(
            "# Plocha Samaru (ADR 0058). Mřížka má {COLUMNS} sloupců: x a y jsou sloupec a řádek\n\
             # levého horního rohu (od 0), w a h šířka a výška v buňkách. Komentáře Samar při\n\
             # uložení z aplikace nezachová.\n\n{body}"
        )
    }

    /// Pořadí widgetů po řádcích a sloupcích (pořadí čtení, poskládání pod sebe na telefonu).
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.widgets.len()).collect();
        order.sort_by_key(|&i| {
            let rect = self.widgets[i].rect;
            (rect.y, rect.x)
        });
        order
    }

    /// Počet řádků, které plocha zabírá.
    pub fn rows(&self) -> u16 {
        let rows = self
            .widgets
            .iter()
            .map(|w| w.rect.bottom())
            .max()
            .unwrap_or(0);
        u16::try_from(rows).unwrap_or(u16::MAX)
    }

    /// Lze přidat další widget (strop `MAX_WIDGETS`)?
    pub fn is_full(&self) -> bool {
        self.widgets.len() >= MAX_WIDGETS
    }

    /// Je na ploše widget daného druhu?
    pub fn contains(&self, kind: WidgetKind) -> bool {
        self.widgets.iter().any(|w| w.known() == Some(kind))
    }

    /// Přesune nebo změní velikost widgetu `index`: obdélník se zarovná do mřížky, widgety,
    /// do kterých narazí, se odsunou dolů a celá plocha se setřese nahoru.
    pub fn place(&mut self, index: usize, rect: Rect) {
        let before = self.widgets.clone();
        let Some(widget) = self.widgets.get_mut(index) else {
            return;
        };
        widget.rect = rect.clamped(widget.min_size());
        if self
            .settle(Some(index))
            .and_then(|()| self.settle(None))
            .is_err()
        {
            self.widgets = before;
        }
    }

    /// Jako [`Dashboard::place`], ale bez závěrečného setřesení: náhled během tažení, kdy
    /// tažený widget zůstává tam, kde je ukazatel.
    pub fn place_pinned(&mut self, index: usize, rect: Rect) {
        let before = self.widgets.clone();
        let Some(widget) = self.widgets.get_mut(index) else {
            return;
        };
        widget.rect = rect.clamped(widget.min_size());
        if self.settle(Some(index)).is_err() {
            self.widgets = before;
        }
    }

    /// Přidá widget do prvního volného místa (od shora, zleva) a vrátí jeho pořadí. Plná plocha
    /// (`MAX_WIDGETS`) nebo místo pod `MAX_BOARD_ROWS` vrátí `None` a plochu nezmění.
    pub fn add(&mut self, kind: WidgetKind) -> Option<usize> {
        if self.is_full() {
            return None;
        }
        let mut widget = Widget::new(kind, 0, 0);
        if kind == WidgetKind::Tasks {
            widget.set_text("filter", "today");
        }
        widget.rect = self.free_spot(widget.rect.w, widget.rect.h)?;
        let before = self.widgets.clone();
        self.widgets.push(widget);
        let index = self.widgets.len() - 1;
        if self.settle(None).is_err() {
            self.widgets = before;
            return None;
        }
        Some(index)
    }

    /// Přesune widget `index` v pořadí čtení (poskládání pod sebe, tlačítka nahoru a dolů) na
    /// pozici `position` (od 0, větší = poslední). Krok o jedno místo = widget se položí na
    /// místo souseda v mřížce a ten se mu odsune (pravidla [`Dashboard::place`]). Vrátí `true`,
    /// když se pořadí změnilo.
    pub fn reorder(&mut self, index: usize, position: usize) -> bool {
        if index >= self.widgets.len() {
            return false;
        }
        let target = position.min(self.widgets.len() - 1);
        let start = self.order().iter().position(|&i| i == index);
        // Každý krok posune widget aspoň o jedno místo; strop chrání před zacyklením.
        for _ in 0..2 * MAX_WIDGETS {
            let order = self.order();
            let Some(at) = order.iter().position(|&i| i == index) else {
                return false;
            };
            if at == target {
                break;
            }
            let (moving, onto) = if at > target {
                (index, order[at - 1])
            } else {
                (order[at + 1], index)
            };
            let spot = self.widgets[onto].rect;
            let rect = self.widgets[moving].rect;
            let before = self.order();
            self.place(moving, Rect::new(spot.x, spot.y, rect.w, rect.h));
            if self.order() == before {
                break;
            }
        }
        self.order().iter().position(|&i| i == index) != start
    }

    /// Odebere widget.
    pub fn remove(&mut self, index: usize) {
        if index < self.widgets.len() {
            self.widgets.remove(index);
            // Odebrání plochu jen zmenší; setřesení nahoru proto selhat nemůže.
            let _ = self.settle(None);
        }
    }

    /// První místo, kam se vejde obdélník `w` × `h` bez překrytí.
    fn free_spot(&self, w: u16, h: u16) -> Option<Rect> {
        let w = w.clamp(1, COLUMNS);
        // Kandidáti na řádek: začátek plochy a spodní okraje widgetů (jinde se volné místo
        // poprvé neobjeví), takže hledání nezávisí na výšce plochy.
        let mut rows: Vec<u32> = std::iter::once(0)
            .chain(self.widgets.iter().map(|other| other.rect.bottom()))
            .filter(|&y| y <= MAX_BOARD_ROWS)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        for y in rows {
            let y = u16::try_from(y).ok()?;
            for x in 0..=COLUMNS.saturating_sub(w) {
                let rect = Rect::new(x, y, w, h);
                if !self.widgets.iter().any(|other| other.rect.overlaps(&rect)) {
                    return Some(rect);
                }
            }
        }
        None
    }

    /// Odstraní překryvy a setřese widgety nahoru. `pinned` zůstane, kde je, ostatní se mu
    /// vyhnou; bez něj se setřesou všechny. Widgety se zpracují v pořadí čtení: každý se nejdřív
    /// odsune dolů, dokud se s něčím překrývá, a pak vyjede nahoru, kam až může.
    fn settle(&mut self, pinned: Option<usize>) -> Result<(), String> {
        let mut placed: Vec<Rect> = Vec::new();
        if let Some(rect) = pinned.and_then(|i| self.widgets.get(i)).map(|w| w.rect) {
            placed.push(rect);
        }
        for index in self.order() {
            if Some(index) == pinned {
                continue;
            }
            let mut rect = self.widgets[index].rect;
            // Dolů: skok pod spodní okraj překážky. Každý skok y zvětší aspoň na spodek jednoho
            // z umístěných, takže skoků je nejvýš tolik, kolik je umístěných widgetů.
            while let Some(bottom) = placed
                .iter()
                .filter(|other| other.overlaps(&rect))
                .map(Rect::bottom)
                .max()
            {
                rect.y = u16::try_from(bottom)
                    .ok()
                    .filter(|&y| u32::from(y) <= MAX_BOARD_ROWS)
                    .ok_or_else(|| {
                        format!(
                            "widget „{}“ se nevejde nad řádek {MAX_BOARD_ROWS}",
                            self.widgets[index].kind
                        )
                    })?;
            }
            // Nahoru: těsně pod nejnižší widget nad ním ve stejných sloupcích, jinak na řádek 0.
            let top = placed
                .iter()
                .filter(|other| other.columns_overlap(&rect) && other.bottom() <= u32::from(rect.y))
                .map(Rect::bottom)
                .max()
                .unwrap_or(0);
            rect.y = u16::try_from(top).unwrap_or(rect.y);
            self.widgets[index].rect = rect;
            placed.push(rect);
        }
        Ok(())
    }
}

/// „4 sloupce × 3 řádky“ pro popisek při změně velikosti.
pub fn size_label(w: u16, h: u16) -> String {
    let plural = |n: u16, one: &str, few: &str, many: &str| -> String {
        let word = match n {
            1 => one,
            2..=4 => few,
            _ => many,
        };
        format!("{n} {word}")
    };
    format!(
        "{} × {}",
        plural(w, "sloupec", "sloupce", "sloupců"),
        plural(h, "řádek", "řádky", "řádků")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects(board: &Dashboard) -> Vec<(u16, u16, u16, u16)> {
        board
            .widgets
            .iter()
            .map(|w| (w.rect.x, w.rect.y, w.rect.w, w.rect.h))
            .collect()
    }

    fn no_overlaps(board: &Dashboard) -> bool {
        board.widgets.iter().enumerate().all(|(i, a)| {
            board
                .widgets
                .iter()
                .skip(i + 1)
                .all(|b| !a.rect.overlaps(&b.rect))
        })
    }

    #[test]
    fn kinds_match_their_table() {
        for (i, info) in KINDS.iter().enumerate() {
            assert_eq!(info.kind as usize, i);
            assert_eq!(WidgetKind::from_id(info.id), Some(info.kind));
            assert!(info.size.0 >= info.min.0 && info.size.1 >= info.min.1);
        }
        assert_eq!(WidgetKind::from_id("pocasi"), None);
    }

    #[test]
    fn the_default_home_fits_the_grid_and_round_trips() {
        let board = default_home();
        assert!(no_overlaps(&board));
        assert!(board.widgets.iter().all(|w| w.rect.x + w.rect.w <= COLUMNS));
        let kinds: Vec<_> = board.widgets.iter().filter_map(Widget::known).collect();
        assert_eq!(
            kinds,
            [
                WidgetKind::DailyNote,
                WidgetKind::Tasks,
                WidgetKind::Recent,
                WidgetKind::Calendar,
                WidgetKind::QuickNote
            ]
        );
        let text = board.to_toml();
        assert!(text.starts_with("# Plocha Samaru"));
        assert_eq!(parse(&text), Ok(board));
    }

    #[test]
    fn unknown_widgets_and_keys_survive_reading_and_writing() {
        let text = "version = 1\nname = \"Moje\"\nbarva = \"modrá\"\n\n\
                    [[widget]]\nkind = \"pocasi\"\nx = 2\ny = 0\nw = 3\nh = 2\nnovinka = true\n\
                    [widget.options]\nmesto = \"Brno\"\n\n\
                    [[widget]]\nkind = \"recent\"\nx = 0\ny = 2\nw = 4\nh = 3\n";
        let board = parse(text).unwrap();
        assert_eq!(board.name, "Moje");
        assert_eq!(board.widgets[0].kind, "pocasi");
        assert_eq!(board.widgets[0].known(), None);
        assert_eq!(board.widgets[0].text("mesto"), "Brno");
        let again = parse(&board.to_toml()).unwrap();
        assert_eq!(again, board);
        let written = board.to_toml();
        assert!(written.contains("barva = \"modrá\""), "{written}");
        assert!(written.contains("novinka = true"), "{written}");
        assert!(written.contains("mesto = \"Brno\""), "{written}");
    }

    #[test]
    fn broken_files_report_where_the_problem_is() {
        assert!(parse("name = ").unwrap_err().starts_with("chyba TOML"));
        assert_eq!(
            parse("[[widget]]\nx = 1\n").unwrap_err(),
            "widget č. 1: chybí „kind“ (druh widgetu)"
        );
        assert_eq!(
            parse("[[widget]]\nkind = \"recent\"\nx = \"vlevo\"\n").unwrap_err(),
            "widget č. 1: „x“ musí být celé číslo"
        );
        assert!(parse("version = 9\n").unwrap_err().contains("verzi 9"));
        assert!(parse("widget = 3\n").is_err());
        // Prázdný soubor je prázdná plocha, ne chyba.
        assert_eq!(parse("").unwrap().widgets.len(), 0);
    }

    #[test]
    fn hand_edited_positions_are_clamped_and_overlaps_resolved() {
        let text = "[[widget]]\nkind = \"recent\"\nx = 10\ny = 0\nw = 5\nh = 3\n\
                    [[widget]]\nkind = \"note\"\nx = 7\ny = 0\nw = 40\nh = 0\n\
                    [[widget]]\nkind = \"search\"\nx = 0\ny = 50\nw = 4\nh = 2\n";
        let board = parse(text).unwrap();
        assert!(no_overlaps(&board));
        // Šířka nejvýš celá mřížka (a sloupec se posune na začátek), výška aspoň minimum druhu.
        assert_eq!(board.widgets[1].rect, Rect::new(0, 0, 12, 2));
        // Šířka 5 od sloupce 10 by přetekla: widget se posune doleva a srážka ho odsune dolů.
        assert_eq!(board.widgets[0].rect, Rect::new(7, 2, 5, 3));
        // Díra nad widgetem se setřese.
        assert_eq!(board.widgets[2].rect, Rect::new(0, 2, 4, 2));
    }

    #[test]
    fn moving_a_widget_pushes_the_ones_it_hits_down() {
        let mut board = default_home();
        // Úkoly (8, 0) doleva na místo denní poznámky.
        board.place(1, Rect::new(0, 0, 4, 4));
        assert!(no_overlaps(&board));
        assert_eq!(board.widgets[1].rect, Rect::new(0, 0, 4, 4));
        assert_eq!(board.widgets[0].rect.y, 4, "{:?}", rects(&board));
        // Náhled během tažení nechá tažený widget i pod volným místem.
        let mut preview = default_home();
        preview.place_pinned(4, Rect::new(9, 12, 3, 5));
        assert_eq!(preview.widgets[4].rect, Rect::new(9, 12, 3, 5));
        preview.place(4, Rect::new(9, 12, 3, 5));
        assert_eq!(preview.widgets[4].rect.y, 4);
    }

    #[test]
    fn resizing_respects_the_grid_and_the_minimum() {
        let mut board = default_home();
        board.place(0, Rect::new(0, 0, 30, 1));
        assert_eq!(board.widgets[0].rect, Rect::new(0, 0, 12, 2));
        assert!(no_overlaps(&board));
        // Úkoly už se vedle nevejdou, jsou pod ní.
        assert_eq!(board.widgets[1].rect.y, 2);
    }

    #[test]
    fn adding_finds_the_first_free_spot_and_removing_closes_the_gap() {
        let mut board = Dashboard::empty("Test");
        let a = board.add(WidgetKind::Search).unwrap();
        let b = board.add(WidgetKind::Search).unwrap();
        let c = board.add(WidgetKind::Search).unwrap();
        let d = board.add(WidgetKind::Search).unwrap();
        assert_eq!(board.widgets[a].rect, Rect::new(0, 0, 4, 3));
        assert_eq!(board.widgets[b].rect, Rect::new(4, 0, 4, 3));
        assert_eq!(board.widgets[c].rect, Rect::new(8, 0, 4, 3));
        assert_eq!(board.widgets[d].rect, Rect::new(0, 3, 4, 3));
        board.remove(a);
        // Widget pod odebraným vyjede nahoru.
        assert_eq!(board.widgets[2].rect, Rect::new(0, 0, 4, 3));
        assert_eq!(board.add(WidgetKind::Tasks), Some(3));
        assert_eq!(board.widgets[3].text("filter"), "today");
    }

    #[test]
    fn the_stacked_order_follows_rows_then_columns() {
        let board = default_home();
        assert_eq!(board.order(), [0, 1, 2, 3, 4]);
        assert_eq!(board.rows(), 9);
    }

    #[test]
    fn files_are_read_written_and_a_broken_file_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(DIR).join("home.toml");
        let (board, state) = read(&file);
        assert_eq!(state, FileState::Missing);
        assert_eq!(board, default_home());
        assert!(!file.exists(), "bez úpravy se soubor nezakládá");

        assert_eq!(write(&file, &board, &state).unwrap(), None);
        let (again, state) = read(&file);
        assert_eq!((again, state), (board.clone(), FileState::Loaded));

        fs::write(&file, "[[widget]\nnesmysl").unwrap();
        let (shown, state) = read(&file);
        assert_eq!(shown, default_home());
        assert!(matches!(state, FileState::Corrupt(_)));
        let backup = write(&file, &shown, &state).unwrap().unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "[[widget]\nnesmysl");
        assert_eq!(read(&file).1, FileState::Loaded);
        // Druhá odložená kopie nepřepíše první.
        fs::write(&file, "x = ").unwrap();
        let second = write(&file, &shown, &read(&file).1).unwrap().unwrap();
        assert_ne!(second, backup);
        assert!(backup.exists() && second.exists());
    }

    #[test]
    fn boards_are_listed_with_home_first() {
        let dir = tempfile::tempdir().unwrap();
        let vault = crate::Vault::open(dir.path()).unwrap();
        assert_eq!(list(&vault), [(HOME.to_owned(), "Domů".to_owned())]);
        let board = Dashboard::empty("Práce");
        write(&path(&vault, "prace"), &board, &FileState::Missing).unwrap();
        fs::write(path(&vault, "rozbita"), "x = ").unwrap();
        assert_eq!(
            list(&vault),
            [
                (HOME.to_owned(), "Domů".to_owned()),
                ("prace".to_owned(), "Práce".to_owned()),
                ("rozbita".to_owned(), "rozbita".to_owned()),
            ]
        );
    }

    #[test]
    fn size_labels_use_czech_plurals() {
        assert_eq!(size_label(4, 3), "4 sloupce × 3 řádky");
        assert_eq!(size_label(1, 1), "1 sloupec × 1 řádek");
        assert_eq!(size_label(12, 5), "12 sloupců × 5 řádků");
    }

    #[test]
    fn the_sample_board_in_fixtures_has_every_kind_and_keeps_the_unknown_one() {
        let text = include_str!("../../../fixtures/vault/.samar/dashboards/ukazka.toml");
        let board = parse(text).unwrap();
        assert_eq!(board.name, "Ukázka");
        for info in &KINDS {
            assert!(board.contains(info.kind), "{}", info.id);
        }
        let unknown: Vec<&Widget> = board
            .widgets
            .iter()
            .filter(|w| w.known().is_none())
            .collect();
        assert_eq!(unknown.len(), 1);
        // Nic se nepřekrývá a po zápisu a čtení je plocha stejná.
        for (i, a) in board.widgets.iter().enumerate() {
            for b in &board.widgets[i + 1..] {
                assert!(!a.rect.overlaps(&b.rect), "{:?} × {:?}", a.rect, b.rect);
            }
        }
        assert_eq!(parse(&board.to_toml()).unwrap(), board);
    }

    fn widget_toml(x: &str, y: &str, w: &str, h: &str) -> String {
        format!("[[widget]]\nkind = \"search\"\nx = {x}\ny = {y}\nw = {w}\nh = {h}\n")
    }

    #[test]
    fn huge_and_zero_sizes_are_clipped_into_the_grid() {
        let max = u32::MAX.to_string();
        let huge = i64::MAX.to_string();
        let text = [
            widget_toml(&max, &max, &max, &max),
            widget_toml(&huge, &huge, &huge, &huge),
            widget_toml("-5", "-5", "0", "0"),
            widget_toml("65535", "65535", "65535", "65535"),
            widget_toml("11", "999", "12", "24"),
        ]
        .concat();
        let board = parse(&text).unwrap();
        assert_eq!(board.widgets.len(), 5);
        for widget in &board.widgets {
            let rect = widget.rect;
            assert!(rect.w >= 1 && rect.h >= 1, "{rect:?}");
            assert!(rect.right() <= u32::from(COLUMNS), "{rect:?}");
            assert!(rect.h <= MAX_ROWS, "{rect:?}");
            assert!(rect.bottom() <= MAX_BOARD_ROWS, "{rect:?}");
        }
        assert!(no_overlaps(&board));
        // Geometrie nepřeteče ani u obdélníku na samém kraji `u16`.
        let edge = Rect::new(u16::MAX, u16::MAX, u16::MAX, u16::MAX);
        assert!(edge.overlaps(&edge));
        assert_eq!(edge.bottom(), 2 * u32::from(u16::MAX));
        assert_eq!(edge.clamped((0, 0)).right(), u32::from(COLUMNS));
    }

    #[test]
    fn too_many_widgets_make_the_file_corrupt() {
        let text = widget_toml("0", "0", "12", "24").repeat(MAX_WIDGETS + 1);
        let error = parse(&text).unwrap_err();
        assert!(error.contains("nejvýš"), "{error}");
        // Strop sám o sobě projde: plné widgety pod sebou se vejdou nad `MAX_BOARD_ROWS`.
        let text = widget_toml("0", &MAX_Y.to_string(), "12", "24").repeat(MAX_WIDGETS);
        let board = parse(&text).unwrap();
        assert_eq!(board.widgets.len(), MAX_WIDGETS);
        assert!(
            board
                .widgets
                .iter()
                .all(|w| w.rect.bottom() <= MAX_BOARD_ROWS)
        );
        assert!(no_overlaps(&board));
    }

    #[test]
    fn thousands_of_widgets_are_rejected_quickly() {
        let text = widget_toml("0", "0", "1", "1").repeat(5000);
        let started = std::time::Instant::now();
        assert!(parse(&text).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_full_board_refuses_more_widgets_and_stays_fast() {
        let mut board = Dashboard::empty("Test");
        let started = std::time::Instant::now();
        for _ in 0..MAX_WIDGETS {
            assert!(board.add(WidgetKind::Calendar).is_some());
        }
        assert!(board.is_full());
        assert_eq!(board.add(WidgetKind::Search), None);
        assert_eq!(board.widgets.len(), MAX_WIDGETS);
        assert!(no_overlaps(&board));
        // Přesun přes celou plochu proběhne bez přetečení a v rozumném čase.
        board.place(0, Rect::new(0, u16::MAX, 12, u16::MAX));
        board.place(MAX_WIDGETS - 1, Rect::new(0, 0, 12, 24));
        assert!(no_overlaps(&board));
        assert!(
            board
                .widgets
                .iter()
                .all(|w| w.rect.bottom() <= MAX_BOARD_ROWS)
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn reordering_moves_a_widget_through_the_reading_order() {
        let mut board = default_home();
        // Rychlý zápis (poslední) na začátek.
        assert!(board.reorder(4, 0));
        assert_eq!(board.order()[0], 4);
        assert!(no_overlaps(&board));
        // A zpět na konec. Mřížka je dvourozměrná: ostatní widgety se mohou přeskládat, ale
        // žádný se neztratí ani nepřekryje.
        assert!(board.reorder(4, usize::MAX));
        assert_eq!(*board.order().last().unwrap(), 4);
        let mut rest: Vec<usize> = board.order().into_iter().filter(|&i| i != 4).collect();
        rest.sort_unstable();
        assert_eq!(rest, [0, 1, 2, 3]);
        assert!(no_overlaps(&board));
        // Krok dolů o jedno místo.
        let mut board = default_home();
        assert!(board.reorder(0, 1));
        assert_eq!(board.order()[..2], [1, 0]);
        assert!(no_overlaps(&board));
        // Na stejné místo nebo mimo plochu se nic nezmění.
        assert!(!board.reorder(1, 0));
        assert!(!board.reorder(99, 0));
        assert!(!Dashboard::empty("x").reorder(0, 0));
    }

    #[test]
    fn reordering_works_on_a_full_board_and_stays_fast() {
        let mut board = Dashboard::empty("Test");
        for i in 0..MAX_WIDGETS {
            let kind = KINDS[i % KINDS.len()].kind;
            assert!(board.add(kind).is_some());
        }
        let started = std::time::Instant::now();
        let last = *board.order().last().unwrap();
        assert!(board.reorder(last, 0));
        assert_eq!(board.order()[0], last);
        assert!(no_overlaps(&board));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn options_titles_and_paths_follow_the_widget() {
        let mut widget = Widget::new(WidgetKind::Block, 0, 0);
        widget.set_option("index", " 3 ");
        assert_eq!(widget.int("index"), Some(3));
        widget.set_option("note", "Projekty/Samar");
        assert_eq!(widget.note_path().as_deref(), Some("Projekty/Samar.md"));
        widget.set_option("note", "");
        assert_eq!(widget.note_path(), None);
        // Číslo u textové volby zůstane textem.
        widget.set_option("heading", "12");
        assert_eq!(widget.text("heading"), "12");

        let mut tasks = Widget::new(WidgetKind::Tasks, 0, 0);
        assert_eq!(tasks.title(), "Úkoly dnes");
        assert_eq!(tasks.task_query(), "not done\nhappens on or before today");
        tasks.set_option("filter", "custom");
        tasks.set_option("query", "not done; due before tomorrow");
        assert_eq!(tasks.task_query(), "not done\n due before tomorrow");
        let mut note = Widget::new(WidgetKind::Note, 0, 0);
        assert_eq!(note.title(), "Poznámka");
        note.set_option("note", "Složka/Plán.md");
        note.set_option("heading", "Cíl");
        assert_eq!(note.title(), "Poznámka · Plán › Cíl");
        let unknown = parse("[[widget]]\nkind = \"pocasi\"\n").unwrap();
        assert_eq!(unknown.widgets[0].title(), "Neznámý widget „pocasi“");
    }

    #[test]
    fn quick_notes_go_on_a_new_line_and_paths_get_the_extension() {
        assert_eq!(appended("", "ahoj"), "ahoj\n");
        assert_eq!(appended("a", "b\n\n"), "a\nb\n");
        assert_eq!(appended("a\n", "b"), "a\nb\n");
        assert_eq!(note_path("Projekty/Samar"), "Projekty/Samar.md");
        assert_eq!(note_path("/README.md"), "README.md");
        assert_eq!(note_name("a/b/Plán.md"), "Plán");
    }
}
