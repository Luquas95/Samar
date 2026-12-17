//! draw.io (diagrams.net): `.drawio` (XML, diagram stlačený nebo ne) a `.drawio.svg` (SVG,
//! který nese celý diagram v atributu `content`).
//!
//! Čtou se tvary, hrany, popisky a základní styly. Uložení vždy zapíše nestlačený diagram;
//! u `.drawio.svg` se přepíše jen atribut `content` (nakreslený obrázek v SVG zůstane
//! starý, dokud se soubor neuloží v draw.io). Ostatní stránky diagramu se nemění.

use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::color::{self, Rgba};
use crate::drawing::{Drawing, Tool, new_id};
use crate::excalidraw::DrawingError;
use crate::scene::{Align, Geometry, Scene, Shape};

/// Je soubor kresba draw.io (podle názvu)?
pub fn is_drawio_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".drawio") || lower.ends_with(".drawio.svg")
}

/// Nejvíc bajtů rozbaleného diagramu (ochrana před archivní bombou).
const MAX_DIAGRAM_BYTES: u64 = 32 * 1024 * 1024;

type Attrs = Vec<(String, String)>;

fn attr<'a>(attrs: &'a Attrs, key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn set_attr(attrs: &mut Attrs, key: &str, value: impl Into<String>) {
    let value = value.into();
    match attrs.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => attrs.push((key.to_owned(), value)),
    }
}

fn read_attrs(node: roxmltree::Node<'_, '_>) -> Attrs {
    node.attributes()
        .map(|a| (a.name().to_owned(), a.value().to_owned()))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Geo {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// Ostatní atributy `mxGeometry` (např. `relative`, `as`).
    rest: Attrs,
    points: Vec<[f32; 2]>,
    source_point: Option<[f32; 2]>,
    target_point: Option<[f32; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
struct Cell {
    /// Obal `UserObject`/`object` s vlastními atributy (např. `label`).
    wrapper: Option<(String, Attrs)>,
    attrs: Attrs,
    geo: Option<Geo>,
}

impl Cell {
    fn id(&self) -> &str {
        self.wrapper
            .as_ref()
            .and_then(|(_, a)| attr(a, "id"))
            .or_else(|| attr(&self.attrs, "id"))
            .unwrap_or_default()
    }

    fn get(&self, key: &str) -> Option<&str> {
        attr(&self.attrs, key)
    }

    fn is_vertex(&self) -> bool {
        self.get("vertex") == Some("1")
    }

    fn is_edge(&self) -> bool {
        self.get("edge") == Some("1")
    }

    fn label(&self) -> String {
        let raw = self
            .wrapper
            .as_ref()
            .and_then(|(_, a)| attr(a, "label"))
            .or_else(|| self.get("value"))
            .unwrap_or_default();
        if self.style().get("html").is_some_and(|v| v == "1") || raw.contains('<') {
            strip_html(raw)
        } else {
            raw.to_owned()
        }
    }

    fn style(&self) -> Style {
        Style::parse(self.get("style").unwrap_or_default())
    }
}

/// Styl buňky: `klíč=hodnota;` a samostatné značky (`ellipse;`).
#[derive(Debug, Default)]
struct Style(Vec<(String, String)>);

impl Style {
    fn parse(text: &str) -> Self {
        Self(
            text.split(';')
                .filter(|part| !part.trim().is_empty())
                .map(|part| match part.split_once('=') {
                    Some((k, v)) => (k.trim().to_owned(), v.trim().to_owned()),
                    None => (part.trim().to_owned(), String::new()),
                })
                .collect(),
        )
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn flag(&self, key: &str) -> bool {
        self.0.iter().any(|(k, v)| k == key && v.is_empty())
    }

    fn color(&self, key: &str) -> Option<Rgba> {
        self.get(key).and_then(color::parse)
    }

    fn number(&self, key: &str, default: f32) -> f32 {
        self.get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }
}

/// HTML popisek → prostý text (`<br>` a konce bloků jsou nové řádky).
fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        let name = tag
            .trim_start_matches('/')
            .split([' ', '/'])
            .next()
            .unwrap_or("");
        let breaks = match name {
            "br" | "hr" => true,
            "div" | "p" | "li" | "tr" => tag.starts_with('/'),
            _ => false,
        };
        if breaks && !out.ends_with('\n') {
            out.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .trim_matches('\n')
        .to_owned()
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#xa;"),
            c => out.push(c),
        }
    }
    out
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(Ok(byte)) = text.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16))
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Rozbalí obsah `<diagram>`: base64 → deflate → URL kódovaný XML.
fn inflate(packed: &str) -> Result<String, DrawingError> {
    let compact: String = packed.chars().filter(|c| !c.is_whitespace()).collect();
    let raw = STANDARD
        .decode(compact)
        .map_err(|_| DrawingError("Stlačený diagram není platný base64.".into()))?;
    let mut text = String::new();
    // Čte se o bajt víc než dovoluje mez, aby šlo poznat, že diagram je větší.
    flate2::read::DeflateDecoder::new(raw.as_slice())
        .take(MAX_DIAGRAM_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|_| DrawingError("Stlačený diagram se nepodařilo rozbalit.".into()))?;
    if text.len() as u64 > MAX_DIAGRAM_BYTES {
        return Err(DrawingError("Stlačený diagram je příliš velký.".into()));
    }
    Ok(percent_decode(&text))
}

fn point(node: roxmltree::Node<'_, '_>) -> Option<[f32; 2]> {
    let n = |key: &str| node.attribute(key).and_then(|v| v.parse::<f32>().ok());
    Some([n("x").unwrap_or(0.0), n("y").unwrap_or(0.0)])
}

fn read_geo(node: roxmltree::Node<'_, '_>) -> Geo {
    let n = |key: &str| {
        node.attribute(key)
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.0)
    };
    let mut geo = Geo {
        x: n("x"),
        y: n("y"),
        w: n("width"),
        h: n("height"),
        rest: node
            .attributes()
            .filter(|a| !matches!(a.name(), "x" | "y" | "width" | "height"))
            .map(|a| (a.name().to_owned(), a.value().to_owned()))
            .collect(),
        ..Geo::default()
    };
    for child in node.children().filter(roxmltree::Node::is_element) {
        match (child.tag_name().name(), child.attribute("as")) {
            ("mxPoint", Some("sourcePoint")) => geo.source_point = point(child),
            ("mxPoint", Some("targetPoint")) => geo.target_point = point(child),
            ("Array", _) => {
                geo.points = child
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "mxPoint")
                    .filter_map(point)
                    .collect();
            }
            _ => {}
        }
    }
    geo
}

fn read_cells(model: roxmltree::Node<'_, '_>) -> Vec<Cell> {
    let Some(root) = model
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "root")
    else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    for node in root.children().filter(roxmltree::Node::is_element) {
        let (wrapper, cell_node) = match node.tag_name().name() {
            "UserObject" | "object" => {
                let inner = node
                    .children()
                    .find(|c| c.is_element() && c.tag_name().name() == "mxCell");
                (
                    Some((node.tag_name().name().to_owned(), read_attrs(node))),
                    inner,
                )
            }
            "mxCell" => (None, Some(node)),
            _ => continue,
        };
        let Some(cell_node) = cell_node else {
            continue;
        };
        let geo = cell_node
            .children()
            .find(|c| c.is_element() && c.tag_name().name() == "mxGeometry")
            .map(read_geo);
        cells.push(Cell {
            wrapper,
            attrs: read_attrs(cell_node),
            geo,
        });
    }
    cells
}

fn write_attrs(out: &mut String, attrs: &Attrs) {
    for (key, value) in attrs {
        out.push_str(&format!(" {key}=\"{}\"", escape(value)));
    }
}

fn num(value: f32) -> String {
    if (value - value.round()).abs() < 1e-3 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

fn write_point(out: &mut String, tag_as: Option<&str>, p: [f32; 2]) {
    out.push_str("<mxPoint");
    if let Some(name) = tag_as {
        out.push_str(&format!(" as=\"{name}\""));
    }
    out.push_str(&format!(" x=\"{}\" y=\"{}\"/>", num(p[0]), num(p[1])));
}

fn write_cell(out: &mut String, cell: &Cell) {
    if let Some((tag, attrs)) = &cell.wrapper {
        out.push_str(&format!("<{tag}"));
        write_attrs(out, attrs);
        out.push('>');
    }
    out.push_str("<mxCell");
    write_attrs(out, &cell.attrs);
    match &cell.geo {
        None => out.push_str("/>"),
        Some(geo) => {
            out.push_str("><mxGeometry");
            if cell.is_vertex() || geo.w != 0.0 || geo.h != 0.0 {
                out.push_str(&format!(
                    " x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
                    num(geo.x),
                    num(geo.y),
                    num(geo.w),
                    num(geo.h)
                ));
            }
            write_attrs(out, &geo.rest);
            if geo.points.is_empty() && geo.source_point.is_none() && geo.target_point.is_none() {
                out.push_str("/>");
            } else {
                out.push('>');
                if let Some(p) = geo.source_point {
                    write_point(out, Some("sourcePoint"), p);
                }
                if let Some(p) = geo.target_point {
                    write_point(out, Some("targetPoint"), p);
                }
                if !geo.points.is_empty() {
                    out.push_str("<Array as=\"points\">");
                    for p in &geo.points {
                        write_point(out, None, *p);
                    }
                    out.push_str("</Array>");
                }
                out.push_str("</mxGeometry>");
            }
            out.push_str("</mxCell>");
        }
    }
    if let Some((tag, _)) = &cell.wrapper {
        out.push_str(&format!("</{tag}>"));
    }
}

/// Kde v souboru leží diagram a jak se po úpravě zapíše zpátky.
#[derive(Debug, Clone, PartialEq)]
struct Inner {
    /// Text před a za prvním `<diagram>` (nebo holým `<mxGraphModel>`).
    before: String,
    after: String,
    /// Atributy `<diagram>`; `None` u holého modelu.
    diagram: Option<Attrs>,
    model: Attrs,
}

#[derive(Debug, Clone, PartialEq)]
enum Outer {
    Xml,
    /// SVG: text před a za hodnotou atributu `content`.
    Svg {
        before: String,
        after: String,
    },
}

/// Diagram draw.io.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawIoDoc {
    outer: Outer,
    inner: Inner,
    cells: Vec<Cell>,
}

fn xml_error(e: roxmltree::Error) -> DrawingError {
    DrawingError(format!("Diagram draw.io není platné XML: {e}"))
}

fn xml_document(text: &str) -> Result<roxmltree::Document<'_>, DrawingError> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    roxmltree::Document::parse_with_options(text, options).map_err(xml_error)
}

/// Atributy modelu a jeho buňky z textu `<mxGraphModel>`.
fn read_model(xml: &str) -> Result<(Attrs, Vec<Cell>), DrawingError> {
    let doc = xml_document(xml)?;
    let model = doc.root_element();
    Ok((read_attrs(model), read_cells(model)))
}

fn parse_model(text: &str) -> Result<(Inner, Vec<Cell>), DrawingError> {
    let doc = xml_document(text)?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "mxfile" => {
            let diagram = root
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "diagram")
                .ok_or_else(|| DrawingError("Soubor draw.io neobsahuje žádný diagram.".into()))?;
            let (model, cells) = match diagram
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "mxGraphModel")
            {
                Some(model) => (read_attrs(model), read_cells(model)),
                None => {
                    let packed: String = diagram.children().filter_map(|c| c.text()).collect();
                    read_model(&inflate(&packed)?)?
                }
            };
            let range = diagram.range();
            let inner = Inner {
                before: text[..range.start].to_owned(),
                after: text[range.end..].to_owned(),
                diagram: Some(read_attrs(diagram)),
                model,
            };
            Ok((inner, cells))
        }
        "mxGraphModel" => {
            let range = root.range();
            let inner = Inner {
                before: text[..range.start].to_owned(),
                after: text[range.end..].to_owned(),
                diagram: None,
                model: read_attrs(root),
            };
            Ok((inner, read_cells(root)))
        }
        other => Err(DrawingError(format!(
            "Soubor draw.io začíná neznámým prvkem „{other}“."
        ))),
    }
}

impl DrawIoDoc {
    /// Prázdný diagram (`svg` = `.drawio.svg`).
    pub fn empty(svg: bool) -> Self {
        let xml = "<mxfile><diagram id=\"1\" name=\"Stránka 1\"><mxGraphModel>\
                   <root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/></root>\
                   </mxGraphModel></diagram></mxfile>";
        // Pevný text se přečte vždy (hlídají to testy); kdyby ne, zbude holý model bez buněk
        // místo paniky.
        let (inner, cells) = parse_model(xml).unwrap_or_else(|_| {
            let inner = Inner {
                before: String::new(),
                after: String::new(),
                diagram: None,
                model: Attrs::new(),
            };
            (inner, Vec::new())
        });
        Self {
            outer: if svg {
                Outer::Svg {
                    before: "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"1px\" height=\"1px\" viewBox=\"0 0 1 1\" content=\"".into(),
                    after: "\"><g/></svg>\n".into(),
                }
            } else {
                Outer::Xml
            },
            inner,
            cells,
        }
    }

    /// Přečte `.drawio` (`svg` = false) nebo `.drawio.svg` (`svg` = true).
    pub fn parse(text: &str, svg: bool) -> Result<Self, DrawingError> {
        if text.trim().is_empty() {
            return Ok(Self::empty(svg));
        }
        if !svg {
            let (inner, cells) = parse_model(text)?;
            return Ok(Self {
                outer: Outer::Xml,
                inner,
                cells,
            });
        }
        let doc = roxmltree::Document::parse(text)
            .map_err(|e| DrawingError(format!("SVG není platné XML: {e}")))?;
        let root = doc.root_element();
        let node = root.attribute_node("content").ok_or_else(|| {
            DrawingError("SVG neobsahuje diagram draw.io (atribut content).".into())
        })?;
        let range = node.range_value();
        let (inner, cells) = parse_model(node.value())?;
        Ok(Self {
            outer: Outer::Svg {
                before: text[..range.start].to_owned(),
                after: text[range.end..].to_owned(),
            },
            inner,
            cells,
        })
    }

    fn cell(&self, id: &str) -> Option<&Cell> {
        self.cells.iter().find(|c| c.id() == id)
    }

    fn cell_mut(&mut self, id: &str) -> Option<&mut Cell> {
        self.cells.iter_mut().find(|c| c.id() == id)
    }

    /// Počet tvarů a hran.
    pub fn len(&self) -> usize {
        self.cells
            .iter()
            .filter(|c| c.is_vertex() || c.is_edge())
            .count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Posun tvaru oproti světu: součet pozic rodičů (kontejnery a skupiny).
    fn origin(&self, cell: &Cell) -> [f32; 2] {
        let mut at = [0.0, 0.0];
        let mut parent = cell.get("parent");
        for _ in 0..16 {
            let Some(p) = parent.and_then(|id| self.cell(id)) else {
                break;
            };
            if p.is_vertex()
                && let Some(geo) = &p.geo
            {
                at[0] += geo.x;
                at[1] += geo.y;
            }
            parent = p.get("parent");
        }
        at
    }

    /// Obdélník tvaru ve světě `[x1, y1, x2, y2]`.
    fn rect(&self, cell: &Cell) -> Option<[f32; 4]> {
        let geo = cell.geo.as_ref()?;
        let o = self.origin(cell);
        Some([
            o[0] + geo.x,
            o[1] + geo.y,
            o[0] + geo.x + geo.w,
            o[1] + geo.y + geo.h,
        ])
    }

    fn vertex_at(&self, at: [f32; 2]) -> Option<&Cell> {
        self.cells.iter().rev().filter(|c| c.is_vertex()).find(|c| {
            self.rect(c)
                .is_some_and(|r| at[0] >= r[0] && at[0] <= r[2] && at[1] >= r[1] && at[1] <= r[3])
        })
    }

    fn layer(&self) -> String {
        self.cells
            .iter()
            .find(|c| c.get("parent") == Some("0"))
            .map_or_else(|| "1".to_owned(), |c| c.id().to_owned())
    }

    fn vertex_shapes(&self, cell: &Cell, out: &mut Vec<Shape>) {
        let Some(rect) = self.rect(cell) else {
            return;
        };
        let style = cell.style();
        let (x, y, w, h) = (rect[0], rect[1], rect[2] - rect[0], rect[3] - rect[1]);
        let id = cell.id().to_owned();
        let no_stroke = style.get("strokeColor") == Some("none");
        let text_only = style.flag("text") || (no_stroke && style.get("fillColor") == Some("none"));
        let size = style.number("fontSize", 12.0);
        let font_color = style.color("fontColor");
        let opacity = style.number("opacity", 100.0).clamp(0.0, 100.0) / 100.0;
        let label = cell.label();
        if !text_only {
            let geometry = if style.flag("ellipse") || style.get("shape") == Some("ellipse") {
                Geometry::Ellipse { x, y, w, h }
            } else if style.flag("rhombus") || style.get("shape") == Some("rhombus") {
                Geometry::Diamond { x, y, w, h }
            } else {
                let rounded = style.get("rounded") == Some("1") || style.flag("rounded");
                Geometry::Rect {
                    x,
                    y,
                    w,
                    h,
                    radius: if rounded {
                        (w.min(h) * 0.16).min(20.0)
                    } else {
                        0.0
                    },
                }
            };
            let mut shape = Shape::new(id.clone(), geometry);
            shape.stroke = if no_stroke {
                None
            } else {
                Some(style.color("strokeColor").unwrap_or([0, 0, 0, 255]))
            };
            shape.fill = style.color("fillColor");
            shape.width = style.number("strokeWidth", 1.0);
            shape.dashed = style.get("dashed") == Some("1");
            shape.opacity = opacity;
            out.push(shape);
        } else {
            // Neviditelný obdélník, ať jde textový prvek vybrat a přesunout.
            let mut shape = Shape::new(
                id.clone(),
                Geometry::Rect {
                    x,
                    y,
                    w,
                    h,
                    radius: 0.0,
                },
            );
            shape.opacity = 0.0;
            out.push(shape);
        }
        if !label.is_empty() {
            let lines = label.lines().count().max(1) as f32;
            let align = match style.get("align") {
                Some("left") => Align::Left,
                Some("right") => Align::Right,
                _ => Align::Center,
            };
            let top = match style.get("verticalAlign") {
                Some("top") => y + 4.0,
                Some("bottom") => y + h - lines * size * 1.25 - 4.0,
                _ => y + (h - lines * size * 1.25) / 2.0,
            };
            let mut text = Shape::new(
                format!("{id}#text"),
                Geometry::Text {
                    x,
                    y: top,
                    w,
                    text: label,
                    size,
                    align,
                },
            );
            text.stroke = font_color.or(Some([0, 0, 0, 255]));
            text.opacity = opacity;
            text.selectable = false;
            out.push(text);
        }
    }

    fn edge_shapes(&self, cell: &Cell, out: &mut Vec<Shape>) {
        let Some(geo) = &cell.geo else {
            return;
        };
        let end_rect = |key: &str| {
            cell.get(key)
                .and_then(|id| self.cell(id))
                .and_then(|c| self.rect(c))
        };
        let (from, to) = (end_rect("source"), end_rect("target"));
        let center = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let waypoints = geo.points.clone();
        let start_target = waypoints
            .first()
            .copied()
            .or_else(|| to.map(center))
            .or(geo.target_point);
        let end_target = waypoints
            .last()
            .copied()
            .or_else(|| from.map(center))
            .or(geo.source_point);
        let first = match (from, start_target) {
            (Some(r), Some(toward)) => clip(r, toward),
            (Some(r), None) => center(r),
            (None, _) => geo.source_point.unwrap_or([0.0, 0.0]),
        };
        let last = match (to, end_target) {
            (Some(r), Some(toward)) => clip(r, toward),
            (Some(r), None) => center(r),
            (None, _) => geo.target_point.unwrap_or(first),
        };
        let mut points = vec![first];
        points.extend(waypoints);
        points.push(last);
        let style = cell.style();
        let id = cell.id().to_owned();
        // Popisek hrany leží uprostřed (u dvou bodů mezi nimi, ne na konci).
        let (m1, m2) = (points[(points.len() - 1) / 2], points[points.len() / 2]);
        let mid = [(m1[0] + m2[0]) / 2.0, (m1[1] + m2[1]) / 2.0];
        let mut line = Shape::new(
            id.clone(),
            Geometry::Path {
                points,
                closed: false,
                smooth: false,
            },
        );
        line.stroke = Some(style.color("strokeColor").unwrap_or([0, 0, 0, 255]));
        line.width = style.number("strokeWidth", 1.0);
        line.dashed = style.get("dashed") == Some("1");
        line.arrow_end = !matches!(style.get("endArrow"), Some("none"));
        line.arrow_start = style.get("startArrow").is_some_and(|a| a != "none");
        out.push(line);
        let label = cell.label();
        if !label.is_empty() {
            let size = style.number("fontSize", 11.0);
            let mut text = Shape::new(
                format!("{id}#text"),
                Geometry::Text {
                    x: mid[0] - label.chars().count() as f32 * size * 0.3,
                    y: mid[1] - size * 0.7,
                    w: 0.0,
                    text: label,
                    size,
                    align: Align::Left,
                },
            );
            text.stroke = style.color("fontColor").or(Some([0, 0, 0, 255]));
            text.selectable = false;
            out.push(text);
        }
    }

    fn new_vertex(&mut self, style: &str, rect: [f32; 4], value: &str) -> String {
        let id = new_id();
        let mut attrs: Attrs = Vec::new();
        set_attr(&mut attrs, "id", id.clone());
        set_attr(&mut attrs, "value", to_html(value));
        set_attr(&mut attrs, "style", style);
        set_attr(&mut attrs, "vertex", "1");
        set_attr(&mut attrs, "parent", self.layer());
        let layer_origin = [0.0, 0.0];
        self.cells.push(Cell {
            wrapper: None,
            attrs,
            geo: Some(Geo {
                x: rect[0] - layer_origin[0],
                y: rect[1] - layer_origin[1],
                w: rect[2] - rect[0],
                h: rect[3] - rect[1],
                rest: vec![("as".into(), "geometry".into())],
                ..Geo::default()
            }),
        });
        id
    }
}

/// Průsečík spojnice střed → `toward` s obdélníkem (kam hrana vstupuje do tvaru).
fn clip(rect: [f32; 4], toward: [f32; 2]) -> [f32; 2] {
    let center = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
    let (dx, dy) = (toward[0] - center[0], toward[1] - center[1]);
    if dx == 0.0 && dy == 0.0 {
        return center;
    }
    let (hw, hh) = ((rect[2] - rect[0]) / 2.0, (rect[3] - rect[1]) / 2.0);
    let scale = (hw / dx.abs().max(f32::EPSILON)).min(hh / dy.abs().max(f32::EPSILON));
    if scale >= 1.0 {
        // Cíl leží uvnitř tvaru.
        return center;
    }
    [center[0] + dx * scale, center[1] + dy * scale]
}

/// Prostý text → HTML popisek (nové řádky jako `<br>`).
fn to_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

impl Drawing for DrawIoDoc {
    fn scene(&self, _preview: &dyn Fn(&str) -> Option<String>) -> Scene {
        let mut shapes = Vec::new();
        // Tvary se kreslí v pořadí souboru, hrany nad nimi (jako v draw.io).
        for cell in self.cells.iter().filter(|c| c.is_vertex()) {
            self.vertex_shapes(cell, &mut shapes);
        }
        for cell in self.cells.iter().filter(|c| c.is_edge()) {
            self.edge_shapes(cell, &mut shapes);
        }
        Scene {
            shapes,
            background: Some([255, 255, 255, 255]),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        &[
            Tool::Select,
            Tool::Rect,
            Tool::Ellipse,
            Tool::Diamond,
            Tool::Text,
            Tool::Line,
            Tool::Arrow,
        ]
    }

    fn move_by(&mut self, id: &str, delta: [f32; 2]) -> bool {
        let Some(cell) = self.cell_mut(id) else {
            return false;
        };
        let Some(geo) = &mut cell.geo else {
            return false;
        };
        if cell.attrs.iter().any(|(k, v)| k == "edge" && v == "1") {
            for p in geo
                .points
                .iter_mut()
                .chain(geo.source_point.iter_mut())
                .chain(geo.target_point.iter_mut())
            {
                p[0] += delta[0];
                p[1] += delta[1];
            }
        } else {
            geo.x += delta[0];
            geo.y += delta[1];
        }
        true
    }

    fn resize(&mut self, id: &str, size: [f32; 2]) -> bool {
        match self.cell_mut(id) {
            Some(cell) if cell.is_vertex() => match &mut cell.geo {
                Some(geo) => {
                    geo.w = size[0].max(10.0);
                    geo.h = size[1].max(10.0);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    fn delete(&mut self, id: &str) -> bool {
        if self.cell(id).is_none() || matches!(id, "0" | "1") {
            return false;
        }
        let mut removed = vec![id.to_owned()];
        // Potomci (obsah kontejnerů) a hrany napojené na odstraněné tvary.
        loop {
            let more: Vec<String> = self
                .cells
                .iter()
                .filter(|c| !removed.iter().any(|r| r == c.id()))
                .filter(|c| {
                    [c.get("parent"), c.get("source"), c.get("target")]
                        .into_iter()
                        .flatten()
                        .any(|r| removed.iter().any(|x| x == r))
                })
                .map(|c| c.id().to_owned())
                .collect();
            if more.is_empty() {
                break;
            }
            removed.extend(more);
        }
        self.cells.retain(|c| !removed.iter().any(|r| r == c.id()));
        true
    }

    fn text_of(&self, id: &str) -> Option<String> {
        let cell = self.cell(id)?;
        (cell.is_vertex() || cell.is_edge()).then(|| cell.label())
    }

    fn set_text(&mut self, id: &str, text: &str) -> bool {
        let Some(cell) = self.cell_mut(id) else {
            return false;
        };
        if !(cell.is_vertex() || cell.is_edge()) {
            return false;
        }
        let html = to_html(text);
        match &mut cell.wrapper {
            Some((_, attrs)) if attr(attrs, "label").is_some() => set_attr(attrs, "label", html),
            _ => set_attr(&mut cell.attrs, "value", html),
        }
        // Hodnota je HTML, tak to draw.io musí vědět.
        let style = cell.get("style").unwrap_or_default().to_owned();
        if !style.split(';').any(|p| p == "html=1") {
            let joined = if style.is_empty() || style.ends_with(';') {
                format!("{style}html=1;")
            } else {
                format!("{style};html=1;")
            };
            set_attr(&mut cell.attrs, "style", joined);
        }
        true
    }

    fn add(&mut self, tool: Tool, points: &[[f32; 2]], text: &str) -> Option<String> {
        let first = *points.first()?;
        let last = *points.last()?;
        let rect = [
            first[0].min(last[0]),
            first[1].min(last[1]),
            first[0].max(last[0]),
            first[1].max(last[1]),
        ];
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        let sized = if w >= 20.0 && h >= 20.0 {
            rect
        } else {
            [rect[0], rect[1], rect[0] + 120.0, rect[1] + 60.0]
        };
        match tool {
            Tool::Rect => Some(self.new_vertex("rounded=0;whiteSpace=wrap;html=1;", sized, text)),
            Tool::Ellipse => Some(self.new_vertex("ellipse;whiteSpace=wrap;html=1;", sized, text)),
            Tool::Diamond => Some(self.new_vertex("rhombus;whiteSpace=wrap;html=1;", sized, text)),
            Tool::Text => {
                if text.is_empty() {
                    return None;
                }
                let size = [
                    rect[0],
                    rect[1],
                    rect[0] + text.chars().count().max(4) as f32 * 8.0,
                    rect[1] + 24.0,
                ];
                Some(self.new_vertex(
                    "text;html=1;align=center;verticalAlign=middle;resizable=0;points=[];autosize=1;strokeColor=none;fillColor=none;",
                    size,
                    text,
                ))
            }
            Tool::Line | Tool::Arrow => {
                if (w < 2.0 && h < 2.0) || points.len() < 2 {
                    return None;
                }
                let source = self.vertex_at(first).map(|c| c.id().to_owned());
                let target = self.vertex_at(last).map(|c| c.id().to_owned());
                let id = new_id();
                let mut attrs: Attrs = Vec::new();
                set_attr(&mut attrs, "id", id.clone());
                set_attr(&mut attrs, "value", "");
                set_attr(
                    &mut attrs,
                    "style",
                    if tool == Tool::Arrow {
                        "endArrow=classic;html=1;"
                    } else {
                        "endArrow=none;html=1;"
                    },
                );
                set_attr(&mut attrs, "edge", "1");
                set_attr(&mut attrs, "parent", self.layer());
                if let Some(source) = &source {
                    set_attr(&mut attrs, "source", source.clone());
                }
                if let Some(target) = &target {
                    set_attr(&mut attrs, "target", target.clone());
                }
                let mut geo = Geo {
                    rest: vec![
                        ("relative".into(), "1".into()),
                        ("as".into(), "geometry".into()),
                    ],
                    ..Geo::default()
                };
                if source.is_none() {
                    geo.source_point = Some(first);
                }
                if target.is_none() {
                    geo.target_point = Some(last);
                }
                self.cells.push(Cell {
                    wrapper: None,
                    attrs,
                    geo: Some(geo),
                });
                Some(id)
            }
            _ => None,
        }
    }

    fn serialize(&self) -> String {
        let mut model = String::from("<mxGraphModel");
        write_attrs(&mut model, &self.inner.model);
        model.push_str("><root>");
        for cell in &self.cells {
            write_cell(&mut model, cell);
        }
        model.push_str("</root></mxGraphModel>");
        let body = match &self.inner.diagram {
            Some(attrs) => {
                let mut diagram = String::from("<diagram");
                write_attrs(&mut diagram, attrs);
                diagram.push('>');
                diagram.push_str(&model);
                diagram.push_str("</diagram>");
                diagram
            }
            None => model,
        };
        let xml = format!("{}{}{}", self.inner.before, body, self.inner.after);
        match &self.outer {
            Outer::Xml => xml,
            Outer::Svg { before, after } => format!("{before}{}{after}", escape(&xml)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_preview(_: &str) -> Option<String> {
        None
    }

    const MODEL: &str = r##"<mxGraphModel dx="800" dy="600" grid="1"><root>
<mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="a" value="Start" style="ellipse;whiteSpace=wrap;html=1;fillColor=#d5e8d4;strokeColor=#82b366;" vertex="1" parent="1"><mxGeometry x="40" y="40" width="120" height="60" as="geometry"/></mxCell>
<UserObject label="Krok&lt;br&gt;dva" id="b"><mxCell style="rounded=1;whiteSpace=wrap;html=1;" vertex="1" parent="1"><mxGeometry x="300" y="40" width="120" height="60" as="geometry"/></mxCell></UserObject>
<mxCell id="e" value="ano" style="endArrow=classic;html=1;" edge="1" parent="1" source="a" target="b"><mxGeometry relative="1" as="geometry"><Array as="points"><mxPoint x="200" y="120"/></Array></mxGeometry></mxCell>
</root></mxGraphModel>"##;

    fn file() -> String {
        format!(
            "<mxfile host=\"x\"><diagram id=\"d1\" name=\"Stránka 1\">{MODEL}</diagram><diagram id=\"d2\" name=\"Druhá\">{MODEL}</diagram></mxfile>"
        )
    }

    #[test]
    fn reads_shapes_edges_and_labels() {
        let doc = DrawIoDoc::parse(&file(), false).expect("platné");
        assert_eq!(doc.len(), 3);
        let scene = doc.scene(&no_preview);
        let a = scene.find("a").expect("tvar");
        assert!(matches!(a.geometry, Geometry::Ellipse { .. }));
        assert_eq!(a.fill, Some([0xd5, 0xe8, 0xd4, 255]));
        assert_eq!(a.stroke, Some([0x82, 0xb3, 0x66, 255]));
        let Geometry::Text { text, .. } = &scene.find("b#text").expect("popisek").geometry else {
            panic!("text");
        };
        assert_eq!(text, "Krok\ndva");
        let edge = scene.find("e").expect("hrana");
        assert!(edge.arrow_end);
        // Hrana vychází z okraje tvaru a prochází ohybem.
        let Geometry::Path { points, .. } = &edge.geometry else {
            panic!("cesta");
        };
        assert_eq!(points.len(), 3);
        assert_eq!(points[1], [200.0, 120.0]);
        assert!(points[0] == [160.0, 100.0]);
    }

    #[test]
    fn reads_a_compressed_diagram() {
        use flate2::Compression;
        use flate2::write::DeflateEncoder;
        use std::io::Write;
        let encoded: String = MODEL
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(encoded.as_bytes()).expect("zápis");
        let packed = STANDARD.encode(encoder.finish().expect("komprese"));
        let text = format!("<mxfile><diagram id=\"d\" name=\"x\">{packed}</diagram></mxfile>");
        let doc = DrawIoDoc::parse(&text, false).expect("platné");
        assert_eq!(doc.len(), 3);
        // Uložený diagram je čitelný a znovu se otevře.
        let saved = doc.serialize();
        assert!(saved.contains("<mxGraphModel"));
        assert_eq!(DrawIoDoc::parse(&saved, false).expect("platné").len(), 3);
    }

    #[test]
    fn svg_keeps_its_picture_and_only_rewrites_content() {
        let content = escape(&file());
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\" content=\"{content}\"><g><rect width=\"10\" height=\"10\"/></g></svg>"
        );
        let mut doc = DrawIoDoc::parse(&svg, true).expect("platné");
        assert_eq!(doc.len(), 3);
        assert!(doc.move_by("a", [10.0, 0.0]));
        let saved = doc.serialize();
        assert!(saved.starts_with("<svg xmlns"));
        assert!(saved.ends_with("<g><rect width=\"10\" height=\"10\"/></g></svg>"));
        let again = DrawIoDoc::parse(&saved, true).expect("platné");
        assert_eq!(
            again.cell("a").expect("a").geo.as_ref().expect("geo").x,
            50.0
        );
    }

    #[test]
    fn second_pages_survive_an_edit() {
        let mut doc = DrawIoDoc::parse(&file(), false).expect("platné");
        doc.move_by("a", [1.0, 1.0]);
        let saved = doc.serialize();
        assert!(saved.contains("<diagram id=\"d2\" name=\"Druhá\">"));
        assert!(saved.starts_with("<mxfile host=\"x\">"));
    }

    #[test]
    fn edits_move_resize_text_and_delete() {
        let mut doc = DrawIoDoc::parse(&file(), false).expect("platné");
        assert!(doc.move_by("b", [-100.0, 10.0]));
        assert!(doc.resize("b", [200.0, 80.0]));
        assert!(doc.set_text("a", "Nový <text> & co"));
        assert_eq!(doc.text_of("a").as_deref(), Some("Nový <text> & co"));
        let saved = DrawIoDoc::parse(&doc.serialize(), false).expect("platné");
        let b = saved.cell("b").expect("b").geo.as_ref().expect("geo");
        assert_eq!((b.x, b.y, b.w, b.h), (200.0, 50.0, 200.0, 80.0));
        assert_eq!(saved.text_of("a").as_deref(), Some("Nový <text> & co"));
        // Smazání tvaru odstraní i napojenou hranu, vrstvy zůstanou.
        assert!(doc.delete("a"));
        assert!(doc.cell("e").is_none());
        assert!(!doc.delete("1"));
        assert_eq!(doc.len(), 1);
    }

    #[test]
    fn adds_shapes_and_connects_them() {
        let mut doc = DrawIoDoc::empty(false);
        let a = doc
            .add(Tool::Rect, &[[0.0, 0.0], [100.0, 50.0]], "A")
            .expect("tvar");
        let b = doc
            .add(Tool::Ellipse, &[[300.0, 0.0], [400.0, 50.0]], "B")
            .expect("tvar");
        doc.add(Tool::Diamond, &[[0.0, 200.0], [100.0, 300.0]], "")
            .expect("tvar");
        doc.add(Tool::Text, &[[200.0, 200.0]], "Popis")
            .expect("text");
        let edge = doc
            .add(Tool::Arrow, &[[50.0, 25.0], [350.0, 25.0]], "")
            .expect("hrana");
        doc.add(Tool::Line, &[[0.0, 500.0], [90.0, 500.0]], "")
            .expect("volná čára");
        assert_eq!(
            doc.cell(&edge).expect("hrana").get("source"),
            Some(a.as_str())
        );
        assert_eq!(
            doc.cell(&edge).expect("hrana").get("target"),
            Some(b.as_str())
        );
        let reopened = DrawIoDoc::parse(&doc.serialize(), false).expect("platné");
        assert_eq!(reopened.len(), 6);
        assert_eq!(
            reopened.scene(&no_preview).find(&a).map(|s| s.id.clone()),
            Some(a)
        );
        assert!(doc.add(Tool::Draw, &[[0.0, 0.0], [5.0, 5.0]], "").is_none());
    }

    #[test]
    fn nested_shapes_use_their_parents_offset() {
        let text = r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="box" value="" style="swimlane" vertex="1" parent="1"><mxGeometry x="100" y="100" width="200" height="200" as="geometry"/></mxCell>
<mxCell id="in" value="X" style="" vertex="1" parent="box"><mxGeometry x="10" y="20" width="50" height="30" as="geometry"/></mxCell></root></mxGraphModel>"#;
        let doc = DrawIoDoc::parse(text, false).expect("platné");
        let scene = doc.scene(&no_preview);
        assert!(matches!(
            scene.find("in").expect("vnořený").geometry,
            Geometry::Rect { x, y, .. } if x == 110.0 && y == 120.0
        ));
    }

    #[test]
    fn refuses_a_diagram_that_inflates_beyond_the_limit() {
        use flate2::Compression;
        use flate2::write::DeflateEncoder;
        use std::io::Write;
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        let chunk = vec![b'a'; 1 << 20];
        for _ in 0..(MAX_DIAGRAM_BYTES >> 20) + 2 {
            encoder.write_all(&chunk).expect("zápis");
        }
        let packed = STANDARD.encode(encoder.finish().expect("komprese"));
        let text = format!("<mxfile><diagram>{packed}</diagram></mxfile>");
        let error = DrawIoDoc::parse(&text, false).expect_err("bomba");
        assert!(error.0.contains("příliš velký"));
    }

    #[test]
    fn strips_html_labels() {
        assert_eq!(strip_html("a<br>b"), "a\nb");
        assert_eq!(strip_html("<div>a</div><div>b</div>"), "a\nb");
        assert_eq!(strip_html("<b>tučně</b> &amp; &lt;x&gt;"), "tučně & <x>");
        assert_eq!(to_html("a<b\n&"), "a&lt;b<br>&amp;");
    }

    #[test]
    fn broken_input_is_reported() {
        assert!(DrawIoDoc::parse("<mxfile>", false).is_err());
        assert!(DrawIoDoc::parse("<neco/>", false).is_err());
        assert!(DrawIoDoc::parse("<mxfile><diagram>!!!</diagram></mxfile>", false).is_err());
        assert!(DrawIoDoc::parse("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", true).is_err());
        assert!(DrawIoDoc::parse("", true).expect("prázdné").is_empty());
        assert!(
            is_drawio_path("a.drawio.svg")
                && is_drawio_path("B.DRAWIO")
                && !is_drawio_path("a.svg")
        );
    }
}
