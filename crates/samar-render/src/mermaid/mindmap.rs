//! `mindmap`: strom daný odsazením, tvary uzlů (`id[text]`, `id(text)`, `id((text))`,
//! `id{{text}}`, `id))text((`, `id)text(`), kořen uprostřed a větve na obě strany, každá
//! hlavní větev má vlastní barvu.

use super::flowchart::{Shape, draw_shape};
use super::source::Source;
use super::svg::{Anchor, Canvas, Pt, Style};
use super::text;
use super::{Diagram, MAX_NESTING, MermaidError, Theme, finish};

#[derive(Debug, Clone)]
struct Node {
    label: String,
    shape: Shape,
    children: Vec<usize>,
}

#[derive(Debug, Default)]
struct Model {
    nodes: Vec<Node>,
}

/// Tvar a text uzlu: `id((text))` → kruh, `id[text]` → obdélník…; bez závorek je to prostý text.
fn parse_label(raw: &str) -> (String, Shape) {
    let raw = raw.trim();
    let Some(open) = raw.find(['(', '[', '{', ')']) else {
        return (text::unquote(raw), Shape::Round);
    };
    // Tvar má jen uzel, kde závorka následuje hned za id (`id((text))`); `Text (pozn.)` je prostý text.
    if raw[..open].chars().any(char::is_whitespace) {
        return (text::unquote(raw), Shape::Round);
    }
    let body = &raw[open..];
    let pairs: [(&str, &str, Shape); 7] = [
        ("((", "))", Shape::Circle),
        ("))", "((", Shape::Hexagon),
        ("{{", "}}", Shape::Hexagon),
        ("(", ")", Shape::Round),
        (")", "(", Shape::Round),
        ("[", "]", Shape::Rect),
        ("{", "}", Shape::Diamond),
    ];
    for (l, r, shape) in pairs {
        if let Some(inner) = body.strip_prefix(l).and_then(|b| b.strip_suffix(r)) {
            return (text::unquote(inner), shape);
        }
    }
    (text::unquote(raw), Shape::Round)
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model::default();
    // Zásobník (odsazení, index uzlu) cesty od kořene.
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for (line, &indent) in source.body().iter().zip(source.indents.iter().skip(1)) {
        if line.starts_with("::") || line.starts_with("accTitle") || line.starts_with("accDescr") {
            continue;
        }
        let (label, shape) = parse_label(line);
        while stack.last().is_some_and(|&(i, _)| i >= indent) {
            stack.pop();
        }
        if stack.len() >= MAX_NESTING {
            return Err(MermaidError::Syntax(
                "příliš hluboké vnoření mindmapy".to_owned(),
            ));
        }
        m.nodes.push(Node {
            label,
            shape,
            children: Vec::new(),
        });
        let index = m.nodes.len() - 1;
        match stack.last() {
            Some(&(_, parent)) => m.nodes[parent].children.push(index),
            None if index > 0 => {
                // Druhý kořen: přijde jako dítě prvního.
                m.nodes[0].children.push(index);
            }
            None => {}
        }
        stack.push((indent, index));
    }
    if m.nodes.is_empty() {
        return Err(MermaidError::Syntax("mindmap nemá žádné uzly".to_owned()));
    }
    Ok(m)
}

struct Metrics {
    w: Vec<f32>,
    h: Vec<f32>,
    lines: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
struct Placed {
    cx: f32,
    cy: f32,
}

const GAP_X: f32 = 46.0;
const GAP_Y: f32 = 12.0;

struct Layout<'a> {
    m: &'a Model,
    metrics: &'a Metrics,
    heights: Vec<f32>,
}

impl Layout<'_> {
    /// Výška pásu, který potřebuje podstrom (uzel nebo součet potomků).
    fn extent(&self, i: usize) -> f32 {
        let kids = &self.m.nodes[i].children;
        let below: f32 = kids.iter().map(|&k| self.heights[k]).sum::<f32>()
            + kids.len().saturating_sub(1) as f32 * GAP_Y;
        self.metrics.h[i].max(below)
    }

    /// Umístí uzel `i` do pásu od `top` a rekurzivně jeho potomky směrem `dir` (+1 vpravo, −1 vlevo).
    fn place(
        &self,
        i: usize,
        dir: f32,
        edge_x: f32,
        top: f32,
        out: &mut [Option<Placed>],
        parent: &mut Vec<(usize, usize)>,
    ) {
        let band = self.heights[i];
        let w = self.metrics.w[i];
        out[i] = Some(Placed {
            cx: edge_x + dir * w / 2.0,
            cy: top + band / 2.0,
        });
        let kids = &self.m.nodes[i].children;
        let total: f32 = kids.iter().map(|&k| self.heights[k]).sum::<f32>()
            + kids.len().saturating_sub(1) as f32 * GAP_Y;
        let mut y = top + (band - total) / 2.0;
        for &k in kids {
            parent.push((i, k));
            self.place(k, dir, edge_x + dir * (w + GAP_X), y, out, parent);
            y += self.heights[k] + GAP_Y;
        }
    }
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let mut metrics = Metrics {
        w: Vec::new(),
        h: Vec::new(),
        lines: Vec::new(),
    };
    for (i, n) in m.nodes.iter().enumerate() {
        let size = if i == 0 { fs + 2.0 } else { fs };
        let lines = text::wrap(&text::lines(&n.label), size, i == 0, 200.0);
        let (tw, th) = text::block(&lines, size, i == 0);
        let (w, h) = match n.shape {
            Shape::Circle => {
                let d = tw.hypot(th) + 18.0;
                (d.max(60.0), d.max(60.0))
            }
            Shape::Diamond => (2.0 * (tw + 12.0), 2.0 * (th + 8.0)),
            _ => (tw + 28.0, (th + 16.0).max(34.0)),
        };
        metrics.w.push(w);
        metrics.h.push(h);
        metrics.lines.push(lines);
    }
    // Výšky pásů: spodní podstromy první (děti mají vyšší index než rodič).
    let mut layout = Layout {
        m: &m,
        metrics: &metrics,
        heights: vec![0.0; m.nodes.len()],
    };
    for i in (0..m.nodes.len()).rev() {
        layout.heights[i] = layout.extent(i);
    }

    // Hlavní větve rozdělíme na dvě strany tak, aby výšky byly vyrovnané.
    let roots = &m.nodes[0].children;
    let (mut right, mut left): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let (mut hr, mut hl) = (0.0f32, 0.0f32);
    for &k in roots {
        if hr <= hl {
            right.push(k);
            hr += layout.heights[k] + GAP_Y;
        } else {
            left.push(k);
            hl += layout.heights[k] + GAP_Y;
        }
    }
    let mut placed: Vec<Option<Placed>> = vec![None; m.nodes.len()];
    let mut links: Vec<(usize, usize)> = Vec::new();
    let root_w = metrics.w[0];
    for (side, dir) in [(&right, 1.0f32), (&left, -1.0f32)] {
        let total: f32 = side.iter().map(|&k| layout.heights[k]).sum::<f32>()
            + side.len().saturating_sub(1) as f32 * GAP_Y;
        let mut y = -total / 2.0;
        for &k in side {
            links.push((0, k));
            layout.place(
                k,
                dir,
                dir * (root_w / 2.0 + GAP_X),
                y,
                &mut placed,
                &mut links,
            );
            y += layout.heights[k] + GAP_Y;
        }
    }
    placed[0] = Some(Placed { cx: 0.0, cy: 0.0 });

    // Barva větve: podle hlavní větve, ke které uzel patří.
    let mut branch = vec![0usize; m.nodes.len()];
    for (bi, &k) in roots.iter().enumerate() {
        let mut stack = vec![k];
        while let Some(n) = stack.pop() {
            branch[n] = bi + 1;
            stack.extend(&m.nodes[n].children);
        }
    }
    let colors: Vec<_> = (0..=roots.len())
        .map(|b| {
            if b == 0 {
                theme.accent
            } else {
                theme.series(b - 1)
            }
        })
        .collect();

    let mut canvas = Canvas::new();
    let (mut min, mut max) = (Pt::new(f32::MAX, f32::MAX), Pt::new(f32::MIN, f32::MIN));
    for (parent, child) in &links {
        let (Some(p), Some(c)) = (placed[*parent], placed[*child]) else {
            continue;
        };
        let dir = if c.cx >= p.cx { 1.0 } else { -1.0 };
        let a = Pt::new(p.cx + dir * metrics.w[*parent] / 2.0, p.cy);
        let b = Pt::new(c.cx - dir * metrics.w[*child] / 2.0, c.cy);
        let mid = (a.x + b.x) / 2.0;
        // Jedna kubická křivka s vodorovnými tečnami na obou koncích (bez zákrutů).
        let d = format!(
            "M{},{} C{},{} {},{} {},{}",
            a.x, a.y, mid, a.y, mid, b.y, b.x, b.y
        );
        canvas.path(&d, &Style::line(colors[branch[*child]], 2.0));
    }
    for (i, n) in m.nodes.iter().enumerate() {
        let Some(p) = placed[i] else { continue };
        let (w, h) = (metrics.w[i], metrics.h[i]);
        let color = colors[branch[i]];
        let style = Style::shape(Some(theme.node_fill), color, if i == 0 { 2.4 } else { 1.6 });
        draw_shape(
            &mut canvas,
            if i == 0 && n.shape == Shape::Round {
                Shape::Stadium
            } else {
                n.shape
            },
            Pt::new(p.cx, p.cy),
            w,
            h,
            &style,
        );
        canvas.text(
            p.cx,
            p.cy,
            &metrics.lines[i],
            if i == 0 { fs + 2.0 } else { fs },
            theme.text,
            Anchor::Middle,
            i == 0,
        );
        for q in [
            Pt::new(p.cx - w / 2.0, p.cy - h / 2.0),
            Pt::new(p.cx + w / 2.0, p.cy + h / 2.0),
        ] {
            min = Pt::new(min.x.min(q.x), min.y.min(q.y));
            max = Pt::new(max.x.max(q.x), max.y.max(q.y));
        }
    }
    Ok(finish(canvas, min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        parse(&Source::parse(text)).expect("mindmap")
    }

    #[test]
    fn parses_tree_from_indentation_and_shapes() {
        let m = model(
            "mindmap\n  root((Kořen))\n    Větev A\n      List 1\n      List 2\n    id[Větev B]\n      {{Šest}}",
        );
        assert_eq!(m.nodes.len(), 6);
        assert_eq!(m.nodes[0].label, "Kořen");
        assert_eq!(m.nodes[0].shape, Shape::Circle);
        assert_eq!(m.nodes[0].children, [1, 4]);
        assert_eq!(m.nodes[1].children, [2, 3]);
        assert_eq!(m.nodes[4].shape, Shape::Rect);
        assert_eq!(m.nodes[5].shape, Shape::Hexagon);
    }

    #[test]
    fn second_root_becomes_a_child_of_the_first() {
        let m = model("mindmap\nA\nB\nC");
        assert_eq!(m.nodes[0].children, [1, 2]);
    }

    #[test]
    fn very_deep_nesting_is_rejected() {
        let mut text = String::from("mindmap\n");
        for i in 0..30 {
            text.push_str(&format!("{}n{i}\n", " ".repeat(i + 1)));
        }
        assert!(parse(&Source::parse(&text)).is_err());
    }

    #[test]
    fn renders_both_sides_of_the_root() {
        let d = render(
            &Source::parse("mindmap\n  root((Samar))\n    Editor\n      Live Preview\n      Zdroj\n    Renderery\n      Mermaid\n      Matematika\n    Moduly\n    Index"),
            &Theme::amoled(),
        )
        .expect("diagram");
        for word in ["Samar", "Editor", "Live Preview", "Mermaid", "Index"] {
            assert!(d.svg.contains(word), "{word}");
        }
        assert!(d.width > 300.0 && d.height > 120.0);
    }

    #[test]
    fn empty_mindmap_is_an_error() {
        assert!(parse(&Source::parse("mindmap")).is_err());
    }
}
