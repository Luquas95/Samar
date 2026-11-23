//! `erDiagram`: entity s atributy (typ, název, klíče PK/FK/UK, komentář) a vztahy s kardinalitou
//! v „crow's foot“ notaci, identifikující (`--`) i neidentifikující (`..`).

use std::sync::LazyLock;

use regex::Regex;

use super::edges::{self, End};
use super::layout::{self, Config, Dir, LayoutEdge, LayoutNode};
use super::source::Source;
use super::svg::{Anchor, Canvas, Outline, Pt, Rgb, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

/// Kardinalita jednoho konce vztahu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Card {
    One,
    ZeroOne,
    Many,
    ZeroMany,
}

#[derive(Debug, Clone, Default)]
struct Attribute {
    kind: String,
    name: String,
    keys: String,
    comment: String,
}

#[derive(Debug, Clone, Default)]
struct Entity {
    id: String,
    label: String,
    attributes: Vec<Attribute>,
}

#[derive(Debug, Clone)]
struct Relation {
    from: usize,
    to: usize,
    from_card: Card,
    to_card: Card,
    dashed: bool,
    label: String,
}

#[derive(Debug, Default)]
struct Model {
    entities: Vec<Entity>,
    relations: Vec<Relation>,
}

static RELATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?P<a>\S+)\s+(?P<l>\|\||\|o|\}o|\}\|)(?P<line>--|\.\.)(?P<r>\|\||o\||o\{|\|\{)\s+(?P<b>\S+)(?:\s*:\s*(?P<label>.*))?$",
    )
    .expect("platný regulární výraz")
});

fn left_card(token: &str) -> Card {
    match token {
        "||" => Card::One,
        "|o" => Card::ZeroOne,
        "}o" => Card::ZeroMany,
        _ => Card::Many,
    }
}

fn right_card(token: &str) -> Card {
    match token {
        "||" => Card::One,
        "o|" => Card::ZeroOne,
        "o{" => Card::ZeroMany,
        _ => Card::Many,
    }
}

impl Model {
    fn entity(&mut self, id: &str) -> usize {
        let id = text::unquote(id);
        if let Some(i) = self.entities.iter().position(|e| e.id == id) {
            return i;
        }
        self.entities.push(Entity {
            label: id.clone(),
            id,
            attributes: Vec::new(),
        });
        self.entities.len() - 1
    }
}

fn parse_attribute(line: &str) -> Option<Attribute> {
    let (before, comment) = match line.find('"') {
        Some(i) => (&line[..i], line[i..].trim().trim_matches('"').to_owned()),
        None => (line, String::new()),
    };
    let mut words = before.split_whitespace();
    let kind = words.next()?.to_owned();
    let name = words.next()?.to_owned();
    let keys = words.collect::<Vec<_>>().join(" ").replace(' ', "");
    Some(Attribute {
        kind,
        name,
        keys,
        comment,
    })
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model::default();
    let mut open: Option<usize> = None;
    for line in source.body() {
        let line = line.trim().trim_end_matches(';');
        if let Some(entity) = open {
            if line == "}" {
                open = None;
            } else if let Some(attr) = parse_attribute(line) {
                m.entities[entity].attributes.push(attr);
            }
            continue;
        }
        if line.starts_with("direction ")
            || line.starts_with("style ")
            || line.starts_with("classDef ")
            || line.starts_with("class ")
        {
            continue;
        }
        if let Some(c) = RELATION.captures(line) {
            let from = m.entity(&c["a"]);
            let to = m.entity(&c["b"]);
            m.relations.push(Relation {
                from,
                to,
                from_card: left_card(&c["l"]),
                to_card: right_card(&c["r"]),
                dashed: &c["line"] == "..",
                label: c
                    .name("label")
                    .map_or(String::new(), |l| text::unquote(l.as_str())),
            });
        } else if let Some(head) = line.strip_suffix('{') {
            let head = head.trim();
            let (id, alias) = match head.split_once('[') {
                Some((id, a)) => (id.trim(), Some(text::unquote(a.trim_end_matches(']')))),
                None => (head, None),
            };
            let i = m.entity(id);
            if let Some(alias) = alias {
                m.entities[i].label = alias;
            }
            open = Some(i);
        } else if !line.is_empty() {
            let (id, alias) = match line.split_once('[') {
                Some((id, a)) => (id.trim(), Some(text::unquote(a.trim_end_matches(']')))),
                None => (line, None),
            };
            if !id.contains(char::is_whitespace) {
                let i = m.entity(id);
                if let Some(alias) = alias {
                    m.entities[i].label = alias;
                }
            }
        }
    }
    if m.entities.is_empty() {
        return Err(MermaidError::Syntax("diagram nemá žádné entity".to_owned()));
    }
    Ok(m)
}

struct Table {
    w: f32,
    h: f32,
    head_h: f32,
    /// Šířky sloupců: typ, název, klíče, komentář.
    cols: [f32; 4],
}

const ROW_PAD: f32 = 10.0;

fn measure_entity(e: &Entity, theme: &Theme) -> Table {
    let fs = theme.font_size;
    let small = fs - 1.0;
    let row = fs * 1.45;
    let (tw, _) = text::block(&text::lines(&e.label), fs, true);
    let mut cols = [0.0f32; 4];
    for a in &e.attributes {
        cols[0] = cols[0].max(text::width(&a.kind, small, false));
        cols[1] = cols[1].max(text::width(&a.name, small, false));
        cols[2] = cols[2].max(text::width(&a.keys, small, true));
        cols[3] = cols[3].max(text::width(&a.comment, small, false));
    }
    let gaps: f32 = cols.iter().filter(|c| **c > 0.0).count().saturating_sub(1) as f32 * 14.0;
    let body_w = cols.iter().sum::<f32>() + gaps;
    let head_h = fs * 1.25 + 16.0;
    let rows = e.attributes.len() as f32 * row + if e.attributes.is_empty() { 0.0 } else { 10.0 };
    Table {
        w: (tw.max(body_w) + 2.0 * ROW_PAD).max(90.0),
        h: head_h + rows,
        head_h,
        cols,
    }
}

/// Značka kardinality u hrany entity: `at` je bod na obrysu, `inward` směr od entity po čáře.
fn marker(canvas: &mut Canvas, card: Card, at: Pt, toward: Pt, color: Rgb, bg: Rgb) {
    let d = at.dist(toward).max(1e-3);
    let u = Pt::new((toward.x - at.x) / d, (toward.y - at.y) / d);
    let n = Pt::new(-u.y, u.x);
    let point = |along: f32, across: f32| {
        Pt::new(
            at.x + u.x * along + n.x * across,
            at.y + u.y * along + n.y * across,
        )
    };
    let line = Style::line(color, 1.5);
    let bar =
        |canvas: &mut Canvas, along: f32| canvas.line(point(along, -6.0), point(along, 6.0), &line);
    let foot = |canvas: &mut Canvas| {
        let apex = point(12.0, 0.0);
        canvas.line(apex, point(0.0, 7.0), &line);
        canvas.line(apex, point(0.0, -7.0), &line);
    };
    let ring = |canvas: &mut Canvas, along: f32| {
        let c = point(along, 0.0);
        canvas.ellipse(c.x, c.y, 4.5, 4.5, &Style::shape(Some(bg), color, 1.5));
    };
    match card {
        Card::One => {
            bar(canvas, 8.0);
            bar(canvas, 13.0);
        }
        Card::ZeroOne => {
            bar(canvas, 8.0);
            ring(canvas, 17.0);
        }
        Card::Many => {
            foot(canvas);
            bar(canvas, 16.0);
        }
        Card::ZeroMany => {
            foot(canvas);
            ring(canvas, 19.0);
        }
    }
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let small = fs - 1.0;
    let tables: Vec<Table> = m
        .entities
        .iter()
        .map(|e| measure_entity(e, theme))
        .collect();
    let nodes: Vec<LayoutNode> = tables
        .iter()
        .map(|t| LayoutNode { w: t.w, h: t.h })
        .collect();
    let edges_in: Vec<LayoutEdge> = m
        .relations
        .iter()
        .map(|r| LayoutEdge {
            from: r.from,
            to: r.to,
            label: (!r.label.is_empty()).then(|| text::block(&text::lines(&r.label), small, false)),
        })
        .collect();
    let placed = layout::layout(
        &nodes,
        &edges_in,
        &Config {
            dir: Dir::TopDown,
            node_sep: 60.0,
            rank_sep: 90.0,
        },
    );
    let ends: Vec<End> = placed
        .centers
        .iter()
        .zip(&tables)
        .map(|(c, t)| End {
            center: *c,
            w: t.w,
            h: t.h,
            outline: Outline::Box,
        })
        .collect();

    let mut canvas = Canvas::new();
    let (mut min, mut max) = (Pt::new(f32::MAX, f32::MAX), Pt::new(f32::MIN, f32::MIN));
    let mut grow = |p: Pt| {
        min = Pt::new(min.x.min(p.x), min.y.min(p.y));
        max = Pt::new(max.x.max(p.x), max.y.max(p.y));
    };
    for (i, r) in m.relations.iter().enumerate() {
        let mut style = Style::line(theme.line, 1.5);
        if r.dashed {
            style = style.dashed("6 4");
        }
        if r.from == r.to {
            let e = &ends[r.from];
            let a = Pt::new(e.center.x + e.w / 2.0, e.center.y - e.h / 4.0);
            let b = Pt::new(e.center.x + e.w / 2.0, e.center.y + e.h / 4.0);
            canvas.curve(
                &[
                    a,
                    Pt::new(a.x + 36.0, a.y - 4.0),
                    Pt::new(b.x + 36.0, b.y + 4.0),
                    b,
                ],
                &style,
            );
            marker(
                &mut canvas,
                r.from_card,
                a,
                Pt::new(a.x + 20.0, a.y - 3.0),
                theme.line,
                theme.background,
            );
            marker(
                &mut canvas,
                r.to_card,
                b,
                Pt::new(b.x + 20.0, b.y + 3.0),
                theme.line,
                theme.background,
            );
            if !r.label.is_empty() {
                canvas.label(
                    a.x + 42.0,
                    e.center.y,
                    &r.label,
                    small,
                    theme.muted,
                    Anchor::Start,
                );
            }
            grow(Pt::new(
                a.x + 44.0 + text::width(&r.label, small, false),
                e.center.y + e.h,
            ));
            continue;
        }
        let Some(pts) = edges::clip(&placed.routes[i], &ends[r.from], &ends[r.to]) else {
            continue;
        };
        canvas.curve(&pts, &style);
        let n = pts.len();
        marker(
            &mut canvas,
            r.from_card,
            pts[0],
            pts[1],
            theme.line,
            theme.background,
        );
        marker(
            &mut canvas,
            r.to_card,
            pts[n - 1],
            pts[n - 2],
            theme.line,
            theme.background,
        );
        if let Some(at) = placed.routes[i].label {
            canvas.edge_label(
                at,
                &text::lines(&r.label),
                small,
                theme.muted,
                theme.background,
            );
        }
        for p in &pts {
            grow(*p);
        }
    }

    for (i, e) in m.entities.iter().enumerate() {
        let t = &tables[i];
        let c = placed.centers[i];
        let (x, y) = (c.x - t.w / 2.0, c.y - t.h / 2.0);
        grow(Pt::new(x, y));
        grow(Pt::new(x + t.w, y + t.h));
        canvas.rect(
            x,
            y,
            t.w,
            t.h,
            2.0,
            &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
        );
        canvas.text(
            c.x,
            y + t.head_h / 2.0,
            &text::lines(&e.label),
            fs,
            theme.accent,
            Anchor::Middle,
            true,
        );
        if e.attributes.is_empty() {
            continue;
        }
        canvas.line(
            Pt::new(x, y + t.head_h),
            Pt::new(x + t.w, y + t.head_h),
            &Style::line(theme.node_stroke, 1.0),
        );
        let row = fs * 1.45;
        let mut offsets = [0.0f32; 4];
        let mut acc = x + ROW_PAD;
        for (k, w) in t.cols.iter().enumerate() {
            offsets[k] = acc;
            if *w > 0.0 {
                acc += w + 14.0;
            }
        }
        for (k, a) in e.attributes.iter().enumerate() {
            let cy = y + t.head_h + 5.0 + row * (k as f32 + 0.5);
            canvas.label(offsets[0], cy, &a.kind, small, theme.muted, Anchor::Start);
            canvas.label(offsets[1], cy, &a.name, small, theme.text, Anchor::Start);
            canvas.text(
                offsets[2],
                cy,
                std::slice::from_ref(&a.keys),
                small,
                theme.accent,
                Anchor::Start,
                true,
            );
            canvas.label(
                offsets[3],
                cy,
                &a.comment,
                small,
                theme.muted,
                Anchor::Start,
            );
        }
    }
    Ok(finish(canvas, min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        parse(&Source::parse(text)).expect("diagram")
    }

    #[test]
    fn parses_relations_with_cardinalities() {
        let m =
            model("erDiagram\nA ||--o{ B : \"má\"\nB }|..|| C : x\nC |o--o| D : y\nD }o--|{ E : z");
        let cards: Vec<(Card, Card, bool)> = m
            .relations
            .iter()
            .map(|r| (r.from_card, r.to_card, r.dashed))
            .collect();
        assert_eq!(
            cards,
            [
                (Card::One, Card::ZeroMany, false),
                (Card::Many, Card::One, true),
                (Card::ZeroOne, Card::ZeroOne, false),
                (Card::ZeroMany, Card::Many, false),
            ]
        );
        assert_eq!(m.relations[0].label, "má");
    }

    #[test]
    fn parses_entity_attributes_with_keys_and_comments() {
        let m =
            model("erDiagram\nFILE {\n int id PK\n string path \"cesta\"\n int owner FK, UK\n}");
        let a = &m.entities[0].attributes;
        assert_eq!(
            (a[0].kind.as_str(), a[0].name.as_str(), a[0].keys.as_str()),
            ("int", "id", "PK")
        );
        assert_eq!(a[1].comment, "cesta");
        assert_eq!(a[2].keys, "FK,UK");
    }

    #[test]
    fn renders_the_fixture() {
        let d = render(
            &Source::parse("erDiagram\n    FILE ||--o{ LINK : \"zdroj\"\n    FILE ||--o{ TAG : \"má\"\n    FILE {\n        int id PK\n        string path\n    }"),
            &Theme::amoled(),
        )
        .expect("diagram");
        for word in ["FILE", "LINK", "TAG", "zdroj", "path", "PK"] {
            assert!(d.svg.contains(word), "{word}");
        }
    }

    #[test]
    fn entity_without_relations_is_still_drawn() {
        assert!(render(&Source::parse("erDiagram\nA"), &Theme::amoled()).is_ok());
    }
}
