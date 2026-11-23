//! `sequenceDiagram`: účastníci a aktéři, zprávy všech druhů šipek, aktivace, poznámky, bloky
//! (`loop`, `alt`/`else`, `opt`, `par`/`and`, `critical`/`option`, `break`) a `autonumber`.

use std::sync::LazyLock;

use regex::Regex;

use super::source::Source;
use super::svg::{Anchor, Canvas, Head, Pt, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone)]
struct Participant {
    id: String,
    label: String,
    actor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Over(usize, usize),
    Left(usize),
    Right(usize),
}

#[derive(Debug, Clone)]
enum Event {
    Message {
        from: usize,
        to: usize,
        text: String,
        dashed: bool,
        head: Head,
        both: bool,
        activate: bool,
        deactivate: bool,
    },
    Note {
        place: Place,
        text: String,
    },
    Activate(usize),
    Deactivate(usize),
    Start {
        kind: String,
        label: String,
    },
    Divider {
        label: String,
    },
    End,
}

#[derive(Debug, Default)]
struct Parsed {
    participants: Vec<Participant>,
    events: Vec<Event>,
    autonumber: bool,
    title: Option<String>,
}

static MESSAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(.+?)\s*(<<-->>|<<->>|-->>|->>|--x|-x|--\)|-\)|-->|->)\s*([+-])?\s*(.+?)\s*:\s*(.*)$",
    )
    .expect("platný regulární výraz")
});
static NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^note\s+(over|left of|right of)\s+(.+?)\s*:\s*(.*)$")
        .expect("platný regulární výraz")
});

impl Parsed {
    fn index(&mut self, id: &str) -> usize {
        let id = text::unquote(id);
        if let Some(i) = self.participants.iter().position(|p| p.id == id) {
            return i;
        }
        self.participants.push(Participant {
            label: id.clone(),
            id,
            actor: false,
        });
        self.participants.len() - 1
    }

    fn declare(&mut self, rest: &str, actor: bool) {
        let (id, label) = match rest.split_once(" as ") {
            Some((id, label)) => (id.trim(), label.trim()),
            None => (rest.trim(), rest.trim()),
        };
        let id = id.split('@').next().unwrap_or(id).trim();
        let i = self.index(id);
        self.participants[i].label = text::unquote(label);
        self.participants[i].actor = actor;
    }
}

fn parse(source: &Source) -> Result<Parsed, MermaidError> {
    let mut d = Parsed {
        title: source.title.clone(),
        ..Parsed::default()
    };
    let mut boxes = 0usize;
    for line in source.body() {
        let line = line.trim().trim_end_matches(';');
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match word {
            "participant" => d.declare(rest, false),
            "actor" => d.declare(rest, true),
            "create" => {
                let (kind, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                d.declare(tail, kind == "actor");
            }
            "destroy" | "link" | "links" | "properties" | "accTitle" | "accDescr" => {}
            "autonumber" => d.autonumber = true,
            "title" => d.title = Some(rest.to_owned()),
            "activate" => {
                let i = d.index(rest);
                d.events.push(Event::Activate(i));
            }
            "deactivate" => {
                let i = d.index(rest);
                d.events.push(Event::Deactivate(i));
            }
            "box" => boxes += 1,
            "loop" | "alt" | "opt" | "par" | "critical" | "break" | "rect" => {
                d.events.push(Event::Start {
                    kind: word.to_owned(),
                    label: rest.to_owned(),
                });
            }
            "else" | "and" | "option" => d.events.push(Event::Divider {
                label: rest.to_owned(),
            }),
            "end" => {
                if boxes > 0 && !has_open_block(&d.events) {
                    boxes -= 1;
                } else {
                    d.events.push(Event::End);
                }
            }
            _ => {
                if let Some(c) = NOTE.captures(line) {
                    let place = c[1].to_ascii_lowercase();
                    let names: Vec<&str> = c[2].split(',').map(str::trim).collect();
                    let first = d.index(names[0]);
                    let place = match (place.as_str(), names.get(1)) {
                        ("left of", _) => Place::Left(first),
                        ("right of", _) => Place::Right(first),
                        (_, Some(second)) => {
                            let second = d.index(second);
                            Place::Over(first.min(second), first.max(second))
                        }
                        _ => Place::Over(first, first),
                    };
                    d.events.push(Event::Note {
                        place,
                        text: c[3].to_owned(),
                    });
                } else if let Some(c) = MESSAGE.captures(line) {
                    let from = d.index(&c[1]);
                    let to = d.index(&c[4]);
                    let arrow = &c[2];
                    let marker = c.get(3).map(|m| m.as_str());
                    let head = if arrow.ends_with(">>") {
                        Head::Arrow
                    } else if arrow.ends_with('x') {
                        Head::Cross
                    } else if arrow.ends_with(')') {
                        Head::Open
                    } else {
                        Head::None
                    };
                    d.events.push(Event::Message {
                        from,
                        to,
                        text: c[5].to_owned(),
                        dashed: arrow.contains("--"),
                        head,
                        both: arrow.starts_with("<<"),
                        activate: marker == Some("+"),
                        deactivate: marker == Some("-"),
                    });
                }
            }
        }
    }
    if d.participants.is_empty() {
        return Err(MermaidError::Syntax("diagram nemá účastníky".to_owned()));
    }
    Ok(d)
}

fn has_open_block(events: &[Event]) -> bool {
    let mut depth = 0i32;
    for e in events {
        match e {
            Event::Start { .. } => depth += 1,
            Event::End => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

struct Frame {
    kind: String,
    label: String,
    top: f32,
    min_x: f32,
    max_x: f32,
    dividers: Vec<(f32, String)>,
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let d = parse(source)?;
    let fs = theme.font_size;
    let small = (fs - 1.0).max(8.0);
    let n = d.participants.len();

    // Šířky účastníků a minimální mezery.
    let labels: Vec<Vec<String>> = d
        .participants
        .iter()
        .map(|p| text::wrap(&text::lines(&p.label), fs, false, 200.0))
        .collect();
    let box_w: Vec<f32> = labels
        .iter()
        .map(|l| (text::block(l, fs, false).0 + 28.0).max(90.0))
        .collect();
    let box_h = |i: usize| -> f32 {
        let h = labels[i].len() as f32 * fs * text::LINE_FACTOR + 16.0;
        if d.participants[i].actor {
            h.max(34.0) + 40.0
        } else {
            h.max(36.0)
        }
    };
    let head_h = (0..n).map(box_h).fold(0.0, f32::max);

    let mut gaps: Vec<f32> = (0..n.saturating_sub(1))
        .map(|i| (box_w[i] + box_w[i + 1]) / 2.0 + 24.0)
        .collect();
    let mut constraints: Vec<(usize, usize, f32)> = Vec::new();
    let mut right_extra = 0.0f32;
    let mut left_extra = vec![0.0f32; n];
    for e in &d.events {
        match e {
            Event::Message {
                from, to, text: t, ..
            } => {
                let lines = text::lines(t);
                let w = text::block(&lines, small, false).0;
                if from == to {
                    if *from + 1 < n {
                        constraints.push((*from, *from + 1, w + 60.0));
                    } else {
                        right_extra = right_extra.max(w + 60.0);
                    }
                } else {
                    constraints.push(((*from).min(*to), (*from).max(*to), w + 36.0));
                }
            }
            Event::Note { place, text: t } => {
                let lines = text::lines(t);
                let w = text::block(&lines, small, false).0 + 20.0;
                match *place {
                    Place::Over(a, b) if a != b => constraints.push((a, b, w + 10.0)),
                    Place::Over(a, _) => {
                        if a > 0 {
                            constraints.push((a - 1, a, w / 2.0 + box_w[a - 1] / 2.0 + 10.0));
                        }
                        if a + 1 < n {
                            constraints.push((a, a + 1, w / 2.0 + box_w[a + 1] / 2.0 + 10.0));
                        }
                    }
                    Place::Right(a) => {
                        if a + 1 < n {
                            constraints.push((a, a + 1, w + 20.0 + box_w[a + 1] / 2.0));
                        } else {
                            right_extra = right_extra.max(w + 20.0);
                        }
                    }
                    Place::Left(a) => {
                        if a > 0 {
                            constraints.push((a - 1, a, w + 20.0 + box_w[a - 1] / 2.0));
                        } else {
                            left_extra[0] = left_extra[0].max(w + 20.0);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    constraints.sort_by_key(|&(a, b, _)| b - a);
    for (a, b, need) in constraints {
        let have: f32 = gaps[a..b].iter().sum();
        if have < need {
            let add = (need - have) / (b - a) as f32;
            for g in &mut gaps[a..b] {
                *g += add;
            }
        }
    }
    let mut xs = vec![0.0f32; n];
    for i in 1..n {
        xs[i] = xs[i - 1] + gaps[i - 1];
    }
    let shift = (left_extra[0] - box_w[0] / 2.0).max(0.0) + 10.0;
    for x in &mut xs {
        *x += shift + box_w[0] / 2.0;
    }

    // Svislé rozložení.
    let title_lines = d.title.as_deref().map(text::lines);
    let title_h = title_lines
        .as_ref()
        .map_or(0.0, |l| l.len() as f32 * fs * 1.5 + 14.0);
    let mut y = title_h + head_h + 14.0;
    let top_of_lifelines = title_h + head_h;
    let mut number = 0usize;
    let mut frames: Vec<Frame> = Vec::new();
    let mut done_frames: Vec<(Frame, f32)> = Vec::new();
    let mut active: Vec<Vec<f32>> = vec![Vec::new(); n];
    let mut bars: Vec<(usize, usize, f32, f32)> = Vec::new(); // (účastník, hloubka, od, do)
    #[derive(Debug)]
    struct Msg {
        y: f32,
        from: usize,
        to: usize,
        lines: Vec<String>,
        dashed: bool,
        head: Head,
        both: bool,
        number: Option<usize>,
        depth_from: usize,
        depth_to: usize,
    }
    #[derive(Debug)]
    struct NoteBox {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        lines: Vec<String>,
    }
    let mut msgs: Vec<Msg> = Vec::new();
    let mut notes: Vec<NoteBox> = Vec::new();
    let mut max_x = xs[n - 1] + box_w[n - 1] / 2.0 + right_extra;
    let mut min_x = xs[0] - box_w[0] / 2.0;
    let touch = |frames: &mut Vec<Frame>, a: f32, b: f32| {
        for f in frames.iter_mut() {
            f.min_x = f.min_x.min(a);
            f.max_x = f.max_x.max(b);
        }
    };

    for e in &d.events {
        match e {
            Event::Message {
                from,
                to,
                text: t,
                dashed,
                head,
                both,
                activate,
                deactivate,
            } => {
                let lines = text::wrap(&text::lines(t), small, false, 260.0);
                let th = lines.len() as f32 * small * text::LINE_FACTOR;
                let self_msg = from == to;
                y += th + if self_msg { 6.0 } else { 14.0 };
                number += 1;
                if *activate {
                    active[*to].push(y);
                }
                let depth_from = active[*from].len();
                let depth_to = active[*to].len();
                msgs.push(Msg {
                    y,
                    from: *from,
                    to: *to,
                    lines,
                    dashed: *dashed,
                    head: *head,
                    both: *both,
                    number: d.autonumber.then_some(number),
                    depth_from,
                    depth_to,
                });
                let (a, b) = if self_msg {
                    (xs[*from], xs[*from] + 44.0 + text::width(t, small, false))
                } else {
                    (xs[*from].min(xs[*to]), xs[*from].max(xs[*to]))
                };
                touch(&mut frames, a, b);
                max_x = max_x.max(b);
                if *deactivate && let Some(start) = active[*from].pop() {
                    bars.push((*from, active[*from].len(), start, y));
                }
                y += if self_msg { 26.0 } else { 10.0 };
            }
            Event::Note { place, text: t } => {
                let lines = text::wrap(&text::lines(t), small, false, 220.0);
                let (tw, th) = text::block(&lines, small, false);
                let (w, h) = (tw + 20.0, th + 12.0);
                let x = match *place {
                    Place::Over(a, b) if a != b => {
                        (xs[a] + xs[b]) / 2.0 - w.max(xs[b] - xs[a] + 20.0) / 2.0
                    }
                    Place::Over(a, _) => xs[a] - w / 2.0,
                    Place::Right(a) => xs[a] + 12.0,
                    Place::Left(a) => xs[a] - 12.0 - w,
                };
                let w = match *place {
                    Place::Over(a, b) if a != b => w.max(xs[b] - xs[a] + 20.0),
                    _ => w,
                };
                y += 6.0;
                notes.push(NoteBox { x, y, w, h, lines });
                touch(&mut frames, x, x + w);
                min_x = min_x.min(x);
                max_x = max_x.max(x + w);
                y += h + 10.0;
            }
            Event::Activate(i) => active[*i].push(y),
            Event::Deactivate(i) => {
                if let Some(start) = active[*i].pop() {
                    bars.push((*i, active[*i].len(), start, y));
                }
            }
            Event::Start { kind, label } => {
                y += 10.0;
                frames.push(Frame {
                    kind: kind.clone(),
                    label: label.clone(),
                    top: y,
                    min_x: f32::MAX,
                    max_x: f32::MIN,
                    dividers: Vec::new(),
                });
                y += 22.0;
            }
            Event::Divider { label } => {
                y += 6.0;
                if let Some(f) = frames.last_mut() {
                    f.dividers.push((y, label.clone()));
                }
                y += 20.0;
            }
            Event::End => {
                if let Some(f) = frames.pop() {
                    y += 6.0;
                    if f.min_x <= f.max_x {
                        // Rodič se rozšíří o vnořený blok.
                        let (a, b) = (f.min_x - 12.0, f.max_x + 12.0);
                        touch(&mut frames, a, b);
                    }
                    done_frames.push((f, y));
                    y += 10.0;
                }
            }
        }
    }
    // Neukončené bloky a aktivace se doříznou na konec.
    while let Some(f) = frames.pop() {
        done_frames.push((f, y));
    }
    for (i, stack) in active.iter_mut().enumerate() {
        while let Some(start) = stack.pop() {
            bars.push((i, stack.len(), start, y));
        }
    }
    let bottom_y = y + 14.0;

    let mut canvas = Canvas::new();

    // Rámečky bloků.
    done_frames.sort_by(|a, b| (a.1 - a.0.top).total_cmp(&(b.1 - b.0.top)).reverse());
    for (f, end) in &done_frames {
        if f.min_x > f.max_x || f.kind == "rect" {
            continue;
        }
        let (x0, x1) = (f.min_x - 12.0, f.max_x + 12.0);
        min_x = min_x.min(x0);
        max_x = max_x.max(x1);
        canvas.rect(
            x0,
            f.top,
            x1 - x0,
            end - f.top,
            2.0,
            &Style::shape(None, theme.cluster_stroke, 1.2),
        );
        let tag_w = text::width(&f.kind, small, true) + 18.0;
        canvas.polygon(
            &[
                Pt::new(x0, f.top),
                Pt::new(x0 + tag_w, f.top),
                Pt::new(x0 + tag_w, f.top + 10.0),
                Pt::new(x0 + tag_w - 8.0, f.top + 18.0),
                Pt::new(x0, f.top + 18.0),
            ],
            &Style::shape(Some(theme.background), theme.cluster_stroke, 1.2),
        );
        canvas.text(
            x0 + (tag_w - 4.0) / 2.0,
            f.top + 9.0,
            std::slice::from_ref(&f.kind),
            small,
            theme.accent,
            Anchor::Middle,
            true,
        );
        if !f.label.is_empty() {
            canvas.label(
                x0 + tag_w + 8.0,
                f.top + 9.0,
                &format!("[{}]", text::unquote(&f.label)),
                small,
                theme.text,
                Anchor::Start,
            );
        }
        for (dy, label) in &f.dividers {
            canvas.line(
                Pt::new(x0, *dy),
                Pt::new(x1, *dy),
                &Style::line(theme.cluster_stroke, 1.2).dashed("6 4"),
            );
            if !label.is_empty() {
                canvas.label(
                    x0 + 10.0,
                    dy + 12.0,
                    &format!("[{}]", text::unquote(label)),
                    small,
                    theme.text,
                    Anchor::Start,
                );
            }
        }
    }

    // Čáry života.
    for (i, x) in xs.iter().enumerate() {
        let _ = i;
        canvas.line(
            Pt::new(*x, top_of_lifelines),
            Pt::new(*x, bottom_y),
            &Style::line(theme.muted, 1.0).dashed("4 4"),
        );
    }
    // Aktivace.
    for (p, depth, from, to) in &bars {
        let x = xs[*p] - 4.0 + *depth as f32 * 4.0;
        canvas.rect(
            x,
            *from,
            8.0,
            (to - from).max(8.0),
            1.0,
            &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.2),
        );
    }
    // Poznámky.
    for note in &notes {
        canvas.rect(
            note.x,
            note.y,
            note.w,
            note.h,
            2.0,
            &Style::shape(Some(theme.background), theme.accent, 1.2),
        );
        canvas.text(
            note.x + note.w / 2.0,
            note.y + note.h / 2.0,
            &note.lines,
            small,
            theme.text,
            Anchor::Middle,
            false,
        );
    }
    // Zprávy.
    for m in &msgs {
        let color = theme.line;
        let mut style = Style::line(color, 1.5);
        if m.dashed {
            style = style.dashed("5 4");
        }
        let off = |depth: usize| {
            if depth > 0 {
                4.0 + (depth - 1) as f32 * 4.0
            } else {
                0.0
            }
        };
        if m.from == m.to {
            let x = xs[m.from] + off(m.depth_from);
            let pts = [
                Pt::new(x, m.y),
                Pt::new(x + 40.0, m.y),
                Pt::new(x + 40.0, m.y + 20.0),
                Pt::new(x + head_back(m.head), m.y + 20.0),
            ];
            let d = format!(
                "M{} L{} L{} L{}",
                coord(pts[0]),
                coord(pts[1]),
                coord(pts[2]),
                coord(pts[3])
            );
            canvas.path(&d, &style);
            canvas.head(
                m.head,
                Pt::new(x, m.y + 20.0),
                Pt::new(x + 12.0, m.y + 20.0),
                color,
                theme.background,
            );
            canvas.text(
                x + 6.0,
                m.y - (m.lines.len() as f32 * small * text::LINE_FACTOR) / 2.0 - 4.0,
                &m.lines,
                small,
                theme.text,
                Anchor::Start,
                false,
            );
        } else {
            let dir = if xs[m.to] > xs[m.from] { 1.0 } else { -1.0 };
            let a = Pt::new(xs[m.from] + dir * off(m.depth_from), m.y);
            let b = Pt::new(xs[m.to] - dir * off(m.depth_to), m.y);
            let end = Pt::new(b.x - dir * m.head.len(), m.y);
            let start = if m.both {
                Pt::new(a.x + dir * Head::Arrow.len(), m.y)
            } else {
                a
            };
            canvas.line(start, end, &style);
            canvas.head(m.head, b, a, color, theme.background);
            if m.both {
                canvas.head(Head::Arrow, a, b, color, theme.background);
            }
            let th = m.lines.len() as f32 * small * text::LINE_FACTOR;
            canvas.text(
                (a.x + b.x) / 2.0,
                m.y - th / 2.0 - 5.0,
                &m.lines,
                small,
                theme.text,
                Anchor::Middle,
                false,
            );
        }
        if let Some(num) = m.number {
            let x = xs[m.from];
            canvas.ellipse(x, m.y, 7.5, 7.5, &Style::filled(theme.accent));
            canvas.label(
                x,
                m.y,
                &num.to_string(),
                small - 2.0,
                theme.background,
                Anchor::Middle,
            );
        }
    }
    // Účastníci nahoře a dole.
    for (i, p) in d.participants.iter().enumerate() {
        for top in [title_h, bottom_y] {
            let w = box_w[i];
            let h = box_h(i);
            if p.actor {
                actor(&mut canvas, xs[i], top, h, &labels[i], theme);
            } else {
                canvas.rect(
                    xs[i] - w / 2.0,
                    top,
                    w,
                    h,
                    3.0,
                    &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
                );
                canvas.text(
                    xs[i],
                    top + h / 2.0,
                    &labels[i],
                    fs,
                    theme.text,
                    Anchor::Middle,
                    false,
                );
            }
        }
    }
    if let Some(lines) = &title_lines {
        canvas.text(
            (min_x + max_x) / 2.0,
            title_h / 2.0,
            lines,
            fs * 1.2,
            theme.accent,
            Anchor::Middle,
            true,
        );
    }

    let bottom = bottom_y + head_h;
    Ok(finish(canvas, Pt::new(min_x, 0.0), Pt::new(max_x, bottom)))
}

fn head_back(head: Head) -> f32 {
    head.len()
}

fn coord(p: Pt) -> String {
    format!("{},{}", super::svg::num(p.x), super::svg::num(p.y))
}

/// Postavička aktéra (hlava, tělo, ruce, nohy) s popiskem pod ní.
fn actor(canvas: &mut Canvas, x: f32, top: f32, h: f32, label: &[String], theme: &Theme) {
    let line = Style::line(theme.node_stroke, 1.5);
    canvas.ellipse(
        x,
        top + 9.0,
        7.0,
        7.0,
        &Style::shape(Some(theme.node_fill), theme.node_stroke, 1.5),
    );
    canvas.line(Pt::new(x, top + 16.0), Pt::new(x, top + 30.0), &line);
    canvas.line(
        Pt::new(x - 10.0, top + 22.0),
        Pt::new(x + 10.0, top + 22.0),
        &line,
    );
    canvas.line(Pt::new(x, top + 30.0), Pt::new(x - 8.0, top + 40.0), &line);
    canvas.line(Pt::new(x, top + 30.0), Pt::new(x + 8.0, top + 40.0), &line);
    canvas.text(
        x,
        top + 40.0 + (h - 40.0) / 2.0,
        label,
        theme.font_size,
        theme.text,
        Anchor::Middle,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_text(text: &str) -> Diagram {
        render(&Source::parse(text), &Theme::amoled()).expect("diagram")
    }

    #[test]
    fn parses_participants_aliases_and_arrows() {
        let d = parse(&Source::parse(
            "sequenceDiagram\nparticipant U as Uživatel\nactor B\nU->>S: a\nS-->>U: b\nU-xS: c\nU-)S: d\nU->S: e\nU<<->>S: f",
        ))
        .expect("diagram");
        assert_eq!(d.participants[0].label, "Uživatel");
        assert!(d.participants[1].actor);
        let heads: Vec<(Head, bool)> = d
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Message { head, dashed, .. } => Some((*head, *dashed)),
                _ => None,
            })
            .collect();
        assert_eq!(
            heads,
            [
                (Head::Arrow, false),
                (Head::Arrow, true),
                (Head::Cross, false),
                (Head::Open, false),
                (Head::None, false),
                (Head::Arrow, false),
            ]
        );
    }

    #[test]
    fn parses_activation_notes_and_blocks() {
        let d = parse(&Source::parse(
            "sequenceDiagram\nA->>+B: x\nB-->>-A: y\nNote over A,B: poznámka\nNote right of B: p\nloop každou minutu\nA->>B: z\nend\nalt ok\nA->>B: 1\nelse chyba\nA->>B: 2\nend",
        ))
        .expect("diagram");
        let starts = d
            .events
            .iter()
            .filter(|e| matches!(e, Event::Start { .. }))
            .count();
        let ends = d.events.iter().filter(|e| matches!(e, Event::End)).count();
        assert_eq!((starts, ends), (2, 2));
        assert!(d.events.iter().any(|e| matches!(
            e,
            Event::Note {
                place: Place::Over(0, 1),
                ..
            }
        )));
        assert!(
            d.events
                .iter()
                .any(|e| matches!(e, Event::Message { activate: true, .. }))
        );
        assert!(d.events.iter().any(|e| matches!(
            e,
            Event::Message {
                deactivate: true,
                ..
            }
        )));
    }

    #[test]
    fn renders_the_fixture_sequence() {
        let d = render_text(
            "sequenceDiagram\n    participant U as Uživatel\n    participant S as Samar\n    U->>S: Otevři poznámku\n    S-->>U: Obsah\n    Note over U,S: Poznámka přes oba\n    alt nalezeno\n        S->>U: Zobraz\n    else nenalezeno\n        S->>U: Chyba\n    end",
        );
        assert!(d.width > 200.0 && d.height > 250.0);
        for word in [
            "Uživatel",
            "Samar",
            "alt",
            "nalezeno",
            "nenalezeno",
            "Poznámka přes oba",
        ] {
            assert!(d.svg.contains(word), "{word}");
        }
    }

    #[test]
    fn long_messages_widen_the_gap_between_participants() {
        let short = render_text("sequenceDiagram\nA->>B: ok");
        let long = render_text(
            "sequenceDiagram\nA->>B: velmi dlouhý popisek zprávy mezi účastníky diagramu",
        );
        assert!(long.width > short.width + 100.0);
    }

    #[test]
    fn self_messages_and_autonumber_render() {
        let d = render_text("sequenceDiagram\nautonumber\nA->>A: sám sobě\nA->>B: ven");
        assert!(d.svg.contains("sám sobě") && d.svg.contains(">2<"));
    }

    #[test]
    fn diagram_without_participants_is_an_error() {
        assert!(parse(&Source::parse("sequenceDiagram")).is_err());
    }
}
