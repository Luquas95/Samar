//! `classDiagram`: třídy s atributy a metodami, anotace (`<<interface>>`), generika (`~T~`),
//! vztahy (dědičnost, kompozice, agregace, asociace, závislost, realizace) s kardinalitami.

use std::sync::LazyLock;

use regex::Regex;

use super::edges::{self, End};
use super::layout::{self, Config, Dir, LayoutEdge, LayoutNode};
use super::source::Source;
use super::svg::{Anchor, Canvas, Head, Outline, Pt, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone, Default)]
struct Class {
    id: String,
    label: String,
    annotation: Option<String>,
    attributes: Vec<String>,
    methods: Vec<String>,
}

#[derive(Debug, Clone)]
struct Relation {
    from: usize,
    to: usize,
    tail: Head,
    head: Head,
    dashed: bool,
    label: String,
    from_card: String,
    to_card: String,
}

#[derive(Debug, Default)]
struct Model {
    dir: Dir,
    classes: Vec<Class>,
    relations: Vec<Relation>,
}

static RELATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^(?P<a>[^\s"]+?)\s*(?:"(?P<ca>[^"]*)"\s*)?(?P<rel>(?:<\|\||<\||\*|o|<)?(?:--|\.\.)(?:\|>|\*|o|>)?)\s*(?:"(?P<cb>[^"]*)"\s*)?(?P<b>[^\s:]+)(?:\s*:\s*(?P<label>.*))?$"#,
    )
    .expect("platný regulární výraz")
});
static GENERIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"~([^~]*)~").expect("platný regulární výraz"));

fn generics(text: &str) -> String {
    GENERIC.replace_all(text, "<$1>").into_owned()
}

fn marker(token: &str, tail_side: bool) -> Head {
    match token {
        "<|" | "|>" => Head::Triangle,
        "*" => Head::Diamond,
        "o" => Head::DiamondHollow,
        "<" | ">" => Head::Open,
        _ => {
            let _ = tail_side;
            Head::None
        }
    }
}

impl Model {
    fn class(&mut self, id: &str) -> usize {
        let (name, generic) = match id.split_once('~') {
            Some((name, rest)) => (name, Some(rest.trim_end_matches('~'))),
            None => (id, None),
        };
        let name = name.trim().trim_matches('`');
        if let Some(i) = self.classes.iter().position(|c| c.id == name) {
            return i;
        }
        let label = match generic {
            Some(g) => format!("{name}<{g}>"),
            None => name.to_owned(),
        };
        self.classes.push(Class {
            id: name.to_owned(),
            label,
            ..Class::default()
        });
        self.classes.len() - 1
    }

    fn member(&mut self, class: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if let Some(annotation) = text.strip_prefix("<<").and_then(|t| t.strip_suffix(">>")) {
            self.classes[class].annotation = Some(annotation.trim().to_owned());
            return;
        }
        let shown = generics(text);
        if text.contains('(') {
            self.classes[class].methods.push(shown);
        } else {
            self.classes[class].attributes.push(shown);
        }
    }
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model::default();
    let mut open: Option<usize> = None;
    let mut namespaces = 0usize;
    for line in source.body() {
        let line = line.trim().trim_end_matches(';');
        if let Some(class) = open {
            if line == "}" {
                open = None;
            } else {
                m.member(class, line);
            }
            continue;
        }
        if line == "}" {
            namespaces = namespaces.saturating_sub(1);
            continue;
        }
        if let Some(rest) = line.strip_prefix("direction ") {
            m.dir = Dir::parse(rest).unwrap_or_default();
        } else if line.starts_with("namespace ") {
            namespaces += 1;
        } else if let Some(rest) = line.strip_prefix("class ") {
            let (head, body) = match rest.split_once('{') {
                Some((head, body)) => (head.trim(), Some(body)),
                None => (rest.trim(), None),
            };
            // `class A["Popisek"]`
            let (id, label) = match head.split_once('[') {
                Some((id, l)) => (id.trim(), Some(text::unquote(l.trim_end_matches(']')))),
                None => (head, None),
            };
            let i = m.class(id);
            if let Some(label) = label {
                m.classes[i].label = label;
            }
            if let Some(body) = body {
                let body = body.trim();
                if let Some(inline) = body.strip_suffix('}') {
                    for part in inline.split(';') {
                        m.member(i, part);
                    }
                } else {
                    open = Some(i);
                    m.member(i, body);
                }
            }
        } else if let Some(rest) = line.strip_prefix("<<")
            && let Some((annotation, id)) = rest.split_once(">>")
        {
            let i = m.class(id.trim());
            m.classes[i].annotation = Some(annotation.trim().to_owned());
        } else if line.starts_with("note")
            || line.starts_with("style ")
            || line.starts_with("cssClass ")
            || line.starts_with("click ")
            || line.starts_with("link ")
            || line.starts_with("callback ")
        {
            // poznámky a styly se zatím nekreslí
        } else if let Some(c) = RELATION.captures(line) {
            let from = m.class(&c["a"]);
            let to = m.class(&c["b"]);
            let rel = &c["rel"];
            let dashed = rel.contains("..");
            let (left, right) = rel
                .split_once(if dashed { ".." } else { "--" })
                .unwrap_or((rel, ""));
            m.relations.push(Relation {
                from,
                to,
                tail: marker(left, true),
                head: marker(right, false),
                dashed,
                label: c
                    .name("label")
                    .map_or(String::new(), |l| l.as_str().trim().to_owned()),
                from_card: c
                    .name("ca")
                    .map_or(String::new(), |l| l.as_str().to_owned()),
                to_card: c
                    .name("cb")
                    .map_or(String::new(), |l| l.as_str().to_owned()),
            });
        } else if let Some((id, member)) = line.split_once(':') {
            let i = m.class(id.trim());
            m.member(i, member);
        } else if !line.is_empty() && !line.contains(char::is_whitespace) {
            m.class(line);
        }
    }
    if m.classes.is_empty() {
        return Err(MermaidError::Syntax("diagram nemá žádné třídy".to_owned()));
    }
    Ok(m)
}

struct Boxed {
    w: f32,
    h: f32,
    head_h: f32,
    attr_h: f32,
    title: Vec<String>,
}

const PAD: f32 = 10.0;

fn measure_class(c: &Class, theme: &Theme) -> Boxed {
    let fs = theme.font_size;
    let row = fs * 1.4;
    let title = text::lines(&c.label);
    let (tw, th) = text::block(&title, fs, true);
    let ann_h = if c.annotation.is_some() {
        (fs - 2.0) * 1.3
    } else {
        0.0
    };
    let head_h = th + ann_h + 14.0;
    let widest = c
        .attributes
        .iter()
        .chain(&c.methods)
        .map(|m| text::width(m, fs - 1.0, false))
        .fold(0.0, f32::max)
        .max(
            c.annotation
                .as_ref()
                .map_or(0.0, |a| text::width(&format!("«{a}»"), fs - 2.0, false)),
        );
    let attr_h = (c.attributes.len() as f32 * row).max(8.0) + 8.0;
    let meth_h = (c.methods.len() as f32 * row).max(8.0) + 8.0;
    Boxed {
        w: (tw.max(widest) + 2.0 * PAD).max(80.0),
        h: head_h + attr_h + meth_h,
        head_h,
        attr_h,
        title,
    }
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let small = (fs - 1.0).max(8.0);
    let boxes: Vec<Boxed> = m.classes.iter().map(|c| measure_class(c, theme)).collect();
    let nodes: Vec<LayoutNode> = boxes
        .iter()
        .map(|b| LayoutNode { w: b.w, h: b.h })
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
            dir: m.dir,
            node_sep: 50.0,
            rank_sep: 70.0,
        },
    );

    let mut canvas = Canvas::new();
    let (mut min, mut max) = (Pt::new(f32::MAX, f32::MAX), Pt::new(f32::MIN, f32::MIN));
    let mut grow = |p: Pt| {
        min = Pt::new(min.x.min(p.x), min.y.min(p.y));
        max = Pt::new(max.x.max(p.x), max.y.max(p.y));
    };

    let ends: Vec<End> = placed
        .centers
        .iter()
        .zip(&boxes)
        .map(|(c, b)| End {
            center: *c,
            w: b.w,
            h: b.h,
            outline: Outline::Box,
        })
        .collect();
    for (i, r) in m.relations.iter().enumerate() {
        let mut style = Style::line(theme.line, 1.5);
        if r.dashed {
            style = style.dashed("5 4");
        }
        if r.from == r.to {
            let e = &ends[r.from];
            let a = Pt::new(e.center.x + e.w / 2.0, e.center.y - e.h / 4.0);
            let b = Pt::new(e.center.x + e.w / 2.0, e.center.y + e.h / 4.0);
            canvas.curve(
                &[
                    a,
                    Pt::new(a.x + 30.0, a.y - 4.0),
                    Pt::new(b.x + 30.0, b.y + 4.0),
                    b,
                ],
                &style,
            );
            canvas.head(
                r.head,
                b,
                Pt::new(b.x + 10.0, b.y + 3.0),
                theme.line,
                theme.background,
            );
            grow(Pt::new(a.x + 36.0, e.center.y + e.h));
            continue;
        }
        let Some(drawn) = edges::draw(
            &mut canvas,
            &placed.routes[i],
            &ends[r.from],
            &ends[r.to],
            &style,
            r.tail,
            r.head,
            theme.line,
            theme.background,
        ) else {
            continue;
        };
        if let Some(at) = placed.routes[i].label {
            canvas.edge_label(
                at,
                &text::lines(&r.label),
                small,
                theme.muted,
                theme.background,
            );
        }
        let n = drawn.points.len();
        for (text_card, base, next) in [
            (&r.from_card, drawn.start, drawn.points[1]),
            (&r.to_card, drawn.end, drawn.points[n - 2]),
        ] {
            if !text_card.is_empty() {
                let at = edges::beside(base, next, 14.0, 10.0);
                canvas.label(at.x, at.y, text_card, small, theme.muted, Anchor::Middle);
            }
        }
        for p in &drawn.points {
            grow(*p);
        }
    }

    for (i, class) in m.classes.iter().enumerate() {
        let b = &boxes[i];
        let c = placed.centers[i];
        let (x, y) = (c.x - b.w / 2.0, c.y - b.h / 2.0);
        grow(Pt::new(x, y));
        grow(Pt::new(x + b.w, y + b.h));
        canvas.rect(
            x,
            y,
            b.w,
            b.h,
            2.0,
            &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
        );
        let mut ty = y + 7.0;
        if let Some(a) = &class.annotation {
            canvas.label(
                c.x,
                ty + (fs - 2.0) * 0.65,
                &format!("«{a}»"),
                fs - 2.0,
                theme.muted,
                Anchor::Middle,
            );
            ty += (fs - 2.0) * 1.3;
        }
        canvas.text(
            c.x,
            ty + (b.head_h - (ty - y) - 7.0) / 2.0,
            &b.title,
            fs,
            theme.accent,
            Anchor::Middle,
            true,
        );
        let div = Style::line(theme.node_stroke, 1.0);
        let y1 = y + b.head_h;
        let y2 = y1 + b.attr_h;
        canvas.line(Pt::new(x, y1), Pt::new(x + b.w, y1), &div);
        canvas.line(Pt::new(x, y2), Pt::new(x + b.w, y2), &div);
        let row = fs * 1.4;
        for (k, a) in class.attributes.iter().enumerate() {
            canvas.label(
                x + PAD,
                y1 + 4.0 + row * (k as f32 + 0.5),
                a,
                fs - 1.0,
                theme.text,
                Anchor::Start,
            );
        }
        for (k, a) in class.methods.iter().enumerate() {
            canvas.label(
                x + PAD,
                y2 + 4.0 + row * (k as f32 + 0.5),
                a,
                fs - 1.0,
                theme.text,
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
    fn parses_relations_and_markers() {
        let m = model(
            "classDiagram\nAnimal <|-- Duck\nA *-- B\nC o-- D\nE --> F\nG ..> H\nI ..|> J\nK -- L : label\nVault \"1\" --> \"*\" Note : obsahuje",
        );
        let r = &m.relations;
        assert_eq!(
            (r[0].tail, r[0].head, r[0].dashed),
            (Head::Triangle, Head::None, false)
        );
        assert_eq!(r[1].tail, Head::Diamond);
        assert_eq!(r[2].tail, Head::DiamondHollow);
        assert_eq!(r[3].head, Head::Open);
        assert!(r[4].dashed && r[4].head == Head::Open);
        assert!(r[5].dashed && r[5].head == Head::Triangle);
        assert_eq!(r[6].label, "label");
        assert_eq!(
            (
                r[7].from_card.as_str(),
                r[7].to_card.as_str(),
                r[7].label.as_str()
            ),
            ("1", "*", "obsahuje")
        );
    }

    #[test]
    fn parses_class_bodies_members_and_annotations() {
        let m = model(
            "classDiagram\nclass Vault {\n  +PathBuf root\n  +open(path) Vault\n}\nclass Note\nNote : +String title\nNote : +Vec~Tag~ tags\n<<interface>> Note\nclass Box~T~",
        );
        assert_eq!(m.classes[0].attributes, ["+PathBuf root"]);
        assert_eq!(m.classes[0].methods, ["+open(path) Vault"]);
        assert_eq!(m.classes[1].attributes, ["+String title", "+Vec<Tag> tags"]);
        assert_eq!(m.classes[1].annotation.as_deref(), Some("interface"));
        assert_eq!(m.classes[2].label, "Box<T>");
    }

    #[test]
    fn relation_creates_missing_classes() {
        let m = model("classDiagram\nA --> B");
        assert_eq!(m.classes.len(), 2);
    }

    #[test]
    fn renders_the_fixture() {
        let d = render(
            &Source::parse("classDiagram\n    class Vault {\n        +PathBuf root\n        +open(path) Vault\n    }\n    class Note {\n        +String title\n        +Vec~Tag~ tags\n    }\n    Vault \"1\" --> \"*\" Note : obsahuje"),
            &Theme::amoled(),
        )
        .expect("diagram");
        assert!(
            d.svg.contains("Vault")
                && d.svg.contains("Vec&lt;Tag&gt; tags")
                && d.svg.contains("obsahuje")
        );
        assert!(
            d.width > 100.0 && d.height > 150.0,
            "{}x{}",
            d.width,
            d.height
        );
    }
}
