//! Rozvržení stromu bloků do stránek: mezery, odsazení, dělení na stránky a struktura dokumentu.

use std::collections::HashMap;

use parley::Alignment;

use super::Rgb;
use super::text::{
    CODE_LEADING, Item, LEADING, Line, Look, Role, TASK_SIDE, Text, Typesetter, code_lines,
    task_box,
};
use super::tree::{self, BASE, Block, Inline, Math, Note, Shift, Style};
use crate::export::ExportError;

/// A4 v bodech.
pub(super) const PAGE_WIDTH: f32 = 595.276;
pub(super) const PAGE_HEIGHT: f32 = 841.89;
const MARGIN_X: f32 = 62.362;
const MARGIN_Y: f32 = 68.031;
pub(super) const TEXT_WIDTH: f32 = PAGE_WIDTH - 2.0 * MARGIN_X;
/// Největší výška obrázku: nechá místo na účaří a okraje citace nebo buňky, ve které stojí.
pub(super) const TEXT_HEIGHT: f32 = PAGE_HEIGHT - 2.0 * MARGIN_Y - 2.0 * BASE;
/// Volné místo řádku nad velkými písmeny a pod účařím. Okraje se měří od písmen, proto se o něj
/// zmenšují.
pub(super) const SLACK: f32 = 3.6;
const TOP: f32 = MARGIN_Y - SLACK;
const BOTTOM: f32 = PAGE_HEIGHT - MARGIN_Y + SLACK;
/// Účaří čísla stránky.
const NUMBER_Y: f32 = 800.0;
/// Pojistka proti vstupu, který by zaplnil paměť.
const MAX_PAGES: usize = 5_000;
/// Nejvíc kusů textu v jednom odstavci; `parley` má strop 65 535 stylů a za ním panikaří.
const MAX_INLINES: usize = 10_000;
/// Nejužší sloupec, který se ještě odsadí; hlubší vnoření už zůstane bez odsazení.
const MIN_WIDTH: f32 = 120.0;

/// Mezera mezi odstavci v násobcích velikosti písma.
const PARAGRAPH_GAP: f32 = 0.45;
/// Mezera kolem bloků s podkladem nebo rámečkem.
const BOX_GAP: f32 = 9.5;
/// Písmo poznámek pod čarou.
const FOOTNOTE_SIZE: f32 = 9.35;

const LINE_COLOR: Rgb = [160, 160, 160];
const QUOTE_BAR: Rgb = [170, 170, 170];
const CALLOUT_FILL: Rgb = [247, 247, 247];
const CODE_BLOCK_FILL: Rgb = [245, 245, 245];

/// Umístěný prvek a uzel struktury, do kterého patří; `None` = ozdoba, kterou čtečka přeskočí.
#[derive(Debug)]
pub(super) struct Placed {
    pub(super) item: Item,
    pub(super) node: Option<usize>,
}

/// Uzel struktury dokumentu (značky PDF).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Kind {
    Paragraph,
    /// Úroveň a text nadpisu.
    Heading(u8, String),
    Quote,
    /// Číslovaný?
    List(bool),
    ListItem,
    Label,
    ListBody,
    Code,
    Table,
    Row,
    HeadCell,
    Cell,
    Link,
    Figure(String),
    Formula(String),
    Note,
}

#[derive(Debug)]
pub(super) struct Node {
    pub(super) kind: Kind,
    pub(super) parent: Option<usize>,
}

/// Místo nadpisu pro osnovu.
#[derive(Debug)]
pub(super) struct Anchor {
    pub(super) level: u8,
    pub(super) text: String,
    pub(super) page: usize,
    pub(super) y: f32,
}

#[derive(Debug, Default)]
pub(super) struct Pages {
    pub(super) pages: Vec<Vec<Placed>>,
    pub(super) headings: Vec<Anchor>,
    pub(super) nodes: Vec<Node>,
}

/// Rozvrhne poznámku do stránek.
pub(super) fn lay_out(note: &Note) -> Result<Pages, ExportError> {
    let mut flow = Flow::new(note);
    let area = Area {
        x: MARGIN_X,
        width: TEXT_WIDTH,
        size: BASE,
        level: 0,
        tight: false,
        node: None,
    };
    flow.blocks(&note.blocks, area);
    flow.footnotes(area);
    if flow.full {
        return Err(ExportError(format!(
            "poznámka má víc než {MAX_PAGES} stránek"
        )));
    }
    flow.number_pages();
    Ok(flow.out)
}

/// Kam se bloky sázejí.
#[derive(Debug, Clone, Copy)]
pub(super) struct Area {
    pub(super) x: f32,
    pub(super) width: f32,
    /// Velikost písma.
    pub(super) size: f32,
    /// Kolik seznamů s odrážkami je kolem (podle toho se střídají odrážky).
    level: usize,
    /// Uvnitř těsné položky seznamu nemá vnořený seznam mezeru.
    tight: bool,
    /// Uzel struktury, do kterého bloky patří.
    pub(super) node: Option<usize>,
}

impl Area {
    fn inset(self, left: f32, right: f32) -> Self {
        if self.width - left - right < MIN_WIDTH {
            return self;
        }
        Self {
            x: self.x + left,
            width: self.width - left - right,
            ..self
        }
    }
}

/// Co stojí na okraji mezery mezi bloky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Text,
    Heading,
    /// Podklad, rámeček nebo čára, které na rozdíl od řádku nemají vlastní volné místo.
    Framed,
}

/// Otevřený blok s podkladem nebo proužkem, který se nakreslí, až se ví, kde končí.
struct Frame {
    page: usize,
    /// Kolik prvků měla stránka při otevření; podklad patří pod ty další.
    index: usize,
    y: f32,
    /// Kde začíná pokračování na další stránce.
    top: f32,
    /// Vnitřní okraj nahoře a dole.
    pad: f32,
}

/// Odrážka nebo číslo položky, které čeká na účaří jejího prvního řádku.
struct Marker {
    items: Vec<Item>,
    node: Option<usize>,
}

pub(super) struct Flow<'a> {
    pub(super) note: &'a Note,
    pub(super) type_: Typesetter,
    out: Pages,
    pub(super) y: f32,
    /// Horní a dolní mez obsahu; vnitřní okraje otevřených bloků ji zmenšují.
    top: f32,
    pub(super) bottom: f32,
    /// Mezera pod posledním blokem; `None` na začátku stránky nebo bloku, kde se mezera nedělá.
    gap: Option<(f32, Edge)>,
    /// Je na stránce už nějaký obsah? Prázdná stránka se nepřeskakuje.
    pub(super) placed: bool,
    markers: Vec<Marker>,
    link_nodes: HashMap<(usize, usize), usize>,
    full: bool,
}

impl<'a> Flow<'a> {
    fn new(note: &'a Note) -> Self {
        Self {
            note,
            type_: Typesetter::new(),
            out: Pages {
                pages: vec![Vec::new()],
                ..Pages::default()
            },
            y: TOP,
            top: TOP,
            bottom: BOTTOM,
            gap: None,
            placed: false,
            markers: Vec::new(),
            link_nodes: HashMap::new(),
            full: false,
        }
    }

    pub(super) fn node(&mut self, kind: Kind, parent: Option<usize>) -> usize {
        self.out.nodes.push(Node { kind, parent });
        self.out.nodes.len() - 1
    }

    pub(super) fn new_page(&mut self) {
        if self.out.pages.len() >= MAX_PAGES {
            self.full = true;
        } else {
            self.out.pages.push(Vec::new());
        }
        self.y = self.top;
        self.gap = None;
        self.placed = false;
    }

    /// Výška obsahu prázdné stránky.
    pub(super) fn capacity(&self) -> f32 {
        self.bottom - self.top
    }

    /// Mezera před blokem: větší z mezery pod předchozím a nad tímto blokem. Text k nadpisu nad
    /// sebou patří, tam platí jen menší mezera nadpisu.
    fn space(&mut self, above: f32, edge: Edge) {
        let Some((below, last)) = self.gap.take() else {
            return;
        };
        self.y += match (last, edge) {
            (Edge::Heading, Edge::Text) => below,
            (Edge::Heading, Edge::Framed) => below + SLACK / 2.0,
            (Edge::Framed, Edge::Framed) => below.max(above) + SLACK,
            _ => below.max(above),
        };
    }

    /// Přejde na další stránku, když se `height` do zbytku nevejde (a na prázdnou by se vešla).
    pub(super) fn ensure(&mut self, height: f32) {
        if self.placed && self.y + height > self.bottom + 0.01 && height <= self.capacity() {
            self.new_page();
        }
    }

    pub(super) fn place(&mut self, item: Item, node: Option<usize>) {
        if let Some(page) = self.out.pages.last_mut() {
            page.push(Placed { item, node });
        }
    }

    /// Umístí řádek levým horním rohem na `x`, `y`; `node` je uzel odstavce.
    pub(super) fn place_line(&mut self, line: Line, x: f32, y: f32, node: Option<usize>) {
        self.release_markers(y + line.baseline);
        for (mut item, role) in line.items {
            item.shift(x, y);
            let node = node.and_then(|node| self.role_node(role, node));
            self.place(item, node);
        }
    }

    fn role_node(&mut self, role: Role, parent: usize) -> Option<usize> {
        Some(match role {
            Role::Text => parent,
            Role::Decoration => return None,
            Role::Link(link) => self.link_node(link, parent),
            Role::Formula(latex) => self.node(Kind::Formula(latex), Some(parent)),
            Role::Image(picture, link) => {
                let parent = link.map_or(parent, |link| self.link_node(link, parent));
                let alt = self.note.pictures.get(picture).map(|p| p.alt.clone());
                self.node(Kind::Figure(alt.unwrap_or_default()), Some(parent))
            }
        })
    }

    /// Uzel odkazu; odkaz zalomený na víc řádků má jeden společný.
    fn link_node(&mut self, link: usize, parent: usize) -> usize {
        if let Some(known) = self.link_nodes.get(&(link, parent)) {
            return *known;
        }
        let node = self.node(Kind::Link, Some(parent));
        self.link_nodes.insert((link, parent), node);
        node
    }

    /// Nakreslí čekající odrážky a čísla na účaří `y`.
    fn release_markers(&mut self, y: f32) {
        for marker in std::mem::take(&mut self.markers) {
            for mut item in marker.items {
                item.shift(0.0, y);
                self.place(item, marker.node);
            }
        }
    }

    /// Umístí řádky odstavce pod sebe a rozdělí je mezi stránky.
    fn lines(&mut self, text: &Text, x: f32, node: Option<usize>) {
        let count = text.len();
        let mut next = 0;
        while next < count && !self.full {
            let mut height = 0.0;
            let mut fit = 0;
            while next + fit < count {
                height += text.line_height(next + fit);
                if self.y + height > self.bottom + 0.01 {
                    break;
                }
                fit += 1;
            }
            let rest = count - next - fit;
            // Na další stránku nepřejde jediný řádek a na konci stránky jediný nezůstane.
            if rest == 1 && fit > 0 {
                fit -= 1;
            }
            if rest > 0 && fit == 1 && next == 0 {
                fit = 0;
            }
            if fit == 0 {
                if self.placed {
                    self.new_page();
                    continue;
                }
                fit = (count - next).min(if rest == 0 { 1 } else { 2 });
            }
            for index in next..next + fit {
                if let Some(line) = text.line(index) {
                    let height = line.height;
                    self.place_line(line, x, self.y, node);
                    self.y += height;
                    self.placed = true;
                }
            }
            next += fit;
            if next < count {
                self.new_page();
            }
        }
    }

    pub(super) fn typeset(&mut self, content: &[Inline], look: Look, width: f32) -> Text {
        self.type_
            .text(content, &self.note.pictures, look, Some(width), width)
    }

    fn blocks(&mut self, blocks: &[Block], area: Area) {
        for (index, block) in blocks.iter().enumerate() {
            if self.full {
                return;
            }
            self.block(block, &blocks[index + 1..], area);
        }
    }

    /// `rest` jsou bloky za tímto; nadpis podle nich pozná, jestli by na stránce nezůstal sám.
    fn block(&mut self, block: &Block, rest: &[Block], area: Area) {
        let paragraph_gap = PARAGRAPH_GAP * area.size;
        match block {
            Block::Paragraph(content) => {
                self.space(paragraph_gap, Edge::Text);
                let node = self.node(Kind::Paragraph, area.node);
                for part in content.chunks(MAX_INLINES) {
                    let text = self.typeset(part, Look::plain(area.size), area.width);
                    self.lines(&text, area.x, Some(node));
                }
                self.gap = Some((paragraph_gap, Edge::Text));
            }
            Block::Heading { level, content } => self.heading(*level, content, rest, area),
            Block::Quote(blocks) => {
                self.space(BOX_GAP, Edge::Framed);
                let node = self.node(Kind::Quote, area.node);
                let frame = self.open(0.0, self.start_height(blocks, area));
                let inner = Area {
                    node: Some(node),
                    ..area.inset(10.0, 0.0)
                };
                self.blocks(blocks, inner);
                self.close(&frame, |y, height| {
                    vec![rect(area.x - 1.0, y, 2.0, height, QUOTE_BAR)]
                });
                self.gap = Some((BOX_GAP, Edge::Framed));
            }
            Block::Callout { color, title, body } => {
                self.space(BOX_GAP, Edge::Framed);
                let node = self.node(Kind::Quote, area.node);
                let first = if body.is_empty() {
                    0.0
                } else {
                    paragraph_gap + self.start_height(body, area)
                };
                let frame = self.open(8.0 - SLACK, area.size * LEADING + first);
                let inner = Area {
                    node: Some(node),
                    ..area.inset(10.0, 10.0)
                };
                let look = Look {
                    bold: true,
                    ..Look::plain(area.size)
                };
                let text = self.typeset(title, look, inner.width);
                let title_node = self.node(Kind::Paragraph, Some(node));
                self.lines(&text, inner.x, Some(title_node));
                self.gap = Some((paragraph_gap, Edge::Text));
                self.blocks(body, inner);
                self.close(&frame, |y, height| {
                    vec![
                        rect(area.x, y, area.width, height, CALLOUT_FILL),
                        rect(area.x - 1.5, y, 3.0, height, *color),
                    ]
                });
                self.gap = Some((BOX_GAP, Edge::Framed));
            }
            Block::List { start, items } => {
                if !area.tight {
                    self.space(paragraph_gap, Edge::Text);
                }
                self.gap = None;
                self.list(*start, items, area);
                let gap = if area.tight { 0.0 } else { paragraph_gap };
                self.gap = Some((gap, Edge::Text));
            }
            Block::Code { language, source } => self.code(language, source, area),
            Block::Table(table) => {
                self.space(BOX_GAP, Edge::Framed);
                self.table(table, area);
                self.gap = Some((BOX_GAP, Edge::Framed));
            }
            Block::Formula(math) => self.formula(math, area),
            Block::Diagram(picture) => self.diagram(*picture, area),
            Block::Rule => {
                self.space(BOX_GAP, Edge::Framed);
                self.ensure(1.0);
                self.release_markers(self.y + area.size);
                self.place(rect(area.x, self.y, area.width, 0.5, LINE_COLOR), None);
                self.y += 0.5;
                self.placed = true;
                self.gap = Some((BOX_GAP, Edge::Framed));
            }
        }
    }

    /// Odhad výšky začátku bloků, který má zůstat pohromadě s tím, co je před ním.
    fn start_height(&self, blocks: &[Block], area: Area) -> f32 {
        let line = area.size * LEADING;
        let picture = |index: usize| {
            self.note.pictures.get(index).map_or(0.0, |picture| {
                picture.height * (area.width / picture.width).min(1.0) + 2.0 * BOX_GAP
            })
        };
        let mut height = 0.0;
        for block in blocks {
            height += match block {
                // Nadpis drží s dalším blokem, počítá se tedy i ten.
                Block::Heading { level, .. } => {
                    height += 2.0 * heading_scale(*level) * line;
                    continue;
                }
                Block::Formula(math) => math.formula.ascent + math.formula.descent + 2.0 * BOX_GAP,
                Block::Table(_) => 2.0 * (line + BOX_GAP) + BOX_GAP,
                Block::Code { .. } | Block::Quote(_) | Block::Callout { .. } => {
                    2.0 * (line + BOX_GAP)
                }
                Block::Diagram(index) => picture(*index),
                Block::Paragraph(content) => match content.as_slice() {
                    [Inline::Image { picture: index, .. }] => picture(*index),
                    _ => 2.0 * line,
                },
                Block::List { .. } => 2.0 * line,
                Block::Rule => BOX_GAP,
            };
            break;
        }
        height
    }

    fn heading(&mut self, level: u8, content: &[Inline], rest: &[Block], area: Area) {
        let size = area.size * heading_scale(level);
        let look = Look {
            bold: true,
            ..Look::plain(size)
        };
        let text = self.typeset(content, look, area.width);
        let below = (0.374 * size - 0.33 * area.size).max(0.0);
        self.space(0.971 * size - 0.33 * area.size, Edge::Heading);
        let next = if rest.is_empty() {
            0.0
        } else {
            below + self.start_height(rest, area)
        };
        self.ensure(text.height_from(0) + next);
        // Kdyby se s dalším blokem nevešel ani na prázdnou stránku, zůstane aspoň celý.
        self.ensure(text.height_from(0));
        let title = tree::plain(content);
        self.out.headings.push(Anchor {
            level,
            text: title.clone(),
            page: self.out.pages.len() - 1,
            y: self.y,
        });
        let node = self.node(Kind::Heading(level, title), area.node);
        self.lines(&text, area.x, Some(node));
        self.gap = Some((below, Edge::Heading));
    }

    /// Otevře blok s vnitřním okrajem `pad`; `first` je výška, která nesmí zůstat oddělená.
    fn open(&mut self, pad: f32, first: f32) -> Frame {
        self.ensure(first + 2.0 * pad);
        let frame = Frame {
            page: self.out.pages.len() - 1,
            index: self.out.pages.last().map_or(0, Vec::len),
            y: self.y,
            top: self.top,
            pad,
        };
        self.y += pad;
        self.top += pad;
        self.bottom -= pad;
        self.gap = None;
        frame
    }

    /// Zavře blok a na každé jeho stránce nakreslí pod obsah prvky z `draw(y, výška)`.
    fn close(&mut self, frame: &Frame, draw: impl Fn(f32, f32) -> Vec<Item>) {
        self.top -= frame.pad;
        self.bottom += frame.pad;
        self.y += frame.pad;
        self.gap = None;
        let last = self.out.pages.len() - 1;
        for number in frame.page..=last {
            let first = number == frame.page;
            let index = if first { frame.index } else { 0 };
            let top = if first { frame.y } else { frame.top };
            let bottom = if number == last { self.y } else { self.bottom };
            let page = &mut self.out.pages[number];
            // Obsah celý přešel na další stránku, prázdný podklad tu nemá zůstat.
            if first && last > number && page.len() == index {
                continue;
            }
            let items = draw(top, bottom - top);
            page.splice(
                index..index,
                items.into_iter().map(|item| Placed { item, node: None }),
            );
        }
        self.placed = true;
    }

    fn list(&mut self, start: Option<u64>, items: &[tree::Item], area: Area) {
        const BULLETS: [&str; 3] = ["•", "‣", "–"];
        let size = area.size;
        let list = self.node(Kind::List(start.is_some()), area.node);
        let label = |index: usize| match start {
            Some(start) => format!("{}.", start.saturating_add(index as u64)),
            None => BULLETS[area.level % BULLETS.len()].to_owned(),
        };
        let widest = self.label(&label(items.len().saturating_sub(1)), size);
        for (index, item) in items.iter().enumerate() {
            if self.full {
                return;
            }
            let gap = if item.loose {
                PARAGRAPH_GAP * size
            } else {
                0.0
            };
            self.space(gap, Edge::Text);
            let li = self.node(Kind::ListItem, Some(list));
            let label_node = self.node(Kind::Label, Some(li));
            let body = self.node(Kind::ListBody, Some(li));
            let (marker, width) = match item.task {
                Some(done) => (vec![task_box(area.x, 0.0, size, done)], TASK_SIDE * size),
                None => {
                    let (mut items, width) = self.label(&label(index), size);
                    let x = area.x + (widest.1 - width).max(0.0);
                    items.iter_mut().for_each(|item| item.shift(x, 0.0));
                    (items, widest.1)
                }
            };
            self.markers.push(Marker {
                items: marker,
                node: Some(label_node),
            });
            let inner = Area {
                level: area.level + usize::from(start.is_none()),
                tight: !item.loose,
                node: Some(body),
                ..area.inset(width + 0.5 * size, 0.0)
            };
            self.blocks(&item.blocks, inner);
            if !self.markers.is_empty() {
                // Položka bez textu: odrážka má vlastní řádek.
                let height = size * LEADING;
                self.ensure(height);
                self.release_markers(self.y + 0.95 * size);
                self.y += height;
                self.placed = true;
            }
            self.gap = Some((gap, Edge::Text));
        }
    }

    /// Odrážka nebo číslo s účařím v nule a jeho šířka.
    fn label(&mut self, label: &str, size: f32) -> (Vec<Item>, f32) {
        let content = [Inline::Text(label.to_owned(), Style::default())];
        let text = self.typeset(&content, Look::plain(size), TEXT_WIDTH);
        let width = text.content_widths().1;
        let Some(line) = text.line(0) else {
            return (Vec::new(), 0.0);
        };
        let items = line.items.into_iter().map(|(mut item, _)| {
            item.shift(0.0, -line.baseline);
            item
        });
        (items.collect(), width)
    }

    fn code(&mut self, language: &str, source: &str, area: Area) {
        let size = area.size * 9.0 / BASE;
        let pitch = size * CODE_LEADING;
        self.space(BOX_GAP, Edge::Framed);
        let lines = source.split('\n').count().min(2) as f32;
        let frame = self.open(5.0, lines * pitch);
        let node = self.node(Kind::Code, area.node);
        let inner = area.inset(8.0, 8.0);
        for (line, tokens) in code_lines(language, source) {
            if self.full {
                break;
            }
            if line.trim().is_empty() {
                self.ensure(pitch);
                self.y += pitch;
                continue;
            }
            let text = self.type_.code(&line, &tokens, size, inner.width);
            self.lines(&text, inner.x, Some(node));
        }
        self.close(&frame, |y, height| {
            vec![Item::Rect {
                x: area.x,
                y,
                width: area.width,
                height,
                radius: 3.0,
                fill: Some(CODE_BLOCK_FILL),
                stroke: None,
            }]
        });
        self.gap = Some((BOX_GAP, Edge::Framed));
    }

    fn formula(&mut self, math: &Math, area: Area) {
        let formula = &math.formula;
        let height = (formula.ascent + formula.descent).max(0.1);
        let scale = (area.size / BASE)
            .min(area.width / formula.width.max(0.1))
            .min(self.capacity() / height);
        self.space(BOX_GAP, Edge::Framed);
        self.ensure(height * scale);
        let baseline = self.y + formula.ascent * scale;
        self.release_markers(baseline);
        let node = self.node(Kind::Formula(math.latex.clone()), area.node);
        let item = Item::Formula {
            x: area.x + (area.width - formula.width * scale) / 2.0,
            y: baseline,
            scale,
            math: math.clone(),
        };
        self.place(item, Some(node));
        self.y += height * scale;
        self.placed = true;
        self.gap = Some((BOX_GAP, Edge::Framed));
    }

    fn diagram(&mut self, index: usize, area: Area) {
        let Some(picture) = self.note.pictures.get(index) else {
            return;
        };
        let scale = (area.width / picture.width)
            .min(self.capacity() / picture.height)
            .min(1.0);
        let (width, height) = (picture.width * scale, picture.height * scale);
        self.space(BOX_GAP, Edge::Framed);
        self.ensure(height);
        self.release_markers(self.y + area.size);
        let node = self.node(Kind::Figure(picture.alt.clone()), area.node);
        let item = Item::Image {
            x: area.x + (area.width - width) / 2.0,
            y: self.y,
            width,
            height,
            picture: index,
        };
        self.place(item, Some(node));
        self.y += height;
        self.placed = true;
        self.gap = Some((BOX_GAP, Edge::Framed));
    }

    /// Poznámky pod čarou na konci dokumentu.
    fn footnotes(&mut self, area: Area) {
        if self.note.footnotes.is_empty() || self.full {
            return;
        }
        let note = self.note;
        self.space(BASE, Edge::Framed);
        self.ensure(4.0 + 2.0 * FOOTNOTE_SIZE * LEADING);
        self.place(rect(area.x, self.y, area.width * 0.3, 0.5, [0, 0, 0]), None);
        self.y += 4.0;
        self.placed = true;
        for (index, blocks) in note.footnotes.iter().enumerate() {
            if self.full {
                return;
            }
            self.space(0.0, Edge::Text);
            let node = self.node(Kind::Note, area.node);
            let label = self.node(Kind::Label, Some(node));
            let number = [Inline::Text(
                (index + 1).to_string(),
                Style {
                    shift: Shift::Super,
                    ..Style::default()
                },
            )];
            let text = self.typeset(&number, Look::plain(FOOTNOTE_SIZE), TEXT_WIDTH);
            let width = text.content_widths().1;
            if let Some(line) = text.line(0) {
                let items = line.items.into_iter().map(|(mut item, _)| {
                    item.shift(area.x, -line.baseline);
                    item
                });
                self.markers.push(Marker {
                    items: items.collect(),
                    node: Some(label),
                });
            }
            let inner = Area {
                size: FOOTNOTE_SIZE,
                node: Some(node),
                ..area.inset(width.max(5.0) + 2.0, 0.0)
            };
            self.blocks(blocks, inner);
            if !self.markers.is_empty() {
                self.release_markers(self.y + FOOTNOTE_SIZE);
                self.y += FOOTNOTE_SIZE * LEADING;
            }
            self.gap = Some((1.0, Edge::Text));
        }
    }

    /// Čísla stránek uprostřed dole.
    fn number_pages(&mut self) {
        let look = Look {
            align: Alignment::Center,
            ..Look::plain(BASE)
        };
        for index in 0..self.out.pages.len() {
            let number = [Inline::Text((index + 1).to_string(), Style::default())];
            let text = self.typeset(&number, look, TEXT_WIDTH);
            let Some(line) = text.line(0) else {
                continue;
            };
            for (mut item, _) in line.items {
                item.shift(MARGIN_X, NUMBER_Y - line.baseline);
                self.out.pages[index].push(Placed { item, node: None });
            }
        }
    }
}

fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 1.4,
        2 => 1.2,
        _ => 1.0,
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32, fill: Rgb) -> Item {
    Item::Rect {
        x,
        y,
        width,
        height,
        radius: 0.0,
        fill: Some(fill),
        stroke: None,
    }
}
