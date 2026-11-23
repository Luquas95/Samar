//! `C4Context`, `C4Container`, `C4Component` (a `C4Dynamic`/`C4Deployment` ve stejné podobě):
//! osoby, systémy, kontejnery a komponenty (včetně databází, front a externích), hranice
//! (`Boundary`, `System_Boundary`…), vztahy `Rel*` a `UpdateElementStyle`. Prvky se skládají
//! do mřížky jako v mermaidu (`$c4ShapeInRow`, `$c4BoundaryInRow`).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::source::{Source, parse_color};
use super::svg::{Anchor, Canvas, Outline, Pt, Rgb, Style, exit_point};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Person,
    System,
    Container,
    Component,
    Node,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Plain,
    Db,
    Queue,
}

#[derive(Debug, Clone)]
struct Element {
    alias: String,
    role: Role,
    form: Form,
    external: bool,
    label: String,
    tech: String,
    descr: String,
}

#[derive(Debug, Clone)]
struct Boundary {
    label: String,
    kind: String,
}

#[derive(Debug, Clone, Copy)]
enum Item {
    Elem(usize),
    Bound(usize),
}

#[derive(Debug, Clone)]
struct Rel {
    from: String,
    to: String,
    label: String,
    tech: String,
    both: bool,
}

#[derive(Debug, Default)]
struct Model {
    title: Option<String>,
    elements: Vec<Element>,
    boundaries: Vec<Boundary>,
    /// Obsah kořene a každé hranice (pořadí podle zdroje).
    root: Vec<Item>,
    children: Vec<Vec<Item>>,
    rels: Vec<Rel>,
    styles: HashMap<String, HashMap<String, String>>,
    rel_styles: HashMap<(String, String), HashMap<String, String>>,
    shapes_in_row: usize,
    boundaries_in_row: usize,
}

static CALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\w+)\s*\((.*)\)\s*(\{)?\s*$").expect("platný regulární výraz"));

/// Argumenty volání: pozicové a pojmenované (`$bgColor="red"`); uvozovky se odstraní.
fn arguments(inner: &str) -> (Vec<String>, HashMap<String, String>) {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in inner.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                current.push(c);
            }
            ',' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    let mut positional = Vec::new();
    let mut named = HashMap::new();
    for part in parts {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix('$')
            && let Some((key, value)) = rest.split_once('=')
        {
            named.insert(key.trim().to_owned(), text::unquote(value.trim()));
        } else {
            positional.push(text::unquote(part));
        }
    }
    (positional, named)
}

fn element_kind(name: &str) -> Option<(Role, Form, bool)> {
    let (base, external) = match name.strip_suffix("_Ext") {
        Some(base) => (base, true),
        None => (name, false),
    };
    let (role, form) = match base {
        "Person" => (Role::Person, Form::Plain),
        "System" => (Role::System, Form::Plain),
        "SystemDb" => (Role::System, Form::Db),
        "SystemQueue" => (Role::System, Form::Queue),
        "Container" => (Role::Container, Form::Plain),
        "ContainerDb" => (Role::Container, Form::Db),
        "ContainerQueue" => (Role::Container, Form::Queue),
        "Component" => (Role::Component, Form::Plain),
        "ComponentDb" => (Role::Component, Form::Db),
        "ComponentQueue" => (Role::Component, Form::Queue),
        "Node" | "Node_L" | "Node_R" | "Deployment_Node" => (Role::Node, Form::Plain),
        _ => return None,
    };
    Some((role, form, external))
}

fn boundary_kind(name: &str) -> Option<&'static str> {
    Some(match name {
        "Boundary" => "BOUNDARY",
        "Enterprise_Boundary" => "ENTERPRISE",
        "System_Boundary" => "SYSTEM",
        "Container_Boundary" => "CONTAINER",
        _ => return None,
    })
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model {
        title: source.title.clone(),
        shapes_in_row: 4,
        boundaries_in_row: 2,
        ..Model::default()
    };
    // Zásobník otevřených hranic (index do `boundaries`) a hranice čekající na `{`.
    let mut stack: Vec<usize> = Vec::new();
    let mut pending: Option<usize> = None;
    for line in source.body() {
        let line = line.trim().trim_end_matches(';');
        if let Some(rest) = line.strip_prefix("title ") {
            m.title = Some(rest.trim().to_owned());
            continue;
        }
        if line == "{" {
            if let Some(b) = pending.take() {
                stack.push(b);
            }
            continue;
        }
        if line == "}" {
            stack.pop();
            continue;
        }
        let Some(c) = CALL.captures(line) else {
            continue;
        };
        let name = &c[1];
        let (args, named) = arguments(&c[2]);
        let opens = c.get(3).is_some();
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        if let Some((role, form, external)) = element_kind(name) {
            let (tech, descr) = match role {
                Role::Person | Role::System => (String::new(), arg(2)),
                Role::Node => (arg(2), arg(3)),
                _ => (arg(2), arg(3)),
            };
            if role == Role::Node && opens {
                // Uzel nasazení se složeným obsahem je zároveň hranice.
                m.boundaries.push(Boundary {
                    label: arg(1),
                    kind: arg(2).to_uppercase(),
                });
                m.children.push(Vec::new());
                let index = m.boundaries.len() - 1;
                match stack.last() {
                    Some(&b) => m.children[b].push(Item::Bound(index)),
                    None => m.root.push(Item::Bound(index)),
                }
                if stack.len() >= C4_MAX_DEPTH {
                    return Err(MermaidError::Syntax(
                        "příliš hluboké vnoření hranic".to_owned(),
                    ));
                }
                stack.push(index);
                continue;
            }
            m.elements.push(Element {
                alias: arg(0),
                role,
                form,
                external,
                label: arg(1),
                tech,
                descr,
            });
            let item = Item::Elem(m.elements.len() - 1);
            match stack.last() {
                Some(&b) => m.children[b].push(item),
                None => m.root.push(item),
            }
        } else if let Some(kind) = boundary_kind(name) {
            let kind = if name == "Boundary" && !arg(2).is_empty() {
                arg(2).to_uppercase()
            } else {
                kind.to_owned()
            };
            m.boundaries.push(Boundary {
                label: arg(1),
                kind,
            });
            m.children.push(Vec::new());
            let index = m.boundaries.len() - 1;
            let item = Item::Bound(index);
            match stack.last() {
                Some(&b) => m.children[b].push(item),
                None => m.root.push(item),
            }
            if stack.len() >= C4_MAX_DEPTH {
                return Err(MermaidError::Syntax(
                    "příliš hluboké vnoření hranic".to_owned(),
                ));
            }
            if opens {
                stack.push(index);
            } else {
                pending = Some(index);
            }
        } else if name == "RelIndex" {
            m.rels.push(Rel {
                from: arg(1),
                to: arg(2),
                label: arg(3),
                tech: arg(4),
                both: false,
            });
        } else if name.starts_with("Rel") || name == "BiRel" {
            let back = name == "Rel_Back";
            let (from, to) = if back {
                (arg(1), arg(0))
            } else {
                (arg(0), arg(1))
            };
            m.rels.push(Rel {
                from,
                to,
                label: arg(2),
                tech: arg(3),
                both: name == "BiRel",
            });
        } else if name == "UpdateElementStyle" {
            m.styles.insert(arg(0), named);
        } else if name == "UpdateRelStyle" {
            m.rel_styles.insert((arg(0), arg(1)), named);
        } else if name == "UpdateLayoutConfig" {
            if let Some(n) = named
                .get("c4ShapeInRow")
                .and_then(|v| v.parse::<usize>().ok())
            {
                m.shapes_in_row = n.clamp(1, 12);
            }
            if let Some(n) = named
                .get("c4BoundaryInRow")
                .and_then(|v| v.parse::<usize>().ok())
            {
                m.boundaries_in_row = n.clamp(1, 6);
            }
        }
    }
    if m.elements.is_empty() {
        return Err(MermaidError::Syntax("diagram nemá žádné prvky".to_owned()));
    }
    Ok(m)
}

#[derive(Debug, Clone, Copy)]
struct Placed {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Nejhlubší vnoření hranic; rozměry se počítají zkušebním rozložením, jehož cena roste s hloubkou.
const C4_MAX_DEPTH: usize = 6;
const ELEM_W: f32 = 216.0;
/// Nejmenší vodorovný a svislý odstup prvků (vodorovný se zvětší podle popisků vztahů).
const GAP_X: f32 = 44.0;
const GAP_Y: f32 = 44.0;
const BOUND_PAD: f32 = 20.0;
const BOUND_TITLE: f32 = 40.0;

struct Sized {
    h: f32,
    lines: Vec<(String, f32, bool)>,
}

/// Řádky textu prvku (text, velikost, tučně) a jeho výška.
fn element_text(e: &Element, theme: &Theme) -> Sized {
    let fs = theme.font_size;
    let mut lines: Vec<(String, f32, bool)> = Vec::new();
    for l in text::wrap(&text::lines(&e.label), fs + 1.0, true, ELEM_W - 24.0) {
        lines.push((l, fs + 1.0, true));
    }
    let kind = match (e.role, e.external) {
        (Role::Person, false) => "[Person]".to_owned(),
        (Role::Person, true) => "[External Person]".to_owned(),
        (Role::System, false) => "[Software System]".to_owned(),
        (Role::System, true) => "[External System]".to_owned(),
        (Role::Container, _) | (Role::Component, _) | (Role::Node, _) => {
            let name = match e.role {
                Role::Container => "Container",
                Role::Component => "Component",
                _ => "Node",
            };
            if e.tech.is_empty() {
                format!("[{name}]")
            } else {
                format!("[{name}: {}]", e.tech)
            }
        }
    };
    lines.push((kind, fs - 2.0, false));
    for l in text::wrap(&text::lines(&e.descr), fs - 1.0, false, ELEM_W - 28.0) {
        if !l.is_empty() {
            lines.push((l, fs - 1.0, false));
        }
    }
    let body: f32 = lines.iter().map(|(_, s, _)| s * text::LINE_FACTOR).sum();
    let icon = if e.role == Role::Person { 34.0 } else { 0.0 };
    let extra = if e.form == Form::Db { 14.0 } else { 0.0 };
    Sized {
        h: (body + icon + 28.0 + extra).max(76.0),
        lines,
    }
}

struct Ctx<'a> {
    m: &'a Model,
    heights: Vec<f32>,
    gap_x: f32,
}

impl Ctx<'_> {
    /// Rozloží obsah kontejneru do mřížky od `(ox, oy)`; vrací jeho rozměr.
    fn flow(&self, items: &[Item], ox: f32, oy: f32, out: &mut Vec<(Item, Placed)>) -> (f32, f32) {
        let elems: Vec<usize> = items
            .iter()
            .filter_map(|i| {
                if let Item::Elem(e) = i {
                    Some(*e)
                } else {
                    None
                }
            })
            .collect();
        let bounds: Vec<usize> = items
            .iter()
            .filter_map(|i| {
                if let Item::Bound(b) = i {
                    Some(*b)
                } else {
                    None
                }
            })
            .collect();
        let mut y = oy;
        let mut width = 0.0f32;
        for row in elems.chunks(self.m.shapes_in_row) {
            let row_h = row.iter().map(|&e| self.heights[e]).fold(0.0, f32::max);
            let mut x = ox;
            for &e in row {
                out.push((
                    Item::Elem(e),
                    Placed {
                        x,
                        y,
                        w: ELEM_W,
                        h: row_h,
                    },
                ));
                x += ELEM_W + self.gap_x;
            }
            width = width.max(x - self.gap_x - ox);
            y += row_h + GAP_Y;
        }
        for row in bounds.chunks(self.m.boundaries_in_row) {
            let sizes: Vec<(f32, f32)> = row
                .iter()
                .map(|&b| {
                    let (w, h) = self.flow(&self.m.children[b], 0.0, 0.0, &mut Vec::new());
                    (
                        w.max(120.0) + 2.0 * BOUND_PAD,
                        h + BOUND_TITLE + 2.0 * BOUND_PAD - BOUND_PAD,
                    )
                })
                .collect();
            let row_h = sizes.iter().map(|s| s.1).fold(0.0, f32::max);
            let mut x = ox;
            for (&b, &(w, _)) in row.iter().zip(&sizes) {
                out.push((Item::Bound(b), Placed { x, y, w, h: row_h }));
                self.flow(&self.m.children[b], x + BOUND_PAD, y + BOUND_TITLE, out);
                x += w + self.gap_x;
            }
            width = width.max(x - self.gap_x - ox);
            y += row_h + GAP_Y;
        }
        (width, (y - GAP_Y - oy).max(0.0))
    }
}

fn style_color(styles: &HashMap<String, String>, key: &str) -> Option<Rgb> {
    styles.get(key).and_then(|v| parse_color(v))
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let texts: Vec<Sized> = m.elements.iter().map(|e| element_text(e, theme)).collect();
    // Vodorovný odstup se přizpůsobí nejširšímu popisku vztahu, aby se vešel mezi prvky.
    let widest_label = m
        .rels
        .iter()
        .flat_map(|r| {
            text::wrap(&text::lines(&r.label), fs - 1.0, false, 150.0)
                .into_iter()
                .chain((!r.tech.is_empty()).then(|| format!("[{}]", r.tech)))
        })
        .map(|l| text::width(&l, fs - 1.0, false))
        .fold(0.0, f32::max);
    let ctx = Ctx {
        m: &m,
        heights: texts.iter().map(|t| t.h).collect(),
        gap_x: (widest_label + 28.0).clamp(GAP_X, 200.0),
    };
    let title_h = m.title.as_ref().map_or(0.0, |_| fs * 1.8 + 12.0);
    let mut placed: Vec<(Item, Placed)> = Vec::new();
    let (total_w, total_h) = ctx.flow(&m.root, 0.0, title_h, &mut placed);

    let mut canvas = Canvas::new();
    // Hranice pod prvky, od vnějších k vnitřním (pořadí vzniku je takové).
    for (item, p) in &placed {
        if let Item::Bound(b) = item {
            let boundary = &m.boundaries[*b];
            canvas.rect(
                p.x,
                p.y,
                p.w,
                p.h,
                4.0,
                &Style::shape(None, theme.cluster_stroke, 1.3).dashed("7 5"),
            );
            canvas.text(
                p.x + 12.0,
                p.y + 14.0,
                std::slice::from_ref(&boundary.label),
                fs,
                theme.text,
                Anchor::Start,
                true,
            );
            if !boundary.kind.is_empty() {
                canvas.label(
                    p.x + 12.0,
                    p.y + 14.0 + fs * 1.3,
                    &format!("[{}]", boundary.kind),
                    fs - 2.0,
                    theme.muted,
                    Anchor::Start,
                );
            }
        }
    }

    // Vztahy: čáry pod prvky, popisky nad nimi (po vykreslení prvků).
    let mut rel_labels: Vec<(Pt, Vec<String>, Rgb)> = Vec::new();
    let find = |alias: &str| -> Option<Placed> {
        let e = m.elements.iter().position(|e| e.alias == alias)?;
        placed
            .iter()
            .find_map(|(item, p)| matches!(item, Item::Elem(i) if *i == e).then_some(*p))
    };
    for rel in &m.rels {
        let (Some(a), Some(b)) = (find(&rel.from), find(&rel.to)) else {
            continue;
        };
        let custom = m.rel_styles.get(&(rel.from.clone(), rel.to.clone()));
        let color = custom
            .and_then(|s| style_color(s, "lineColor"))
            .unwrap_or(theme.line);
        let text_color = custom
            .and_then(|s| style_color(s, "textColor"))
            .unwrap_or(theme.muted);
        let (ca, cb) = (
            Pt::new(a.x + a.w / 2.0, a.y + a.h / 2.0),
            Pt::new(b.x + b.w / 2.0, b.y + b.h / 2.0),
        );
        let p0 = exit_point(Outline::Box, ca, a.w, a.h, cb);
        let p1 = exit_point(Outline::Box, cb, b.w, b.h, ca);
        let line = Style::line(color, 1.5);
        let tip = p1;
        let end = p1.toward(p0, super::svg::Head::Arrow.len());
        let start = if rel.both {
            p0.toward(p1, super::svg::Head::Arrow.len())
        } else {
            p0
        };
        canvas.line(start, end, &line);
        canvas.head(super::svg::Head::Arrow, tip, p0, color, theme.background);
        if rel.both {
            canvas.head(super::svg::Head::Arrow, p0, p1, color, theme.background);
        }
        let mut mid = Pt::new((p0.x + p1.x) / 2.0, (p0.y + p1.y) / 2.0);
        if let Some(s) = custom {
            mid.x += s
                .get("offsetX")
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0);
            mid.y += s
                .get("offsetY")
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0);
        }
        let mut lines = text::wrap(&text::lines(&rel.label), fs - 1.0, false, 150.0);
        if !rel.tech.is_empty() {
            lines.push(format!("[{}]", rel.tech));
        }
        if !lines.iter().all(String::is_empty) {
            rel_labels.push((mid, lines, text_color));
        }
    }

    // Prvky.
    for (item, p) in &placed {
        let Item::Elem(i) = item else { continue };
        let e = &m.elements[*i];
        let custom = m.styles.get(&e.alias);
        let stroke = custom
            .and_then(|s| style_color(s, "borderColor"))
            .unwrap_or(if e.external {
                theme.muted
            } else if e.role == Role::Person {
                theme.accent
            } else {
                theme.node_stroke
            });
        let fill = custom
            .and_then(|s| style_color(s, "bgColor"))
            .unwrap_or(theme.node_fill);
        let ink = custom
            .and_then(|s| style_color(s, "fontColor"))
            .unwrap_or(theme.text);
        let mut style = Style::shape(Some(fill), stroke, 1.6);
        if e.external {
            style = style.dashed("6 4");
        }
        match e.form {
            Form::Plain => canvas.rect(
                p.x,
                p.y,
                p.w,
                p.h,
                if e.role == Role::Person { 14.0 } else { 4.0 },
                &style,
            ),
            Form::Db => {
                let ry = 8.0;
                let d = format!(
                    "M{x},{t} A{rx},{ry} 0 0 1 {r},{t} L{r},{b} A{rx},{ry} 0 0 1 {x},{b} Z",
                    x = p.x,
                    r = p.x + p.w,
                    rx = p.w / 2.0,
                    t = p.y + ry,
                    b = p.y + p.h - ry,
                );
                canvas.path(&d, &style);
                let d = format!(
                    "M{x},{t} A{rx},{ry} 0 0 0 {r},{t}",
                    x = p.x,
                    r = p.x + p.w,
                    rx = p.w / 2.0,
                    t = p.y + ry
                );
                canvas.path(
                    &d,
                    &Style {
                        fill: None,
                        ..style.clone()
                    },
                );
            }
            Form::Queue => {
                let rx = 10.0;
                canvas.rect(p.x, p.y, p.w, p.h, rx, &style);
                let d = format!(
                    "M{x},{t} A{rx},{ry} 0 0 0 {x},{b}",
                    x = p.x + p.w - rx - 2.0,
                    t = p.y,
                    ry = p.h / 2.0,
                    b = p.y + p.h
                );
                canvas.path(
                    &d,
                    &Style {
                        fill: None,
                        ..style.clone()
                    },
                );
            }
        }
        let mut y = p.y + 12.0;
        if e.role == Role::Person {
            let cx = p.x + p.w / 2.0;
            canvas.ellipse(
                cx,
                y + 8.0,
                8.0,
                8.0,
                &Style::shape(Some(fill), stroke, 1.5),
            );
            let body = format!(
                "M{},{} Q{},{} {},{} Q{},{} {},{} Z",
                cx - 14.0,
                y + 32.0,
                cx - 14.0,
                y + 19.0,
                cx,
                y + 19.0,
                cx + 14.0,
                y + 19.0,
                cx + 14.0,
                y + 32.0
            );
            canvas.path(&body, &Style::shape(Some(fill), stroke, 1.5));
            y += 34.0;
        } else if e.form == Form::Db {
            y += 12.0;
        }
        for (line, size, bold) in &texts[*i].lines {
            let lh = size * text::LINE_FACTOR;
            let color = if *bold {
                if custom.is_some() { ink } else { theme.accent }
            } else if line.starts_with('[') {
                theme.muted
            } else {
                ink
            };
            canvas.text(
                p.x + p.w / 2.0,
                y + lh / 2.0,
                std::slice::from_ref(line),
                *size,
                color,
                Anchor::Middle,
                *bold,
            );
            y += lh;
        }
    }
    for (at, lines, color) in &rel_labels {
        canvas.edge_label(*at, lines, fs - 1.0, *color, theme.background);
    }
    if let Some(title) = &m.title {
        canvas.text(
            total_w / 2.0,
            title_h / 2.0,
            &text::lines(title),
            fs * 1.2,
            theme.accent,
            Anchor::Middle,
            true,
        );
    }
    Ok(finish(
        canvas,
        Pt::new(0.0, 0.0),
        Pt::new(total_w, title_h + total_h),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        parse(&Source::parse(text)).expect("diagram")
    }

    #[test]
    fn parses_arguments_with_quotes_commas_and_named() {
        let (pos, named) = arguments("a, \"Text, s čárkou\", $bgColor=\"red\"");
        assert_eq!(pos, ["a", "Text, s čárkou"]);
        assert_eq!(named["bgColor"], "red");
    }

    #[test]
    fn parses_elements_roles_and_relations() {
        let m = model(
            "C4Context\ntitle Kontext\nPerson(u, \"Uživatel\")\nSystem_Ext(nc, \"Nextcloud\", \"Sync\")\nSystemDb(db, \"DB\")\nRel(u, nc, \"WebDAV\", \"HTTPS\")\nBiRel(u, db, \"x\")",
        );
        assert_eq!(m.title.as_deref(), Some("Kontext"));
        assert_eq!(m.elements.len(), 3);
        assert!(m.elements[1].external && m.elements[1].role == Role::System);
        assert_eq!(m.elements[2].form, Form::Db);
        assert_eq!(m.rels.len(), 2);
        assert_eq!(m.rels[0].tech, "HTTPS");
        assert!(m.rels[1].both);
    }

    #[test]
    fn parses_nested_boundaries_with_brace_on_next_line() {
        let m = model(
            "C4Container\nSystem_Boundary(s, \"Samar\") {\nContainer(a, \"app\", \"Rust\")\nContainerDb(d, \"idx\", \"SQLite\")\n}\nBoundary(b, \"Cizí\")\n{\nContainer(c, \"x\", \"y\")\n}\nPerson(p, \"P\")",
        );
        assert_eq!(m.boundaries.len(), 2);
        assert_eq!(m.children[0].len(), 2);
        assert_eq!(m.children[1].len(), 1);
        assert_eq!(m.root.len(), 3);
        assert_eq!(m.boundaries[0].kind, "SYSTEM");
    }

    #[test]
    fn layout_config_changes_row_size() {
        let m = model(
            "C4Context\nUpdateLayoutConfig($c4ShapeInRow=\"2\", $c4BoundaryInRow=\"1\")\nPerson(a, \"A\")",
        );
        assert_eq!((m.shapes_in_row, m.boundaries_in_row), (2, 1));
    }

    #[test]
    fn renders_the_fixture_context() {
        let d = render(
            &Source::parse("C4Context\n    title Kontext Samaru\n    Person(user, \"Uživatel\")\n    System(samar, \"Samar\", \"Poznámky v Markdownu\")\n    System_Ext(nc, \"Nextcloud\", \"Synchronizace\")\n    Rel(user, samar, \"Píše poznámky\")\n    Rel(samar, nc, \"WebDAV\")"),
            &Theme::amoled(),
        )
        .expect("diagram");
        for word in [
            "Kontext Samaru",
            "Uživatel",
            "Samar",
            "Nextcloud",
            "WebDAV",
            "Software System",
        ] {
            assert!(d.svg.contains(word), "{word}");
        }
    }

    #[test]
    fn renders_container_with_boundary_and_db() {
        let d = render(
            &Source::parse("C4Container\nSystem_Boundary(s, \"Samar\") {\nContainer(app, \"samar-app\", \"Rust, Iced\")\nContainerDb(db, \"index.sqlite\", \"SQLite\")\n}\nRel(app, db, \"čte/zapisuje\")"),
            &Theme::amoled(),
        )
        .expect("diagram");
        assert!(
            d.svg.contains("[SYSTEM]")
                && d.svg.contains("Container: SQLite")
                && d.svg.contains("čte/zapisuje")
        );
    }
}
