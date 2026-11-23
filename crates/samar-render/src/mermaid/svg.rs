//! Malé plátno pro skládání SVG: tvary, text, křivky a šipky. Šipky se kreslí jako cesty (ne jako
//! `<marker>`), takže vypadají stejně ve `resvg` i v jiných prohlížečích exportovaného SVG.

use std::fmt::Write;

use super::text::{self, FAMILY, LINE_FACTOR};

/// Barva jako RGB.
pub type Rgb = [u8; 3];

/// Bod v rovině.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn dist(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// Bod posunutý o `by` ve směru od `self` k `to`.
    pub fn toward(self, to: Self, by: f32) -> Self {
        let d = self.dist(to);
        if d < 1e-3 {
            return self;
        }
        Self::new(
            self.x + (to.x - self.x) * by / d,
            self.y + (to.y - self.y) * by / d,
        )
    }
}

/// Barva jako `#rrggbb`.
pub fn hex(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// Výplň, obrys a čárkování tvaru.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    pub fill: Option<Rgb>,
    pub stroke: Option<Rgb>,
    pub width: f32,
    pub dash: Option<String>,
    pub opacity: Option<f32>,
}

impl Style {
    pub fn line(color: Rgb, width: f32) -> Self {
        Self {
            fill: None,
            stroke: Some(color),
            width,
            dash: None,
            opacity: None,
        }
    }

    pub fn shape(fill: Option<Rgb>, stroke: Rgb, width: f32) -> Self {
        Self {
            fill,
            stroke: Some(stroke),
            width,
            dash: None,
            opacity: None,
        }
    }

    pub fn filled(color: Rgb) -> Self {
        Self {
            fill: Some(color),
            ..Self::default()
        }
    }

    pub fn dashed(mut self, dash: &str) -> Self {
        self.dash = Some(dash.to_owned());
        self
    }

    fn attrs(&self) -> String {
        let mut out = String::new();
        match self.fill {
            Some(c) => {
                let _ = write!(out, " fill=\"{}\"", hex(c));
            }
            None => out.push_str(" fill=\"none\""),
        }
        if let Some(c) = self.stroke {
            let _ = write!(
                out,
                " stroke=\"{}\" stroke-width=\"{}\"",
                hex(c),
                num(self.width)
            );
            if let Some(dash) = &self.dash {
                let _ = write!(out, " stroke-dasharray=\"{}\"", escape(dash));
            }
            out.push_str(" stroke-linejoin=\"round\" stroke-linecap=\"round\"");
        }
        if let Some(o) = self.opacity {
            let _ = write!(out, " opacity=\"{}\"", num(o));
        }
        out
    }
}

/// Číslo pro SVG: bez zbytečných desetinných míst.
pub fn num(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-4 {
        format!("{}", rounded.round() as i64)
    } else {
        format!("{rounded}")
    }
}

/// Escapování textu a atributů.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// Zarovnání textu k bodu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
}

/// Druh hrotu na konci čáry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    None,
    /// Plný trojúhelník.
    Arrow,
    /// Otevřená šipka „V“.
    Open,
    /// Křížek.
    Cross,
    /// Kroužek.
    Circle,
    /// Prázdný trojúhelník (dědičnost, realizace).
    Triangle,
    /// Plný kosočtverec (kompozice).
    Diamond,
    /// Prázdný kosočtverec (agregace).
    DiamondHollow,
}

impl Head {
    /// O kolik se čára před hrotem zkrátí.
    pub fn len(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Arrow => 9.0,
            Self::Open => 1.0,
            Self::Cross => 4.0,
            Self::Circle => 9.0,
            Self::Triangle => 13.0,
            Self::Diamond | Self::DiamondHollow => 18.0,
        }
    }
}

/// Příkaz cesty; oblouky se při vytvoření převedou na kubické křivky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    Move(Pt),
    Line(Pt),
    Cubic(Pt, Pt, Pt),
    Close,
}

/// Jeden prvek scény.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        style: Style,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        style: Style,
    },
    Polygon {
        points: Vec<Pt>,
        style: Style,
    },
    Path {
        cmds: Vec<PathCmd>,
        style: Style,
    },
    Line {
        a: Pt,
        b: Pt,
        style: Style,
    },
    /// Řádky textu vystředěné svisle kolem `y`; `x` podle zarovnání.
    Text {
        x: f32,
        y: f32,
        lines: Vec<String>,
        size: f32,
        color: Rgb,
        anchor: Anchor,
        bold: bool,
    },
}

/// Hotový diagram jako seznam prvků: z něj se kreslí editor (Iced canvas) i export do SVG.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    /// Posun obsahu (okraj kolem diagramu).
    pub dx: f32,
    pub dy: f32,
    pub prims: Vec<Prim>,
}

impl Scene {
    /// Diagram jako SVG (export).
    pub fn to_svg(&self) -> String {
        let mut body = String::new();
        for prim in &self.prims {
            prim.write_svg(&mut body);
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n<g transform=\"translate({} {})\">\n{}</g>\n</svg>\n",
            num(self.width),
            num(self.height),
            num(self.width),
            num(self.height),
            num(self.dx),
            num(self.dy),
            body
        )
    }
}

impl Prim {
    fn write_svg(&self, out: &mut String) {
        match self {
            Self::Rect {
                x,
                y,
                w,
                h,
                radius,
                style,
            } => {
                let _ = writeln!(
                    out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"{}/>",
                    num(*x),
                    num(*y),
                    num(*w),
                    num(*h),
                    num(*radius),
                    style.attrs()
                );
            }
            Self::Ellipse {
                cx,
                cy,
                rx,
                ry,
                style,
            } => {
                let _ = writeln!(
                    out,
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"{}/>",
                    num(*cx),
                    num(*cy),
                    num(*rx),
                    num(*ry),
                    style.attrs()
                );
            }
            Self::Polygon { points, style } => {
                let list: Vec<String> = points.iter().map(|p| pt(*p)).collect();
                let _ = writeln!(
                    out,
                    "<polygon points=\"{}\"{}/>",
                    list.join(" "),
                    style.attrs()
                );
            }
            Self::Path { cmds, style } => {
                let _ = writeln!(out, "<path d=\"{}\"{}/>", path_data(cmds), style.attrs());
            }
            Self::Line { a, b, style } => {
                let _ = writeln!(
                    out,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{}/>",
                    num(a.x),
                    num(a.y),
                    num(b.x),
                    num(b.y),
                    style.attrs()
                );
            }
            Self::Text {
                x,
                y,
                lines,
                size,
                color,
                anchor,
                bold,
            } => {
                let lh = size * LINE_FACTOR;
                let first = y - (lines.len() as f32 - 1.0) * lh / 2.0 + size * 0.35;
                let anchor = match anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                };
                let weight = if *bold { " font-weight=\"bold\"" } else { "" };
                let _ = write!(
                    out,
                    "<text x=\"{}\" y=\"{}\" font-family=\"{FAMILY}\" font-size=\"{}\" fill=\"{}\" text-anchor=\"{anchor}\"{weight} xml:space=\"preserve\">",
                    num(*x),
                    num(first),
                    num(*size),
                    hex(*color)
                );
                for (i, line) in lines.iter().enumerate() {
                    if i == 0 {
                        let _ = write!(out, "<tspan x=\"{}\">{}</tspan>", num(*x), escape(line));
                    } else {
                        let _ = write!(
                            out,
                            "<tspan x=\"{}\" dy=\"{}\">{}</tspan>",
                            num(*x),
                            num(lh),
                            escape(line)
                        );
                    }
                }
                out.push_str("</text>\n");
            }
        }
    }
}

/// Data cesty pro atribut `d`.
fn path_data(cmds: &[PathCmd]) -> String {
    let mut d = String::new();
    for cmd in cmds {
        if !d.is_empty() {
            d.push(' ');
        }
        match cmd {
            PathCmd::Move(p) => {
                let _ = write!(d, "M{}", pt(*p));
            }
            PathCmd::Line(p) => {
                let _ = write!(d, "L{}", pt(*p));
            }
            PathCmd::Cubic(a, b, c) => {
                let _ = write!(d, "C{} {} {}", pt(*a), pt(*b), pt(*c));
            }
            PathCmd::Close => d.push('Z'),
        }
    }
    d
}

/// Převede data cesty (`M`, `L`, `C`, `Q`, `A`, `Z`, absolutní souřadnice) na příkazy; oblouky
/// a kvadratické křivky se převedou na kubické.
pub fn parse_path(d: &str) -> Vec<PathCmd> {
    let spaced: String = d
        .chars()
        .map(|c| {
            if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
                format!(" {c} ")
            } else if c == ',' {
                " ".to_owned()
            } else {
                c.to_string()
            }
        })
        .collect();
    let mut tokens = spaced.split_whitespace().peekable();
    let mut out = Vec::new();
    let mut cur = Pt::default();
    let mut start = Pt::default();
    let mut cmd = ' ';
    let num_next = |tokens: &mut std::iter::Peekable<std::str::SplitWhitespace<'_>>| {
        tokens.next().and_then(|t| t.parse::<f32>().ok())
    };
    while let Some(&token) = tokens.peek() {
        if token.len() == 1 && token.chars().all(|c| c.is_ascii_alphabetic()) {
            cmd = token.chars().next().unwrap_or(' ');
            tokens.next();
            if cmd == 'Z' || cmd == 'z' {
                out.push(PathCmd::Close);
                cur = start;
            }
            continue;
        }
        let read = |n: usize, tokens: &mut std::iter::Peekable<std::str::SplitWhitespace<'_>>| {
            (0..n)
                .map(|_| num_next(tokens))
                .collect::<Option<Vec<f32>>>()
        };
        match cmd {
            'M' | 'L' => {
                let Some(v) = read(2, &mut tokens) else { break };
                cur = Pt::new(v[0], v[1]);
                if cmd == 'M' {
                    start = cur;
                    out.push(PathCmd::Move(cur));
                    cmd = 'L';
                } else {
                    out.push(PathCmd::Line(cur));
                }
            }
            'C' => {
                let Some(v) = read(6, &mut tokens) else { break };
                let end = Pt::new(v[4], v[5]);
                out.push(PathCmd::Cubic(
                    Pt::new(v[0], v[1]),
                    Pt::new(v[2], v[3]),
                    end,
                ));
                cur = end;
            }
            'Q' => {
                let Some(v) = read(4, &mut tokens) else { break };
                let (q, end) = (Pt::new(v[0], v[1]), Pt::new(v[2], v[3]));
                let c1 = Pt::new(
                    cur.x + 2.0 / 3.0 * (q.x - cur.x),
                    cur.y + 2.0 / 3.0 * (q.y - cur.y),
                );
                let c2 = Pt::new(
                    end.x + 2.0 / 3.0 * (q.x - end.x),
                    end.y + 2.0 / 3.0 * (q.y - end.y),
                );
                out.push(PathCmd::Cubic(c1, c2, end));
                cur = end;
            }
            'A' => {
                let Some(v) = read(7, &mut tokens) else { break };
                let end = Pt::new(v[5], v[6]);
                arc_to_cubics(cur, v[0], v[1], v[3] != 0.0, v[4] != 0.0, end, &mut out);
                cur = end;
            }
            _ => {
                tokens.next();
            }
        }
    }
    out
}

/// Eliptický oblouk bez natočení (SVG `A`) jako kubické křivky.
fn arc_to_cubics(
    from: Pt,
    rx: f32,
    ry: f32,
    large: bool,
    sweep: bool,
    to: Pt,
    out: &mut Vec<PathCmd>,
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-6 || ry < 1e-6 || from.dist(to) < 1e-6 {
        out.push(PathCmd::Line(to));
        return;
    }
    let (x1p, y1p) = ((from.x - to.x) / 2.0, (from.y - to.y) / 2.0);
    let lambda = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
    if lambda > 1.0 {
        let k = lambda.sqrt();
        rx *= k;
        ry *= k;
    }
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let num_ = rx * rx * ry * ry - den;
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let coef = if den < 1e-12 {
        0.0
    } else {
        sign * (num_ / den).max(0.0).sqrt()
    };
    let (cxp, cyp) = (coef * rx * y1p / ry, -coef * ry * x1p / rx);
    let (cx, cy) = (cxp + (from.x + to.x) / 2.0, cyp + (from.y + to.y) / 2.0);
    let theta1 = ((y1p - cyp) / ry).atan2((x1p - cxp) / rx);
    let theta2 = ((-y1p - cyp) / ry).atan2((-x1p - cxp) / rx);
    let mut delta = theta2 - theta1;
    if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    } else if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    }
    let segments = (delta.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as usize;
    let step = delta / segments as f32;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    for i in 0..segments {
        let a1 = theta1 + step * i as f32;
        let a2 = a1 + step;
        let p = |a: f32| Pt::new(cx + rx * a.cos(), cy + ry * a.sin());
        let d = |a: f32| Pt::new(-rx * a.sin(), ry * a.cos());
        let (p1, p2, d1, d2) = (p(a1), p(a2), d(a1), d(a2));
        let end = if i + 1 == segments { to } else { p2 };
        out.push(PathCmd::Cubic(
            Pt::new(p1.x + t * d1.x, p1.y + t * d1.y),
            Pt::new(p2.x - t * d2.x, p2.y - t * d2.y),
            end,
        ));
    }
}

/// Plátno: zaznamenává prvky scény.
#[derive(Debug, Default)]
pub struct Canvas {
    prims: Vec<Prim>,
}

impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }

    /// Obdélník se zaoblenými rohy.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, style: &Style) {
        self.prims.push(Prim::Rect {
            x,
            y,
            w,
            h,
            radius,
            style: style.clone(),
        });
    }

    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, style: &Style) {
        self.prims.push(Prim::Ellipse {
            cx,
            cy,
            rx,
            ry,
            style: style.clone(),
        });
    }

    pub fn polygon(&mut self, points: &[Pt], style: &Style) {
        self.prims.push(Prim::Polygon {
            points: points.to_vec(),
            style: style.clone(),
        });
    }

    /// Cesta zadaná datovým řetězcem jako atribut `d` v SVG (viz [`parse_path`]).
    pub fn path(&mut self, d: &str, style: &Style) {
        self.prims.push(Prim::Path {
            cmds: parse_path(d),
            style: style.clone(),
        });
    }

    pub fn line(&mut self, a: Pt, b: Pt, style: &Style) {
        self.prims.push(Prim::Line {
            a,
            b,
            style: style.clone(),
        });
    }

    /// Hladká křivka procházející body.
    pub fn curve(&mut self, points: &[Pt], style: &Style) {
        self.path(&smooth(points), style);
    }

    /// Řádky textu vystředěné svisle kolem `y` (`x` podle zarovnání).
    #[expect(
        clippy::too_many_arguments,
        reason = "text se volá všude, osm skalárních parametrů je čitelnější než pomocná struktura"
    )]
    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        lines: &[String],
        size: f32,
        color: Rgb,
        anchor: Anchor,
        bold: bool,
    ) {
        if lines.iter().all(String::is_empty) {
            return;
        }
        self.prims.push(Prim::Text {
            x,
            y,
            lines: lines.to_vec(),
            size,
            color,
            anchor,
            bold,
        });
    }

    /// Jednořádkový text, který se svisle vystředí.
    pub fn label(&mut self, x: f32, y: f32, s: &str, size: f32, color: Rgb, anchor: Anchor) {
        self.text(x, y, &[s.to_owned()], size, color, anchor, false);
    }

    /// Popisek hrany: text na obdélníku v barvě pozadí, který přeruší čáru pod ním.
    pub fn edge_label(&mut self, at: Pt, lines: &[String], size: f32, color: Rgb, bg: Rgb) {
        let (w, h) = text::block(lines, size, false);
        self.rect(
            at.x - w / 2.0 - 4.0,
            at.y - h / 2.0 - 2.0,
            w + 8.0,
            h + 4.0,
            3.0,
            &Style::filled(bg),
        );
        self.text(at.x, at.y, lines, size, color, Anchor::Middle, false);
    }

    /// Hrot šipky v bodě `tip`; čára k němu přichází z bodu `from`.
    pub fn head(&mut self, kind: Head, tip: Pt, from: Pt, color: Rgb, bg: Rgb) {
        if kind == Head::None || tip.dist(from) < 1e-3 {
            return;
        }
        let back = tip.toward(from, kind.len().max(1.0));
        // jednotkové vektory: `u` podél čáry směrem ke hrotu, `n` kolmo na ni
        let d = tip.dist(back).max(1e-3);
        let u = Pt::new((tip.x - back.x) / d, (tip.y - back.y) / d);
        let n = Pt::new(-u.y, u.x);
        let at = |along: f32, across: f32| {
            Pt::new(
                tip.x - u.x * along + n.x * across,
                tip.y - u.y * along + n.y * across,
            )
        };
        let solid = Style::shape(Some(color), color, 1.0);
        let hollow = Style::shape(Some(bg), color, 1.4);
        match kind {
            Head::None => {}
            Head::Arrow => self.polygon(&[tip, at(9.0, 4.5), at(9.0, -4.5)], &solid),
            Head::Open => self.prims.push(Prim::Path {
                cmds: vec![
                    PathCmd::Move(at(10.0, 5.0)),
                    PathCmd::Line(tip),
                    PathCmd::Line(at(10.0, -5.0)),
                ],
                style: Style::line(color, 1.4),
            }),
            Head::Cross => {
                let line = Style::line(color, 1.6);
                self.line(at(-4.0, -4.5), at(4.0 + 2.0, 4.5), &line);
                self.line(at(-4.0, 4.5), at(4.0 + 2.0, -4.5), &line);
            }
            Head::Circle => {
                let c = at(4.5, 0.0);
                self.ellipse(c.x, c.y, 4.5, 4.5, &hollow);
            }
            Head::Triangle => self.polygon(&[tip, at(13.0, 6.0), at(13.0, -6.0)], &hollow),
            Head::Diamond => {
                self.polygon(&[tip, at(9.0, 5.0), at(18.0, 0.0), at(9.0, -5.0)], &solid)
            }
            Head::DiamondHollow => {
                self.polygon(&[tip, at(9.0, 5.0), at(18.0, 0.0), at(9.0, -5.0)], &hollow)
            }
        }
    }

    /// Dokončí scénu o rozměrech `w` × `h`, obsah posunutý o `(dx, dy)`.
    pub fn finish(self, w: f32, h: f32, dx: f32, dy: f32) -> Scene {
        Scene {
            width: w,
            height: h,
            dx,
            dy,
            prims: self.prims,
        }
    }
}

fn pt(p: Pt) -> String {
    format!("{},{}", num(p.x), num(p.y))
}

/// Cesta hladce procházející body (Catmull-Rom převedený na kubické Bézierovy křivky).
pub fn smooth(points: &[Pt]) -> String {
    match points {
        [] => String::new(),
        [a] => format!("M{}", pt(*a)),
        [a, b] => format!("M{} L{}", pt(*a), pt(*b)),
        _ => {
            let mut d = format!("M{}", pt(points[0]));
            for i in 0..points.len() - 1 {
                let p0 = points[i.saturating_sub(1)];
                let p1 = points[i];
                let p2 = points[i + 1];
                let p3 = points[(i + 2).min(points.len() - 1)];
                let c1 = Pt::new(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0);
                let c2 = Pt::new(p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0);
                let _ = write!(d, " C{} {} {}", pt(c1), pt(c2), pt(p2));
            }
            d
        }
    }
}

/// Tvar, jehož obrys potřebuje hrana: kam z uzlu vychází čára.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    Box,
    Ellipse,
    Diamond,
}

/// Průsečík obrysu uzlu (střed `c`, rozměry `w` × `h`) s přímkou ze středu k bodu `toward`.
pub fn exit_point(outline: Outline, c: Pt, w: f32, h: f32, toward: Pt) -> Pt {
    let dx = toward.x - c.x;
    let dy = toward.y - c.y;
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return c;
    }
    let (hw, hh) = (w / 2.0, h / 2.0);
    let t = match outline {
        Outline::Box => {
            let tx = if dx.abs() < 1e-4 {
                f32::MAX
            } else {
                hw / dx.abs()
            };
            let ty = if dy.abs() < 1e-4 {
                f32::MAX
            } else {
                hh / dy.abs()
            };
            tx.min(ty)
        }
        Outline::Ellipse => 1.0 / ((dx / hw).powi(2) + (dy / hh).powi(2)).sqrt(),
        Outline::Diamond => 1.0 / (dx.abs() / hw + dy.abs() / hh),
    };
    Pt::new(c.x + dx * t, c.y + dy * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_trims_zeros() {
        assert_eq!(num(3.0), "3");
        assert_eq!(num(3.456), "3.46");
        assert_eq!(num(-0.0), "0");
    }

    #[test]
    fn escape_handles_markup() {
        assert_eq!(escape("a<b>&\"c\""), "a&lt;b&gt;&amp;&quot;c&quot;");
        assert_eq!(escape("it's"), "it&#39;s");
    }

    #[test]
    fn dash_attribute_cannot_inject_markup() {
        let evil =
            super::super::source::UserStyle::parse("stroke-dasharray:1\"/><script>x</script>");
        assert_eq!(evil.dash, None);
        let ok = super::super::source::UserStyle::parse("stroke-dasharray:5 5");
        assert_eq!(ok.dash.as_deref(), Some("5 5"));
        let mut c = Canvas::new();
        let style = Style::line([0; 3], 1.0).dashed("1\"><b>");
        c.line(Pt::new(0.0, 0.0), Pt::new(1.0, 1.0), &style);
        assert!(!c.finish(2.0, 2.0, 0.0, 0.0).to_svg().contains("<b>"));
    }

    #[test]
    fn exit_point_lies_on_the_outline() {
        let c = Pt::new(0.0, 0.0);
        let p = exit_point(Outline::Box, c, 100.0, 40.0, Pt::new(100.0, 0.0));
        assert!((p.x - 50.0).abs() < 1e-3 && p.y.abs() < 1e-3);
        let p = exit_point(Outline::Box, c, 100.0, 40.0, Pt::new(0.0, -90.0));
        assert!((p.y + 20.0).abs() < 1e-3);
        let p = exit_point(Outline::Diamond, c, 100.0, 40.0, Pt::new(50.0, 20.0));
        assert!((p.x.abs() / 50.0 + p.y.abs() / 20.0 - 1.0).abs() < 1e-3);
        let p = exit_point(Outline::Ellipse, c, 100.0, 100.0, Pt::new(0.0, 10.0));
        assert!((p.y - 50.0).abs() < 1e-3);
    }

    #[test]
    fn smooth_starts_with_move_and_uses_curves_for_many_points() {
        let d = smooth(&[Pt::new(0.0, 0.0), Pt::new(10.0, 10.0), Pt::new(0.0, 20.0)]);
        assert!(d.starts_with("M0,0") && d.contains('C'));
        assert_eq!(smooth(&[Pt::new(0.0, 0.0), Pt::new(1.0, 1.0)]), "M0,0 L1,1");
    }

    #[test]
    fn text_is_escaped_and_multiline() {
        let mut c = Canvas::new();
        c.text(
            5.0,
            5.0,
            &["a<b".to_owned(), "c".to_owned()],
            14.0,
            [1, 2, 3],
            Anchor::Middle,
            false,
        );
        let svg = c.finish(10.0, 10.0, 0.0, 0.0).to_svg();
        assert!(svg.contains("a&lt;b") && svg.contains("dy="));
    }

    #[test]
    fn parse_path_reads_lines_curves_and_close() {
        let cmds = parse_path("M0,0 L10,0 C10,5 5,10 0,10 Z");
        assert_eq!(cmds.len(), 4);
        assert_eq!(cmds[0], PathCmd::Move(Pt::new(0.0, 0.0)));
        assert_eq!(cmds[3], PathCmd::Close);
        assert_eq!(path_data(&cmds), "M0,0 L10,0 C10,5 5,10 0,10 Z");
    }

    #[test]
    fn arcs_become_cubics_that_end_at_the_target() {
        // půlkruh o poloměru 10 ze (0,0) do (20,0)
        let cmds = parse_path("M0,0 A10,10 0 0 1 20,0");
        let cubics: Vec<_> = cmds
            .iter()
            .filter(|c| matches!(c, PathCmd::Cubic(..)))
            .collect();
        assert_eq!(cubics.len(), 2);
        let Some(PathCmd::Cubic(_, _, end)) = cmds.last() else {
            panic!("chybí oblouk")
        };
        assert!((end.x - 20.0).abs() < 1e-3 && end.y.abs() < 1e-3);
        // střed prvního segmentu leží na kružnici
        if let PathCmd::Cubic(a, b, e) = cubics[0] {
            let mid = Pt::new(
                (0.0 + 3.0 * a.x + 3.0 * b.x + e.x) / 8.0,
                (0.0 + 3.0 * a.y + 3.0 * b.y + e.y) / 8.0,
            );
            assert!((mid.dist(Pt::new(10.0, 0.0)) - 10.0).abs() < 0.1, "{mid:?}");
        }
    }

    #[test]
    fn quadratic_and_degenerate_arcs_are_handled() {
        assert_eq!(parse_path("M0,0 Q5,5 10,0").len(), 2);
        let line = parse_path("M0,0 A0,0 0 0 1 5,5");
        assert_eq!(line[1], PathCmd::Line(Pt::new(5.0, 5.0)));
        assert!(parse_path("garbage").is_empty());
    }

    #[test]
    fn scene_serializes_every_primitive_kind() {
        let mut c = Canvas::new();
        let st = Style::shape(Some([1, 2, 3]), [4, 5, 6], 1.0);
        c.rect(0.0, 0.0, 5.0, 5.0, 1.0, &st);
        c.ellipse(1.0, 1.0, 2.0, 2.0, &st);
        c.polygon(
            &[Pt::new(0.0, 0.0), Pt::new(1.0, 0.0), Pt::new(0.0, 1.0)],
            &st,
        );
        c.path("M0,0 L1,1", &st);
        c.line(Pt::new(0.0, 0.0), Pt::new(1.0, 1.0), &st);
        c.label(1.0, 1.0, "x", 10.0, [0; 3], Anchor::Start);
        let scene = c.finish(10.0, 10.0, 1.0, 2.0);
        assert_eq!(scene.prims.len(), 6);
        let svg = scene.to_svg();
        for tag in [
            "<rect",
            "<ellipse",
            "<polygon",
            "<path",
            "<line",
            "<text",
            "translate(1 2)",
        ] {
            assert!(svg.contains(tag), "{tag}");
        }
    }
}
