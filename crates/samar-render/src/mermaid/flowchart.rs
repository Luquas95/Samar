//! `flowchart` / `graph`: uzly všech běžných tvarů, hrany se šipkami a popisky, podgrafy,
//! `classDef`, `class`, `style`, `linkStyle`. Rozložení dělá `layout` (Sugiyama).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::layout::{self, Config, Dir, LayoutEdge, LayoutNode};
use super::source::{Source, UserStyle, comma_list};
use super::svg::{Anchor, Canvas, Head, Outline, Pt, Rgb, Style, exit_point};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

/// Tvar uzlu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Rect,
    Round,
    Stadium,
    Subroutine,
    Cylinder,
    Circle,
    DoubleCircle,
    Diamond,
    Hexagon,
    /// `[/text/]`
    LeanRight,
    /// `[\text\]`
    LeanLeft,
    /// `[/text\]`: užší nahoře.
    Trapezoid,
    /// `[\text/]`: užší dole.
    TrapezoidInverted,
    Asymmetric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Normal,
    Thick,
    Dotted,
    Invisible,
}

#[derive(Debug, Clone)]
struct NodeDef {
    id: String,
    label: Option<String>,
    shape: Shape,
    classes: Vec<String>,
    style: UserStyle,
    sub: Option<usize>,
}

#[derive(Debug, Clone)]
struct LinkDef {
    from: usize,
    to: usize,
    label: String,
    line: Line,
    head: Head,
    tail: Head,
}

#[derive(Debug, Clone)]
struct Sub {
    title: String,
    members: Vec<usize>,
    children: Vec<usize>,
    parent: Option<usize>,
}

#[derive(Debug, Default)]
struct Graph {
    dir: Dir,
    nodes: Vec<NodeDef>,
    index: HashMap<String, usize>,
    links: Vec<LinkDef>,
    subs: Vec<Sub>,
    class_defs: HashMap<String, UserStyle>,
    link_styles: Vec<(Option<Vec<usize>>, UserStyle)>,
    /// První nečitelný zápis; diagram s chybou se nevykreslí a zůstane jako kód (#131).
    error: Option<String>,
}

static LINK_PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([<xo])?(?:(-{2,})([>xo])?|(={2,})([>xo])?|(-\.+-)(>)?|(~~~))")
        .expect("platný regulární výraz")
});
static LINK_TEXT_NORMAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([<xo])?--\s+(.+?)\s+(-{2,})([>xo])?").expect("platný regulární výraz")
});
static LINK_TEXT_THICK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([<xo])?==\s+(.+?)\s+(={2,})([>xo])?").expect("platný regulární výraz")
});
static LINK_TEXT_DOTTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([<xo])?-\.\s+(.+?)\s+(\.+-)(>)?").expect("platný regulární výraz")
});

fn head_of(mark: Option<&str>) -> Head {
    match mark {
        Some(">" | "<") => Head::Arrow,
        Some("x") => Head::Cross,
        Some("o") => Head::Circle,
        _ => Head::None,
    }
}

/// Výsledek čtení hrany: popis, čára, hroty a zbytek vstupu.
struct ParsedLink<'a> {
    label: String,
    line: Line,
    tail: Head,
    head: Head,
    rest: &'a str,
}

fn parse_link(input: &str) -> Option<ParsedLink<'_>> {
    let text_forms: [(&LazyLock<Regex>, Line); 3] = [
        (&LINK_TEXT_NORMAL, Line::Normal),
        (&LINK_TEXT_THICK, Line::Thick),
        (&LINK_TEXT_DOTTED, Line::Dotted),
    ];
    for (re, line) in text_forms {
        if let Some(c) = re.captures(input) {
            let all = c.get(0)?;
            return Some(ParsedLink {
                label: text::unquote(c.get(2)?.as_str()),
                line,
                tail: head_of(c.get(1).map(|m| m.as_str())),
                head: head_of(c.get(4).map(|m| m.as_str())),
                rest: &input[all.end()..],
            });
        }
    }
    let c = LINK_PLAIN.captures(input)?;
    let all = c.get(0)?;
    let tail = head_of(c.get(1).map(|m| m.as_str()));
    let (line, head) = if c.get(2).is_some() {
        (Line::Normal, head_of(c.get(3).map(|m| m.as_str())))
    } else if c.get(4).is_some() {
        (Line::Thick, head_of(c.get(5).map(|m| m.as_str())))
    } else if c.get(6).is_some() {
        (Line::Dotted, head_of(c.get(7).map(|m| m.as_str())))
    } else {
        (Line::Invisible, Head::None)
    };
    let mut rest = &input[all.end()..];
    let mut label = String::new();
    let trimmed = rest.trim_start();
    if let Some(after) = trimmed.strip_prefix('|')
        && let Some(end) = after.find('|')
    {
        label = text::unquote(&after[..end]);
        rest = &after[end + 1..];
    }
    Some(ParsedLink {
        label,
        line,
        tail,
        head,
        rest,
    })
}

/// Otevírač tvaru: text otevírače, zavírače a tvar podle zavírače.
const OPENERS: [(&str, &[(&str, Shape)]); 12] = [
    ("(((", &[(")))", Shape::DoubleCircle)]),
    ("((", &[("))", Shape::Circle)]),
    ("([", &[("])", Shape::Stadium)]),
    ("(", &[(")", Shape::Round)]),
    ("[[", &[("]]", Shape::Subroutine)]),
    ("[(", &[(")]", Shape::Cylinder)]),
    ("[/", &[("/]", Shape::LeanRight), ("\\]", Shape::Trapezoid)]),
    (
        "[\\",
        &[("\\]", Shape::LeanLeft), ("/]", Shape::TrapezoidInverted)],
    ),
    ("[", &[("]", Shape::Rect)]),
    ("{{", &[("}}", Shape::Hexagon)]),
    ("{", &[("}", Shape::Diamond)]),
    (">", &[("]", Shape::Asymmetric)]),
];

/// Přečte text uzlu po zavírač; vrací text, tvar a počet spotřebovaných bajtů.
fn read_shape(rest: &str) -> Option<(String, Shape, usize)> {
    for (open, closers) in OPENERS {
        let Some(body) = rest.strip_prefix(open) else {
            continue;
        };
        let (content, tail_start) = if let Some(quoted) = body.trim_start().strip_prefix('"') {
            let end = quoted.find('"')?;
            let after = &quoted[end + 1..];
            let skipped = after.len() - after.trim_start().len();
            let offset = body.len() - after.len() + skipped;
            (quoted[..end].to_owned(), offset)
        } else {
            let (idx, _) = closers
                .iter()
                .filter_map(|(c, shape)| body.find(c).map(|i| (i, *shape)))
                .min_by_key(|(i, _)| *i)?;
            (body[..idx].to_owned(), idx)
        };
        let tail = &body[tail_start..];
        for (closer, shape) in closers {
            if tail.starts_with(closer) {
                let used = open.len() + tail_start + closer.len();
                return Some((text::unquote(&content), *shape, used));
            }
        }
    }
    None
}

fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || (c as u32) > 127
}

/// Přečte identifikátor uzlu (spojovník jen uvnitř slova, aby se nepletl se šipkou).
fn read_id(input: &str) -> usize {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut end = 0;
    let mut i = 0;
    while i < chars.len() {
        let (pos, c) = chars[i];
        if is_id_char(c) {
            end = pos + c.len_utf8();
            i += 1;
        } else if c == '-' && i > 0 && chars.get(i + 1).is_some_and(|(_, n)| is_id_char(*n)) {
            i += 1;
        } else {
            break;
        }
    }
    end
}

impl Graph {
    fn node(&mut self, id: &str, current: Option<usize>) -> usize {
        let index = match self.index.get(id) {
            Some(&i) => i,
            None => {
                self.nodes.push(NodeDef {
                    id: id.to_owned(),
                    label: None,
                    shape: Shape::Rect,
                    classes: Vec::new(),
                    style: UserStyle::default(),
                    sub: None,
                });
                self.index.insert(id.to_owned(), self.nodes.len() - 1);
                self.nodes.len() - 1
            }
        };
        if let Some(sub) = current
            && self.nodes[index].sub.is_none()
        {
            self.nodes[index].sub = Some(sub);
            self.subs[sub].members.push(index);
        }
        index
    }

    /// Přečte uzel (id, tvar, `:::třída`); vrací index a zbytek vstupu.
    fn parse_node<'a>(
        &mut self,
        input: &'a str,
        current: Option<usize>,
    ) -> Option<(usize, &'a str)> {
        let input = input.trim_start();
        let id_len = read_id(input);
        if id_len == 0 {
            return None;
        }
        let id = &input[..id_len];
        let mut rest = &input[id_len..];
        let index = self.node(id, current);
        let spaced = rest.trim_start();
        let candidate = if rest.starts_with(|c: char| "[({".contains(c)) {
            rest
        } else if spaced.starts_with(['[', '(', '{']) && !spaced.starts_with("(-") {
            spaced
        } else if rest.starts_with('>') {
            rest
        } else {
            ""
        };
        if !candidate.is_empty()
            && let Some((label, shape, used)) = read_shape(candidate)
        {
            self.nodes[index].label = Some(label);
            self.nodes[index].shape = shape;
            rest = &candidate[used..];
        }
        while let Some(after) = rest.strip_prefix(":::") {
            let len = read_id(after);
            self.nodes[index].classes.push(after[..len].to_owned());
            rest = &after[len..];
        }
        Some((index, rest))
    }

    /// Skupina uzlů spojených `&`.
    fn parse_group<'a>(
        &mut self,
        input: &'a str,
        current: Option<usize>,
    ) -> Option<(Vec<usize>, &'a str)> {
        let (first, mut rest) = self.parse_node(input, current)?;
        let mut group = vec![first];
        while let Some(after) = rest.trim_start().strip_prefix('&') {
            let (next, r) = self.parse_node(after, current)?;
            group.push(next);
            rest = r;
        }
        Some((group, rest))
    }

    fn statement(&mut self, stmt: &str, current: &mut Option<usize>) {
        let stmt = stmt.trim();
        if stmt.is_empty() {
            return;
        }
        let word = stmt.split_whitespace().next().unwrap_or("");
        let after = stmt[word.len()..].trim();
        match word {
            "subgraph" => {
                let title = parse_subgraph_header(after);
                let parent = *current;
                self.subs.push(Sub {
                    title,
                    members: Vec::new(),
                    children: Vec::new(),
                    parent,
                });
                let idx = self.subs.len() - 1;
                if let Some(p) = parent {
                    self.subs[p].children.push(idx);
                }
                *current = Some(idx);
            }
            "end" => *current = current.and_then(|c| self.subs[c].parent),
            "direction" | "click" | "accTitle" | "accDescr" | "callback" | "href" => {}
            "classDef" => {
                let mut parts = after.splitn(2, char::is_whitespace);
                let names = parts.next().unwrap_or("");
                let style = UserStyle::parse(parts.next().unwrap_or(""));
                for name in comma_list(names) {
                    self.class_defs.entry(name).or_default().merge(&style);
                }
            }
            "class" => {
                let mut parts = after.rsplitn(2, char::is_whitespace);
                let class = parts.next().unwrap_or("").to_owned();
                for id in comma_list(parts.next().unwrap_or("")) {
                    let i = self.node(&id, None);
                    self.nodes[i].classes.push(class.clone());
                }
            }
            "style" => {
                let mut parts = after.splitn(2, char::is_whitespace);
                let ids = parts.next().unwrap_or("");
                let style = UserStyle::parse(parts.next().unwrap_or(""));
                for id in comma_list(ids) {
                    let i = self.node(&id, None);
                    self.nodes[i].style.merge(&style);
                }
            }
            "linkStyle" => {
                let mut parts = after.splitn(2, char::is_whitespace);
                let which = parts.next().unwrap_or("");
                let style = UserStyle::parse(parts.next().unwrap_or(""));
                let targets = if which == "default" {
                    None
                } else {
                    Some(
                        comma_list(which)
                            .iter()
                            .filter_map(|n| n.parse::<usize>().ok())
                            .collect(),
                    )
                };
                self.link_styles.push((targets, style));
            }
            _ => self.chain(stmt, *current),
        }
    }

    /// Zapamatuje si první chybu zápisu.
    fn fail(&mut self, error: String) {
        self.error.get_or_insert(error);
    }

    /// `A --> B -.-> C & D` a samotné definice uzlů.
    fn chain(&mut self, stmt: &str, current: Option<usize>) {
        let Some((mut prev, mut rest)) = self.parse_group(stmt, current) else {
            return;
        };
        loop {
            let trimmed = rest.trim_start();
            if trimmed.is_empty() {
                return;
            }
            // `e1@-->` (identifikátor hrany) se přeskočí.
            let trimmed = match trimmed.find('@') {
                Some(at) if trimmed[..at].chars().all(is_id_char) => &trimmed[at + 1..],
                _ => trimmed,
            };
            let Some(link) = parse_link(trimmed) else {
                // Rozbitá spojnice je chyba; jiný nečitelný zbytek (např. neznámý tvar popisku)
                // se jako dřív přeskočí.
                if trimmed.starts_with(['-', '=', '.', '~', '<']) {
                    self.fail(format!("nečitelná spojnice „{trimmed}“"));
                }
                return;
            };
            let Some((next, after)) = self.parse_group(link.rest, current) else {
                self.fail(format!("spojnice bez cílového uzlu v „{}“", stmt.trim()));
                return;
            };
            for &from in &prev {
                for &to in &next {
                    self.links.push(LinkDef {
                        from,
                        to,
                        label: link.label.clone(),
                        line: link.line,
                        head: link.head,
                        tail: link.tail,
                    });
                }
            }
            prev = next;
            rest = after;
        }
    }
}

/// Titulek podgrafu z `subgraph id [Titulek]` nebo `subgraph Titulek`.
fn parse_subgraph_header(after: &str) -> String {
    match after.find('[') {
        Some(open) => text::unquote(after[open + 1..].trim_end().trim_end_matches(']')),
        None => text::unquote(after),
    }
}

/// Rozdělí řádek na příkazy podle `;` mimo uvozovky.
fn split_statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[start..]);
    out
}

fn parse(source: &Source) -> Result<Graph, MermaidError> {
    let mut graph = Graph::default();
    let header = source
        .lines
        .first()
        .ok_or_else(|| MermaidError::Syntax("prázdný diagram".to_owned()))?;
    graph.dir = header
        .split(|c: char| c.is_whitespace() || c == ';')
        .nth(1)
        .and_then(Dir::parse)
        .unwrap_or_default();
    let mut current = None;
    // Zbytek hlavičky za směrem (`flowchart TD; A --> B`).
    if let Some((_, tail)) = header.split_once(';') {
        for stmt in split_statements(tail) {
            graph.statement(stmt, &mut current);
        }
    }
    for line in source.body() {
        for stmt in split_statements(line) {
            graph.statement(stmt, &mut current);
        }
    }
    if let Some(error) = graph.error.take() {
        return Err(MermaidError::Syntax(error));
    }
    if (0..graph.subs.len()).any(|s| depth(&graph, s) >= super::MAX_NESTING) {
        return Err(MermaidError::Syntax(
            "příliš hluboké vnoření podgrafů".to_owned(),
        ));
    }
    if graph.nodes.is_empty() {
        return Err(MermaidError::Syntax("diagram nemá žádné uzly".to_owned()));
    }
    Ok(graph)
}

/// Rozměry uzlu a řádky jeho textu.
struct Sized {
    w: f32,
    h: f32,
    lines: Vec<String>,
}

const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 9.0;
const WRAP: f32 = 220.0;

fn size_of(node: &NodeDef, theme: &Theme) -> Sized {
    let label = node.label.as_deref().unwrap_or(&node.id);
    let size = theme.font_size;
    let lines = text::wrap(&text::lines(label), size, false, WRAP);
    let (tw, th) = text::block(&lines, size, false);
    let rect_h = (th + 2.0 * PAD_Y).max(36.0);
    let (w, h) = match node.shape {
        Shape::Rect | Shape::Round | Shape::Stadium => ((tw + 2.0 * PAD_X).max(48.0), rect_h),
        Shape::Subroutine => (tw + 2.0 * PAD_X + 16.0, rect_h),
        Shape::Cylinder => (tw + 2.0 * PAD_X, rect_h + 14.0),
        Shape::Circle => {
            let d = tw.hypot(th) + 14.0;
            (d.max(40.0), d.max(40.0))
        }
        Shape::DoubleCircle => {
            let d = tw.hypot(th) + 24.0;
            (d.max(48.0), d.max(48.0))
        }
        Shape::Diamond => (2.0 * (tw + 14.0), 2.0 * (th + 8.0)),
        Shape::Hexagon => (tw + 2.0 * PAD_X + rect_h / 2.0, rect_h),
        Shape::LeanRight | Shape::LeanLeft | Shape::Trapezoid | Shape::TrapezoidInverted => {
            (tw + 2.0 * PAD_X + 20.0, rect_h)
        }
        Shape::Asymmetric => (tw + 2.0 * PAD_X + 12.0, rect_h),
    };
    Sized { w, h, lines }
}

fn outline_of(shape: Shape) -> Outline {
    match shape {
        Shape::Circle | Shape::DoubleCircle => Outline::Ellipse,
        Shape::Diamond => Outline::Diamond,
        _ => Outline::Box,
    }
}

/// Nakreslí tvar uzlu se středem `c`.
pub(super) fn draw_shape(canvas: &mut Canvas, shape: Shape, c: Pt, w: f32, h: f32, style: &Style) {
    let (x, y) = (c.x - w / 2.0, c.y - h / 2.0);
    let skew = 10.0;
    match shape {
        Shape::Rect => canvas.rect(x, y, w, h, 3.0, style),
        Shape::Round => canvas.rect(x, y, w, h, 10.0, style),
        Shape::Stadium => canvas.rect(x, y, w, h, h / 2.0, style),
        Shape::Subroutine => {
            canvas.rect(x, y, w, h, 2.0, style);
            let line = Style::line(style.stroke.unwrap_or([255; 3]), style.width);
            canvas.line(Pt::new(x + 8.0, y), Pt::new(x + 8.0, y + h), &line);
            canvas.line(Pt::new(x + w - 8.0, y), Pt::new(x + w - 8.0, y + h), &line);
        }
        Shape::Cylinder => {
            let ry = 7.0;
            let (rx, left, right) = (w / 2.0, x, x + w);
            let d = format!(
                "M{left},{top} A{rx},{ry} 0 0 1 {right},{top} L{right},{bot} A{rx},{ry} 0 0 1 {left},{bot} Z",
                top = y + ry,
                bot = y + h - ry,
            );
            canvas.path(&d, style);
            let d = format!("M{left},{top} A{rx},{ry} 0 0 0 {right},{top}", top = y + ry);
            canvas.path(
                &d,
                &Style {
                    fill: None,
                    ..style.clone()
                },
            );
        }
        Shape::Circle => canvas.ellipse(c.x, c.y, w / 2.0, h / 2.0, style),
        Shape::DoubleCircle => {
            canvas.ellipse(c.x, c.y, w / 2.0, h / 2.0, style);
            canvas.ellipse(
                c.x,
                c.y,
                w / 2.0 - 5.0,
                h / 2.0 - 5.0,
                &Style {
                    fill: None,
                    ..style.clone()
                },
            );
        }
        Shape::Diamond => canvas.polygon(
            &[
                Pt::new(c.x, y),
                Pt::new(x + w, c.y),
                Pt::new(c.x, y + h),
                Pt::new(x, c.y),
            ],
            style,
        ),
        Shape::Hexagon => {
            let i = h / 4.0;
            canvas.polygon(
                &[
                    Pt::new(x + i, y),
                    Pt::new(x + w - i, y),
                    Pt::new(x + w, c.y),
                    Pt::new(x + w - i, y + h),
                    Pt::new(x + i, y + h),
                    Pt::new(x, c.y),
                ],
                style,
            );
        }
        Shape::LeanRight => canvas.polygon(
            &[
                Pt::new(x + skew, y),
                Pt::new(x + w, y),
                Pt::new(x + w - skew, y + h),
                Pt::new(x, y + h),
            ],
            style,
        ),
        Shape::LeanLeft => canvas.polygon(
            &[
                Pt::new(x, y),
                Pt::new(x + w - skew, y),
                Pt::new(x + w, y + h),
                Pt::new(x + skew, y + h),
            ],
            style,
        ),
        Shape::Trapezoid => canvas.polygon(
            &[
                Pt::new(x + skew, y),
                Pt::new(x + w - skew, y),
                Pt::new(x + w, y + h),
                Pt::new(x, y + h),
            ],
            style,
        ),
        Shape::TrapezoidInverted => canvas.polygon(
            &[
                Pt::new(x, y),
                Pt::new(x + w, y),
                Pt::new(x + w - skew, y + h),
                Pt::new(x + skew, y + h),
            ],
            style,
        ),
        Shape::Asymmetric => canvas.polygon(
            &[
                Pt::new(x, y),
                Pt::new(x + w, y),
                Pt::new(x + w, y + h),
                Pt::new(x, y + h),
                Pt::new(x + 12.0, c.y),
            ],
            style,
        ),
    }
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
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

/// Obdélník podgrafu z uzlů a vnořených podgrafů (rekurzivně).
fn sub_rect(
    graph: &Graph,
    s: usize,
    nodes: &[Rect],
    title_h: f32,
    cache: &mut [Option<Rect>],
) -> Option<Rect> {
    if let Some(r) = cache[s] {
        return Some(r);
    }
    let mut rect: Option<Rect> = None;
    let mut add = |r: Rect| {
        rect = Some(rect.map_or(r, |acc| acc.union(r)));
    };
    for &m in &graph.subs[s].members {
        add(nodes[m]);
    }
    for &c in &graph.subs[s].children {
        if let Some(r) = sub_rect(graph, c, nodes, title_h, cache) {
            add(r);
        }
    }
    let r = rect?;
    let pad = 14.0;
    let out = Rect {
        x: r.x - pad,
        y: r.y - pad - title_h,
        w: r.w + 2.0 * pad,
        h: r.h + 2.0 * pad + title_h,
    };
    cache[s] = Some(out);
    Some(out)
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let graph = parse(source)?;
    let sizes: Vec<Sized> = graph.nodes.iter().map(|n| size_of(n, theme)).collect();
    let label_size = (theme.font_size - 1.0).max(8.0);
    let link_labels: Vec<Vec<String>> = graph
        .links
        .iter()
        .map(|l| text::wrap(&text::lines(&l.label), label_size, false, 160.0))
        .collect();

    let nodes: Vec<LayoutNode> = sizes
        .iter()
        .map(|s| LayoutNode { w: s.w, h: s.h })
        .collect();
    let edges: Vec<LayoutEdge> = graph
        .links
        .iter()
        .zip(&link_labels)
        .map(|(l, lines)| LayoutEdge {
            from: l.from,
            to: l.to,
            label: if l.label.is_empty() {
                None
            } else {
                Some(text::block(lines, label_size, false))
            },
        })
        .collect();
    let cfg = Config {
        dir: graph.dir,
        node_sep: 36.0,
        rank_sep: 56.0 + if graph.subs.is_empty() { 0.0 } else { 14.0 },
    };
    let placed = layout::layout(&nodes, &edges, &cfg);

    let rects: Vec<Rect> = placed
        .centers
        .iter()
        .zip(&sizes)
        .map(|(c, s)| Rect {
            x: c.x - s.w / 2.0,
            y: c.y - s.h / 2.0,
            w: s.w,
            h: s.h,
        })
        .collect();
    let mut bounds = rects.iter().copied().reduce(Rect::union).unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    });
    let mut canvas = Canvas::new();

    // Podgrafy pod vším ostatním.
    let title_h = theme.font_size * 1.25 + 8.0;
    let mut cache = vec![None; graph.subs.len()];
    let mut order: Vec<usize> = (0..graph.subs.len()).collect();
    order.sort_by_key(|&s| depth(&graph, s));
    for &s in &order {
        let Some(r) = sub_rect(&graph, s, &rects, title_h, &mut cache) else {
            continue;
        };
        bounds = bounds.union(r);
        canvas.rect(
            r.x,
            r.y,
            r.w,
            r.h,
            6.0,
            &Style::shape(None, theme.cluster_stroke, 1.2).dashed("6 4"),
        );
        let title = text::lines(&graph.subs[s].title);
        canvas.text(
            r.x + r.w / 2.0,
            r.y + title_h / 2.0 + 3.0,
            &title,
            theme.font_size,
            theme.text,
            Anchor::Middle,
            true,
        );
    }

    // Hrany.
    let mut ends: Vec<(Pt, Pt, Head, Rgb)> = Vec::new();
    for (i, link) in graph.links.iter().enumerate() {
        let route = &placed.routes[i];
        let stroke = link_style(&graph, i);
        let color = stroke.stroke.unwrap_or(theme.line);
        let (width, dash) = match link.line {
            Line::Thick => (stroke.width.unwrap_or(3.0), None),
            Line::Dotted => (stroke.width.unwrap_or(1.5), Some("3 4")),
            _ => (stroke.width.unwrap_or(1.5), None),
        };
        if link.line == Line::Invisible {
            continue;
        }
        let mut style = Style::line(color, width);
        if let Some(d) = stroke.dash.as_deref().or(dash) {
            style = style.dashed(d);
        }
        let from_node = &graph.nodes[link.from];
        let to_node = &graph.nodes[link.to];
        if link.from == link.to {
            let c = placed.centers[link.from];
            let (w, h) = (sizes[link.from].w, sizes[link.from].h);
            let a = Pt::new(c.x + w / 2.0, c.y - h / 4.0);
            let b = Pt::new(c.x + w / 2.0, c.y + h / 4.0);
            let pts = [
                a,
                Pt::new(a.x + 28.0, a.y - 6.0),
                Pt::new(b.x + 28.0, b.y + 6.0),
                b,
            ];
            canvas.curve(&pts, &style);
            if link.head != Head::None {
                canvas.head(
                    link.head,
                    b,
                    Pt::new(b.x + 10.0, b.y + 3.0),
                    color,
                    theme.background,
                );
            }
            if !link.label.is_empty() {
                canvas.edge_label(
                    Pt::new(
                        a.x + 40.0 + text::width(&link.label, label_size, false) / 2.0,
                        c.y,
                    ),
                    &link_labels[i],
                    label_size,
                    theme.muted,
                    theme.background,
                );
                bounds = bounds.union(Rect {
                    x: a.x,
                    y: c.y - 10.0,
                    w: 60.0 + text::width(&link.label, label_size, false),
                    h: 20.0,
                });
            } else {
                bounds = bounds.union(Rect {
                    x: a.x,
                    y: a.y - 10.0,
                    w: 36.0,
                    h: h / 2.0 + 20.0,
                });
            }
            continue;
        }
        let mut pts = route.points.clone();
        if pts.len() < 2 {
            continue;
        }
        let last = pts.len() - 1;
        pts[0] = exit_point(
            outline_of(from_node.shape),
            placed.centers[link.from],
            sizes[link.from].w,
            sizes[link.from].h,
            pts[1],
        );
        pts[last] = exit_point(
            outline_of(to_node.shape),
            placed.centers[link.to],
            sizes[link.to].w,
            sizes[link.to].h,
            pts[last - 1],
        );
        let tip = pts[last];
        let tail_tip = pts[0];
        pts[last] = tip.toward(pts[last - 1], link.head.len());
        pts[0] = tail_tip.toward(pts[1], link.tail.len());
        let before_tip = pts[last - 1];
        let after_tail = pts[1];
        canvas.curve(&pts, &style);
        ends.push((tip, before_tip, link.head, color));
        ends.push((tail_tip, after_tail, link.tail, color));
        if let Some(at) = route.label {
            canvas.edge_label(
                at,
                &link_labels[i],
                label_size,
                theme.muted,
                theme.background,
            );
        }
        for p in &pts {
            bounds = bounds.union(Rect {
                x: p.x,
                y: p.y,
                w: 0.0,
                h: 0.0,
            });
        }
    }
    // Hroty se kreslí po všech čarách, aby je nepřekryla další čára.
    for (tip, from, head, color) in ends {
        canvas.head(head, tip, from, color, theme.background);
    }

    // Uzly nad hranami.
    for (i, node) in graph.nodes.iter().enumerate() {
        let size = &sizes[i];
        let mut user = UserStyle::default();
        if let Some(def) = graph.class_defs.get("default") {
            user.merge(def);
        }
        for class in &node.classes {
            if let Some(def) = graph.class_defs.get(class) {
                user.merge(def);
            }
        }
        user.merge(&node.style);
        let fill = user.fill.unwrap_or(theme.node_fill);
        let stroke = user.stroke.unwrap_or(theme.node_stroke);
        let mut style = Style::shape(Some(fill), stroke, user.width.unwrap_or(1.5));
        if let Some(d) = &user.dash {
            style = style.dashed(d);
        }
        let c = placed.centers[i];
        draw_shape(&mut canvas, node.shape, c, size.w, size.h, &style);
        let text_color = user.color.unwrap_or(theme.text);
        let dy = if node.shape == Shape::Cylinder {
            5.0
        } else {
            0.0
        };
        canvas.text(
            c.x,
            c.y + dy,
            &size.lines,
            theme.font_size,
            text_color,
            Anchor::Middle,
            false,
        );
    }

    let min = Pt::new(bounds.x, bounds.y);
    let max = Pt::new(bounds.x + bounds.w, bounds.y + bounds.h);
    Ok(finish(canvas, min, max))
}

fn depth(graph: &Graph, mut s: usize) -> usize {
    let mut d = 0;
    while let Some(p) = graph.subs[s].parent {
        d += 1;
        s = p;
    }
    d
}

/// Styl hrany podle `linkStyle` (pořadí hran jako ve zdroji).
fn link_style(graph: &Graph, index: usize) -> UserStyle {
    let mut style = UserStyle::default();
    for (targets, s) in &graph.link_styles {
        match targets {
            None => style.merge(s),
            Some(list) if list.contains(&index) => style.merge(s),
            Some(_) => {}
        }
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(text: &str) -> Graph {
        parse(&Source::parse(text)).expect("diagram")
    }

    #[test]
    fn parses_node_shapes() {
        let g = graph(
            "flowchart TD\nA[Obdélník]\nB(Kulatý)\nC([Stadion])\nD[[Podprogram]]\nE[(DB)]\nF((Kruh))\nG{Rozhodnutí}\nH{{Šestiúhelník}}\nI[/Šikmý/]\nJ>Prapor]\nK(((Dvojitý)))",
        );
        let shapes: Vec<Shape> = g.nodes.iter().map(|n| n.shape).collect();
        assert_eq!(
            shapes,
            [
                Shape::Rect,
                Shape::Round,
                Shape::Stadium,
                Shape::Subroutine,
                Shape::Cylinder,
                Shape::Circle,
                Shape::Diamond,
                Shape::Hexagon,
                Shape::LeanRight,
                Shape::Asymmetric,
                Shape::DoubleCircle,
            ]
        );
        assert_eq!(g.nodes[6].label.as_deref(), Some("Rozhodnutí"));
    }

    #[test]
    fn parses_chains_labels_and_groups() {
        let g = graph(
            "graph LR\nA -->|ano| B --- C\nB -.-> D\nE ==> F\nA & B --> X & Y\nP -- text --> Q",
        );
        let labels: Vec<&str> = g.links.iter().map(|l| l.label.as_str()).collect();
        assert_eq!(g.dir, Dir::LeftRight);
        assert_eq!(g.links[0].label, "ano");
        assert_eq!(g.links[0].head, Head::Arrow);
        assert_eq!(g.links[1].head, Head::None);
        assert_eq!(g.links[2].line, Line::Dotted);
        assert_eq!(g.links[3].line, Line::Thick);
        assert_eq!(g.links.len(), 9);
        assert_eq!(*labels.last().expect("hrana"), "text");
    }

    #[test]
    fn parses_edge_heads() {
        let g = graph("flowchart TD\nA --x B\nB --o C\nC <--> D\nD o--o E");
        assert_eq!(g.links[0].head, Head::Cross);
        assert_eq!(g.links[1].head, Head::Circle);
        assert_eq!(
            (g.links[2].tail, g.links[2].head),
            (Head::Arrow, Head::Arrow)
        );
        assert_eq!(
            (g.links[3].tail, g.links[3].head),
            (Head::Circle, Head::Circle)
        );
    }

    #[test]
    fn parses_subgraphs_with_nesting_and_titles() {
        let g = graph("flowchart TD\nsubgraph outer [Vnější]\nA\nsubgraph inner\nB\nend\nend\nC");
        assert_eq!(g.subs.len(), 2);
        assert_eq!(g.subs[0].title, "Vnější");
        assert_eq!(g.subs[0].members, [0]);
        assert_eq!(g.subs[0].children, [1]);
        assert_eq!(g.subs[1].parent, Some(0));
        assert_eq!(g.nodes[2].sub, None);
    }

    #[test]
    fn parses_styles_and_classes() {
        let g = graph(
            "flowchart TD\nA:::hot --> B\nclassDef hot fill:#f00,stroke:#fff\nstyle B fill:#0f0\nclass A,B x",
        );
        assert_eq!(g.nodes[0].classes, ["hot", "x"]);
        assert_eq!(g.class_defs["hot"].fill, Some([255, 0, 0]));
        assert_eq!(g.nodes[1].style.fill, Some([0, 255, 0]));
    }

    #[test]
    fn node_ids_may_contain_hyphens_and_unicode() {
        let g = graph("flowchart TD\nmy-node --> ěščř");
        assert_eq!(g.nodes[0].id, "my-node");
        assert_eq!(g.nodes[1].id, "ěščř");
    }

    #[test]
    fn quoted_labels_keep_special_characters() {
        let g = graph("flowchart TD\nA[\"text (se závorkami) a ]\"] --> B");
        assert_eq!(g.nodes[0].label.as_deref(), Some("text (se závorkami) a ]"));
    }

    #[test]
    fn semicolons_separate_statements() {
        let g = graph("flowchart TD; A --> B; B --> C");
        assert_eq!(g.links.len(), 2);
    }

    #[test]
    fn renders_the_fixture_flowchart() {
        let d = render(
            &Source::parse("flowchart TD\n    A[Start] --> B{Rozhodnutí}\n    B -->|Ano| C[Akce]\n    B -->|Ne| D((Konec))\n    C --> E[(Databáze)]\n    subgraph Skupina\n        C\n        E\n    end"),
            &Theme::amoled(),
        )
        .expect("diagram");
        assert!(d.width > 100.0 && d.height > 150.0);
        assert!(d.svg.contains("Rozhodnutí") && d.svg.contains("Skupina") && d.svg.contains("Ano"));
    }

    #[test]
    fn empty_flowchart_is_an_error() {
        assert!(parse(&Source::parse("flowchart TD")).is_err());
    }
}
