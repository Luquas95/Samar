//! Kresba výstupu bloků `samar-js` (ADR 0030): uzly z `samar_script::Node` se rozvrhnou do
//! šířky editoru a převedou na dekorace (`Decor`), které nakreslí widget. Výšky uzlů počítá
//! `syntax::node_height` (text se zalamuje podle šířky), kresba rozvrhuje stejně. Grafy se vykreslí přes tiny-skia do obrázku,
//! který se drží v cache; šířky textů se měří při převzetí výsledků (`measure_script_texts`).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use iced::advanced::graphics::text::cosmic_text::{Attrs, Buffer, Metrics, Shaping, Weight};
use iced::advanced::graphics::text::font_system;
use iced::widget::image::Handle;
use iced::{Color, Point, Rectangle, Size};
use jiff::civil::Date;
use samar_core::date::add_days;
use samar_render::map::{LatLon, View, fit};
use samar_script::{Card, ChartKind, Inline, MapMarker, Node, Series};

use super::super::tiles::{self, Tile};

use super::super::syntax::{
    BOX_PAD, CHART_HEIGHT, DIAGRAM_PAD, HEAT_CELL, HEAT_GAP, MATH_PAD, NODE_GAP, ScriptView,
    card_height, column_gap, column_height, column_width, diagram_font, diagram_size,
    header_height, math_style, node_height, timeline_row, wrap_inlines,
};
use super::{CODE_INSET, Decor, EditorState, LINE_HEIGHT_FACTOR, TOC_PAD, Tone};
use samar_render::math::measure;

/// Počet barev řad grafu; další řady barvy opakují.
pub const SERIES_COLORS: usize = 7;
/// Odstíny dalších řad grafu. První řada má barvu zvýraznění motivu, ostatní se berou odsud
/// a jejich světlost se doladí podle pozadí (`series_colors`).
const HUES: [(u8, u8, u8); SERIES_COLORS] = [
    (0x61, 0xaf, 0xef),
    (0xe5, 0xc0, 0x7b),
    (0xc6, 0x78, 0xdd),
    (0xe0, 0x6c, 0x75),
    (0x56, 0xb6, 0xc2),
    (0xd1, 0x9a, 0x66),
    (0x4c, 0xb0, 0x5a),
];
/// Nejmenší kontrast barvy řady vůči pozadí (WCAG 1.4.11, grafické prvky).
const SERIES_CONTRAST: f32 = 3.0;
/// O kolik stupňů se musí odstín řady lišit od zvýraznění, aby se nepletl s první řadou.
const HUE_GAP: f32 = 30.0;
/// Nejvíc obrázků grafů v cache.
const CHART_CACHE: usize = 64;

/// Barva plochy: tón tématu s průhledností, nebo konkrétní barva.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    Tone(Tone, f32),
    Rgb(Color),
    /// Barva řady grafu `index`; odvodí se z motivu při kreslení (`series_colors`).
    Series(usize),
    /// Pozadí editoru s průhledností (podklad popisků nad mapou, čitelný v každém tématu).
    Background(f32),
}

/// Zarovnání textu ve výstupu skriptu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
}

/// Klikací místo výstupu skriptu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptHit {
    /// Odkaz na poznámku (cesta nebo název).
    Link(String),
    /// Tlačítko `index` v bloku s úvodní ohradou na řádku `line`.
    Button { line: usize, index: usize },
    /// Pole `key` v bloku s úvodní ohradou na řádku `line`.
    Input {
        line: usize,
        key: String,
        label: String,
        value: String,
    },
}

/// Relativní jas barvy podle WCAG (0 = černá, 1 = bílá).
fn luminance(color: Color) -> f32 {
    let channel = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// Kontrastní poměr dvou barev podle WCAG (1 až 21).
fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Odstín barvy ve stupních; `None` u šedé, která odstín nemá.
fn hue(color: Color) -> Option<f32> {
    let max = color.r.max(color.g).max(color.b);
    let min = color.r.min(color.g).min(color.b);
    let delta = max - min;
    if delta < 0.08 {
        return None;
    }
    let hue = if max == color.r {
        ((color.g - color.b) / delta).rem_euclid(6.0)
    } else if max == color.g {
        (color.b - color.r) / delta + 2.0
    } else {
        (color.r - color.g) / delta + 4.0
    };
    Some(hue * 60.0)
}

/// Barvy řad grafu pro motiv: první je zvýraznění motivu, další mají odstíny z [`HUES`]
/// ztmavené nebo zesvětlené tak, aby měly na pozadí motivu kontrast aspoň
/// [`SERIES_CONTRAST`]. Odstíny blízké zvýraznění jdou až na konec, aby se nepletly s první řadou.
pub fn series_colors(accent: Color, background: Color) -> [Color; SERIES_COLORS] {
    let accent = Color { a: 1.0, ..accent };
    let background = Color {
        a: 1.0,
        ..background
    };
    // Kam barvu posouvat: k černé na světlém pozadí, k bílé na tmavém.
    let target = if contrast(background, Color::BLACK) >= contrast(background, Color::WHITE) {
        Color::BLACK
    } else {
        Color::WHITE
    };
    let fit = |color: Color| {
        let mut fitted = color;
        let mut step = 0.0;
        while contrast(fitted, background) < SERIES_CONTRAST && step < 1.0 {
            step += 0.05;
            fitted = Color::from_rgb(
                color.r + (target.r - color.r) * step,
                color.g + (target.g - color.g) * step,
                color.b + (target.b - color.b) * step,
            );
        }
        fitted
    };
    let near = |color: Color| match (hue(accent), hue(color)) {
        (Some(a), Some(b)) => {
            let gap = (a - b).abs();
            gap.min(360.0 - gap) < HUE_GAP
        }
        _ => false,
    };
    let hues = HUES.map(|(r, g, b)| Color::from_rgb8(r, g, b));
    let rest = hues
        .iter()
        .filter(|c| !near(**c))
        .chain(hues.iter().filter(|c| near(**c)));
    let mut colors = [accent; SERIES_COLORS];
    for (slot, color) in colors.iter_mut().skip(1).zip(rest) {
        *slot = fit(*color);
    }
    colors
}

/// Barva z textu skriptu: `#rrggbb` nebo název tónu.
fn paint_of(name: &str, alpha: f32) -> Option<Paint> {
    let name = name.trim().to_lowercase();
    let tone = match name.as_str() {
        "green" | "accent" | "zelená" => Some(Tone::Accent),
        "red" | "error" | "červená" => Some(Tone::Error),
        "yellow" | "orange" | "warning" | "žlutá" | "oranžová" => Some(Tone::Warning),
        "grey" | "gray" | "muted" | "šedá" => Some(Tone::Muted),
        _ => None,
    };
    if let Some(tone) = tone {
        return Some(Paint::Tone(tone, alpha));
    }
    let hex = name.strip_prefix('#')?;
    // Jen ASCII číslice: řez po bajtech by jinak mohl padnout doprostřed znaku.
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let mut color = Color::from_rgb8(byte(0)?, byte(2)?, byte(4)?);
    color.a = alpha;
    Some(Paint::Rgb(color))
}

/// Všechny texty uzlu, jejichž šířku je třeba znát (a zda jsou tučné).
fn texts_of(node: &Node, out: &mut Vec<(String, bool)>) {
    let mut inlines = |parts: &[Inline], bold: bool| {
        for part in parts {
            out.push((part.label().to_owned(), bold));
        }
    };
    match node {
        Node::Text { parts } => inlines(parts, false),
        Node::List { items, .. } => {
            for item in items {
                inlines(item, false);
            }
        }
        Node::Table { headers, rows } => {
            for header in headers {
                out.push((header.clone(), true));
            }
            for cell in rows.iter().flatten() {
                for part in cell {
                    out.push((part.label().to_owned(), false));
                }
            }
        }
        Node::Card(card) => card_texts(card, out),
        Node::Grid { cards, .. } => {
            for card in cards {
                card_texts(card, out);
            }
        }
        Node::Progress { label, .. } => out.push((label.clone(), false)),
        Node::Input { label, .. } => out.push((label.clone(), false)),
        Node::Button { label, .. } => out.push((label.clone(), false)),
        Node::Columns { columns } => {
            for node in columns.iter().flatten() {
                texts_of(node, out);
            }
        }
        Node::Map { markers, .. } => {
            for marker in markers {
                out.push((marker.label.clone(), false));
            }
        }
        Node::Timeline { events } => {
            for event in events {
                out.push((event.date.clone(), true));
                for part in &event.text {
                    out.push((part.label().to_owned(), false));
                }
            }
        }
        Node::Header { .. }
        | Node::Heatmap { .. }
        | Node::Chart { .. }
        | Node::Math { .. }
        | Node::Mermaid { .. } => {}
    }
}

fn card_texts(card: &Card, out: &mut Vec<(String, bool)>) {
    for part in &card.title {
        out.push((part.label().to_owned(), true));
    }
    for part in card.body.iter().flatten() {
        out.push((part.label().to_owned(), false));
    }
}

/// Rozvržení: kam se kreslí a jak široké jsou texty.
struct Layout<'a> {
    state: &'a EditorState,
    out: &'a mut Vec<Decor>,
    /// Řádek úvodní ohrady bloku.
    line: usize,
    th: f32,
}

impl Layout<'_> {
    fn text(&mut self, rect: Rectangle, text: &str, tone: Tone, scale: f32, bold: bool) {
        self.text_aligned(rect, text, tone, scale, bold, Align::Left);
    }

    fn text_aligned(
        &mut self,
        rect: Rectangle,
        text: &str,
        tone: Tone,
        scale: f32,
        bold: bool,
        align: Align,
    ) {
        if text.is_empty() || rect.width <= 0.0 {
            return;
        }
        self.out.push(Decor::Text {
            rect,
            text: text.to_owned(),
            tone,
            scale,
            bold,
            align,
        });
    }

    fn fill(&mut self, rect: Rectangle, paint: Paint) {
        self.out.push(Decor::Fill { rect, paint });
    }

    fn width(&self, text: &str, bold: bool) -> f32 {
        self.state.text_width(text, bold)
    }

    /// Kusy textu za sebou od `x` do `right`; odkazy jsou klikací. Vrací konec textu.
    fn inlines(&mut self, parts: &[Inline], x: f32, y: f32, right: f32, tone: Tone, bold: bool) {
        let mut x = x;
        for part in parts {
            if x >= right {
                break;
            }
            let width = self.width(part.label(), bold).min(right - x);
            let rect = Rectangle::new(Point::new(x, y), Size::new(right - x, self.th));
            match part {
                Inline::Text(text) => self.text(rect, text, tone, 1.0, bold),
                Inline::Link { target, label } => {
                    self.text(rect, label, Tone::Accent, 1.0, bold);
                    self.out.push(Decor::Hit {
                        rect: Rectangle::new(Point::new(x, y), Size::new(width, self.th)),
                        hit: ScriptHit::Link(target.clone()),
                    });
                }
            }
            x += width;
        }
    }

    fn card(&mut self, card: &Card, rect: Rectangle) {
        self.out.push(Decor::Panel(rect));
        let inner = rect.x + BOX_PAD;
        let right = rect.x + rect.width - BOX_PAD;
        let mut y = rect.y + BOX_PAD;
        self.inlines(&card.title, inner, y, right, Tone::Normal, true);
        for line in &card.body {
            y += self.th;
            self.inlines(line, inner, y, right, Tone::Muted, false);
        }
    }

    fn node(&mut self, node: &Node, x: f32, y: f32, width: f32) {
        let th = self.th;
        let right = x + width;
        match node {
            Node::Text { parts } => {
                // Zalamuje se stejně jako ve výpočtu výšky (`node_height`), #133.
                for (index, line) in wrap_inlines(parts, width, th).iter().enumerate() {
                    self.inlines(line, x, y + index as f32 * th, right, Tone::Normal, false);
                }
            }
            Node::Header { level, text } => {
                let scale = match level {
                    1 => 1.5,
                    2 => 1.3,
                    3 => 1.15,
                    _ => 1.0,
                };
                let height = header_height(*level, th);
                self.text(
                    Rectangle::new(Point::new(x, y), Size::new(width, height)),
                    text,
                    Tone::Accent,
                    scale,
                    true,
                );
            }
            Node::List { items, ordered } => {
                let indent = th * 1.4;
                for (index, item) in items.iter().enumerate() {
                    let top = y + index as f32 * th;
                    let marker = if *ordered {
                        format!("{}.", index + 1)
                    } else {
                        "•".to_owned()
                    };
                    self.text(
                        Rectangle::new(Point::new(x, top), Size::new(indent, th)),
                        &marker,
                        Tone::Muted,
                        1.0,
                        false,
                    );
                    self.inlines(item, x + indent, top, right, Tone::Normal, false);
                }
            }
            Node::Table { headers, rows } => self.table(headers, rows, x, y, width),
            Node::Card(card) => {
                let rect = Rectangle::new(
                    Point::new(x, y),
                    Size::new(width, card_height(card.body.len(), th)),
                );
                self.card(card, rect);
            }
            Node::Grid { columns, cards } => {
                let columns = (*columns).max(1);
                let gap = NODE_GAP * 2.0;
                let card_width = (width - gap * (columns - 1) as f32) / columns as f32;
                let tallest = cards.iter().map(|c| c.body.len()).max().unwrap_or(0);
                let height = card_height(tallest, th);
                for (index, card) in cards.iter().enumerate() {
                    let (row, column) = (index / columns, index % columns);
                    let rect = Rectangle::new(
                        Point::new(
                            x + column as f32 * (card_width + gap),
                            y + row as f32 * (height + NODE_GAP),
                        ),
                        Size::new(card_width, height),
                    );
                    self.card(card, rect);
                }
            }
            Node::Progress {
                value,
                label,
                color,
            } => {
                let label_width = (self.width(label, false) + th * 0.6).min(width * 0.4);
                self.text(
                    Rectangle::new(Point::new(x, y), Size::new(label_width, th)),
                    label,
                    Tone::Normal,
                    1.0,
                    false,
                );
                let bar = Rectangle::new(
                    Point::new(x + label_width, y + th * 0.25),
                    Size::new((width - label_width).max(0.0), th * 0.5),
                );
                self.fill(bar, Paint::Tone(Tone::Muted, 0.25));
                let paint = color
                    .as_deref()
                    .and_then(|c| paint_of(c, 1.0))
                    .unwrap_or_else(|| {
                        let tone = if *value < 0.34 {
                            Tone::Error
                        } else if *value < 0.67 {
                            Tone::Warning
                        } else {
                            Tone::Accent
                        };
                        Paint::Tone(tone, 1.0)
                    });
                let filled = bar.width * value.clamp(0.0, 1.0) as f32;
                if filled > 0.0 {
                    self.fill(
                        Rectangle::new(bar.position(), Size::new(filled, bar.height)),
                        paint,
                    );
                }
            }
            Node::Heatmap { days, label, color } => self.heatmap(days, label, color, x, y, width),
            Node::Chart {
                kind,
                title,
                labels,
                series,
            } => self.chart(*kind, title, labels, series, x, y, width),
            Node::Math { latex, display } => {
                let style = math_style(*display, th, [255; 3]);
                match measure(latex, style) {
                    Some((w, h)) => {
                        let left = if *display {
                            x + ((width - w) / 2.0).max(0.0)
                        } else {
                            x
                        };
                        self.out.push(Decor::Math {
                            rect: Rectangle::new(Point::new(left, y + MATH_PAD), Size::new(w, h)),
                            latex: latex.clone(),
                            display: *display,
                            size: style.size,
                        });
                    }
                    // Vzorec, který se nepodařilo vysázet, zůstane jako zdroj (v barvě chyby).
                    None => self.out.push(Decor::Math {
                        rect: Rectangle::new(Point::new(x, y), Size::new(width, th)),
                        latex: latex.clone(),
                        display: *display,
                        size: style.size,
                    }),
                }
            }
            Node::Mermaid { source, max_width } => {
                let font = diagram_font(th);
                if let Some((w, h)) = diagram_size(source, font, *max_width) {
                    let left = x + ((width - w) / 2.0).max(0.0);
                    self.out.push(Decor::Diagram {
                        rect: Rectangle::new(Point::new(left, y + DIAGRAM_PAD), Size::new(w, h)),
                        source: source.clone(),
                        size: font,
                    });
                }
            }
            Node::Columns { columns } => {
                let gap = column_gap(th);
                let column_width = column_width(width, columns.len(), th);
                for (index, nodes) in columns.iter().enumerate() {
                    let left = x + index as f32 * (column_width + gap);
                    let mut top = y;
                    for child in nodes {
                        self.node(child, left, top, column_width);
                        top += node_height(child, th, column_width) + NODE_GAP;
                    }
                    if index > 0 {
                        self.out.push(Decor::Grid(Rectangle::new(
                            Point::new(left - gap / 2.0, y),
                            Size::new(1.0, column_height(nodes, th, column_width).max(th)),
                        )));
                    }
                }
            }
            Node::Map {
                image,
                center,
                zoom,
                height,
                markers,
            } => self.map(
                image.as_deref(),
                (*center, *zoom),
                height.clamp(120.0, 900.0),
                markers,
                (x, y, width),
            ),
            Node::Timeline { events } => {
                let row = timeline_row(th);
                let date_width = events
                    .iter()
                    .map(|e| self.width(&e.date, true))
                    .fold(0.0, f32::max)
                    .min(width * 0.35);
                let axis = x + date_width + th;
                let dot = th * 0.5;
                if !events.is_empty() {
                    self.fill(
                        Rectangle::new(
                            Point::new(axis - 0.5, y),
                            Size::new(1.5, events.len() as f32 * row),
                        ),
                        Paint::Tone(Tone::Muted, 0.6),
                    );
                }
                for (index, event) in events.iter().enumerate() {
                    let top = y + index as f32 * row;
                    let mid = top + (row - th) / 2.0;
                    self.text_aligned(
                        Rectangle::new(Point::new(x, mid), Size::new(date_width, th)),
                        &event.date,
                        Tone::Accent,
                        1.0,
                        true,
                        Align::Left,
                    );
                    self.fill(
                        Rectangle::new(
                            Point::new(axis - dot / 2.0 + 0.5, top + (row - dot) / 2.0),
                            Size::new(dot, dot),
                        ),
                        Paint::Tone(Tone::Accent, 1.0),
                    );
                    self.inlines(&event.text, axis + th, mid, right, Tone::Normal, false);
                }
            }
            Node::Input {
                key,
                label,
                placeholder,
                value,
            } => {
                let label_width = self.width(label, false) + th * 0.6;
                self.text(
                    Rectangle::new(Point::new(x, y + BOX_PAD), Size::new(label_width, th)),
                    label,
                    Tone::Normal,
                    1.0,
                    false,
                );
                let field = Rectangle::new(
                    Point::new(x + label_width, y),
                    Size::new((width - label_width).clamp(0.0, 360.0), th + 2.0 * BOX_PAD),
                );
                self.out.push(Decor::Panel(field));
                let (shown, tone) = if value.is_empty() {
                    (placeholder.as_str(), Tone::Muted)
                } else {
                    (value.as_str(), Tone::Normal)
                };
                self.text(
                    Rectangle::new(
                        Point::new(field.x + BOX_PAD, y + BOX_PAD),
                        Size::new(field.width - 2.0 * BOX_PAD, th),
                    ),
                    shown,
                    tone,
                    1.0,
                    false,
                );
                self.out.push(Decor::Hit {
                    rect: field,
                    hit: ScriptHit::Input {
                        line: self.line,
                        key: key.clone(),
                        label: label.clone(),
                        value: value.clone(),
                    },
                });
            }
            Node::Button { label, index } => {
                let rect = Rectangle::new(
                    Point::new(x, y),
                    Size::new(
                        (self.width(label, false) + 4.0 * BOX_PAD).min(width),
                        th + 2.0 * BOX_PAD,
                    ),
                );
                self.out.push(Decor::Panel(rect));
                self.text_aligned(
                    Rectangle::new(Point::new(rect.x, y + BOX_PAD), Size::new(rect.width, th)),
                    label,
                    Tone::Accent,
                    1.0,
                    false,
                    Align::Center,
                );
                self.out.push(Decor::Hit {
                    rect,
                    hit: ScriptHit::Button {
                        line: self.line,
                        index: *index,
                    },
                });
            }
        }
    }

    fn table(&mut self, headers: &[String], rows: &[Vec<Vec<Inline>>], x: f32, y: f32, width: f32) {
        let th = self.th;
        let pad = BOX_PAD;
        let columns = headers
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0))
            .max(1);
        // Přirozená šířka sloupců podle nejširšího textu; je-li tabulka širší, zúží se poměrně.
        let mut natural = vec![0.0f32; columns];
        for (index, header) in headers.iter().enumerate() {
            natural[index] = natural[index].max(self.width(header, true));
        }
        for row in rows {
            for (index, cell) in row.iter().enumerate() {
                let w: f32 = cell.iter().map(|p| self.width(p.label(), false)).sum();
                natural[index] = natural[index].max(w);
            }
        }
        let total: f32 = natural.iter().map(|w| w + 2.0 * pad).sum();
        let scale = if total > width { width / total } else { 1.0 };
        let widths: Vec<f32> = natural.iter().map(|w| (w + 2.0 * pad) * scale).collect();
        let table_width = widths.iter().sum::<f32>();
        let height = (rows.len() + 1) as f32 * th + 2.0;
        self.out.push(Decor::Panel(Rectangle::new(
            Point::new(x, y),
            Size::new(table_width, height),
        )));
        // Čára pod záhlavím a mezi sloupci.
        self.out.push(Decor::Grid(Rectangle::new(
            Point::new(x, y + th),
            Size::new(table_width, 1.0),
        )));
        let mut left = x;
        for (index, w) in widths.iter().enumerate() {
            if index > 0 {
                self.out.push(Decor::Grid(Rectangle::new(
                    Point::new(left, y),
                    Size::new(1.0, height),
                )));
            }
            if let Some(header) = headers.get(index) {
                self.text(
                    Rectangle::new(Point::new(left + pad, y), Size::new(w - 2.0 * pad, th)),
                    header,
                    Tone::Muted,
                    1.0,
                    true,
                );
            }
            for (row_index, row) in rows.iter().enumerate() {
                if let Some(cell) = row.get(index) {
                    let top = y + (row_index + 1) as f32 * th + 1.0;
                    self.inlines(cell, left + pad, top, left + w - pad, Tone::Normal, false);
                }
            }
            left += w;
        }
    }

    /// Mapa: dlaždice OpenStreetMap, nebo vlastní obrázek jako podklad, a na ní značky.
    fn map(
        &mut self,
        image: Option<&str>,
        (center, zoom): (Option<(f64, f64)>, Option<u8>),
        height: f32,
        markers: &[MapMarker],
        (x, y, width): (f32, f32, f32),
    ) {
        let th = self.th;
        let area = Rectangle::new(Point::new(x, y), Size::new(width, height));
        self.fill(area, Paint::Tone(Tone::Muted, 0.12));
        // Značky na ploše: střed značky a značka.
        let mut placed: Vec<(Point, &MapMarker)> = Vec::new();
        match image {
            Some(target) => {
                let Some(loaded) = self.state.images.as_ref().and_then(|i| i.get(target)) else {
                    let message = format!("Obrázek „{target}“ nenalezen");
                    self.text(area, &message, Tone::Error, 1.0, false);
                    self.out.push(Decor::Panel(area));
                    return;
                };
                let scale = (width / loaded.width as f32).min(height / loaded.height as f32);
                let (w, h) = (loaded.width as f32 * scale, loaded.height as f32 * scale);
                let (left, top) = (x + (width - w) / 2.0, y + (height - h) / 2.0);
                self.out.push(Decor::Picture {
                    rect: Rectangle::new(Point::new(left, top), Size::new(w, h)),
                    handle: loaded.handle,
                });
                for marker in markers {
                    let point = Point::new(
                        left + marker.x as f32 * scale,
                        top + marker.y as f32 * scale,
                    );
                    placed.push((point, marker));
                }
            }
            None => {
                let points: Vec<LatLon> = markers
                    .iter()
                    .filter_map(|m| LatLon::new(m.y, m.x))
                    .collect();
                let (w, h) = (f64::from(width), f64::from(height));
                let fitted = fit(&points, w, h, 36.0, 12);
                let view = View {
                    center: center
                        .and_then(|(lon, lat)| LatLon::new(lat, lon))
                        .unwrap_or(fitted.center),
                    zoom: zoom.unwrap_or(if center.is_some() { 12 } else { fitted.zoom }),
                    ..fitted
                };
                let mut offline = false;
                for (id, tx, ty) in view.tiles() {
                    match tiles::tile(id) {
                        Tile::Ready(handle) => self.out.push(Decor::Tile {
                            rect: Rectangle::new(
                                Point::new(x + tx as f32, y + ty as f32),
                                Size::new(256.0, 256.0),
                            ),
                            clip: area,
                            handle,
                        }),
                        Tile::Offline => offline = true,
                        Tile::Loading | Tile::Failed => {}
                    }
                }
                for marker in markers {
                    if let Some(point) = LatLon::new(marker.y, marker.x) {
                        let (px, py) = view.to_screen(point);
                        placed.push((Point::new(x + px as f32, y + py as f32), marker));
                    }
                }
                let note = if offline {
                    Some("Dlaždice se nestahují: zapněte Nastavení › Mapa › Stahovat dlaždice")
                } else {
                    None
                };
                if let Some(note) = note {
                    self.text(
                        Rectangle::new(Point::new(x + 6.0, y + 4.0), Size::new(width - 12.0, th)),
                        note,
                        Tone::Warning,
                        1.0,
                        false,
                    );
                }
                // Zdroj dat vyžaduje licence OpenStreetMap.
                let credit = "© OpenStreetMap";
                let credit_width = self.width(credit, false);
                self.text(
                    Rectangle::new(
                        Point::new(x + width - credit_width - 6.0, y + height - th - 2.0),
                        Size::new(credit_width + 2.0, th),
                    ),
                    credit,
                    Tone::Muted,
                    1.0,
                    false,
                );
            }
        }
        // Značky a popisky nad podkladem (dlaždicemi nebo obrázkem).
        self.out.push(Decor::Layer);
        let pin = 10.0;
        for (point, marker) in placed {
            if !area.contains(point) {
                continue;
            }
            let dot = Rectangle::new(
                Point::new(point.x - pin / 2.0, point.y - pin / 2.0),
                Size::new(pin, pin),
            );
            let mut hit = dot;
            // Tmavý lem, aby byla značka vidět i na světlé mapě.
            let rim = Rectangle::new(
                Point::new(dot.x - 2.0, dot.y - 2.0),
                Size::new(pin + 4.0, pin + 4.0),
            );
            self.fill(rim, Paint::Rgb(Color::from_rgba(0.0, 0.0, 0.0, 0.85)));
            self.fill(dot, Paint::Tone(Tone::Accent, 1.0));
            if !marker.label.is_empty() {
                let label_width = (self.width(&marker.label, false) + 8.0)
                    .min((area.x + area.width - point.x - pin).max(0.0));
                let label = Rectangle::new(
                    Point::new(point.x + pin, point.y - th / 2.0),
                    Size::new(label_width, th),
                );
                // Podklad barvy pozadí: text barvy `fg` na něm je čitelný v tmavém
                // i světlém tématu (černý podklad by ve světlém tématu text schoval).
                self.fill(label, Paint::Background(0.85));
                self.text(
                    Rectangle::new(
                        Point::new(label.x + 4.0, label.y),
                        Size::new((label.width - 4.0).max(0.0), th),
                    ),
                    &marker.label,
                    Tone::Normal,
                    1.0,
                    false,
                );
                hit.width = pin + label_width;
            }
            if let Some(link) = &marker.link {
                self.out.push(Decor::Hit {
                    rect: hit,
                    hit: ScriptHit::Link(link.clone()),
                });
            }
        }
        self.out.push(Decor::Panel(area));
    }

    fn heatmap(
        &mut self,
        days: &[(String, f64)],
        label: &str,
        color: &Option<String>,
        x: f32,
        y: f32,
        width: f32,
    ) {
        let mut top = y;
        if !label.is_empty() {
            self.text(
                Rectangle::new(Point::new(x, y), Size::new(width, self.th)),
                label,
                Tone::Normal,
                1.0,
                false,
            );
            top += self.th;
        }
        let mut values: HashMap<Date, f64> = HashMap::new();
        for (day, value) in days {
            if let Ok(date) = Date::strptime("%Y-%m-%d", day) {
                *values.entry(date).or_default() += value;
            }
        }
        let end = values
            .keys()
            .max()
            .copied()
            .unwrap_or_else(crate::clock::today);
        let step = HEAT_CELL + HEAT_GAP;
        let weeks = ((width / step).floor() as u64).clamp(1, 53);
        let week = self.state.week_start;
        let last_week = week.first(end);
        let back = i64::try_from((weeks - 1) * 7).unwrap_or(0);
        let Some(start) = add_days(last_week, -back) else {
            return;
        };
        let max = values
            .values()
            .copied()
            .fold(0.0, f64::max)
            .max(f64::EPSILON);
        let custom = color.as_deref();
        let mut date = start;
        while date <= end {
            let offset = (date.duration_since(start).as_secs() / 86_400) as u64;
            let column = (offset / 7) as f32;
            let row = week.index(date) as f32;
            let value = values.get(&date).copied().unwrap_or(0.0);
            let paint = if value <= 0.0 {
                Paint::Tone(Tone::Muted, 0.18)
            } else {
                let level = (value / max * 4.0).ceil().clamp(1.0, 4.0) as f32;
                let alpha = 0.25 + 0.75 * level / 4.0;
                custom
                    .and_then(|c| paint_of(c, alpha))
                    .unwrap_or(Paint::Tone(Tone::Accent, alpha))
            };
            self.fill(
                Rectangle::new(
                    Point::new(x + column * step, top + row * step),
                    Size::new(HEAT_CELL, HEAT_CELL),
                ),
                paint,
            );
            let Ok(next) = date.tomorrow() else {
                break;
            };
            date = next;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn chart(
        &mut self,
        kind: ChartKind,
        title: &str,
        labels: &[String],
        series: &[Series],
        x: f32,
        y: f32,
        width: f32,
    ) {
        let th = self.th;
        let mut top = y;
        if !title.is_empty() {
            self.text(
                Rectangle::new(Point::new(x, y), Size::new(width, th)),
                title,
                Tone::Normal,
                1.0,
                true,
            );
            top += th;
        }
        let groups = labels
            .len()
            .max(series.iter().map(|s| s.values.len()).max().unwrap_or(0));
        if groups == 0 {
            return;
        }
        match kind {
            ChartKind::Pie => {
                let size = CHART_HEIGHT.min(width);
                self.out.push(Decor::Chart {
                    rect: Rectangle::new(Point::new(x, top), Size::new(size, CHART_HEIGHT)),
                    kind,
                    labels: labels.to_vec(),
                    series: series.to_vec(),
                });
                // Legenda vpravo: barva, popisek, hodnota a podíl.
                let values = series.first().map(|s| s.values.as_slice()).unwrap_or(&[]);
                let total: f64 = values.iter().map(|v| v.max(0.0)).sum();
                let legend = x + size + th;
                for index in 0..groups.min(((CHART_HEIGHT + th) / th) as usize) {
                    let row = top + index as f32 * th;
                    self.fill(
                        Rectangle::new(
                            Point::new(legend, row + th * 0.25),
                            Size::new(th * 0.5, th * 0.5),
                        ),
                        Paint::Series(index),
                    );
                    let value = values.get(index).copied().unwrap_or(0.0);
                    let percent = if total > 0.0 {
                        (value.max(0.0) / total * 100.0).round()
                    } else {
                        0.0
                    };
                    let name = labels.get(index).cloned().unwrap_or_default();
                    self.text(
                        Rectangle::new(
                            Point::new(legend + th * 0.8, row),
                            Size::new((x + width - legend - th).max(0.0), th),
                        ),
                        &format!("{name} – {} ({percent} %)", format_number(value)),
                        Tone::Normal,
                        1.0,
                        false,
                    );
                }
            }
            ChartKind::Bar | ChartKind::Line => {
                // Názvy řad vpravo od grafu; místo na ně se ubere grafu, jinak by legenda
                // v úzkém editoru vyjela za okraj.
                let named: Vec<(usize, &Series)> = series
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.name.is_empty())
                    .collect();
                let legend_width = if named.is_empty() {
                    0.0
                } else {
                    let widest = named
                        .iter()
                        .map(|(_, s)| self.width(&s.name, false))
                        .fold(0.0, f32::max);
                    (widest + th * 1.6).min(width * 0.4)
                };
                let plot = (width - legend_width).clamp(1.0, 720.0);
                self.out.push(Decor::Chart {
                    rect: Rectangle::new(Point::new(x, top), Size::new(plot, CHART_HEIGHT)),
                    kind,
                    labels: labels.to_vec(),
                    series: series.to_vec(),
                });
                // Osa na spodním řádku obrázku, tlumenou barvou tématu.
                self.fill(
                    Rectangle::new(
                        Point::new(x, top + CHART_HEIGHT - 1.0),
                        Size::new(plot, 1.0),
                    ),
                    Paint::Tone(Tone::Muted, 1.0),
                );
                let max = series
                    .iter()
                    .flat_map(|s| s.values.iter().copied())
                    .fold(0.0, f64::max);
                self.text(
                    Rectangle::new(Point::new(x + 4.0, top), Size::new(plot, th)),
                    &format_number(max),
                    Tone::Muted,
                    0.8,
                    false,
                );
                let group = plot / groups as f32;
                for (index, name) in labels.iter().enumerate().take(groups) {
                    self.text_aligned(
                        Rectangle::new(
                            Point::new(x + index as f32 * group, top + CHART_HEIGHT),
                            Size::new(group, th),
                        ),
                        name,
                        Tone::Muted,
                        0.8,
                        false,
                        Align::Center,
                    );
                }
                let legend = x + plot + th * 0.6;
                for (row, (index, one)) in named.iter().enumerate() {
                    let top = top + row as f32 * th;
                    self.fill(
                        Rectangle::new(
                            Point::new(legend, top + th * 0.25),
                            Size::new(th * 0.5, th * 0.5),
                        ),
                        Paint::Series(*index),
                    );
                    self.text(
                        Rectangle::new(
                            Point::new(legend + th * 0.8, top),
                            Size::new((x + width - legend - th * 0.8).max(0.0), th),
                        ),
                        &one.name,
                        Tone::Normal,
                        1.0,
                        false,
                    );
                }
            }
        }
    }
}

/// Číslo bez zbytečných desetinných míst.
fn format_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

/// Obrázek grafu (průhledné pozadí, sloupce, čáry nebo výseče) v barvách řad `colors`.
fn render_chart(
    kind: ChartKind,
    labels: &[String],
    series: &[Series],
    width: u32,
    height: u32,
    colors: &[Color; SERIES_COLORS],
) -> Handle {
    let palette = |index: usize| colors[index % SERIES_COLORS];
    use tiny_skia::{FillRule, Paint as Brush, PathBuilder, Pixmap, Rect, Stroke, Transform};
    let Some(mut pixmap) = Pixmap::new(width.max(1), height.max(1)) else {
        return Handle::from_rgba(1, 1, vec![0, 0, 0, 0]);
    };
    let (w, h) = (width as f32, height as f32);
    let brush = |color: Color| {
        let mut brush = Brush::default();
        let [r, g, b, a] = color.into_rgba8();
        brush.set_color_rgba8(r, g, b, a);
        brush.anti_alias = true;
        brush
    };
    let groups = labels
        .len()
        .max(series.iter().map(|s| s.values.len()).max().unwrap_or(0))
        .max(1);
    match kind {
        ChartKind::Pie => {
            let values = series.first().map(|s| s.values.as_slice()).unwrap_or(&[]);
            let total: f64 = values.iter().map(|v| v.max(0.0)).sum();
            let radius = (w.min(h) / 2.0 - 4.0).max(1.0);
            let (cx, cy) = (w / 2.0, h / 2.0);
            let mut angle = -std::f64::consts::FRAC_PI_2;
            for (index, value) in values.iter().enumerate() {
                if total <= 0.0 || *value <= 0.0 {
                    continue;
                }
                let sweep = value / total * std::f64::consts::TAU;
                let mut path = PathBuilder::new();
                path.move_to(cx, cy);
                let steps = ((sweep / std::f64::consts::TAU) * 96.0).ceil().max(2.0) as usize;
                for step in 0..=steps {
                    let a = angle + sweep * step as f64 / steps as f64;
                    path.line_to(cx + radius * a.cos() as f32, cy + radius * a.sin() as f32);
                }
                path.close();
                if let Some(path) = path.finish() {
                    pixmap.fill_path(
                        &path,
                        &brush(palette(index)),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
                angle += sweep;
            }
        }
        ChartKind::Bar | ChartKind::Line => {
            let max = series
                .iter()
                .flat_map(|s| s.values.iter().copied())
                .fold(0.0, f64::max)
                .max(f64::EPSILON);
            let plot_top = 14.0;
            let baseline = h - 1.0;
            let scale = |value: f64| (value.max(0.0) / max) as f32 * (baseline - plot_top);
            let group = w / groups as f32;
            // Osu (spodní řádek pixelů) kreslí `Layout::chart` jako dekoraci v barvě tématu.
            if kind == ChartKind::Bar {
                let count = series.len().max(1) as f32;
                let inner = group * 0.7;
                let bar = inner / count;
                for (s, one) in series.iter().enumerate() {
                    for (index, value) in one.values.iter().enumerate() {
                        let height = scale(*value);
                        let left = index as f32 * group + (group - inner) / 2.0 + s as f32 * bar;
                        if let Some(rect) = Rect::from_xywh(
                            left,
                            baseline - height,
                            (bar - 1.0).max(1.0),
                            height.max(0.5),
                        ) {
                            pixmap.fill_rect(rect, &brush(palette(s)), Transform::identity(), None);
                        }
                    }
                }
            } else {
                for (s, one) in series.iter().enumerate() {
                    let points: Vec<(f32, f32)> = one
                        .values
                        .iter()
                        .enumerate()
                        .map(|(i, v)| (i as f32 * group + group / 2.0, baseline - scale(*v)))
                        .collect();
                    let mut path = PathBuilder::new();
                    for (i, (px, py)) in points.iter().enumerate() {
                        if i == 0 {
                            path.move_to(*px, *py);
                        } else {
                            path.line_to(*px, *py);
                        }
                    }
                    if let Some(path) = path.finish() {
                        let stroke = Stroke {
                            width: 2.0,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(
                            &path,
                            &brush(palette(s)),
                            &stroke,
                            Transform::identity(),
                            None,
                        );
                    }
                    for (px, py) in points {
                        if let Some(dot) = PathBuilder::from_circle(px, py, 3.0) {
                            pixmap.fill_path(
                                &dot,
                                &brush(palette(s)),
                                FillRule::Winding,
                                Transform::identity(),
                                None,
                            );
                        }
                    }
                }
            }
        }
    }
    let rgba: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let c = pixel.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Handle::from_rgba(width.max(1), height.max(1), rgba)
}

impl EditorState {
    /// Šířka textu písmem editoru. Co ještě změřené není, změří se hned a uloží do cache:
    /// bloky bez skriptu (`columns`, `timeline`, `statblock`) ani části zalomených řádků
    /// (`wrap_inlines`) předem změřené nejsou a odhad podle počtu znaků byl širší než text,
    /// takže před odkazem zůstávala mezera (#133). Je-li zámek písem zrovna obsazený, vrátí odhad.
    pub(super) fn text_width(&self, text: &str, bold: bool) -> f32 {
        let key = (text.to_owned(), bold);
        if let Some(width) = self.text_widths.borrow().get(&key) {
            return *width;
        }
        if self.measure(std::slice::from_ref(&key), false) {
            self.text_widths.borrow().get(&key).copied().unwrap_or(0.0)
        } else {
            text.chars().count() as f32 * self.size * 0.55
        }
    }

    /// Změří texty výstupů skriptů, které ještě změřené nejsou.
    pub(super) fn measure_script_texts(&mut self) {
        let mut wanted: Vec<(String, bool)> = Vec::new();
        for view in self.scripts.values() {
            for node in &view.nodes {
                texts_of(node, &mut wanted);
            }
        }
        wanted.sort();
        wanted.dedup();
        wanted.retain(|key| !self.text_widths.borrow().contains_key(key));
        if !wanted.is_empty() {
            self.measure(&wanted, true);
        }
    }

    /// Změří `texts` a uloží je do cache. `wait` = čekat na zámek písem; bez něj vrací `false`,
    /// je-li zámek obsazený (měření z kreslení nesmí čekat na sebe sama).
    fn measure(&self, texts: &[(String, bool)], wait: bool) -> bool {
        let lock = font_system();
        let mut system = if wait {
            lock.write()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        } else {
            match lock.try_write() {
                Ok(system) => system,
                Err(_) => return false,
            }
        };
        let size = self.size;
        let attrs = self.family.attrs();
        let fs = system.raw();
        let mut widths = self.text_widths.borrow_mut();
        for (text, bold) in texts {
            let attrs: Attrs<'_> = if *bold {
                attrs.clone().weight(Weight::BOLD)
            } else {
                attrs.clone()
            };
            let mut buffer = Buffer::new(fs, Metrics::new(size, size * LINE_HEIGHT_FACTOR));
            buffer.set_size(fs, None, None);
            buffer.set_text(fs, text, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(fs, false);
            let width = buffer
                .layout_runs()
                .map(|run| run.line_w)
                .fold(0.0, f32::max);
            widths.insert((text.clone(), *bold), width);
        }
        true
    }

    /// Obrázek grafu dané velikosti v barvách řad `colors` (z cache).
    pub fn chart_image(
        &self,
        kind: ChartKind,
        labels: &[String],
        series: &[Series],
        width: f32,
        height: f32,
        colors: &[Color; SERIES_COLORS],
    ) -> Handle {
        let (w, h) = (
            width.max(1.0).round() as u32,
            height.max(1.0).round() as u32,
        );
        let mut hasher = DefaultHasher::new();
        format!("{kind:?}{labels:?}{series:?}").hash(&mut hasher);
        (w, h).hash(&mut hasher);
        // Barvy patří do klíče: po změně motivu se graf vykreslí znovu.
        colors.map(Color::into_rgba8).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(handle) = self.charts.borrow().get(&key) {
            return handle.clone();
        }
        let handle = render_chart(kind, labels, series, w, h, colors);
        let mut charts = self.charts.borrow_mut();
        if charts.len() >= CHART_CACHE {
            charts.clear();
        }
        charts.insert(key, handle.clone());
        handle
    }

    /// Výstup bloku `samar-js` s úvodní ohradou na řádku `line`.
    pub(super) fn script_block_decorations(&self, line: usize, top: f32, out: &mut Vec<Decor>) {
        let Some(view) = self.styler.script_block(line) else {
            return;
        };
        let th = self.size * LINE_HEIGHT_FACTOR;
        let x = CODE_INSET;
        let width = (self.viewport.width - 2.0 * CODE_INSET).max(0.0);
        let mut layout = Layout {
            state: self,
            out,
            line,
            th,
        };
        let mut y = top + TOC_PAD;
        draw_view(&mut layout, view, x, &mut y, width);
    }
}

fn draw_view(layout: &mut Layout<'_>, view: &ScriptView, x: f32, y: &mut f32, width: f32) {
    let th = layout.th;
    for node in &view.nodes {
        layout.node(node, x, *y, width);
        *y += node_height(node, th, width) + NODE_GAP;
    }
    if let Some(error) = &view.error {
        // Každý řádek chyby zvlášť (výšku počítá `ScriptView::height`).
        for line in error.lines() {
            layout.text(
                Rectangle::new(Point::new(x, *y), Size::new(width, th)),
                line,
                Tone::Error,
                1.0,
                false,
            );
            *y += th;
        }
    }
    if let Some(note) = &view.note {
        layout.text(
            Rectangle::new(Point::new(x, *y), Size::new(width, th)),
            note,
            Tone::Muted,
            1.0,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_from_names_and_hex() {
        assert_eq!(paint_of("red", 1.0), Some(Paint::Tone(Tone::Error, 1.0)));
        assert_eq!(
            paint_of("#ff0000", 0.5),
            Some(Paint::Rgb(Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 0.5
            }))
        );
        assert_eq!(paint_of("nesmysl", 1.0), None);
        assert_eq!(paint_of("#ff00", 1.0), None);
        assert_eq!(paint_of("#ééé", 1.0), None);
        assert_eq!(paint_of("#gg0000", 1.0), None);
        assert_eq!(format_number(3.0), "3");
        assert_eq!(format_number(2.5), "2.50");
    }

    #[test]
    fn charts_render_pixels_in_the_series_colors() {
        let series = [Series {
            name: String::new(),
            values: vec![1.0, 3.0],
        }];
        let labels = ["a".to_owned(), "b".to_owned()];
        // První řada má barvu zvýraznění motivu, ať je jakákoli (#358).
        let accent = Color::from_rgb8(0x12, 0x34, 0xc8);
        let colors = series_colors(accent, Color::WHITE);
        for kind in [ChartKind::Bar, ChartKind::Line, ChartKind::Pie] {
            let handle = render_chart(kind, &labels, &series, 100, 80, &colors);
            let Handle::Rgba { pixels, .. } = &handle else {
                panic!("{handle:?}");
            };
            let drawn = pixels
                .chunks(4)
                .filter(|p| p[..] == [0x12, 0x34, 0xc8, 255])
                .count();
            assert!(drawn > 20, "{kind:?}: {drawn}");
        }
    }

    #[test]
    fn series_colors_follow_the_theme() {
        let light = Color::from_rgb8(0xfa, 0xfa, 0xf7);
        let dark = Color::from_rgb8(0x1e, 0x1e, 0x22);
        for (accent, background) in [
            (Color::from_rgb8(0x1a, 0x7f, 0x37), light),
            (Color::from_rgb8(0x00, 0xaa, 0x00), dark),
            (Color::from_rgb8(0x2f, 0x6f, 0xd0), light),
            (Color::from_rgb8(0x80, 0x80, 0x80), dark),
        ] {
            let colors = series_colors(accent, background);
            assert_eq!(colors[0], accent);
            for (index, color) in colors.iter().enumerate().skip(1) {
                assert!(
                    contrast(*color, background) >= SERIES_CONTRAST,
                    "řada {index} na {background:?}: {color:?}"
                );
            }
            // Žádné dvě řady nemají stejnou barvu.
            for (index, color) in colors.iter().enumerate() {
                assert!(!colors[..index].contains(color), "{colors:?}");
            }
        }
    }

    #[test]
    fn hues_close_to_the_accent_come_last() {
        // Modré zvýraznění: modrá a tyrkysová řada by se pletly s první, jdou na konec.
        let accent = Color::from_rgb8(0x40, 0xa0, 0xe8);
        let colors = series_colors(accent, Color::from_rgb8(0x1e, 0x1e, 0x22));
        let gap = |color: Color| {
            let gap = (hue(accent).unwrap_or(0.0) - hue(color).unwrap_or(0.0)).abs();
            gap.min(360.0 - gap)
        };
        assert!(gap(colors[1]) >= HUE_GAP, "{:?}", colors[1]);
        assert!(gap(colors[SERIES_COLORS - 1]) < HUE_GAP, "{colors:?}");
    }

    #[test]
    fn the_chart_is_drawn_at_paint_time_in_theme_colors() {
        let series = [Series {
            name: "řada".to_owned(),
            values: vec![1.0, 3.0],
        }];
        let labels = ["a".to_owned(), "b".to_owned()];
        let state = EditorState::new("", iced::Font::MONOSPACE, 14.0);
        let mut out = Vec::new();
        let mut layout = Layout {
            state: &state,
            out: &mut out,
            line: 0,
            th: 20.0,
        };
        layout.chart(ChartKind::Bar, "", &labels, &series, 0.0, 0.0, 400.0);
        // Rozvržení barvy nezná: graf i legenda nesou jen odkaz na řadu.
        assert!(out.iter().any(|d| matches!(d, Decor::Chart { .. })));
        assert!(out.iter().any(|d| matches!(
            d,
            Decor::Fill {
                paint: Paint::Series(0),
                ..
            }
        )));
        assert!(!out.iter().any(|d| matches!(
            d,
            Decor::Fill {
                paint: Paint::Rgb(_),
                ..
            }
        )));
        // Legenda se vejde do šířky bloku: místo na ni se ubralo grafu.
        for decor in &out {
            let rect = match decor {
                Decor::Chart { rect, .. } | Decor::Fill { rect, .. } | Decor::Text { rect, .. } => {
                    rect
                }
                _ => continue,
            };
            assert!(rect.x + rect.width <= 400.5, "{decor:?}");
        }
        assert!(out.iter().any(|d| matches!(
            d,
            Decor::Chart { rect, .. } if rect.width < 400.0
        )));
        // Jiný motiv = jiný obrázek, stejný motiv = obrázek z cache.
        let light = series_colors(Color::from_rgb8(0x1a, 0x7f, 0x37), Color::WHITE);
        let dark = series_colors(Color::from_rgb8(0x00, 0xaa, 0x00), Color::BLACK);
        let first = state.chart_image(ChartKind::Bar, &labels, &series, 100.0, 80.0, &light);
        let again = state.chart_image(ChartKind::Bar, &labels, &series, 100.0, 80.0, &light);
        let other = state.chart_image(ChartKind::Bar, &labels, &series, 100.0, 80.0, &dark);
        assert_eq!(first, again);
        assert_ne!(first, other);
    }

    #[test]
    fn the_chart_axis_takes_the_theme_color() {
        let series = [Series {
            name: String::new(),
            values: vec![1.0, 3.0],
        }];
        let labels = ["a".to_owned(), "b".to_owned()];
        // Obrázek grafu osu nemá: barva natvrdo by neseděla ke každému tématu…
        let colors = series_colors(Color::from_rgb8(0x00, 0xaa, 0x00), Color::BLACK);
        let handle = render_chart(ChartKind::Bar, &labels, &series, 100, 80, &colors);
        let Handle::Rgba { pixels, .. } = &handle else {
            panic!("{handle:?}");
        };
        let bottom = &pixels[pixels.len() - 100 * 4..];
        assert!(bottom.chunks(4).all(|p| p[3] == 0), "{bottom:?}");
        // …kreslí ji dekorace tlumeným tónem tématu na spodním okraji obrázku.
        let state = EditorState::new("", iced::Font::MONOSPACE, 14.0);
        let mut out = Vec::new();
        let mut layout = Layout {
            state: &state,
            out: &mut out,
            line: 0,
            th: 20.0,
        };
        layout.chart(ChartKind::Bar, "", &labels, &series, 0.0, 0.0, 400.0);
        assert!(
            out.iter().any(|decor| matches!(
                decor,
                Decor::Fill {
                    rect,
                    paint: Paint::Tone(Tone::Muted, _),
                } if rect.height <= 1.0 && (rect.y - (CHART_HEIGHT - 1.0)).abs() < 0.01
            )),
            "{out:?}"
        );
    }
}
