//! Ikony rozhraní ze sady Lucide (ISC, `assets/icons/lucide/`, ADR 0057) kreslené na `canvas`.
//!
//! SVG se při prvním použití převede přes `usvg` na úsečky a křivky v prostoru 24 × 24
//! jednotek a pak se jen obtahuje v barvě tématu. Barva tedy nevyžaduje nové vykreslení
//! obrázku (prolnutí tématu, najetí myší) a ikony nezávisí na písmu rozhraní.

use std::sync::OnceLock;

use iced::widget::canvas::{self, Frame, LineCap, LineJoin, Path, Stroke, path::Builder};
use iced::{Color, Point, Rectangle, mouse};
use resvg::tiny_skia::PathSegment;
use resvg::usvg;

use crate::app::Message;

/// Kterou ikonu nakreslit. Pořadí odpovídá [`SOURCES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    PanelLeft,
    PanelRight,
    Back,
    Forward,
    NewNote,
    NewFolder,
    Search,
    Settings,
    SplitRight,
    SplitDown,
    Close,
    Undo,
    Redo,
    List,
    Task,
    Link,
    Table,
    Home,
    Tasks,
    Calendar,
    Graph,
    Modules,
    ChevronDown,
    ChevronRight,
    Note,
    File,
    Pin,
    Trash,
    FolderOpen,
    Code,
}

/// Všechny ikony v pořadí [`SOURCES`] (pro testy).
#[cfg(test)]
const ALL: [Icon; 30] = [
    Icon::PanelLeft,
    Icon::PanelRight,
    Icon::Back,
    Icon::Forward,
    Icon::NewNote,
    Icon::NewFolder,
    Icon::Search,
    Icon::Settings,
    Icon::SplitRight,
    Icon::SplitDown,
    Icon::Close,
    Icon::Undo,
    Icon::Redo,
    Icon::List,
    Icon::Task,
    Icon::Link,
    Icon::Table,
    Icon::Home,
    Icon::Tasks,
    Icon::Calendar,
    Icon::Graph,
    Icon::Modules,
    Icon::ChevronDown,
    Icon::ChevronRight,
    Icon::Note,
    Icon::File,
    Icon::Pin,
    Icon::Trash,
    Icon::FolderOpen,
    Icon::Code,
];

/// SVG ikon v pořadí výčtu `Icon`.
const SOURCES: [&str; 30] = [
    include_str!("../assets/icons/lucide/panel-left.svg"),
    include_str!("../assets/icons/lucide/panel-right.svg"),
    include_str!("../assets/icons/lucide/arrow-left.svg"),
    include_str!("../assets/icons/lucide/arrow-right.svg"),
    include_str!("../assets/icons/lucide/file-plus.svg"),
    include_str!("../assets/icons/lucide/folder-plus.svg"),
    include_str!("../assets/icons/lucide/search.svg"),
    include_str!("../assets/icons/lucide/settings.svg"),
    include_str!("../assets/icons/lucide/columns-2.svg"),
    include_str!("../assets/icons/lucide/rows-2.svg"),
    include_str!("../assets/icons/lucide/x.svg"),
    include_str!("../assets/icons/lucide/undo-2.svg"),
    include_str!("../assets/icons/lucide/redo-2.svg"),
    include_str!("../assets/icons/lucide/list.svg"),
    include_str!("../assets/icons/lucide/square-check.svg"),
    include_str!("../assets/icons/lucide/link.svg"),
    include_str!("../assets/icons/lucide/table.svg"),
    include_str!("../assets/icons/lucide/house.svg"),
    include_str!("../assets/icons/lucide/circle-check.svg"),
    include_str!("../assets/icons/lucide/calendar.svg"),
    include_str!("../assets/icons/lucide/waypoints.svg"),
    include_str!("../assets/icons/lucide/blocks.svg"),
    include_str!("../assets/icons/lucide/chevron-down.svg"),
    include_str!("../assets/icons/lucide/chevron-right.svg"),
    include_str!("../assets/icons/lucide/file-text.svg"),
    include_str!("../assets/icons/lucide/file.svg"),
    include_str!("../assets/icons/lucide/pin.svg"),
    include_str!("../assets/icons/lucide/trash.svg"),
    include_str!("../assets/icons/lucide/folder-open.svg"),
    include_str!("../assets/icons/lucide/code.svg"),
];

/// Strana prostoru ikon Lucide (`viewBox="0 0 24 24"`).
const GRID: f32 = 24.0;

/// Úsek obrysu ikony v prostoru 24 × 24.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// Obrysy všech ikon, převedené jednou při prvním použití.
fn outlines() -> &'static [Vec<Segment>] {
    static OUTLINES: OnceLock<Vec<Vec<Segment>>> = OnceLock::new();
    OUTLINES.get_or_init(|| SOURCES.iter().map(|source| outline(source)).collect())
}

/// Úseky všech cest SVG (bez výplní; ikony Lucide jsou jen obtažené čáry).
fn outline(source: &str) -> Vec<Segment> {
    let Ok(tree) = usvg::Tree::from_str(source, &usvg::Options::default()) else {
        return Vec::new();
    };
    let mut segments = Vec::new();
    collect(tree.root(), &mut segments);
    segments
}

fn collect(group: &usvg::Group, out: &mut Vec<Segment>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(inner) => collect(inner, out),
            usvg::Node::Path(path) => {
                let t = path.abs_transform();
                let map = |p: resvg::tiny_skia::Point| {
                    (
                        t.sx * p.x + t.kx * p.y + t.tx,
                        t.ky * p.x + t.sy * p.y + t.ty,
                    )
                };
                for segment in path.data().segments() {
                    out.push(match segment {
                        PathSegment::MoveTo(p) => {
                            let (x, y) = map(p);
                            Segment::Move(x, y)
                        }
                        PathSegment::LineTo(p) => {
                            let (x, y) = map(p);
                            Segment::Line(x, y)
                        }
                        PathSegment::QuadTo(c, p) => {
                            let ((cx, cy), (x, y)) = (map(c), map(p));
                            Segment::Quad(cx, cy, x, y)
                        }
                        PathSegment::CubicTo(c1, c2, p) => {
                            let ((ax, ay), (bx, by), (x, y)) = (map(c1), map(c2), map(p));
                            Segment::Cubic(ax, ay, bx, by, x, y)
                        }
                        PathSegment::Close => Segment::Close,
                    });
                }
            }
            _ => {}
        }
    }
}

impl Icon {
    fn segments(self) -> &'static [Segment] {
        outlines()
            .get(self as usize)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Obrys ikony posunutý o `(x, y)` a zvětšený `scale`krát.
    fn trace(self, builder: &mut Builder, x: f32, y: f32, scale: f32) {
        let p = |px: f32, py: f32| Point::new(x + px * scale, y + py * scale);
        for segment in self.segments() {
            match *segment {
                Segment::Move(px, py) => builder.move_to(p(px, py)),
                Segment::Line(px, py) => builder.line_to(p(px, py)),
                Segment::Quad(cx, cy, px, py) => builder.quadratic_curve_to(p(cx, cy), p(px, py)),
                Segment::Cubic(ax, ay, bx, by, px, py) => {
                    builder.bezier_curve_to(p(ax, ay), p(bx, by), p(px, py));
                }
                Segment::Close => builder.close(),
            }
        }
    }
}

/// Ikona jako prvek canvasu dané barvy.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Glyph {
    pub icon: Icon,
    pub color: Color,
}

impl canvas::Program<Message> for Glyph {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let scale = side / GRID;
        let (x, y) = ((bounds.width - side) / 2.0, (bounds.height - side) / 2.0);
        let path = Path::new(|b| self.icon.trace(b, x, y, scale));
        // Lucide má čáru 2 jednotky; u malých ikon nejméně 1,25 px, aby nezmizela.
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(self.color)
                .with_width((2.0 * scale).max(1.25))
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        );
        vec![frame.into_geometry()]
    }
}

/// Ikona o straně `side` pixelů.
pub(crate) fn glyph<'a>(icon: Icon, color: Color, side: f32) -> iced::Element<'a, Message> {
    canvas::Canvas::new(Glyph { icon, color })
        .width(iced::Length::Fixed(side))
        .height(iced::Length::Fixed(side))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_an_outline_inside_its_grid() {
        assert_eq!(ALL.len(), SOURCES.len());
        for (index, icon) in ALL.iter().enumerate() {
            assert_eq!(*icon as usize, index, "pořadí {icon:?}");
            let segments = icon.segments();
            assert!(segments.len() > 1, "{icon:?} nemá obrys");
            for segment in segments {
                let points: Vec<(f32, f32)> = match *segment {
                    Segment::Move(x, y) | Segment::Line(x, y) => vec![(x, y)],
                    Segment::Quad(a, b, x, y) => vec![(a, b), (x, y)],
                    Segment::Cubic(a, b, c, d, x, y) => vec![(a, b), (c, d), (x, y)],
                    Segment::Close => vec![],
                };
                for (x, y) in points {
                    assert!(
                        (-0.5..=GRID + 0.5).contains(&x) && (-0.5..=GRID + 0.5).contains(&y),
                        "{icon:?}: bod ({x}, {y}) mimo mřížku"
                    );
                }
            }
        }
    }

    #[test]
    fn icons_are_lucide_svgs_with_a_licence() {
        for source in SOURCES {
            assert!(source.contains("viewBox=\"0 0 24 24\""));
            assert!(source.contains("stroke=\"currentColor\""));
        }
        let licence = include_str!("../assets/icons/lucide/LICENSE-Lucide.txt");
        assert!(licence.starts_with("ISC License"));
    }
}
