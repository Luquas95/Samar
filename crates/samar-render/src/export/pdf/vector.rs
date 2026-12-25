//! SVG a diagramy mermaid jako křivky: strom `usvg` → operace pro `krilla`.
//!
//! Umí cesty (i text, který `usvg` převede na obrysy), výplně a obrysy barvou nebo přechodem,
//! čárkování, průhlednost, posuny a ořez jednou cestou. Na čemkoli jiném (filtry, masky, vzory,
//! vložené obrázky, režimy míchání…) převod skončí a celý obrázek se vloží jako rastr, aby
//! nikdy nevznikl tiše špatný výsledek.

use std::fmt;

use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Rect, Transform};
use krilla::graphic::Graphic;
use krilla::num::NormalizedF32;
use krilla::paint::{
    Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, RadialGradient, SpreadMethod, Stop,
    Stroke, StrokeDash,
};
use krilla::surface::Surface;
use resvg::{tiny_skia, usvg};

use super::draw::converted;

/// Nejvíc práce v jedné kresbě: úsek cesty i operace stojí 1, přechod a průhledná skupina
/// (samostatný objekt v PDF) [`OBJECT_COST`]. Složitější kresba je menší a rychlejší jako rastr.
const MAX_WORK: usize = 200_000;
const OBJECT_COST: usize = 100;
/// Největší souřadnice; za ní by výpočty v `f32` mohly přetéct.
const MAX_COORDINATE: f32 = 1e6;
/// Nejvíc čárek na délku obrysu; hustší čárkování by zdrželo prohlížeč PDF.
const MAX_DASHES: f32 = 100_000.0;

enum Op {
    Transform(Transform),
    Clip(Path, FillRule),
    Opacity(NormalizedF32),
    Path {
        path: Path,
        fill: Option<Box<Fill>>,
        stroke: Option<Box<Stroke>>,
    },
    /// Zruší poslední nezrušený posun, ořez nebo průhlednost.
    Pop,
}

/// Kresba připravená pro PDF.
pub(super) struct Drawing {
    ops: Vec<Op>,
    /// Šířka a výška v souřadnicích kresby.
    pub(super) size: (f32, f32),
}

impl Drawing {
    /// Převede strom; `None`, když v něm je něco, co převod neumí, nebo je příliš složitý.
    pub(super) fn new(tree: &usvg::Tree) -> Option<Self> {
        let size = (tree.size().width(), tree.size().height());
        let mut page = PathBuilder::new();
        page.push_rect(Rect::from_xywh(0.0, 0.0, size.0, size.1)?);
        let mut converter = Converter {
            ops: Vec::new(),
            left: MAX_WORK,
        };
        // Co přesahuje rozměr SVG, není vidět.
        converter.push(Op::Clip(page.finish()?, FillRule::NonZero))?;
        converter.group(tree.root(), tiny_skia::Transform::identity())?;
        converter.push(Op::Pop)?;
        Some(Self {
            ops: converter.ops,
            size,
        })
    }

    /// Kresba jako objekt, který se dá v dokumentu použít opakovaně.
    pub(super) fn graphic(&self, surface: &mut Surface<'_>) -> Graphic {
        let mut builder = surface.stream_builder();
        let mut inner = builder.surface();
        for op in &self.ops {
            match op {
                Op::Transform(transform) => inner.push_transform(transform),
                Op::Clip(path, rule) => inner.push_clip_path(path, rule),
                Op::Opacity(opacity) => inner.push_opacity(*opacity),
                Op::Path { path, fill, stroke } => {
                    inner.set_fill(fill.as_deref().cloned());
                    inner.set_stroke(stroke.as_deref().cloned());
                    inner.draw_path(path);
                }
                Op::Pop => inner.pop(),
            }
        }
        inner.finish();
        Graphic::new(builder.finish(), false)
    }
}

/// Cesty z `krilla` vypsat neumí.
impl fmt::Debug for Drawing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Drawing")
            .field("ops", &self.ops.len())
            .field("size", &self.size)
            .finish()
    }
}

struct Converter {
    ops: Vec<Op>,
    /// Zbývající práce z [`MAX_WORK`].
    left: usize,
}

impl Converter {
    fn spend(&mut self, work: usize) -> Option<()> {
        self.left = self.left.checked_sub(work)?;
        Some(())
    }

    fn push(&mut self, op: Op) -> Option<()> {
        self.spend(1)?;
        self.ops.push(op);
        Some(())
    }

    /// Skupina; `total` je převod souřadnic nad ní. Hloubku omezuje kontrola v `svg::parse`.
    fn group(&mut self, group: &usvg::Group, total: tiny_skia::Transform) -> Option<()> {
        if !group.filters().is_empty()
            || group.mask().is_some()
            || group.blend_mode() != usvg::BlendMode::Normal
        {
            return None;
        }
        let total = total.pre_concat(group.transform());
        let mut open = 0;
        if !group.transform().is_identity() {
            self.push(Op::Transform(transform(group.transform())?))?;
            open += 1;
        }
        let mut clip = group.clip_path();
        while let Some(path) = clip {
            let (path, rule) = self.clip(path)?;
            self.push(Op::Clip(path, rule))?;
            open += 1;
            clip = clip.and_then(usvg::ClipPath::clip_path);
        }
        if group.opacity() != usvg::Opacity::ONE {
            self.spend(OBJECT_COST)?;
            self.push(Op::Opacity(NormalizedF32::new(group.opacity().get())?))?;
            open += 1;
        }
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.group(group, total)?,
                usvg::Node::Path(path) => self.path(path, total)?,
                usvg::Node::Text(text) => self.group(text.flattened(), total)?,
                usvg::Node::Image(_) => return None,
            }
        }
        for _ in 0..open {
            self.push(Op::Pop)?;
        }
        Some(())
    }

    fn path(&mut self, path: &usvg::Path, total: tiny_skia::Transform) -> Option<()> {
        if !path.is_visible() || (path.fill().is_none() && path.stroke().is_none()) {
            return Some(());
        }
        let data = path.data();
        let bounds = data.bounds();
        if !within(bounds) || !within(bounds.transform(total)?) {
            return None;
        }
        self.spend(data.len())?;
        let shape = converted(data, |x, y| (x, y))?;
        let fill = match path.fill() {
            Some(fill) => Some(Box::new(Fill {
                paint: self.paint(fill.paint())?,
                opacity: NormalizedF32::new(fill.opacity().get())?,
                rule: rule(fill.rule()),
            })),
            None => None,
        };
        let stroke = match path.stroke() {
            Some(stroke) => Some(Box::new(self.stroke(stroke, bounds)?)),
            None => None,
        };
        match (path.paint_order(), fill, stroke) {
            (usvg::PaintOrder::StrokeAndFill, fill @ Some(_), stroke @ Some(_)) => {
                self.push(Op::Path {
                    path: converted(data, |x, y| (x, y))?,
                    fill: None,
                    stroke,
                })?;
                self.push(Op::Path {
                    path: shape,
                    fill,
                    stroke: None,
                })
            }
            (_, fill, stroke) => self.push(Op::Path {
                path: shape,
                fill,
                stroke,
            }),
        }
    }

    fn stroke(&mut self, stroke: &usvg::Stroke, bounds: tiny_skia::Rect) -> Option<Stroke> {
        let width = stroke.width().get();
        // Tečku (čára nulové délky se zaoblenými konci) `krilla` vynechává.
        let dot = bounds.width() == 0.0 && bounds.height() == 0.0;
        if width > MAX_COORDINATE || (dot && stroke.linecap() != usvg::LineCap::Butt) {
            return None;
        }
        let dash = match stroke.dasharray() {
            Some(array) => {
                self.spend(array.len())?;
                let period: f32 = array.iter().sum();
                let valid = array.iter().all(|dash| *dash >= 0.0)
                    && period.is_finite()
                    && stroke.dashoffset().is_finite()
                    && (bounds.width() + bounds.height()) / period <= MAX_DASHES;
                valid.then_some(())?;
                Some(StrokeDash {
                    array: array.to_vec(),
                    // PDF záporný posun nezná.
                    offset: stroke.dashoffset().rem_euclid(period),
                })
            }
            None => None,
        };
        Some(Stroke {
            paint: self.paint(stroke.paint())?,
            width,
            miter_limit: stroke.miterlimit().get(),
            line_cap: match stroke.linecap() {
                usvg::LineCap::Butt => LineCap::Butt,
                usvg::LineCap::Round => LineCap::Round,
                usvg::LineCap::Square => LineCap::Square,
            },
            line_join: match stroke.linejoin() {
                usvg::LineJoin::Miter => LineJoin::Miter,
                usvg::LineJoin::Round => LineJoin::Round,
                usvg::LineJoin::Bevel => LineJoin::Bevel,
                usvg::LineJoin::MiterClip => return None,
            },
            opacity: NormalizedF32::new(stroke.opacity().get())?,
            dash,
        })
    }

    fn paint(&mut self, paint: &usvg::Paint) -> Option<Paint> {
        match paint {
            usvg::Paint::Color(c) => Some(rgb::Color::new(c.red, c.green, c.blue).into()),
            usvg::Paint::LinearGradient(gradient) => {
                let stops = self.stops(gradient)?;
                let (x1, y1) = (gradient.x1(), gradient.y1());
                let (x2, y2) = (gradient.x2(), gradient.y2());
                let length = (x2 - x1).hypot(y2 - y1);
                let valid = length > 1e-6 && [x1, y1, x2, y2].into_iter().all(is_sane);
                valid.then_some(())?;
                Some(
                    LinearGradient {
                        x1,
                        y1,
                        x2,
                        y2,
                        transform: transform(gradient.transform())?,
                        spread_method: SpreadMethod::Pad,
                        stops,
                        anti_alias: false,
                    }
                    .into(),
                )
            }
            usvg::Paint::RadialGradient(gradient) => {
                let stops = self.stops(gradient)?;
                let (cx, cy, cr) = (gradient.cx(), gradient.cy(), gradient.r().get());
                let (fx, fy, fr) = (gradient.fx(), gradient.fy(), gradient.fr().get());
                // Jen vnitřní kružnice celá uvnitř vnější; jinak se výklad PDF a SVG liší.
                let nested = (fx - cx).hypot(fy - cy) + fr < cr;
                let valid = nested && [cx, cy, cr].into_iter().all(is_sane);
                valid.then_some(())?;
                Some(
                    RadialGradient {
                        fx,
                        fy,
                        fr,
                        cx,
                        cy,
                        cr,
                        transform: transform(gradient.transform())?,
                        spread_method: SpreadMethod::Pad,
                        stops,
                        anti_alias: false,
                    }
                    .into(),
                )
            }
            usvg::Paint::Pattern(_) => None,
        }
    }

    fn stops(&mut self, gradient: &usvg::BaseGradient) -> Option<Vec<Stop>> {
        self.spend(OBJECT_COST + gradient.stops().len())?;
        if gradient.spread_method() != usvg::SpreadMethod::Pad
            || gradient.color_interpolation() != usvg::ColorInterpolation::SRGB
        {
            return None;
        }
        let stops = gradient.stops().iter().map(|stop| {
            let color = stop.color();
            Some(Stop {
                offset: NormalizedF32::new(stop.offset().get())?,
                color: rgb::Color::new(color.red, color.green, color.blue).into(),
                opacity: NormalizedF32::new(stop.opacity().get())?,
            })
        });
        stops.collect()
    }

    /// Ořez s jedinou cestou. Víc cest by PDF muselo sjednotit, což ořezová cesta u protisměrných
    /// nebo překrytých tvarů neumí.
    fn clip(&mut self, clip: &usvg::ClipPath) -> Option<(Path, FillRule)> {
        let mut only = None;
        self.clip_paths(clip.root(), clip.transform(), &mut only)?;
        let (path, total) = only?;
        let bounds = path.data().bounds();
        let area = bounds.width() > 0.0 && bounds.height() > 0.0;
        if !area || !within(bounds) || !within(bounds.transform(total)?) {
            return None;
        }
        self.spend(path.data().len())?;
        let shape = converted(path.data(), |x, y| {
            let mut point = tiny_skia::Point::from_xy(x, y);
            total.map_point(&mut point);
            (point.x, point.y)
        })?;
        Some((shape, rule(path.fill()?.rule())))
    }

    /// Najde jedinou viditelnou cestu ořezu; `None`, když je jich víc nebo mají vlastní ořez.
    fn clip_paths<'a>(
        &mut self,
        group: &'a usvg::Group,
        total: tiny_skia::Transform,
        only: &mut Option<(&'a usvg::Path, tiny_skia::Transform)>,
    ) -> Option<()> {
        for node in group.children() {
            self.spend(1)?;
            match node {
                usvg::Node::Path(path) if !path.is_visible() => {}
                usvg::Node::Path(path) if only.is_none() => *only = Some((path, total)),
                usvg::Node::Group(group) if group.clip_path().is_none() => {
                    self.clip_paths(group, total.pre_concat(group.transform()), only)?;
                }
                usvg::Node::Text(text) => self.clip_paths(text.flattened(), total, only)?,
                _ => return None,
            }
        }
        Some(())
    }
}

fn is_sane(value: f32) -> bool {
    value.abs() <= MAX_COORDINATE
}

fn within(bounds: tiny_skia::Rect) -> bool {
    let sides = [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()];
    sides.into_iter().all(is_sane)
}

/// Převod souřadnic; `None`, když je zvrhlý (nulové měřítko) nebo mimo rozsah.
fn transform(from: tiny_skia::Transform) -> Option<Transform> {
    from.invert().filter(tiny_skia::Transform::is_finite)?;
    let values = [from.sx, from.ky, from.kx, from.sy, from.tx, from.ty];
    values
        .into_iter()
        .all(is_sane)
        .then(|| Transform::from_row(from.sx, from.ky, from.kx, from.sy, from.tx, from.ty))
}

fn rule(rule: usvg::FillRule) -> FillRule {
    match rule {
        usvg::FillRule::NonZero => FillRule::NonZero,
        usvg::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export::paper_theme, mermaid, svg};

    fn drawing(body: &str) -> Option<Drawing> {
        let text = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">{body}</svg>"#
        );
        Drawing::new(&svg::parse(text.as_bytes()).expect("platné SVG"))
    }

    fn count(drawing: &Drawing, wanted: impl Fn(&Op) -> bool) -> usize {
        drawing.ops.iter().filter(|op| wanted(op)).count()
    }

    #[test]
    fn supported_content_becomes_paths() {
        let shapes = drawing(
            r##"<defs>
              <linearGradient id="l"><stop offset="0" stop-color="red"/>
                <stop offset="1" stop-color="blue" stop-opacity="0.5"/></linearGradient>
              <radialGradient id="r"><stop offset="0" stop-color="red"/>
                <stop offset="1" stop-color="blue"/></radialGradient>
              <clipPath id="c"><circle cx="20" cy="20" r="10"/></clipPath>
              <marker id="m" markerWidth="4" markerHeight="4"><path d="M0 0L4 2L0 4z"/></marker>
            </defs>
            <rect width="10" height="10" fill="url(#l)"/>
            <rect width="10" height="10" fill="url(#r)" transform="rotate(20)"/>
            <g opacity="0.5" clip-path="url(#c)"><rect width="9" height="9"/><rect width="5" height="5"/></g>
            <path d="M0 0L50 20" stroke="red" stroke-dasharray="3 2" stroke-dashoffset="-1"
              marker-end="url(#m)"/>
            <text x="5" y="30">Text</text>"##,
        )
        .expect("převod");
        assert_eq!(count(&shapes, |op| matches!(op, Op::Opacity(_))), 1);
        // Rozměr SVG, ořez skupiny a rámeček značky.
        assert_eq!(count(&shapes, |op| matches!(op, Op::Clip(..))), 3);
        assert!(count(&shapes, |op| matches!(op, Op::Path { .. })) >= 7);
        let offsets: Vec<_> = shapes
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Path {
                    stroke: Some(stroke),
                    ..
                } => stroke.dash.as_ref().map(|dash| dash.offset),
                _ => None,
            })
            .collect();
        assert_eq!(offsets, [4.0], "záporný posun čárkování");
        let opened = count(&shapes, |op| !matches!(op, Op::Path { .. } | Op::Pop));
        assert_eq!(opened, count(&shapes, |op| matches!(op, Op::Pop)));
    }

    #[test]
    fn stroke_under_the_fill_is_drawn_first() {
        let shape = drawing(
            r#"<rect width="9" height="9" fill="red" stroke="blue" paint-order="stroke"/>"#,
        )
        .expect("převod");
        let fills: Vec<_> = shape
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Path { fill, stroke, .. } => Some((fill.is_some(), stroke.is_some())),
                _ => None,
            })
            .collect();
        assert_eq!(fills, [(false, true), (true, false)]);
    }

    #[test]
    fn unsupported_content_is_left_to_the_raster() {
        let rect = r#"<rect width="9" height="9""#;
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        for body in [
            format!(
                r##"<filter id="a"><feGaussianBlur stdDeviation="2"/></filter>{rect} filter="url(#a)"/>"##
            ),
            format!(r##"<mask id="a"><circle r="5" fill="white"/></mask>{rect} mask="url(#a)"/>"##),
            format!(
                r##"<pattern id="a" width="2" height="2" patternUnits="userSpaceOnUse"><rect width="1" height="1"/></pattern>{rect} fill="url(#a)"/>"##
            ),
            format!(
                r##"<linearGradient id="a" x2="0.2" spreadMethod="repeat"><stop stop-color="red"/><stop offset="1"/></linearGradient>{rect} fill="url(#a)"/>"##
            ),
            format!(
                r##"<clipPath id="a"><circle r="5"/><circle cx="8" r="5"/></clipPath>{rect} clip-path="url(#a)"/>"##
            ),
            format!(r#"{rect} style="mix-blend-mode:multiply"/>"#),
            format!(r#"<image width="9" height="9" href="data:image/png;base64,{png}"/>"#),
            format!(r#"{rect} transform="translate(10000000 0)"/>"#),
            r#"<path d="M5 5L5 5" stroke="red" stroke-width="4" stroke-linecap="round"/>"#.into(),
            r#"<path d="M0 0L90 0" stroke="red" stroke-dasharray="0.0001"/>"#.into(),
        ] {
            assert!(drawing(&body).is_none(), "{body}");
        }
    }

    #[test]
    fn too_complex_drawings_are_refused() {
        let path = |segments: usize| format!(r#"<path d="M0 0{}"/>"#, "L9 9L0 5".repeat(segments));
        assert!(drawing(&path(1_000)).is_some());
        assert!(drawing(&path(MAX_WORK / 2)).is_none());
        let groups =
            r#"<g opacity="0.5"><rect width="9" height="9"/><rect width="5" height="5"/></g>"#;
        assert!(drawing(&groups.repeat(MAX_WORK / OBJECT_COST)).is_none());
    }

    #[test]
    fn every_diagram_from_the_sample_note_is_vector() {
        let note = include_str!("../../../../../fixtures/vault/Mermaid.md");
        let sources: Vec<_> = note
            .split("```mermaid\n")
            .skip(1)
            .filter_map(|rest| rest.split("\n```").next())
            .collect();
        assert!(sources.len() > 10);
        for source in sources {
            // Ukázka nepodporovaného typu zůstává v poznámce jako zdroj.
            let Ok(diagram) = mermaid::render_svg(source, &paper_theme()) else {
                continue;
            };
            let tree = mermaid::tree(&diagram.svg).expect("strom");
            let drawing = Drawing::new(&tree).unwrap_or_else(|| panic!("rastr: {source}"));
            assert!(count(&drawing, |op| matches!(op, Op::Path { .. })) > 0);
        }
    }
}
