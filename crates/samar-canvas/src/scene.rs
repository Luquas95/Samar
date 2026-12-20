//! Společná scéna: to, co kreslí plátno. Každý formát (Canvas, Excalidraw, draw.io) se do ní
//! převede a aplikace ji kreslí jednotně přes Iced canvas (jako u Mermaidu, ADR 0034).

use crate::color::Rgba;

/// Zarovnání textu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Tvar prvku.
#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    /// Obdélník; `radius` zaoblí rohy.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    /// Kosočtverec vepsaný do obdélníku.
    Diamond {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    /// Lomená čára; `closed` ji uzavře, `smooth` ji vyhladí (tah tužky).
    Path {
        points: Vec<[f32; 2]>,
        closed: bool,
        smooth: bool,
    },
    /// Text s levým horním rohem v `[x, y]`; `w` je šířka, do které se zalamuje (0 = nezalamovat).
    Text {
        x: f32,
        y: f32,
        w: f32,
        text: String,
        size: f32,
        align: Align,
    },
}

/// Jeden prvek scény. Barva `None` znamená „barva motivu“ (u kreseb s vlastním pozadím vždy
/// určená formátem).
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// Stabilní id prvku ve zdrojovém formátu (podle něj se prvek upravuje).
    pub id: String,
    pub geometry: Geometry,
    pub stroke: Option<Rgba>,
    pub fill: Option<Rgba>,
    pub width: f32,
    pub dashed: bool,
    pub arrow_start: bool,
    pub arrow_end: bool,
    /// Otočení kolem středu ohraničení v radiánech.
    pub angle: f32,
    /// Neprůhlednost 0–1.
    pub opacity: f32,
    /// Prvek se dá vybrat a přesunout (popisky hran a podobně ne).
    pub selectable: bool,
    /// Text se kreslí tučně (nadpis v kartě plátna).
    pub bold: bool,
}

impl Shape {
    pub fn new(id: impl Into<String>, geometry: Geometry) -> Self {
        Self {
            id: id.into(),
            geometry,
            stroke: None,
            fill: None,
            width: 1.0,
            dashed: false,
            arrow_start: false,
            arrow_end: false,
            angle: 0.0,
            opacity: 1.0,
            selectable: true,
            bold: false,
        }
    }

    /// Ohraničení `[min_x, min_y, max_x, max_y]` bez otočení.
    pub fn bounds(&self) -> [f32; 4] {
        match &self.geometry {
            Geometry::Rect { x, y, w, h, .. }
            | Geometry::Ellipse { x, y, w, h }
            | Geometry::Diamond { x, y, w, h } => {
                [x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)]
            }
            Geometry::Path { points, .. } => {
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for p in points {
                    b = [
                        b[0].min(p[0]),
                        b[1].min(p[1]),
                        b[2].max(p[0]),
                        b[3].max(p[1]),
                    ];
                }
                if points.is_empty() { [0.0; 4] } else { b }
            }
            Geometry::Text {
                x,
                y,
                w,
                text,
                size,
                ..
            } => {
                let lines = text.lines().count().max(1) as f32;
                let widest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
                let width = if *w > 0.0 { *w } else { widest * size * 0.55 };
                [*x, *y, x + width, y + lines * size * 1.25]
            }
        }
    }

    /// Zasáhne bod `at` tento prvek? `tolerance` je tloušťka, kterou se zasahují čáry.
    pub fn hit(&self, at: [f32; 2], tolerance: f32) -> bool {
        let b = self.bounds();
        let center = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let at = if self.angle == 0.0 {
            at
        } else {
            rotate(at, center, -self.angle)
        };
        match &self.geometry {
            Geometry::Ellipse { .. } => {
                let (rx, ry) = (
                    (b[2] - b[0]) / 2.0 + tolerance,
                    (b[3] - b[1]) / 2.0 + tolerance,
                );
                if rx <= 0.0 || ry <= 0.0 {
                    return false;
                }
                let (dx, dy) = ((at[0] - center[0]) / rx, (at[1] - center[1]) / ry);
                dx * dx + dy * dy <= 1.0
            }
            Geometry::Diamond { .. } => {
                let (rx, ry) = (
                    (b[2] - b[0]) / 2.0 + tolerance,
                    (b[3] - b[1]) / 2.0 + tolerance,
                );
                if rx <= 0.0 || ry <= 0.0 {
                    return false;
                }
                (at[0] - center[0]).abs() / rx + (at[1] - center[1]).abs() / ry <= 1.0
            }
            Geometry::Path { points, closed, .. } => {
                let near = points.windows(2).any(|pair| {
                    distance_to_segment(at, pair[0], pair[1]) <= tolerance + self.width / 2.0
                });
                let closing = *closed
                    && points.len() > 2
                    && distance_to_segment(at, points[points.len() - 1], points[0])
                        <= tolerance + self.width / 2.0;
                near || closing
            }
            _ => {
                at[0] >= b[0] - tolerance
                    && at[0] <= b[2] + tolerance
                    && at[1] >= b[1] - tolerance
                    && at[1] <= b[3] + tolerance
            }
        }
    }
}

/// Scéna: prvky v pořadí kreslení (poslední je nahoře).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub shapes: Vec<Shape>,
    /// Pozadí kresby; `None` = pozadí motivu.
    pub background: Option<Rgba>,
}

impl Scene {
    /// Ohraničení všech prvků; prázdná scéna nemá žádné.
    pub fn bounds(&self) -> Option<[f32; 4]> {
        let mut result: Option<[f32; 4]> = None;
        for shape in &self.shapes {
            let b = shape.bounds();
            result = Some(match result {
                None => b,
                Some(r) => [
                    r[0].min(b[0]),
                    r[1].min(b[1]),
                    r[2].max(b[2]),
                    r[3].max(b[3]),
                ],
            });
        }
        result
    }

    /// Nejvyšší vybratelný prvek pod bodem.
    pub fn hit(&self, at: [f32; 2], tolerance: f32) -> Option<&Shape> {
        self.shapes
            .iter()
            .rev()
            .find(|shape| shape.selectable && shape.hit(at, tolerance))
    }

    pub fn find(&self, id: &str) -> Option<&Shape> {
        self.shapes.iter().find(|shape| shape.id == id)
    }
}

fn rotate(point: [f32; 2], center: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (point[0] - center[0], point[1] - center[1]);
    [
        center[0] + dx * cos - dy * sin,
        center[1] + dx * sin + dy * cos,
    ]
}

/// Vzdálenost bodu od úsečky.
pub fn distance_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let length = abx * abx + aby * aby;
    let t = if length <= f32::EPSILON {
        0.0
    } else {
        (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / length).clamp(0.0, 1.0)
    };
    let (cx, cy) = (a[0] + t * abx, a[1] + t * aby);
    ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt()
}

/// Zalomí text na řádky o nejvýš `columns` znacích a utne ho po `max_lines` řádcích (poslední
/// řádek končí `…`). Kreslení textu tak nikdy nepřeteče z karty.
pub fn fit_text(text: &str, columns: usize, max_lines: usize) -> String {
    let columns = columns.max(1);
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        let mut length = 0;
        for word in raw.split(' ') {
            let word_length = word.chars().count();
            if length > 0 && length + 1 + word_length > columns {
                lines.push(std::mem::take(&mut line));
                length = 0;
            }
            if length > 0 {
                line.push(' ');
                length += 1;
            }
            // Slovo delší než řádek se rozseká.
            let mut rest = word;
            while rest.chars().count() > columns {
                let cut = rest
                    .char_indices()
                    .nth(columns)
                    .map_or(rest.len(), |(i, _)| i);
                if length > 0 {
                    lines.push(std::mem::take(&mut line));
                }
                lines.push(rest[..cut].to_owned());
                rest = &rest[cut..];
                length = 0;
            }
            line.push_str(rest);
            length += rest.chars().count();
        }
        lines.push(line);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines.max(1));
        if let Some(last) = lines.last_mut() {
            while last.chars().count() >= columns {
                last.pop();
            }
            last.push('…');
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(id: &str, x: f32, y: f32, w: f32, h: f32) -> Shape {
        Shape::new(
            id,
            Geometry::Rect {
                x,
                y,
                w,
                h,
                radius: 0.0,
            },
        )
    }

    #[test]
    fn topmost_shape_wins_the_hit() {
        let scene = Scene {
            shapes: vec![
                rect("a", 0.0, 0.0, 100.0, 100.0),
                rect("b", 50.0, 50.0, 100.0, 100.0),
            ],
            background: None,
        };
        assert_eq!(
            scene.hit([60.0, 60.0], 0.0).map(|s| s.id.as_str()),
            Some("b")
        );
        assert_eq!(
            scene.hit([10.0, 10.0], 0.0).map(|s| s.id.as_str()),
            Some("a")
        );
        assert!(scene.hit([300.0, 300.0], 0.0).is_none());
        assert_eq!(scene.bounds(), Some([0.0, 0.0, 150.0, 150.0]));
    }

    #[test]
    fn ellipse_and_diamond_hit_follow_their_outline() {
        let ellipse = Shape::new(
            "e",
            Geometry::Ellipse {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
        );
        assert!(ellipse.hit([50.0, 50.0], 0.0));
        assert!(!ellipse.hit([2.0, 2.0], 0.0));
        let diamond = Shape::new(
            "d",
            Geometry::Diamond {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
        );
        assert!(diamond.hit([50.0, 10.0], 0.0));
        assert!(!diamond.hit([5.0, 5.0], 0.0));
    }

    #[test]
    fn lines_are_hit_near_the_stroke_only() {
        let mut line = Shape::new(
            "l",
            Geometry::Path {
                points: vec![[0.0, 0.0], [100.0, 0.0]],
                closed: false,
                smooth: false,
            },
        );
        line.width = 2.0;
        assert!(line.hit([50.0, 4.0], 4.0));
        assert!(!line.hit([50.0, 20.0], 4.0));
    }

    #[test]
    fn rotated_shapes_are_hit_in_their_own_frame() {
        let mut bar = rect("r", 0.0, 0.0, 100.0, 10.0);
        bar.angle = std::f32::consts::FRAC_PI_2;
        // Otočená o 90° je tyč svislá kolem středu [50, 5].
        assert!(bar.hit([50.0, 50.0], 0.0));
        assert!(!bar.hit([95.0, 5.0], 0.0));
    }

    #[test]
    fn fit_text_wraps_and_truncates() {
        assert_eq!(
            fit_text("jedna dvě tři čtyři", 9, 10),
            "jedna dvě\ntři čtyři"
        );
        assert_eq!(fit_text("a\nb", 10, 10), "a\nb");
        let cut = fit_text("aaaaaaaaaaaa", 5, 10);
        assert_eq!(cut, "aaaaa\naaaaa\naa");
        let short = fit_text("a b c d e f g h", 3, 2);
        assert_eq!(short.lines().count(), 2);
        assert!(short.ends_with('…'));
    }
}
