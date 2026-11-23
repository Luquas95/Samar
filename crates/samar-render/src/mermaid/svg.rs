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
#[derive(Debug, Clone, Default)]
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

/// Plátno: tělo SVG skládané po prvcích.
#[derive(Debug, Default)]
pub struct Canvas {
    body: String,
}

impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }

    /// Obdélník se zaoblenými rohy.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, style: &Style) {
        let _ = writeln!(
            self.body,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"{}/>",
            num(x),
            num(y),
            num(w),
            num(h),
            num(radius),
            style.attrs()
        );
    }

    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, style: &Style) {
        let _ = writeln!(
            self.body,
            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"{}/>",
            num(cx),
            num(cy),
            num(rx),
            num(ry),
            style.attrs()
        );
    }

    pub fn polygon(&mut self, points: &[Pt], style: &Style) {
        let list: Vec<String> = points
            .iter()
            .map(|p| format!("{},{}", num(p.x), num(p.y)))
            .collect();
        let _ = writeln!(
            self.body,
            "<polygon points=\"{}\"{}/>",
            list.join(" "),
            style.attrs()
        );
    }

    /// Cesta zadaná atributem `d`.
    pub fn path(&mut self, d: &str, style: &Style) {
        let _ = writeln!(self.body, "<path d=\"{d}\"{}/>", style.attrs());
    }

    pub fn line(&mut self, a: Pt, b: Pt, style: &Style) {
        let _ = writeln!(
            self.body,
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{}/>",
            num(a.x),
            num(a.y),
            num(b.x),
            num(b.y),
            style.attrs()
        );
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
        let lh = size * LINE_FACTOR;
        let first = y - (lines.len() as f32 - 1.0) * lh / 2.0 + size * 0.35;
        let anchor = match anchor {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
        };
        let weight = if bold { " font-weight=\"bold\"" } else { "" };
        let _ = write!(
            self.body,
            "<text x=\"{}\" y=\"{}\" font-family=\"{FAMILY}\" font-size=\"{}\" fill=\"{}\" text-anchor=\"{anchor}\"{weight} xml:space=\"preserve\">",
            num(x),
            num(first),
            num(size),
            hex(color)
        );
        for (i, line) in lines.iter().enumerate() {
            if i == 0 {
                let _ = write!(
                    self.body,
                    "<tspan x=\"{}\">{}</tspan>",
                    num(x),
                    escape(line)
                );
            } else {
                let _ = write!(
                    self.body,
                    "<tspan x=\"{}\" dy=\"{}\">{}</tspan>",
                    num(x),
                    num(lh),
                    escape(line)
                );
            }
        }
        self.body.push_str("</text>\n");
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
            Head::Open => {
                let _ = writeln!(
                    self.body,
                    "<path d=\"M{} L{} L{}\"{}/>",
                    pt(at(10.0, 5.0)),
                    pt(tip),
                    pt(at(10.0, -5.0)),
                    Style::line(color, 1.4).attrs()
                );
            }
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

    /// Dokončí SVG o rozměrech `w` × `h` (body), obsah posunutý o `(dx, dy)`.
    pub fn finish(self, w: f32, h: f32, dx: f32, dy: f32) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n<g transform=\"translate({} {})\">\n{}</g>\n</svg>\n",
            num(w),
            num(h),
            num(w),
            num(h),
            num(dx),
            num(dy),
            self.body
        )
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
        assert!(!c.finish(2.0, 2.0, 0.0, 0.0).contains("<b>"));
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
        let svg = c.finish(10.0, 10.0, 0.0, 0.0);
        assert!(svg.contains("a&lt;b") && svg.contains("dy="));
    }
}
