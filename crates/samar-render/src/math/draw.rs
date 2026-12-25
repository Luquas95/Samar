//! Kreslení rozloženého vzorce: položky RaTeXu se převedou na obrysy v bodech a ty na pixely.

use ratex_types::color::Color;
use ratex_types::display_item::{DisplayItem, DisplayList};
use ratex_types::path_command::PathCommand;
use resvg::tiny_skia::{self, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};
use skrifa::outline::OutlinePen;

use super::{MathError, fonts};

/// Okraj kolem vzorce v bodech.
const MARGIN: f32 = 2.0;
/// Tloušťka čar bez výplně (`\cancel`) v em, stejná jako v KaTeXu.
const STROKE: f32 = 0.046;
/// Největší plocha vzorce ve čtverečních bodech (asi osm stran A4); chrání před `\rule`
/// a `\hspace` s nesmyslnou délkou.
const MAX_AREA: f32 = 4e6;
/// Nejvíc pixelů obrázku.
const MAX_PIXELS: f32 = 64e6;
/// Nejvíc čárek ve všech čárkovaných čarách jednoho vzorce dohromady.
const MAX_DASHES: usize = 65_536;

/// Obrys jedné barvy; `stroke` je tloušťka čáry, bez ní se obrys vyplní.
#[derive(Debug)]
pub(crate) struct Shape {
    pub(crate) path: Path,
    pub(crate) color: Color,
    pub(crate) stroke: Option<f32>,
    /// Glyf, ze kterého obrys vznikl: do PDF se kreslí jako písmo, aby šel text vzorce vybrat.
    pub(crate) glyph: Option<GlyphAt>,
}

/// Znak vzorce v konkrétním písmu; poloha účaří a velikost v bodech.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlyphAt {
    pub(crate) font: &'static [u8],
    pub(crate) id: u32,
    pub(crate) ch: char,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) size: f32,
}

/// Vzorec v bodech: obrysy a výřez, do kterého se vejdou i s okrajem.
pub(super) struct Drawing {
    pub(super) shapes: Vec<Shape>,
    left: f32,
    top: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

/// Skládá obrys glyfu: osa y písma míří nahoru, osa y obrázku dolů.
struct GlyphPen {
    path: PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}

impl GlyphPen {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl OutlinePen for GlyphPen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let ((cx, cy), (x, y)) = (self.point(cx, cy), self.point(x, y));
        self.path.quad_to(cx, cy, x, y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let ((ax, ay), (bx, by), (x, y)) =
            (self.point(ax, ay), self.point(bx, by), self.point(x, y));
        self.path.cubic_to(ax, ay, bx, by, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

impl Drawing {
    /// Převede položky v em na obrysy; `size` je velikost písma v bodech.
    pub(super) fn new(list: &DisplayList, size: f32) -> Result<Self, MathError> {
        let pt = |em: f64| em as f32 * size;
        // Rozměry sazby se ověří dřív, než vznikne první obrys: čárkovaná čára přes obří šířku
        // by jinak stála paměť ještě před kontrolou ve `fit`.
        // Podmínka platí jen pro konečná čísla, NaN a nekonečno jí neprojdou.
        let fits = pt(list.width) * pt(list.total_height()) <= MAX_AREA;
        if !fits {
            return Err(too_large());
        }
        let mut dashes = MAX_DASHES;
        let mut shapes = Vec::with_capacity(list.items.len());
        let mut fill = |path: Option<Path>, color: Color, glyph: Option<GlyphAt>| {
            shapes.extend(path.map(|path| Shape {
                path,
                color,
                stroke: None,
                glyph,
            }));
        };
        let mut strokes = Vec::new();
        for item in &list.items {
            match item {
                DisplayItem::GlyphPath {
                    x,
                    y,
                    scale,
                    font,
                    char_code,
                    color,
                } => {
                    let ch = char::from_u32(*char_code).unwrap_or(char::REPLACEMENT_CHARACTER);
                    if let Some((path, at)) = glyph(font, ch, pt(*x), pt(*y), pt(*scale))? {
                        fill(Some(path), *color, Some(at));
                    }
                }
                DisplayItem::Line {
                    x,
                    y,
                    width,
                    thickness,
                    color,
                    dashed,
                } => {
                    let path = line(
                        pt(*x),
                        pt(*y),
                        pt(*width),
                        pt(*thickness),
                        *dashed,
                        &mut dashes,
                    )?;
                    fill(path, *color, None);
                }
                DisplayItem::Rect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } => {
                    let rect = Rect::from_xywh(pt(*x), pt(*y), pt(*width), pt(*height));
                    fill(rect.map(PathBuilder::from_rect), *color, None);
                }
                DisplayItem::Path {
                    x,
                    y,
                    commands,
                    fill: filled,
                    color,
                } => {
                    let path = outline(commands, |px, py| (pt(x + px), pt(y + py)));
                    if *filled {
                        fill(path, *color, None);
                    } else {
                        // Čáry škrtnutí patří nad to, co škrtají.
                        strokes.extend(path.map(|path| Shape {
                            path,
                            color: *color,
                            stroke: Some(STROKE * size),
                            glyph: None,
                        }));
                    }
                }
            }
        }
        shapes.append(&mut strokes);
        Self::fit(shapes, pt(list.width), pt(list.total_height()))
    }

    /// Výřez podle rozměrů sazby, rozšířený o obrysy, které je přesahují (kurzíva, `\smash`).
    fn fit(shapes: Vec<Shape>, width: f32, height: f32) -> Result<Self, MathError> {
        let (mut left, mut top, mut right, mut bottom) =
            (0.0f32, 0.0f32, width.max(0.0), height.max(0.0));
        for shape in &shapes {
            let bounds = shape.path.bounds();
            let half = shape.stroke.unwrap_or(0.0) / 2.0;
            left = left.min(bounds.left() - half);
            top = top.min(bounds.top() - half);
            right = right.max(bounds.right() + half);
            bottom = bottom.max(bounds.bottom() + half);
        }
        let width = right - left + 2.0 * MARGIN;
        let height = bottom - top + 2.0 * MARGIN;
        // Podmínka platí jen pro konečná čísla, NaN a nekonečno jí neprojdou.
        if width * height <= MAX_AREA {
            Ok(Self {
                shapes,
                left: left - MARGIN,
                top: top - MARGIN,
                width,
                height,
            })
        } else {
            Err(too_large())
        }
    }

    /// Vykreslí vzorec na průhledné pozadí, `scale` pixelů na bod.
    pub(super) fn raster(&self, scale: f32) -> Result<Pixmap, MathError> {
        let (width, height) = ((self.width * scale).ceil(), (self.height * scale).ceil());
        let mut pixmap = (width * height <= MAX_PIXELS)
            .then(|| Pixmap::new(width as u32, height as u32))
            .flatten()
            .ok_or_else(|| MathError("obrázek vzorce je příliš velký".to_owned()))?;
        let transform = Transform::from_scale(scale, scale).pre_translate(-self.left, -self.top);
        for Shape {
            path,
            color,
            stroke,
            ..
        } in &self.shapes
        {
            let color = tiny_skia::Color::from_rgba(
                color.r.clamp(0.0, 1.0),
                color.g.clamp(0.0, 1.0),
                color.b.clamp(0.0, 1.0),
                color.a.clamp(0.0, 1.0),
            )
            .ok_or_else(|| MathError("neplatná barva".to_owned()))?;
            let mut paint = Paint::default();
            paint.set_color(color);
            match stroke {
                Some(width) => {
                    let stroke = Stroke {
                        width: *width,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(path, &paint, &stroke, transform, None);
                }
                None => pixmap.fill_path(path, &paint, FillRule::Winding, transform, None),
            }
        }
        Ok(pixmap)
    }
}

/// Obrys znaku; `None` u mezery. Znak bez glyfu je chyba, prázdné místo by změnilo význam vzorce.
fn glyph(
    font: &str,
    ch: char,
    x: f32,
    y: f32,
    scale: f32,
) -> Result<Option<(Path, GlyphAt)>, MathError> {
    if ch.is_whitespace() {
        return Ok(None);
    }
    let mut pen = GlyphPen {
        path: PathBuilder::new(),
        x,
        y,
        scale,
    };
    fonts::find(font, ch)
        .filter(|glyph| glyph.outline(&mut pen))
        .and_then(|glyph| {
            let at = GlyphAt {
                font: glyph.data,
                id: glyph.id.to_u32(),
                ch: fonts::original(ch),
                x,
                y,
                size: scale,
            };
            Some(Some((pen.path.finish()?, at)))
        })
        .ok_or_else(|| MathError::missing_glyph(fonts::original(ch)))
}

fn too_large() -> MathError {
    MathError("vzorec je příliš velký".to_owned())
}

/// Vodorovná čára se středem ve výšce `y`, případně čárkovaná (`\hdashline`). Čárky všech čar
/// vzorce se odečítají ze společné zásoby `dashes`; když dojde, vzorec je příliš velký.
fn line(
    x: f32,
    y: f32,
    width: f32,
    thickness: f32,
    dashed: bool,
    dashes: &mut usize,
) -> Result<Option<Path>, MathError> {
    let mut path = PathBuilder::new();
    let (dash, step) = if dashed {
        (4.0 * thickness, 8.0 * thickness)
    } else {
        (width, width)
    };
    let count = if step > 0.0 && width > 0.0 {
        (width / step).ceil()
    } else {
        0.0
    };
    // Podmínka platí jen pro konečná čísla, NaN a nekonečno jí neprojdou.
    let fits = count <= *dashes as f32;
    if !fits {
        return Err(too_large());
    }
    let count = count as usize;
    *dashes -= count;
    for index in 0..count {
        let from = x + index as f32 * step;
        let to = (from + dash).min(x + width);
        if let Some(rect) = Rect::from_ltrb(from, y - thickness / 2.0, to, y + thickness / 2.0) {
            path.push_rect(rect);
        }
    }
    Ok(path.finish())
}

fn outline(commands: &[PathCommand], point: impl Fn(f64, f64) -> (f32, f32)) -> Option<Path> {
    let mut path = PathBuilder::new();
    for command in commands {
        match *command {
            PathCommand::MoveTo { x, y } => {
                let (x, y) = point(x, y);
                path.move_to(x, y);
            }
            PathCommand::LineTo { x, y } => {
                let (x, y) = point(x, y);
                path.line_to(x, y);
            }
            PathCommand::QuadTo { x1, y1, x, y } => {
                let ((x1, y1), (x, y)) = (point(x1, y1), point(x, y));
                path.quad_to(x1, y1, x, y);
            }
            PathCommand::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let ((x1, y1), (x2, y2), (x, y)) = (point(x1, y1), point(x2, y2), point(x, y));
                path.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathCommand::Close => path.close(),
        }
    }
    path.finish()
}
