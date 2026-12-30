//! Ikony rozhraní ze sady Lucide (ISC, `assets/icons/lucide/`, ADR 0057) kreslené na `canvas`.
//! Téma se skinem (UFO) má pro ikony sekcí vlastní sadu: Phosphor (MIT,
//! `assets/icons/phosphor/`), které jsou vyplněné obrysy v prostoru 256 × 256 (issue #303).
//!
//! SVG se při prvním použití převede přes `usvg` na úsečky a křivky v prostoru 24 × 24
//! jednotek a pak se jen obtahuje v barvě tématu. Barva tedy nevyžaduje nové vykreslení
//! obrázku (prolnutí tématu, najetí myší) a ikony nezávisí na písmu rozhraní.

use std::sync::OnceLock;

use iced::widget::canvas::{self, Fill, Frame, LineCap, LineJoin, Path, Stroke, path::Builder};
use iced::{Color, Point, Rectangle, mouse};
use resvg::tiny_skia::PathSegment;
use resvg::usvg;
use samar_theme::{IconSet, SectionIcon};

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
    Sliders,
    Palette,
    LayoutGrid,
    PenLine,
    FolderCog,
    Keyboard,
    Info,
    LayoutTemplate,
    Refresh,
    History,
    Minus,
    Plus,
    Zap,
    Grip,
    Check,
    Warning,
}

/// Všechny ikony v pořadí [`SOURCES`] (pro testy).
#[cfg(test)]
const ALL: [Icon; 46] = [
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
    Icon::Sliders,
    Icon::Palette,
    Icon::LayoutGrid,
    Icon::PenLine,
    Icon::FolderCog,
    Icon::Keyboard,
    Icon::Info,
    Icon::LayoutTemplate,
    Icon::Refresh,
    Icon::History,
    Icon::Minus,
    Icon::Plus,
    Icon::Zap,
    Icon::Grip,
    Icon::Check,
    Icon::Warning,
];

/// SVG ikon v pořadí výčtu `Icon`.
const SOURCES: [&str; 46] = [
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
    include_str!("../assets/icons/lucide/sliders-horizontal.svg"),
    include_str!("../assets/icons/lucide/palette.svg"),
    include_str!("../assets/icons/lucide/layout-grid.svg"),
    include_str!("../assets/icons/lucide/pen-line.svg"),
    include_str!("../assets/icons/lucide/folder-cog.svg"),
    include_str!("../assets/icons/lucide/keyboard.svg"),
    include_str!("../assets/icons/lucide/info.svg"),
    include_str!("../assets/icons/lucide/layout-template.svg"),
    include_str!("../assets/icons/lucide/refresh-cw.svg"),
    include_str!("../assets/icons/lucide/history.svg"),
    include_str!("../assets/icons/lucide/minus.svg"),
    include_str!("../assets/icons/lucide/plus.svg"),
    include_str!("../assets/icons/lucide/zap.svg"),
    include_str!("../assets/icons/lucide/grip-vertical.svg"),
    include_str!("../assets/icons/lucide/check.svg"),
    include_str!("../assets/icons/lucide/triangle-alert.svg"),
];

/// Strana prostoru ikon Lucide (`viewBox="0 0 24 24"`).
const GRID: f32 = 24.0;

/// Ikony sekcí ze sady Phosphor (řez regular) podle názvu, jak je uvádí
/// `samar_theme::IconSet::phosphor`.
const PHOSPHOR: [(&str, &str); 8] = [
    (
        "planet",
        include_str!("../assets/icons/phosphor/planet.svg"),
    ),
    (
        "binoculars",
        include_str!("../assets/icons/phosphor/binoculars.svg"),
    ),
    (
        "rocket-launch",
        include_str!("../assets/icons/phosphor/rocket-launch.svg"),
    ),
    (
        "moon-stars",
        include_str!("../assets/icons/phosphor/moon-stars.svg"),
    ),
    ("atom", include_str!("../assets/icons/phosphor/atom.svg")),
    (
        "flying-saucer",
        include_str!("../assets/icons/phosphor/flying-saucer.svg"),
    ),
    (
        "sparkle",
        include_str!("../assets/icons/phosphor/sparkle.svg"),
    ),
    (
        "gear-six",
        include_str!("../assets/icons/phosphor/gear-six.svg"),
    ),
];

/// Strana prostoru ikon Phosphor (`viewBox="0 0 256 256"`).
const PHOSPHOR_GRID: f32 = 256.0;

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

/// Obrysy ikon Phosphor v pořadí [`PHOSPHOR`].
fn phosphor_outlines() -> &'static [Vec<Segment>] {
    static OUTLINES: OnceLock<Vec<Vec<Segment>>> = OnceLock::new();
    OUTLINES.get_or_init(|| PHOSPHOR.iter().map(|(_, source)| outline(source)).collect())
}

/// Úseky všech cest SVG (Lucide se obtahuje, Phosphor vyplňuje; barvu určuje aplikace).
fn outline(source: &str) -> Vec<Segment> {
    let options = usvg::Options::default();
    let Ok(tree) = usvg::Tree::from_str(source, &options, &usvg::Resolvers::default()) else {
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
    /// Místo, pro které může mít téma vlastní ikonu (skin); ostatní ikony jsou vždy Lucide.
    fn section(self) -> Option<SectionIcon> {
        Some(match self {
            Self::Home => SectionIcon::Home,
            Self::Search => SectionIcon::Search,
            Self::Tasks => SectionIcon::Tasks,
            Self::Calendar => SectionIcon::Calendar,
            Self::Graph => SectionIcon::Graph,
            Self::Modules => SectionIcon::Modules,
            Self::Pin => SectionIcon::Pinned,
            Self::Settings => SectionIcon::Settings,
            _ => return None,
        })
    }

    fn segments(self) -> &'static [Segment] {
        outlines()
            .get(self as usize)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

/// Tvar ikony: obtažená ikona Lucide, nebo vyplněná ikona Phosphor (index do [`PHOSPHOR`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Stroke(Icon),
    Fill(usize),
}

impl Shape {
    /// Tvar ikony `icon` ve skinu `set`: ikona sekce ze sady tématu, jinak Lucide.
    fn of(icon: Icon, set: IconSet) -> Self {
        icon.section()
            .and_then(|section| set.phosphor(section))
            .and_then(|name| PHOSPHOR.iter().position(|(n, _)| *n == name))
            .map_or(Self::Stroke(icon), Self::Fill)
    }

    fn segments(self) -> &'static [Segment] {
        match self {
            Self::Stroke(icon) => icon.segments(),
            Self::Fill(index) => phosphor_outlines()
                .get(index)
                .map(Vec::as_slice)
                .unwrap_or_default(),
        }
    }

    fn grid(self) -> f32 {
        match self {
            Self::Stroke(_) => GRID,
            Self::Fill(_) => PHOSPHOR_GRID,
        }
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
struct Glyph {
    shape: Shape,
    color: Color,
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
        let scale = side / self.shape.grid();
        let (x, y) = ((bounds.width - side) / 2.0, (bounds.height - side) / 2.0);
        let path = Path::new(|b| self.shape.trace(b, x, y, scale));
        if let Shape::Fill(_) = self.shape {
            // Phosphor: obrysy čar jsou už v cestě, stačí je vyplnit (pravidlo nonzero jako SVG).
            frame.fill(&path, Fill::from(self.color));
            return vec![frame.into_geometry()];
        }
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

/// Značka ikony v ovládacím prvku pro kontrolu bublin (ADR 0056): taková ikona musí být uvnitř
/// prvku s bublinou s popisem (test `tip_audit`).
pub(crate) const ICON_ID: &str = "samar-icon";
/// Značka ozdobné ikony vedle viditelného popisku (řádek stromu, položka seznamu): bublinu
/// nepotřebuje, popis je hned vedle.
pub(crate) const DECOR_ID: &str = "samar-icon-decor";

/// Ikona o straně `side` pixelů v ovládacím prvku bez popisku (potřebuje bublinu).
pub(crate) fn glyph<'a>(icon: Icon, color: Color, side: f32) -> iced::Element<'a, Message> {
    themed_glyph(icon, IconSet::Lucide, color, side)
}

/// Ikona o straně `side` pixelů; ikony sekcí podle sady ikon tématu (`[skin] icons`).
pub(crate) fn themed_glyph<'a>(
    icon: Icon,
    set: IconSet,
    color: Color,
    side: f32,
) -> iced::Element<'a, Message> {
    marked(icon, set, color, side, ICON_ID)
}

/// Ozdobná ikona vedle viditelného popisku (bublinu nepotřebuje).
pub(crate) fn decor<'a>(icon: Icon, color: Color, side: f32) -> iced::Element<'a, Message> {
    themed_decor(icon, IconSet::Lucide, color, side)
}

/// Ozdobná ikona podle sady ikon tématu.
pub(crate) fn themed_decor<'a>(
    icon: Icon,
    set: IconSet,
    color: Color,
    side: f32,
) -> iced::Element<'a, Message> {
    marked(icon, set, color, side, DECOR_ID)
}

fn marked<'a>(
    icon: Icon,
    set: IconSet,
    color: Color,
    side: f32,
    id: &'static str,
) -> iced::Element<'a, Message> {
    iced::widget::container(
        canvas::Canvas::new(Glyph {
            shape: Shape::of(icon, set),
            color,
        })
        .width(iced::Length::Fixed(side))
        .height(iced::Length::Fixed(side)),
    )
    .id(iced::widget::Id::new(id))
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
    fn the_space_set_swaps_only_section_icons_for_phosphor() {
        for section in SectionIcon::ALL {
            let name = IconSet::Space.phosphor(section).unwrap();
            assert!(PHOSPHOR.iter().any(|(n, _)| *n == name), "{name} chybí");
        }
        for (index, (name, _)) in PHOSPHOR.iter().enumerate() {
            let segments = Shape::Fill(index).segments();
            assert!(segments.len() > 4, "{name} nemá obrys");
            for segment in segments {
                if let Segment::Move(x, y) | Segment::Line(x, y) = *segment {
                    assert!(
                        (-1.0..=PHOSPHOR_GRID + 1.0).contains(&x)
                            && (-1.0..=PHOSPHOR_GRID + 1.0).contains(&y),
                        "{name}: bod ({x}, {y}) mimo mřížku"
                    );
                }
            }
        }
        assert!(matches!(
            Shape::of(Icon::Home, IconSet::Space),
            Shape::Fill(_)
        ));
        assert!(matches!(
            Shape::of(Icon::Pin, IconSet::Space),
            Shape::Fill(_)
        ));
        assert_eq!(
            Shape::of(Icon::Trash, IconSet::Space),
            Shape::Stroke(Icon::Trash)
        );
        assert_eq!(
            Shape::of(Icon::Home, IconSet::Lucide),
            Shape::Stroke(Icon::Home)
        );
        let licence = include_str!("../assets/icons/phosphor/LICENSE-Phosphor.txt");
        assert!(licence.starts_with("MIT License"));
        for (_, source) in PHOSPHOR {
            assert!(source.contains("viewBox=\"0 0 256 256\""));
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
