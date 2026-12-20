//! JSON Canvas 1.0 (`.canvas`, formát Obsidianu): karty, soubory, odkazy, skupiny a hrany.
//!
//! Dokument se drží jako `serde_json::Value`, takže se při uložení neztratí pole, která Samar
//! nezná. Úpravy sahají jen na to, co uživatel změnil.

use serde_json::{Map, Value, json};

use crate::card_text::{CardLine, card_lines};
use crate::color::{self, Rgba};
use crate::drawing::{Drawing, Tool, new_id};
use crate::scene::{Align, Geometry, Scene, Shape, fit_text};

const DEFAULT_WIDTH: f32 = 250.0;
const DEFAULT_HEIGHT: f32 = 60.0;
const TEXT_SIZE: f32 = 14.0;
/// Písmo textu v kartě (Obsidian sází karty šestnáctkou).
const CARD_TEXT_SIZE: f32 = 16.0;
/// Výška řádku jako násobek písma (stejně jako `Shape::bounds`).
const LINE_FACTOR: f32 = 1.25;
const PADDING: f32 = 10.0;
const MIN_SIDE: f32 = 40.0;

/// Chyba čtení souboru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasError(pub String);

impl std::fmt::Display for CanvasError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CanvasError {}

/// Plátno `.canvas`.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasDoc {
    root: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "top" => Some(Self::Top),
            "right" => Some(Self::Right),
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            _ => None,
        }
    }

    fn normal(self) -> [f32; 2] {
        match self {
            Self::Top => [0.0, -1.0],
            Self::Right => [1.0, 0.0],
            Self::Bottom => [0.0, 1.0],
            Self::Left => [-1.0, 0.0],
        }
    }

    fn anchor(self, rect: [f32; 4]) -> [f32; 2] {
        let (cx, cy) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
        match self {
            Self::Top => [cx, rect[1]],
            Self::Right => [rect[2], cy],
            Self::Bottom => [cx, rect[3]],
            Self::Left => [rect[0], cy],
        }
    }
}

fn number(value: &Value, key: &str, default: f32) -> f32 {
    value
        .get(key)
        .and_then(Value::as_f64)
        .map_or(default, |n| n as f32)
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// Obdélník uzlu `[x1, y1, x2, y2]`.
fn rect_of(node: &Value) -> [f32; 4] {
    let (x, y) = (number(node, "x", 0.0), number(node, "y", 0.0));
    [
        x,
        y,
        x + number(node, "width", DEFAULT_WIDTH),
        y + number(node, "height", DEFAULT_HEIGHT),
    ]
}

fn contains(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] && inner[1] >= outer[1] && inner[2] <= outer[2] && inner[3] <= outer[3]
}

fn with_alpha(color: Rgba, alpha: u8) -> Rgba {
    [color[0], color[1], color[2], alpha]
}

impl CanvasDoc {
    /// Prázdné plátno.
    pub fn empty() -> Self {
        Self {
            root: json!({ "nodes": [], "edges": [] }),
        }
    }

    /// Přečte `.canvas`; prázdný soubor je prázdné plátno.
    pub fn parse(text: &str) -> Result<Self, CanvasError> {
        if text.trim().is_empty() {
            return Ok(Self::empty());
        }
        let root: Value = serde_json::from_str(text)
            .map_err(|e| CanvasError(format!("Plátno není platný JSON: {e}")))?;
        if !root.is_object() {
            return Err(CanvasError("Plátno musí být objekt JSON.".into()));
        }
        Ok(Self { root })
    }

    fn array(&self, key: &str) -> &[Value] {
        self.root
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn array_mut(&mut self, key: &str) -> &mut Vec<Value> {
        crate::drawing::json_array(&mut self.root, key)
    }

    /// Počet uzlů.
    pub fn node_count(&self) -> usize {
        self.array("nodes").len()
    }

    /// Počet hran.
    pub fn edge_count(&self) -> usize {
        self.array("edges").len()
    }

    fn node(&self, id: &str) -> Option<&Value> {
        self.array("nodes")
            .iter()
            .find(|n| string(n, "id") == Some(id))
    }

    /// Uzel pod bodem (nejvyšší, ne skupina, pokud je tam karta).
    fn node_at(&self, at: [f32; 2]) -> Option<&Value> {
        let inside = |n: &&Value| {
            let r = rect_of(n);
            at[0] >= r[0] && at[0] <= r[2] && at[1] >= r[1] && at[1] <= r[3]
        };
        let nodes = self.array("nodes");
        nodes
            .iter()
            .rev()
            .filter(inside)
            .find(|n| string(n, "type") != Some("group"))
            .or_else(|| nodes.iter().rev().find(inside))
    }

    /// Přidá kartu s odkazem na soubor (poznámku, obrázek…) a vrátí její id.
    pub fn add_file(&mut self, path: &str, at: [f32; 2]) -> String {
        let id = new_id();
        self.array_mut("nodes").push(json!({
            "id": id, "type": "file", "file": path,
            "x": at[0].round(), "y": at[1].round(),
            "width": 300, "height": 200,
        }));
        id
    }

    /// Přidá hranu mezi dvě karty.
    pub fn connect(&mut self, from: &str, to: &str) -> Option<String> {
        if from == to || self.node(from).is_none() || self.node(to).is_none() {
            return None;
        }
        let id = new_id();
        self.array_mut("edges")
            .push(json!({ "id": id, "fromNode": from, "toNode": to }));
        Some(id)
    }

    /// Cesty souborů, které karty plátna odkazují (kvůli náhledům a indexu).
    pub fn files(&self) -> Vec<String> {
        self.array("nodes")
            .iter()
            .filter_map(|n| string(n, "file").map(str::to_owned))
            .collect()
    }

    fn card(&self, node: &Value, preview: &dyn Fn(&str) -> Option<String>, out: &mut Vec<Shape>) {
        let id = string(node, "id").unwrap_or_default().to_owned();
        let [x1, y1, x2, y2] = rect_of(node);
        let (w, h) = (x2 - x1, y2 - y1);
        let accent = string(node, "color").and_then(color::canvas_color);
        let kind = string(node, "type").unwrap_or("text");
        if kind == "group" {
            let mut group = Shape::new(
                id.clone(),
                Geometry::Rect {
                    x: x1,
                    y: y1,
                    w,
                    h,
                    radius: 12.0,
                },
            );
            group.stroke = accent;
            group.fill = Some(with_alpha(accent.unwrap_or([128, 128, 128, 255]), 24));
            group.width = 2.0;
            group.dashed = true;
            out.push(group);
            if let Some(label) = string(node, "label").filter(|l| !l.is_empty()) {
                let mut text = Shape::new(
                    format!("{id}#text"),
                    Geometry::Text {
                        x: x1 + 8.0,
                        y: y1 - TEXT_SIZE * 1.6,
                        w: 0.0,
                        text: label.to_owned(),
                        size: TEXT_SIZE,
                        align: Align::Left,
                    },
                );
                text.selectable = false;
                out.push(text);
            }
            return;
        }
        let mut shape = Shape::new(
            id.clone(),
            Geometry::Rect {
                x: x1,
                y: y1,
                w,
                h,
                radius: 6.0,
            },
        );
        shape.stroke = accent;
        shape.fill = accent.map(|c| with_alpha(c, 36));
        shape.width = 2.0;
        out.push(shape);

        let lines: Vec<CardLine> = match kind {
            "file" => {
                let path = string(node, "file").unwrap_or_default();
                let name = path.rsplit('/').next().unwrap_or(path);
                let title = name.strip_suffix(".md").unwrap_or(name);
                let mut lines = vec![CardLine {
                    text: title.to_owned(),
                    heading: Some(4),
                }];
                if let Some(excerpt) = preview(path).filter(|e| !e.trim().is_empty()) {
                    lines.extend(card_lines(excerpt.trim()));
                }
                lines
            }
            "link" => vec![CardLine {
                text: string(node, "url").unwrap_or_default().to_owned(),
                heading: None,
            }],
            _ => card_lines(string(node, "text").unwrap_or_default()),
        };
        card_text(&id, [x1, y1, x2, y2], &lines, out);
    }

    fn edge(&self, edge: &Value, out: &mut Vec<Shape>) {
        let (Some(from), Some(to)) = (
            string(edge, "fromNode").and_then(|id| self.node(id)),
            string(edge, "toNode").and_then(|id| self.node(id)),
        ) else {
            return;
        };
        let (a, b) = (rect_of(from), rect_of(to));
        let (side_a, side_b) = (
            string(edge, "fromSide").and_then(Side::parse),
            string(edge, "toSide").and_then(Side::parse),
        );
        let (ca, cb) = (
            [(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0],
            [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
        );
        let facing = |dx: f32, dy: f32, toward: bool| {
            let (dx, dy) = if toward { (dx, dy) } else { (-dx, -dy) };
            if dx.abs() > dy.abs() {
                if dx > 0.0 { Side::Right } else { Side::Left }
            } else if dy > 0.0 {
                Side::Bottom
            } else {
                Side::Top
            }
        };
        let side_a = side_a.unwrap_or_else(|| facing(cb[0] - ca[0], cb[1] - ca[1], true));
        let side_b = side_b.unwrap_or_else(|| facing(cb[0] - ca[0], cb[1] - ca[1], false));
        let (p0, p3) = (side_a.anchor(a), side_b.anchor(b));
        let reach = (((p3[0] - p0[0]).powi(2) + (p3[1] - p0[1]).powi(2)).sqrt() / 3.0).max(40.0);
        let (n0, n3) = (side_a.normal(), side_b.normal());
        let p1 = [p0[0] + n0[0] * reach, p0[1] + n0[1] * reach];
        let p2 = [p3[0] + n3[0] * reach, p3[1] + n3[1] * reach];
        let points: Vec<[f32; 2]> = (0..=24)
            .map(|i| {
                let t = i as f32 / 24.0;
                let u = 1.0 - t;
                let weight = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                [
                    weight[0] * p0[0] + weight[1] * p1[0] + weight[2] * p2[0] + weight[3] * p3[0],
                    weight[0] * p0[1] + weight[1] * p1[1] + weight[2] * p2[1] + weight[3] * p3[1],
                ]
            })
            .collect();
        let id = string(edge, "id").unwrap_or_default().to_owned();
        let mid = points[points.len() / 2];
        let mut line = Shape::new(
            id.clone(),
            Geometry::Path {
                points,
                closed: false,
                smooth: false,
            },
        );
        line.stroke = string(edge, "color").and_then(color::canvas_color);
        line.width = 2.0;
        line.arrow_end = string(edge, "toEnd") != Some("none");
        line.arrow_start = string(edge, "fromEnd") == Some("arrow");
        out.push(line);
        if let Some(label) = string(edge, "label").filter(|l| !l.is_empty()) {
            let mut text = Shape::new(
                format!("{id}#text"),
                Geometry::Text {
                    x: mid[0] - label.chars().count() as f32 * TEXT_SIZE * 0.275,
                    y: mid[1] - TEXT_SIZE * 0.6,
                    w: 0.0,
                    text: label.to_owned(),
                    size: TEXT_SIZE,
                    align: Align::Left,
                },
            );
            text.selectable = false;
            out.push(text);
        }
    }

    fn node_mut(&mut self, id: &str) -> Option<&mut Map<String, Value>> {
        self.array_mut("nodes")
            .iter_mut()
            .find(|n| string(n, "id") == Some(id))
            .and_then(Value::as_object_mut)
    }

    fn shift(node: &mut Map<String, Value>, delta: [f32; 2]) {
        for (key, d) in [("x", delta[0]), ("y", delta[1])] {
            let current = node.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            node.insert(key.to_owned(), json!((current + f64::from(d)).round()));
        }
    }
}

impl Drawing for CanvasDoc {
    fn scene(&self, preview: &dyn Fn(&str) -> Option<String>) -> Scene {
        let mut shapes = Vec::new();
        let nodes = self.array("nodes");
        // Skupiny leží pod vším ostatním, hrany pod kartami.
        for node in nodes.iter().filter(|n| string(n, "type") == Some("group")) {
            self.card(node, preview, &mut shapes);
        }
        for edge in self.array("edges") {
            self.edge(edge, &mut shapes);
        }
        for node in nodes.iter().filter(|n| string(n, "type") != Some("group")) {
            self.card(node, preview, &mut shapes);
        }
        Scene {
            shapes,
            background: None,
        }
    }

    fn tools(&self) -> &'static [Tool] {
        &[
            Tool::Select,
            Tool::Rect,
            Tool::Text,
            Tool::Group,
            Tool::Arrow,
        ]
    }

    fn move_by(&mut self, id: &str, delta: [f32; 2]) -> bool {
        let Some(node) = self.node(id) else {
            return false;
        };
        let is_group = string(node, "type") == Some("group");
        let group_rect = rect_of(node);
        let members: Vec<String> = if is_group {
            self.array("nodes")
                .iter()
                .filter(|n| string(n, "id") != Some(id) && contains(group_rect, rect_of(n)))
                .filter_map(|n| string(n, "id").map(str::to_owned))
                .collect()
        } else {
            Vec::new()
        };
        for target in std::iter::once(id.to_owned()).chain(members) {
            if let Some(node) = self.node_mut(&target) {
                Self::shift(node, delta);
            }
        }
        true
    }

    fn resize(&mut self, id: &str, size: [f32; 2]) -> bool {
        let Some(node) = self.node_mut(id) else {
            return false;
        };
        node.insert("width".into(), json!(size[0].max(MIN_SIDE).round()));
        node.insert("height".into(), json!(size[1].max(MIN_SIDE).round()));
        true
    }

    fn delete(&mut self, id: &str) -> bool {
        let before = (self.node_count(), self.edge_count());
        self.array_mut("nodes")
            .retain(|n| string(n, "id") != Some(id));
        self.array_mut("edges").retain(|e| {
            string(e, "id") != Some(id)
                && string(e, "fromNode") != Some(id)
                && string(e, "toNode") != Some(id)
        });
        before != (self.node_count(), self.edge_count())
    }

    fn text_of(&self, id: &str) -> Option<String> {
        if let Some(node) = self.node(id) {
            // Karty souboru a odkazu text nemají: dvojklik je otevře (`open_target`), #140.
            let key = match string(node, "type") {
                Some("group") => "label",
                Some("file" | "link") => return None,
                _ => "text",
            };
            return Some(string(node, key).unwrap_or_default().to_owned());
        }
        self.array("edges")
            .iter()
            .find(|e| string(e, "id") == Some(id))
            .map(|e| string(e, "label").unwrap_or_default().to_owned())
    }

    fn set_text(&mut self, id: &str, text: &str) -> bool {
        if let Some(node) = self.node(id) {
            let key = match string(node, "type") {
                Some("group") => "label",
                Some("file" | "link") => return false,
                _ => "text",
            };
            if let Some(node) = self.node_mut(id) {
                node.insert(key.into(), json!(text));
                return true;
            }
        }
        match self
            .array_mut("edges")
            .iter_mut()
            .find(|e| string(e, "id") == Some(id))
            .and_then(Value::as_object_mut)
        {
            Some(edge) => {
                if text.is_empty() {
                    edge.remove("label");
                } else {
                    edge.insert("label".into(), json!(text));
                }
                true
            }
            None => false,
        }
    }

    fn add_file_card(&mut self, path: &str, at: [f32; 2]) -> Option<String> {
        Some(self.add_file(path, at))
    }

    fn open_target(&self, id: &str) -> Option<String> {
        let node = self.node(id)?;
        match string(node, "type")? {
            "file" => string(node, "file").map(str::to_owned),
            "link" => string(node, "url").map(str::to_owned),
            _ => None,
        }
    }

    fn add(&mut self, tool: Tool, points: &[[f32; 2]], text: &str) -> Option<String> {
        let first = *points.first()?;
        let last = *points.last()?;
        match tool {
            Tool::Rect | Tool::Text => {
                let id = new_id();
                let dragged = ((last[0] - first[0]).abs(), (last[1] - first[1]).abs());
                let (w, h) = if dragged.0 >= MIN_SIDE && dragged.1 >= MIN_SIDE {
                    dragged
                } else {
                    (DEFAULT_WIDTH, DEFAULT_HEIGHT)
                };
                self.array_mut("nodes").push(json!({
                    "id": id, "type": "text", "text": text,
                    "x": first[0].min(last[0]).round(), "y": first[1].min(last[1]).round(),
                    "width": w.round(), "height": h.round(),
                }));
                Some(id)
            }
            Tool::Group => {
                let id = new_id();
                let (w, h) = (
                    (last[0] - first[0]).abs().max(120.0),
                    (last[1] - first[1]).abs().max(80.0),
                );
                // Skupiny patří na začátek, aby ležely pod kartami i v souboru.
                self.array_mut("nodes").insert(
                    0,
                    json!({
                        "id": id, "type": "group", "label": text,
                        "x": first[0].min(last[0]).round(), "y": first[1].min(last[1]).round(),
                        "width": w.round(), "height": h.round(),
                    }),
                );
                Some(id)
            }
            Tool::Arrow | Tool::Line => {
                let from = string(self.node_at(first)?, "id")?.to_owned();
                let to = string(self.node_at(last)?, "id")?.to_owned();
                self.connect(&from, &to)
            }
            _ => None,
        }
    }

    fn serialize(&self) -> String {
        let mut text = serde_json::to_string_pretty(&self.root).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// Velikost písma řádku karty: nadpisy jsou větší.
fn card_font(heading: Option<u8>) -> f32 {
    CARD_TEXT_SIZE
        * match heading {
            Some(1) => 1.5,
            Some(2) => 1.3,
            Some(3) => 1.15,
            _ => 1.0,
        }
}

/// Vysází řádky textu karty pod sebe do obdélníku `[x1, y1, x2, y2]` s vnitřním okrajem; každý
/// řádek je vlastní text (nadpis větší a tučný). Co se nevejde, utne `…`. První text má id
/// `{id}#text`, další `{id}#text1`, `{id}#text2`…
fn card_text(id: &str, [x1, y1, x2, y2]: [f32; 4], lines: &[CardLine], out: &mut Vec<Shape>) {
    let width = (x2 - x1 - 2.0 * PADDING).max(1.0);
    let bottom = y2 - PADDING;
    let mut y = y1 + PADDING;
    let mut count = 0;
    for line in lines {
        let size = card_font(line.heading);
        let step = size * LINE_FACTOR;
        // Prázdný řádek je jen poloviční mezera mezi odstavci.
        if line.text.is_empty() {
            y += step / 2.0;
            continue;
        }
        let room = ((bottom - y) / step).floor();
        if room < 1.0 {
            mark_cut(out, id, count);
            break;
        }
        let columns = (width / (size * 0.55)).floor().max(1.0) as usize;
        let wrapped = fit_text(&line.text, columns, usize::MAX);
        let total = wrapped.lines().count();
        let shown = fit_text(&line.text, columns, room as usize);
        let mut text = Shape::new(
            if count == 0 {
                format!("{id}#text")
            } else {
                format!("{id}#text{count}")
            },
            Geometry::Text {
                x: x1 + PADDING,
                y,
                w: width,
                text: shown,
                size,
                align: Align::Left,
            },
        );
        text.selectable = false;
        text.bold = line.heading.is_some();
        out.push(text);
        count += 1;
        if total > room as usize {
            break;
        }
        y += total as f32 * step;
    }
}

/// Poslední text karty končí `…`: další řádky se do karty nevešly.
fn mark_cut(out: &mut [Shape], id: &str, count: usize) {
    if count == 0 {
        return;
    }
    let last = if count == 1 {
        format!("{id}#text")
    } else {
        format!("{id}#text{}", count - 1)
    };
    if let Some(Shape {
        geometry: Geometry::Text { text, .. },
        ..
    }) = out.iter_mut().rev().find(|shape| shape.id == last)
        && !text.ends_with('…')
    {
        text.push('…');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{
  "nodes": [
    {"id":"a","type":"text","text":"Nápad","x":0,"y":0,"width":200,"height":80,"color":"4","extra":42},
    {"id":"b","type":"file","file":"Projekty/Plán.md","x":400,"y":0,"width":300,"height":200},
    {"id":"c","type":"link","url":"https://example.com","x":0,"y":300,"width":250,"height":60},
    {"id":"g","type":"group","label":"Skupina","x":-50,"y":-50,"width":300,"height":200}
  ],
  "edges": [
    {"id":"e1","fromNode":"a","toNode":"b","label":"vede k"},
    {"id":"e2","fromNode":"a","toNode":"zmizel"}
  ]
}"##;

    fn doc() -> CanvasDoc {
        CanvasDoc::parse(SAMPLE).expect("platné")
    }

    fn no_preview(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn scene_has_groups_below_edges_below_cards() {
        let scene = doc().scene(&no_preview);
        let order: Vec<&str> = scene.shapes.iter().map(|s| s.id.as_str()).collect();
        let at = |id: &str| order.iter().position(|s| *s == id).expect(id);
        assert!(at("g") < at("e1"));
        assert!(at("e1") < at("a"));
        // Hrana na neexistující uzel se přeskočí.
        assert!(scene.find("e2").is_none());
        assert!(scene.find("e1#text").is_some());
    }

    #[test]
    fn file_card_shows_name_and_preview() {
        let scene =
            doc().scene(&|path| (path == "Projekty/Plán.md").then(|| "Obsah plánu".to_owned()));
        let Geometry::Text { text, .. } = &scene.find("b#text").expect("text").geometry else {
            panic!("text");
        };
        assert_eq!(text, "Plán");
        assert!(scene.find("b#text").expect("titulek").bold);
        let Geometry::Text { text, .. } = &scene.find("b#text1").expect("náhled").geometry else {
            panic!("text");
        };
        assert!(text.contains("Obsah plánu"));
    }

    #[test]
    fn text_cards_show_markdown_without_marks_and_cut_what_does_not_fit() {
        let canvas = CanvasDoc::parse(
            r##"{"nodes":[{"id":"t","type":"text","text":"# Nápad\nJe to **tučně** a [[Cíl|odkaz]]\n- a\n- b\n- c\n- d\n- e\n- f","x":0,"y":0,"width":260,"height":120}]}"##,
        )
        .expect("platné");
        let scene = canvas.scene(&|_| None);
        let text = |id: &str| match &scene.find(id).expect(id).geometry {
            Geometry::Text { text, size, .. } => (text.clone(), *size),
            _ => panic!("text"),
        };
        let (title, title_size) = text("t#text");
        assert_eq!(title, "Nápad");
        assert!(scene.find("t#text").expect("nadpis").bold);
        let (body, body_size) = text("t#text1");
        assert_eq!(body, "Je to tučně a odkaz");
        assert!(title_size > body_size && body_size >= 16.0);
        // Karta je nízká: seznam se utne a poslední vysázený řádek končí `…`.
        let last = scene
            .shapes
            .iter()
            .filter(|shape| shape.id.starts_with("t#text"))
            .filter_map(|shape| match &shape.geometry {
                Geometry::Text { text, y, size, .. } => Some((text.clone(), *y, *size)),
                _ => None,
            })
            .next_back()
            .expect("text");
        assert!(last.0.ends_with('…'), "{last:?}");
        assert!(last.1 + last.2 * 1.25 <= 120.0 - PADDING + 0.01, "{last:?}");
    }

    #[test]
    fn unknown_fields_survive_a_round_trip() {
        let mut canvas = doc();
        assert!(canvas.move_by("a", [10.0, 5.0]));
        let text = canvas.serialize();
        let again = CanvasDoc::parse(&text).expect("platné");
        assert_eq!(again.node("a").expect("a")["extra"], 42);
        assert_eq!(number(again.node("a").expect("a"), "x", 0.0), 10.0);
        assert_eq!(number(again.node("a").expect("a"), "y", 0.0), 5.0);
    }

    #[test]
    fn moving_a_group_moves_the_cards_inside() {
        let mut canvas = doc();
        canvas.move_by("g", [100.0, 0.0]);
        // `a` leží celá ve skupině, `b` ne.
        assert_eq!(number(canvas.node("a").expect("a"), "x", 0.0), 100.0);
        assert_eq!(number(canvas.node("b").expect("b"), "x", 0.0), 400.0);
        assert_eq!(number(canvas.node("g").expect("g"), "x", 0.0), 50.0);
    }

    #[test]
    fn deleting_a_card_removes_its_edges() {
        let mut canvas = doc();
        assert!(canvas.delete("a"));
        assert_eq!(canvas.edge_count(), 0);
        assert_eq!(canvas.node_count(), 3);
        assert!(!canvas.delete("a"));
    }

    #[test]
    fn adds_cards_groups_and_edges() {
        let mut canvas = CanvasDoc::empty();
        let a = canvas
            .add(Tool::Text, &[[0.0, 0.0]], "Jedna")
            .expect("karta");
        let b = canvas
            .add(Tool::Rect, &[[400.0, 0.0], [600.0, 100.0]], "Dvě")
            .expect("karta");
        let g = canvas
            .add(Tool::Group, &[[-20.0, -20.0], [700.0, 200.0]], "Obě")
            .expect("skupina");
        // Tažení šipky z jedné karty na druhou je propojí.
        let edge = canvas
            .add(Tool::Arrow, &[[10.0, 10.0], [450.0, 20.0]], "")
            .expect("hrana");
        assert_eq!(canvas.node_count(), 3);
        assert_eq!(canvas.edge_count(), 1);
        assert!(canvas.set_text(&edge, "potom"));
        assert_eq!(canvas.text_of(&edge).as_deref(), Some("potom"));
        assert_eq!(canvas.text_of(&a).as_deref(), Some("Jedna"));
        assert_eq!(canvas.text_of(&g).as_deref(), Some("Obě"));
        // Skupina je v souboru první.
        assert_eq!(string(&canvas.array("nodes")[0], "id"), Some(g.as_str()));
        assert!(canvas.resize(&b, [10.0, 10.0]));
        assert_eq!(number(canvas.node(&b).expect("b"), "width", 0.0), MIN_SIDE);
        // Šipka mimo karty nic nepřidá.
        assert!(
            canvas
                .add(Tool::Arrow, &[[5000.0, 5000.0], [6000.0, 6000.0]], "")
                .is_none()
        );
    }

    #[test]
    fn file_and_link_cards_have_an_open_target() {
        let canvas = doc();
        assert_eq!(canvas.open_target("b").as_deref(), Some("Projekty/Plán.md"));
        assert_eq!(
            canvas.open_target("c").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(canvas.open_target("a"), None);
        assert_eq!(canvas.open_target("nic"), None);
        // Karty souboru a odkazu se dvojklikem otevřou, ne upravují (#140).
        assert_eq!(canvas.text_of("b"), None);
        assert_eq!(canvas.text_of("c"), None);
    }

    #[test]
    fn adds_file_cards_and_lists_files() {
        let mut canvas = doc();
        canvas.add_file("Nápady/X.md", [10.0, 20.0]);
        assert_eq!(canvas.files(), ["Projekty/Plán.md", "Nápady/X.md"]);
        assert!(canvas.connect("a", "a").is_none());
    }

    #[test]
    fn rejects_broken_files_and_accepts_empty_ones() {
        assert!(CanvasDoc::parse("").expect("prázdné").node_count() == 0);
        assert!(CanvasDoc::parse("{").is_err());
        assert!(CanvasDoc::parse("[1]").is_err());
        let minimal = CanvasDoc::parse("{}").expect("prázdný objekt");
        assert_eq!(minimal.scene(&no_preview).shapes.len(), 0);
    }

    #[test]
    fn edge_ends_default_to_an_arrow_at_the_target() {
        let scene = doc().scene(&no_preview);
        let edge = scene.find("e1").expect("hrana");
        assert!(edge.arrow_end);
        assert!(!edge.arrow_start);
    }
}
