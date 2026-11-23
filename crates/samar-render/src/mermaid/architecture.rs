//! `architecture-beta`: skupiny, služby s ikonami (`cloud`, `database`, `disk`, `internet`,
//! `server`), křižovatky a hrany mezi stranami `L`/`R`/`T`/`B`. Služby se rozmístí do mřížky
//! podle směrů hran (`a:R -- L:b` = `b` je vpravo od `a`).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::source::Source;
use super::svg::{Anchor, Canvas, Head, Pt, Rgb, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    L,
    R,
    T,
    B,
}

impl Side {
    fn parse(c: &str) -> Option<Self> {
        match c {
            "L" => Some(Self::L),
            "R" => Some(Self::R),
            "T" => Some(Self::T),
            "B" => Some(Self::B),
            _ => None,
        }
    }

    /// Posun buňky mřížky ve směru strany.
    fn step(self) -> (i32, i32) {
        match self {
            Self::L => (-1, 0),
            Self::R => (1, 0),
            Self::T => (0, -1),
            Self::B => (0, 1),
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::L | Self::R)
    }
}

#[derive(Debug, Clone)]
struct Node {
    id: String,
    icon: String,
    label: String,
    parent: Option<usize>,
    junction: bool,
}

#[derive(Debug, Clone)]
struct Group {
    id: String,
    icon: String,
    label: String,
    parent: Option<usize>,
}

#[derive(Debug, Clone)]
struct Edge {
    from: usize,
    from_side: Side,
    from_group: bool,
    to: usize,
    to_side: Side,
    to_group: bool,
    arrow_from: bool,
    arrow_to: bool,
}

#[derive(Debug, Default)]
struct Model {
    nodes: Vec<Node>,
    groups: Vec<Group>,
    edges: Vec<Edge>,
}

static DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(group|service)\s+([\w-]+)(?:\(([^)]*)\))?(?:\[([^\]]*)\])?(?:\s+in\s+([\w-]+))?$",
    )
    .expect("platný regulární výraz")
});
static JUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^junction\s+([\w-]+)(?:\s+in\s+([\w-]+))?$").expect("platný regulární výraz")
});
static EDGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([\w-]+)(\{group\})?:([LRTB])\s*(<)?--(>)?\s*([LRTB]):([\w-]+)(\{group\})?$")
        .expect("platný regulární výraz")
});

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model::default();
    let mut pending_parents: Vec<(bool, usize, String)> = Vec::new();
    for line in source.body() {
        let line = line.trim();
        if let Some(c) = DECL.captures(line) {
            let icon = c.get(3).map_or(String::new(), |v| v.as_str().to_owned());
            let label = c
                .get(4)
                .map_or_else(|| c[2].to_owned(), |v| text::unquote(v.as_str()));
            if let Some(parent) = c.get(5) {
                pending_parents.push((
                    &c[1] == "group",
                    if &c[1] == "group" {
                        m.groups.len()
                    } else {
                        m.nodes.len()
                    },
                    parent.as_str().to_owned(),
                ));
            }
            if &c[1] == "group" {
                m.groups.push(Group {
                    id: c[2].to_owned(),
                    icon,
                    label,
                    parent: None,
                });
            } else {
                m.nodes.push(Node {
                    id: c[2].to_owned(),
                    icon,
                    label,
                    parent: None,
                    junction: false,
                });
            }
        } else if let Some(c) = JUNCTION.captures(line) {
            if let Some(parent) = c.get(2) {
                pending_parents.push((false, m.nodes.len(), parent.as_str().to_owned()));
            }
            m.nodes.push(Node {
                id: c[1].to_owned(),
                icon: String::new(),
                label: String::new(),
                parent: None,
                junction: true,
            });
        }
    }
    for (is_group, index, parent) in pending_parents {
        let parent = m.groups.iter().position(|g| g.id == parent);
        if is_group {
            // Skupina nesmí být vlastním předkem (cyklus by zacyklil výpočet hloubky).
            let mut up = parent;
            let mut steps = 0;
            while let Some(p) = up {
                if p == index || steps > m.groups.len() {
                    up = Some(usize::MAX);
                    break;
                }
                up = m.groups[p].parent;
                steps += 1;
            }
            if up == Some(usize::MAX) {
                continue;
            }
            m.groups[index].parent = parent;
        } else {
            m.nodes[index].parent = parent;
        }
    }
    for line in source.body() {
        let Some(c) = EDGE.captures(line.trim()) else {
            continue;
        };
        let find = |id: &str, group: bool| -> Option<usize> {
            if group {
                // Hrana ke skupině se kreslí k jejímu obdélníku; pro rozmístění stačí první člen.
                let g = m.groups.iter().position(|g| g.id == id)?;
                m.nodes.iter().position(|n| n.parent == Some(g))
            } else {
                m.nodes.iter().position(|n| n.id == id)
            }
        };
        let (Some(from), Some(to)) = (
            find(&c[1], c.get(2).is_some()),
            find(&c[7], c.get(8).is_some()),
        ) else {
            continue;
        };
        let (Some(from_side), Some(to_side)) = (Side::parse(&c[3]), Side::parse(&c[6])) else {
            continue;
        };
        m.edges.push(Edge {
            from,
            from_side,
            from_group: c.get(2).is_some(),
            to,
            to_side,
            to_group: c.get(8).is_some(),
            arrow_from: c.get(4).is_some(),
            arrow_to: c.get(5).is_some(),
        });
    }
    if m.nodes.is_empty() {
        return Err(MermaidError::Syntax("diagram nemá žádné služby".to_owned()));
    }
    Ok(m)
}

/// Rozmístí uzly do buněk mřížky podle směrů hran.
fn grid(m: &Model) -> Vec<(i32, i32)> {
    let n = m.nodes.len();
    let mut cell: Vec<Option<(i32, i32)>> = vec![None; n];
    let mut taken: HashMap<(i32, i32), usize> = HashMap::new();
    let free = |taken: &HashMap<(i32, i32), usize>, mut at: (i32, i32), step: (i32, i32)| {
        while taken.contains_key(&at) {
            at = (at.0 + step.0, at.1 + step.1);
        }
        at
    };
    for root in 0..n {
        if cell[root].is_some() {
            continue;
        }
        let right = taken.keys().map(|c| c.0).max().map_or(0, |x| x + 2);
        let start = free(&taken, (right, 0), (0, 1));
        cell[root] = Some(start);
        taken.insert(start, root);
        let mut queue = vec![root];
        let mut head = 0;
        while head < queue.len() {
            let u = queue[head];
            head += 1;
            for e in &m.edges {
                let (known, other, step) = if e.from == u && cell[e.to].is_none() {
                    (u, e.to, e.from_side.step())
                } else if e.to == u && cell[e.from].is_none() {
                    (u, e.from, e.to_side.step())
                } else {
                    continue;
                };
                let Some(base) = cell[known] else { continue };
                let at = free(&taken, (base.0 + step.0, base.1 + step.1), step);
                cell[other] = Some(at);
                taken.insert(at, other);
                queue.push(other);
            }
        }
    }
    cell.into_iter().map(|c| c.unwrap_or((0, 0))).collect()
}

const ICON: f32 = 76.0;
const PITCH: f32 = 168.0;
const GROUP_PAD: f32 = 26.0;

#[derive(Debug, Clone, Copy)]
struct Box_ {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Box_ {
    fn union(self, o: Self) -> Self {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Self {
            x,
            y,
            w: (self.x + self.w).max(o.x + o.w) - x,
            h: (self.y + self.h).max(o.y + o.h) - y,
        }
    }
}

/// Ikona uvnitř čtverce o hraně `size` se středem `c`.
fn glyph(canvas: &mut Canvas, icon: &str, label: &str, c: Pt, size: f32, ink: Rgb, bg: Rgb) {
    let k = size / ICON;
    let line = Style::line(ink, 2.0 * k.max(0.6));
    let p = |dx: f32, dy: f32| Pt::new(c.x + dx * k, c.y + dy * k);
    match icon {
        "database" => {
            let (rx, ry) = (20.0 * k, 7.0 * k);
            let d = format!(
                "M{},{} A{rx},{ry} 0 0 1 {},{} L{},{} A{rx},{ry} 0 0 1 {},{} Z",
                p(-20.0, -18.0).x,
                p(-20.0, -18.0).y,
                p(20.0, -18.0).x,
                p(20.0, -18.0).y,
                p(20.0, 18.0).x,
                p(20.0, 18.0).y,
                p(-20.0, 18.0).x,
                p(-20.0, 18.0).y,
            );
            canvas.path(&d, &line);
            for dy in [-18.0, 0.0] {
                let d = format!(
                    "M{},{} A{rx},{ry} 0 0 0 {},{}",
                    p(-20.0, dy).x,
                    p(-20.0, dy).y,
                    p(20.0, dy).x,
                    p(20.0, dy).y
                );
                canvas.path(&d, &line);
            }
        }
        "server" => {
            for dy in [-22.0f32, -2.0, 18.0] {
                canvas.rect(
                    c.x - 22.0 * k,
                    c.y + dy * k - 0.0,
                    44.0 * k,
                    16.0 * k,
                    3.0 * k,
                    &line,
                );
                let dot = p(-14.0, dy + 8.0);
                canvas.ellipse(dot.x, dot.y, 2.0 * k, 2.0 * k, &Style::filled(ink));
            }
        }
        "disk" => {
            canvas.rect(
                c.x - 22.0 * k,
                c.y - 22.0 * k,
                44.0 * k,
                44.0 * k,
                5.0 * k,
                &line,
            );
            canvas.ellipse(c.x, c.y - 4.0 * k, 11.0 * k, 11.0 * k, &line);
            canvas.line(p(-12.0, 15.0), p(12.0, 15.0), &line);
        }
        "cloud" => {
            let d = format!(
                "M{},{} C{},{} {},{} {},{} C{},{} {},{} {},{} C{},{} {},{} {},{} Z",
                p(-22.0, 14.0).x,
                p(-22.0, 14.0).y,
                p(-34.0, 14.0).x,
                p(-34.0, 14.0).y,
                p(-34.0, -6.0).x,
                p(-34.0, -6.0).y,
                p(-18.0, -6.0).x,
                p(-18.0, -6.0).y,
                p(-18.0, -26.0).x,
                p(-18.0, -26.0).y,
                p(14.0, -30.0).x,
                p(14.0, -30.0).y,
                p(16.0, -8.0).x,
                p(16.0, -8.0).y,
                p(36.0, -10.0).x,
                p(36.0, -10.0).y,
                p(38.0, 14.0).x,
                p(38.0, 14.0).y,
                p(22.0, 14.0).x,
                p(22.0, 14.0).y,
            );
            canvas.path(&d, &line);
        }
        "internet" => {
            canvas.ellipse(c.x, c.y, 22.0 * k, 22.0 * k, &line);
            canvas.ellipse(c.x, c.y, 9.0 * k, 22.0 * k, &line);
            canvas.line(p(-22.0, 0.0), p(22.0, 0.0), &line);
            canvas.line(p(-19.0, -10.0), p(19.0, -10.0), &line);
            canvas.line(p(-19.0, 10.0), p(19.0, 10.0), &line);
        }
        _ => {
            canvas.ellipse(c.x, c.y, 20.0 * k, 20.0 * k, &line);
            let letter: String = label
                .chars()
                .next()
                .map(|ch| ch.to_uppercase().to_string())
                .unwrap_or_default();
            canvas.text(c.x, c.y, &[letter], 22.0 * k, ink, Anchor::Middle, true);
        }
    }
    let _ = bg;
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let cells = grid(&m);
    let (min_x, min_y) = cells
        .iter()
        .fold((i32::MAX, i32::MAX), |a, c| (a.0.min(c.0), a.1.min(c.1)));
    let centers: Vec<Pt> = cells
        .iter()
        .map(|c| {
            Pt::new(
                (c.0 - min_x) as f32 * PITCH + PITCH / 2.0,
                (c.1 - min_y) as f32 * PITCH + PITCH / 2.0 - 12.0,
            )
        })
        .collect();
    let labels: Vec<Vec<String>> = m
        .nodes
        .iter()
        .map(|n| text::wrap(&text::lines(&n.label), fs, false, PITCH - 20.0))
        .collect();
    let icon_box = |i: usize| -> Box_ {
        let c = centers[i];
        if m.nodes[i].junction {
            Box_ {
                x: c.x - 5.0,
                y: c.y - 5.0,
                w: 10.0,
                h: 10.0,
            }
        } else {
            let label_h = labels[i].len() as f32 * fs * text::LINE_FACTOR;
            let label_w = text::block(&labels[i], fs, false).0;
            let w = ICON.max(label_w);
            Box_ {
                x: c.x - w / 2.0,
                y: c.y - ICON / 2.0,
                w,
                h: ICON + 8.0 + label_h,
            }
        }
    };

    // Obdélníky skupin: členové a vnořené skupiny.
    let mut group_boxes: Vec<Option<Box_>> = vec![None; m.groups.len()];
    let mut order: Vec<usize> = (0..m.groups.len()).collect();
    let depth = |mut g: usize| {
        let mut d = 0;
        while let Some(p) = m.groups[g].parent {
            d += 1;
            g = p;
        }
        d
    };
    order.sort_by_key(|&g| std::cmp::Reverse(depth(g)));
    for &g in &order {
        let mut acc: Option<Box_> = None;
        let mut add = |b: Box_| acc = Some(acc.map_or(b, |a| a.union(b)));
        for (i, n) in m.nodes.iter().enumerate() {
            if n.parent == Some(g) {
                add(icon_box(i));
            }
        }
        for (k, other) in m.groups.iter().enumerate() {
            if other.parent == Some(g)
                && let Some(b) = group_boxes[k]
            {
                add(b);
            }
        }
        group_boxes[g] = acc.map(|b| Box_ {
            x: b.x - GROUP_PAD,
            y: b.y - GROUP_PAD - 18.0,
            w: b.w + 2.0 * GROUP_PAD,
            h: b.h + 2.0 * GROUP_PAD + 18.0,
        });
    }

    let mut canvas = Canvas::new();
    let mut bounds = (0..m.nodes.len())
        .map(icon_box)
        .reduce(Box_::union)
        .unwrap_or(Box_ {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        });
    for (g, b) in group_boxes.iter().enumerate() {
        let Some(b) = b else { continue };
        bounds = bounds.union(*b);
        canvas.rect(
            b.x,
            b.y,
            b.w,
            b.h,
            8.0,
            &Style::shape(None, theme.cluster_stroke, 1.6).dashed("7 5"),
        );
        glyph(
            &mut canvas,
            &m.groups[g].icon,
            &m.groups[g].label,
            Pt::new(b.x + 22.0, b.y + 20.0),
            26.0,
            theme.accent,
            theme.background,
        );
        canvas.label(
            b.x + 42.0,
            b.y + 20.0,
            &m.groups[g].label,
            fs,
            theme.text,
            Anchor::Start,
        );
    }

    // Hrany: přístavy na stranách ikon (nebo skupin), kolmé spoje.
    let port = |node: usize, group: bool, side: Side| -> Pt {
        let b = if group {
            m.nodes[node]
                .parent
                .and_then(|g| group_boxes[g])
                .unwrap_or_else(|| icon_box(node))
        } else if m.nodes[node].junction {
            icon_box(node)
        } else {
            let c = centers[node];
            Box_ {
                x: c.x - ICON / 2.0,
                y: c.y - ICON / 2.0,
                w: ICON,
                h: ICON,
            }
        };
        match side {
            Side::L => Pt::new(b.x, b.y + b.h / 2.0),
            Side::R => Pt::new(b.x + b.w, b.y + b.h / 2.0),
            Side::T => Pt::new(b.x + b.w / 2.0, b.y),
            Side::B => Pt::new(b.x + b.w / 2.0, b.y + b.h),
        }
    };
    let mut heads: Vec<(Head, Pt, Pt)> = Vec::new();
    let line = Style::line(theme.line, 2.0);
    for e in &m.edges {
        let (a, b) = (
            port(e.from, e.from_group, e.from_side),
            port(e.to, e.to_group, e.to_side),
        );
        let mut pts = vec![a];
        match (e.from_side.horizontal(), e.to_side.horizontal()) {
            (true, true) if (a.y - b.y).abs() > 1.0 => {
                let mx = (a.x + b.x) / 2.0;
                pts.extend([Pt::new(mx, a.y), Pt::new(mx, b.y)]);
            }
            (false, false) if (a.x - b.x).abs() > 1.0 => {
                let my = (a.y + b.y) / 2.0;
                pts.extend([Pt::new(a.x, my), Pt::new(b.x, my)]);
            }
            (true, false) => pts.push(Pt::new(b.x, a.y)),
            (false, true) => pts.push(Pt::new(a.x, b.y)),
            _ => {}
        }
        pts.push(b);
        let last = pts.len() - 1;
        let (from_pt, to_pt) = (pts[1], pts[last - 1]);
        let tip_to = pts[last];
        let tip_from = pts[0];
        if e.arrow_to {
            pts[last] = tip_to.toward(to_pt, Head::Arrow.len());
        }
        if e.arrow_from {
            pts[0] = tip_from.toward(from_pt, Head::Arrow.len());
        }
        let d: Vec<String> = pts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                format!(
                    "{}{},{}",
                    if i == 0 { "M" } else { "L" },
                    super::svg::num(p.x),
                    super::svg::num(p.y)
                )
            })
            .collect();
        canvas.path(&d.join(" "), &line);
        if e.arrow_to {
            heads.push((Head::Arrow, tip_to, to_pt));
        }
        if e.arrow_from {
            heads.push((Head::Arrow, tip_from, from_pt));
        }
    }
    for (head, tip, from) in heads {
        canvas.head(head, tip, from, theme.line, theme.background);
    }

    for (i, n) in m.nodes.iter().enumerate() {
        let c = centers[i];
        if n.junction {
            canvas.ellipse(c.x, c.y, 5.0, 5.0, &Style::filled(theme.line));
            continue;
        }
        canvas.rect(
            c.x - ICON / 2.0,
            c.y - ICON / 2.0,
            ICON,
            ICON,
            8.0,
            &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.8),
        );
        glyph(
            &mut canvas,
            &n.icon,
            &n.label,
            c,
            ICON,
            theme.accent,
            theme.background,
        );
        canvas.text(
            c.x,
            c.y + ICON / 2.0 + 8.0 + labels[i].len() as f32 * fs * text::LINE_FACTOR / 2.0,
            &labels[i],
            fs,
            theme.text,
            Anchor::Middle,
            false,
        );
    }
    Ok(finish(
        canvas,
        Pt::new(bounds.x, bounds.y),
        Pt::new(bounds.x + bounds.w, bounds.y + bounds.h),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        parse(&Source::parse(text)).expect("diagram")
    }

    #[test]
    fn parses_groups_services_and_edges() {
        let m = model(
            "architecture-beta\ngroup app(cloud)[Samar]\nservice ui(server)[UI] in app\nservice index(database)[Index] in app\nui:R -- L:index\nindex:B --> T:ui",
        );
        assert_eq!(m.groups.len(), 1);
        assert_eq!(m.nodes[0].parent, Some(0));
        assert_eq!(m.nodes[1].icon, "database");
        assert_eq!(m.edges.len(), 2);
        assert!(m.edges[1].arrow_to && !m.edges[1].arrow_from);
        assert_eq!(m.edges[0].from_side, Side::R);
    }

    #[test]
    fn grid_follows_edge_directions() {
        let m = model(
            "architecture-beta\nservice a(server)[A]\nservice b(server)[B]\nservice c(server)[C]\na:R -- L:b\nb:B -- T:c",
        );
        let g = grid(&m);
        assert_eq!((g[1].0 - g[0].0, g[1].1 - g[0].1), (1, 0));
        assert_eq!((g[2].0 - g[1].0, g[2].1 - g[1].1), (0, 1));
    }

    #[test]
    fn colliding_cells_are_pushed_further() {
        let m = model(
            "architecture-beta\nservice a(server)[A]\nservice b(server)[B]\nservice c(server)[C]\na:R -- L:b\na:R -- L:c",
        );
        let g = grid(&m);
        assert_ne!(g[1], g[2]);
    }

    #[test]
    fn renders_the_fixture() {
        let d = render(
            &Source::parse("architecture-beta\n    group app(cloud)[Samar]\n    service ui(server)[UI] in app\n    service index(database)[Index] in app\n    ui:R -- L:index"),
            &Theme::amoled(),
        )
        .expect("diagram");
        assert!(d.svg.contains("Samar") && d.svg.contains(">UI<") && d.svg.contains("Index"));
        assert!(d.width > 200.0);
    }

    #[test]
    fn unknown_icons_fall_back_to_a_letter() {
        let d = render(
            &Source::parse("architecture-beta\nservice x(logos:aws)[Cloud]"),
            &Theme::amoled(),
        )
        .expect("diagram");
        assert!(d.svg.contains(">C<"));
    }
}
