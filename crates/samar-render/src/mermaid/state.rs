//! `stateDiagram` / `stateDiagram-v2`: stavy s popisem, počáteční a koncové stavy `[*]`, přechody
//! s popisky, složené stavy, `<<choice>>`, `<<fork>>`, `<<join>>` a poznámky.

use std::collections::HashMap;

use super::edges::{self, End};
use super::layout::{self, Config, Dir, LayoutEdge, LayoutNode};
use super::source::Source;
use super::svg::{Anchor, Canvas, Head, Outline, Pt, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Normal,
    Start,
    End,
    Choice,
    Fork,
    Note,
}

#[derive(Debug, Clone)]
struct State {
    label: String,
    desc: Vec<String>,
    kind: Kind,
    parent: Option<usize>,
    composite: bool,
}

#[derive(Debug, Clone)]
struct Transition {
    from: usize,
    to: usize,
    label: String,
    dashed: bool,
}

#[derive(Debug, Default)]
struct Model {
    dir: Dir,
    states: Vec<State>,
    index: HashMap<String, usize>,
    transitions: Vec<Transition>,
}

impl Model {
    fn state(&mut self, id: &str, scope: Option<usize>) -> usize {
        if let Some(&i) = self.index.get(id) {
            return i;
        }
        self.states.push(State {
            label: id.to_owned(),
            desc: Vec::new(),
            kind: Kind::Normal,
            parent: scope,
            composite: false,
        });
        self.index.insert(id.to_owned(), self.states.len() - 1);
        self.states.len() - 1
    }

    /// Stav podle názvu; `[*]` je počátek (zdroj) nebo konec (cíl) v daném rozsahu.
    fn endpoint(&mut self, name: &str, scope: Option<usize>, source: bool) -> usize {
        if name == "[*]" {
            let key = format!(
                "[*]{}#{}",
                if source { "start" } else { "end" },
                scope.map_or(-1, |s| s as i64)
            );
            let i = self.state(&key, scope);
            self.states[i].kind = if source { Kind::Start } else { Kind::End };
            self.states[i].label.clear();
            i
        } else {
            self.state(name, scope)
        }
    }
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model::default();
    let header = source.lines.first().map_or("", String::as_str);
    let _ = header;
    let mut scope: Vec<usize> = Vec::new();
    let mut lines = source.body().iter();
    while let Some(line) = lines.next() {
        let line = line.trim().trim_end_matches(';');
        let current = scope.last().copied();
        if line == "}" {
            scope.pop();
        } else if line == "--"
            || line.starts_with("classDef ")
            || line.starts_with("class ")
            || line.starts_with("style ")
            || line.starts_with("click ")
            || line.starts_with("accTitle")
            || line.starts_with("accDescr")
            || line.starts_with("hide empty")
        {
            continue;
        } else if let Some(rest) = line.strip_prefix("direction ") {
            if current.is_none() {
                m.dir = Dir::parse(rest).unwrap_or_default();
            }
        } else if let Some(rest) = line.strip_prefix("state ") {
            let rest = rest.trim();
            if let Some(body) = rest.strip_suffix('{') {
                let i = m.state(text::unquote(body.trim()).as_str(), current);
                m.states[i].composite = true;
                scope.push(i);
                if scope.len() > super::MAX_NESTING {
                    return Err(MermaidError::Syntax(
                        "příliš hluboké vnoření stavů".to_owned(),
                    ));
                }
            } else if let Some((quoted, id)) = rest.split_once(" as ") {
                let i = m.state(id.trim(), current);
                m.states[i].label = text::unquote(quoted);
            } else if let Some((id, tag)) = rest.split_once("<<") {
                let i = m.state(id.trim(), current);
                m.states[i].kind = match tag.trim_end_matches(">>").trim() {
                    "choice" => Kind::Choice,
                    "fork" | "join" => Kind::Fork,
                    _ => Kind::Normal,
                };
                if m.states[i].kind != Kind::Normal {
                    m.states[i].label.clear();
                }
            } else {
                m.state(rest, current);
            }
        } else if let Some(rest) = line.strip_prefix("note ") {
            // `note right of A : text` nebo víceřádková poznámka až po `end note`.
            let Some((target, body)) = rest.split_once(" of ") else {
                continue;
            };
            let _ = target;
            let (name, inline) = match body.split_once(':') {
                Some((name, text)) => (name.trim(), Some(text.trim().to_owned())),
                None => (body.trim(), None),
            };
            let text = match inline {
                Some(t) => t,
                None => {
                    let mut collected = Vec::new();
                    for next in lines.by_ref() {
                        if next.trim() == "end note" {
                            break;
                        }
                        collected.push(next.trim().to_owned());
                    }
                    collected.join("\n")
                }
            };
            let owner = m.state(name, current);
            m.states.push(State {
                label: text,
                desc: Vec::new(),
                kind: Kind::Note,
                parent: current,
                composite: false,
            });
            let note = m.states.len() - 1;
            m.transitions.push(Transition {
                from: owner,
                to: note,
                label: String::new(),
                dashed: true,
            });
        } else if let Some((left, right)) = line.split_once("-->") {
            let (to, label) = match right.split_once(':') {
                Some((to, label)) => (to.trim(), text::unquote(label.trim())),
                None => (right.trim(), String::new()),
            };
            let from = m.endpoint(left.trim(), current, true);
            let to = m.endpoint(to, current, false);
            m.transitions.push(Transition {
                from,
                to,
                label,
                dashed: false,
            });
        } else if let Some((id, desc)) = line.split_once(':') {
            let i = m.state(id.trim(), current);
            m.states[i].desc.push(desc.trim().to_owned());
        } else if !line.is_empty() && !line.contains(char::is_whitespace) {
            m.state(line, current);
        }
    }
    if m.states.iter().all(|s| s.composite) {
        return Err(MermaidError::Syntax("diagram nemá žádné stavy".to_owned()));
    }
    Ok(m)
}

impl Model {
    /// První člen složeného stavu (pro příchozí přechody) a poslední (pro odchozí).
    fn inner(&self, composite: usize, first: bool) -> usize {
        let members: Vec<usize> = (0..self.states.len())
            .filter(|&i| {
                self.states[i].parent == Some(composite) && self.states[i].kind != Kind::Note
            })
            .collect();
        let pick = if first {
            members
                .iter()
                .copied()
                .find(|&i| self.states[i].kind == Kind::Start)
                .or_else(|| members.first().copied())
        } else {
            members
                .iter()
                .copied()
                .find(|&i| self.states[i].kind == Kind::End)
                .or_else(|| members.last().copied())
        };
        match pick {
            Some(i) if self.states[i].composite => self.inner(i, first),
            Some(i) => i,
            None => composite,
        }
    }
}

struct Sized {
    w: f32,
    h: f32,
    title: Vec<String>,
    desc: Vec<String>,
}

fn size_of(s: &State, dir: Dir, theme: &Theme) -> Sized {
    let fs = theme.font_size;
    let horizontal = matches!(dir, Dir::LeftRight | Dir::RightLeft);
    let (w, h, title, desc) = match s.kind {
        Kind::Start => (16.0, 16.0, Vec::new(), Vec::new()),
        Kind::End => (22.0, 22.0, Vec::new(), Vec::new()),
        Kind::Choice => (30.0, 30.0, Vec::new(), Vec::new()),
        Kind::Fork => {
            if horizontal {
                (8.0, 70.0, Vec::new(), Vec::new())
            } else {
                (70.0, 8.0, Vec::new(), Vec::new())
            }
        }
        Kind::Note => {
            let lines = text::wrap(&text::lines(&s.label), fs - 1.0, false, 200.0);
            let (tw, th) = text::block(&lines, fs - 1.0, false);
            (tw + 20.0, th + 14.0, lines, Vec::new())
        }
        Kind::Normal => {
            let title = text::wrap(&text::lines(&s.label), fs, true, 220.0);
            let desc: Vec<String> = s
                .desc
                .iter()
                .flat_map(|d| text::wrap(&text::lines(d), fs - 1.0, false, 220.0))
                .collect();
            let (tw, th) = text::block(&title, fs, true);
            let (dw, dh) = text::block(&desc, fs - 1.0, false);
            let h = th + if desc.is_empty() { 0.0 } else { dh + 10.0 } + 18.0;
            ((tw.max(dw) + 28.0).max(64.0), h.max(36.0), title, desc)
        }
    };
    Sized { w, h, title, desc }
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

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let small = (fs - 1.0).max(8.0);

    // Do rozložení jdou jen nesložené stavy; přechody ke složeným se přesměrují dovnitř.
    let layout_ids: Vec<usize> = (0..m.states.len())
        .filter(|&i| !m.states[i].composite)
        .collect();
    let slot: HashMap<usize, usize> = layout_ids
        .iter()
        .enumerate()
        .map(|(k, &i)| (i, k))
        .collect();
    let sizes: Vec<Sized> = layout_ids
        .iter()
        .map(|&i| size_of(&m.states[i], m.dir, theme))
        .collect();
    let nodes: Vec<LayoutNode> = sizes
        .iter()
        .map(|s| LayoutNode { w: s.w, h: s.h })
        .collect();
    let resolved: Vec<Option<(usize, usize)>> = m
        .transitions
        .iter()
        .map(|t| {
            let from = if m.states[t.from].composite {
                m.inner(t.from, false)
            } else {
                t.from
            };
            let to = if m.states[t.to].composite {
                m.inner(t.to, true)
            } else {
                t.to
            };
            Some((*slot.get(&from)?, *slot.get(&to)?))
        })
        .collect();
    let edges_in: Vec<LayoutEdge> = m
        .transitions
        .iter()
        .zip(&resolved)
        .map(|(t, r)| {
            let (from, to) = r.unwrap_or((0, 0));
            LayoutEdge {
                from,
                to,
                label: (!t.label.is_empty())
                    .then(|| text::block(&text::lines(&t.label), small, false)),
            }
        })
        .collect();
    let placed = layout::layout(
        &nodes,
        &edges_in,
        &Config {
            dir: m.dir,
            node_sep: 40.0,
            rank_sep: 56.0,
        },
    );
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

    let mut canvas = Canvas::new();
    let mut bounds = rects.iter().copied().reduce(Rect::union).unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    });

    // Složené stavy: obdélník kolem členů (nejhlubší první, aby vnější byl pod nimi).
    let composites: Vec<usize> = (0..m.states.len())
        .filter(|&i| m.states[i].composite)
        .collect();
    let depth = |mut s: usize| {
        let mut d = 0;
        while let Some(p) = m.states[s].parent {
            d += 1;
            s = p;
        }
        d
    };
    let mut order = composites.clone();
    order.sort_by_key(|&c| depth(c));
    let mut cluster: HashMap<usize, Rect> = HashMap::new();
    let mut by_depth_desc = composites.clone();
    by_depth_desc.sort_by_key(|&c| std::cmp::Reverse(depth(c)));
    for &c in &by_depth_desc {
        let mut acc: Option<Rect> = None;
        for (k, &i) in layout_ids.iter().enumerate() {
            if m.states[i].parent == Some(c) {
                acc = Some(acc.map_or(rects[k], |a| a.union(rects[k])));
            }
        }
        for &other in &composites {
            if m.states[other].parent == Some(c)
                && let Some(r) = cluster.get(&other)
            {
                acc = Some(acc.map_or(*r, |a| a.union(*r)));
            }
        }
        if let Some(r) = acc {
            cluster.insert(
                c,
                Rect {
                    x: r.x - 16.0,
                    y: r.y - 16.0 - 26.0,
                    w: r.w + 32.0,
                    h: r.h + 32.0 + 26.0,
                },
            );
        }
    }
    for &c in &order {
        let Some(r) = cluster.get(&c) else { continue };
        bounds = bounds.union(*r);
        canvas.rect(
            r.x,
            r.y,
            r.w,
            r.h,
            8.0,
            &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
        );
        canvas.text(
            r.x + r.w / 2.0,
            r.y + 15.0,
            &text::lines(&m.states[c].label),
            fs,
            theme.accent,
            Anchor::Middle,
            true,
        );
        canvas.line(
            Pt::new(r.x, r.y + 28.0),
            Pt::new(r.x + r.w, r.y + 28.0),
            &Style::line(theme.node_stroke, 1.0),
        );
    }

    // Přechody.
    let ends: Vec<End> = rects
        .iter()
        .zip(layout_ids.iter())
        .map(|(r, &i)| End {
            center: Pt::new(r.x + r.w / 2.0, r.y + r.h / 2.0),
            w: r.w,
            h: r.h,
            outline: match m.states[i].kind {
                Kind::Start | Kind::End => Outline::Ellipse,
                Kind::Choice => Outline::Diamond,
                _ => Outline::Box,
            },
        })
        .collect();
    for (i, t) in m.transitions.iter().enumerate() {
        let Some((a, b)) = resolved[i] else { continue };
        if a == b {
            let e = &ends[a];
            let p = Pt::new(e.center.x + e.w / 2.0, e.center.y - e.h / 4.0);
            let q = Pt::new(e.center.x + e.w / 2.0, e.center.y + e.h / 4.0);
            canvas.curve(
                &[
                    p,
                    Pt::new(p.x + 28.0, p.y - 4.0),
                    Pt::new(q.x + 28.0, q.y + 4.0),
                    q,
                ],
                &Style::line(theme.line, 1.5),
            );
            canvas.head(
                Head::Arrow,
                q,
                Pt::new(q.x + 10.0, q.y + 3.0),
                theme.line,
                theme.background,
            );
            if !t.label.is_empty() {
                canvas.label(
                    p.x + 34.0,
                    e.center.y,
                    &t.label,
                    small,
                    theme.muted,
                    Anchor::Start,
                );
            }
            bounds = bounds.union(Rect {
                x: p.x,
                y: p.y - 6.0,
                w: 40.0 + text::width(&t.label, small, false),
                h: e.h,
            });
            continue;
        }
        let mut style = Style::line(theme.line, 1.5);
        let head = if t.dashed {
            style = style.dashed("4 4");
            Head::None
        } else {
            Head::Arrow
        };
        let Some(drawn) = edges::draw(
            &mut canvas,
            &placed.routes[i],
            &ends[a],
            &ends[b],
            &style,
            Head::None,
            head,
            theme.line,
            theme.background,
        ) else {
            continue;
        };
        if let (Some(at), false) = (placed.routes[i].label, t.label.is_empty()) {
            canvas.edge_label(
                at,
                &text::lines(&t.label),
                small,
                theme.muted,
                theme.background,
            );
        }
        for p in &drawn.points {
            bounds = bounds.union(Rect {
                x: p.x,
                y: p.y,
                w: 0.0,
                h: 0.0,
            });
        }
    }

    // Stavy.
    for (k, &i) in layout_ids.iter().enumerate() {
        let s = &m.states[i];
        let (r, size) = (rects[k], &sizes[k]);
        let c = Pt::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        match s.kind {
            Kind::Start => canvas.ellipse(c.x, c.y, 8.0, 8.0, &Style::filled(theme.accent)),
            Kind::End => {
                canvas.ellipse(c.x, c.y, 10.0, 10.0, &Style::shape(None, theme.accent, 1.6));
                canvas.ellipse(c.x, c.y, 5.5, 5.5, &Style::filled(theme.accent));
            }
            Kind::Choice => canvas.polygon(
                &[
                    Pt::new(c.x, r.y),
                    Pt::new(r.x + r.w, c.y),
                    Pt::new(c.x, r.y + r.h),
                    Pt::new(r.x, c.y),
                ],
                &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
            ),
            Kind::Fork => canvas.rect(r.x, r.y, r.w, r.h, 2.0, &Style::filled(theme.accent)),
            Kind::Note => {
                canvas.rect(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    2.0,
                    &Style::shape(Some(theme.background), theme.accent, 1.2),
                );
                canvas.text(
                    c.x,
                    c.y,
                    &size.title,
                    small,
                    theme.text,
                    Anchor::Middle,
                    false,
                );
            }
            Kind::Normal => {
                canvas.rect(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    8.0,
                    &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
                );
                if size.desc.is_empty() {
                    canvas.text(c.x, c.y, &size.title, fs, theme.text, Anchor::Middle, true);
                } else {
                    let th = size.title.len() as f32 * fs * text::LINE_FACTOR;
                    canvas.text(
                        c.x,
                        r.y + 9.0 + th / 2.0,
                        &size.title,
                        fs,
                        theme.accent,
                        Anchor::Middle,
                        true,
                    );
                    let line_y = r.y + 9.0 + th + 3.0;
                    canvas.line(
                        Pt::new(r.x, line_y),
                        Pt::new(r.x + r.w, line_y),
                        &Style::line(theme.node_stroke, 1.0),
                    );
                    let dh = size.desc.len() as f32 * small * text::LINE_FACTOR;
                    canvas.text(
                        r.x + 12.0,
                        line_y + 6.0 + dh / 2.0,
                        &size.desc,
                        small,
                        theme.text,
                        Anchor::Start,
                        false,
                    );
                }
            }
        }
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
    fn parses_transitions_start_end_and_labels() {
        let m = model("stateDiagram-v2\n[*] --> Still\nStill --> Moving : tlak\nMoving --> [*]");
        assert_eq!(m.transitions.len(), 3);
        assert_eq!(m.states[m.transitions[0].from].kind, Kind::Start);
        assert_eq!(m.states[m.transitions[2].to].kind, Kind::End);
        assert_eq!(m.transitions[1].label, "tlak");
    }

    #[test]
    fn parses_descriptions_aliases_and_special_states() {
        let m = model(
            "stateDiagram-v2\nstate \"Dlouhé jméno\" as s1\ns1 : popis\nstate c <<choice>>\nstate f <<fork>>\ns1 --> c",
        );
        let s1 = &m.states[m.index["s1"]];
        assert_eq!(
            (s1.label.as_str(), s1.desc.as_slice()),
            ("Dlouhé jméno", ["popis".to_owned()].as_slice())
        );
        assert_eq!(m.states[m.index["c"]].kind, Kind::Choice);
        assert_eq!(m.states[m.index["f"]].kind, Kind::Fork);
    }

    #[test]
    fn composite_states_scope_their_start_and_end() {
        let m = model(
            "stateDiagram-v2\n[*] --> Outer\nstate Outer {\n [*] --> In\n In --> [*]\n}\nOuter --> Done",
        );
        let outer = m.index["Outer"];
        assert!(m.states[outer].composite);
        let inner_start = m
            .states
            .iter()
            .position(|s| s.kind == Kind::Start && s.parent == Some(outer));
        assert!(inner_start.is_some());
        assert_eq!(m.states.iter().filter(|s| s.kind == Kind::Start).count(), 2);
        assert_eq!(m.states[m.inner(outer, true)].kind, Kind::Start);
    }

    #[test]
    fn renders_a_machine_with_a_composite_and_a_note() {
        let d = render(
            &Source::parse("stateDiagram-v2\n[*] --> Idle\nIdle --> Work : start\nstate Work {\n [*] --> Run\n Run --> [*]\n}\nWork --> Idle : hotovo\nnote right of Idle : čeká\nIdle --> Idle : tick"),
            &Theme::amoled(),
        )
        .expect("diagram");
        for word in ["Idle", "Work", "Run", "start", "hotovo", "čeká", "tick"] {
            assert!(d.svg.contains(word), "{word}");
        }
    }

    #[test]
    fn multiline_notes_are_collected() {
        let m = model("stateDiagram-v2\nA --> B\nnote left of A\n první\n druhá\nend note");
        let note = m
            .states
            .iter()
            .find(|s| s.kind == Kind::Note)
            .expect("poznámka");
        assert_eq!(note.label, "první\ndruhá");
    }

    #[test]
    fn empty_diagram_is_an_error() {
        assert!(parse(&Source::parse("stateDiagram-v2")).is_err());
    }
}
