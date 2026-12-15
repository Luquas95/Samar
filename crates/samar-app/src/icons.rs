//! Ikony lišt nástrojů (#205) kreslené na `canvas`: nezávisí na tom, které znaky má písmo
//! rozhraní (Liberation Sans nemá šipky, ozubené kolo ani symboly panelů).
//!
//! Každá ikona je pár čar v prostoru 16 × 16 jednotek, škáluje se na velikost tlačítka.

use iced::widget::canvas::{self, Frame, Path, Stroke, path::Builder};
use iced::{Color, Point, Rectangle, mouse};

use crate::app::Message;

/// Kterou ikonu nakreslit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    PanelLeft,
    PanelRight,
    Back,
    Forward,
    NewNote,
    Search,
    Commands,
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
}

/// Ikona jako prvek canvasu dané barvy.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Glyph {
    pub icon: Icon,
    pub color: Color,
}

/// Bod v prostoru ikony (16 × 16) převedený do rámu.
struct Space {
    x: f32,
    y: f32,
    scale: f32,
}

impl Space {
    fn p(&self, x: f32, y: f32) -> Point {
        Point::new(self.x + x * self.scale, self.y + y * self.scale)
    }

    fn line(&self, b: &mut Builder, from: (f32, f32), to: (f32, f32)) {
        b.move_to(self.p(from.0, from.1));
        b.line_to(self.p(to.0, to.1));
    }

    fn polyline(&self, b: &mut Builder, points: &[(f32, f32)]) {
        if let Some((first, rest)) = points.split_first() {
            b.move_to(self.p(first.0, first.1));
            for point in rest {
                b.line_to(self.p(point.0, point.1));
            }
        }
    }

    fn rect(&self, b: &mut Builder, x: f32, y: f32, w: f32, h: f32) {
        self.polyline(b, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]);
    }

    fn circle(&self, b: &mut Builder, x: f32, y: f32, r: f32) {
        b.circle(self.p(x, y), r * self.scale);
    }

    /// Oblouk se středem `(x, y)` od úhlu `from` do `to` (radiány, 0 = vpravo, po směru hodin).
    fn arc(&self, b: &mut Builder, x: f32, y: f32, r: f32, from: f32, to: f32) {
        let (sin, cos) = from.sin_cos();
        b.move_to(self.p(x + r * cos, y + r * sin));
        b.arc(canvas::path::Arc {
            center: self.p(x, y),
            radius: r * self.scale,
            start_angle: iced::Radians(from),
            end_angle: iced::Radians(to),
        });
    }
}

impl Icon {
    fn trace(self, s: &Space, b: &mut Builder) {
        use std::f32::consts::PI;
        match self {
            Self::PanelLeft | Self::PanelRight => {
                s.rect(b, 1.5, 2.5, 13.0, 11.0);
                let x = if self == Self::PanelLeft { 5.5 } else { 10.5 };
                s.line(b, (x, 2.5), (x, 13.5));
            }
            Self::Back => {
                s.line(b, (13.5, 8.0), (2.5, 8.0));
                s.polyline(b, &[(7.0, 3.5), (2.5, 8.0), (7.0, 12.5)]);
            }
            Self::Forward => {
                s.line(b, (2.5, 8.0), (13.5, 8.0));
                s.polyline(b, &[(9.0, 3.5), (13.5, 8.0), (9.0, 12.5)]);
            }
            Self::NewNote => {
                s.polyline(
                    b,
                    &[
                        (9.5, 1.5),
                        (3.0, 1.5),
                        (3.0, 14.5),
                        (13.0, 14.5),
                        (13.0, 5.0),
                    ],
                );
                s.polyline(b, &[(9.5, 1.5), (9.5, 5.0), (13.0, 5.0), (9.5, 1.5)]);
                s.line(b, (8.0, 7.5), (8.0, 12.5));
                s.line(b, (5.5, 10.0), (10.5, 10.0));
            }
            Self::Search => {
                s.circle(b, 6.5, 6.5, 4.5);
                s.line(b, (10.0, 10.0), (14.5, 14.5));
            }
            Self::Commands => {
                s.rect(b, 1.5, 2.5, 13.0, 11.0);
                s.polyline(b, &[(4.0, 6.0), (6.5, 8.0), (4.0, 10.0)]);
                s.line(b, (8.0, 10.5), (12.0, 10.5));
            }
            Self::Settings => {
                s.circle(b, 8.0, 8.0, 2.2);
                s.circle(b, 8.0, 8.0, 5.0);
                for i in 0..8 {
                    let angle = i as f32 * PI / 4.0;
                    let (sin, cos) = angle.sin_cos();
                    s.line(
                        b,
                        (8.0 + 5.0 * cos, 8.0 + 5.0 * sin),
                        (8.0 + 7.0 * cos, 8.0 + 7.0 * sin),
                    );
                }
            }
            Self::SplitRight => {
                s.rect(b, 1.5, 2.5, 13.0, 11.0);
                s.line(b, (8.0, 2.5), (8.0, 13.5));
            }
            Self::SplitDown => {
                s.rect(b, 1.5, 2.5, 13.0, 11.0);
                s.line(b, (1.5, 8.0), (14.5, 8.0));
            }
            Self::Close => {
                s.line(b, (3.5, 3.5), (12.5, 12.5));
                s.line(b, (12.5, 3.5), (3.5, 12.5));
            }
            Self::Undo => {
                s.arc(b, 9.0, 9.0, 4.5, -PI / 2.0, PI / 2.0);
                s.line(b, (9.0, 13.5), (5.0, 13.5));
                s.line(b, (9.0, 4.5), (2.5, 4.5));
                s.polyline(b, &[(5.5, 1.5), (2.5, 4.5), (5.5, 7.5)]);
            }
            Self::Redo => {
                s.arc(b, 7.0, 9.0, 4.5, PI / 2.0, PI * 1.5);
                s.line(b, (7.0, 13.5), (11.0, 13.5));
                s.line(b, (7.0, 4.5), (13.5, 4.5));
                s.polyline(b, &[(10.5, 1.5), (13.5, 4.5), (10.5, 7.5)]);
            }
            Self::List => {
                for y in [4.0, 8.0, 12.0] {
                    s.circle(b, 3.0, y, 0.8);
                    s.line(b, (6.0, y), (14.5, y));
                }
            }
            Self::Task => {
                s.rect(b, 2.0, 2.0, 12.0, 12.0);
                s.polyline(b, &[(4.5, 8.0), (7.0, 10.5), (11.5, 5.0)]);
            }
            Self::Link => {
                s.polyline(b, &[(6.5, 4.5), (4.5, 4.5)]);
                s.arc(b, 4.5, 8.0, 3.5, PI / 2.0, PI * 1.5);
                s.polyline(b, &[(4.5, 11.5), (6.5, 11.5)]);
                s.polyline(b, &[(9.5, 4.5), (11.5, 4.5)]);
                s.arc(b, 11.5, 8.0, 3.5, -PI / 2.0, PI / 2.0);
                s.polyline(b, &[(11.5, 11.5), (9.5, 11.5)]);
                s.line(b, (5.0, 8.0), (11.0, 8.0));
            }
            Self::Table => {
                s.rect(b, 1.5, 2.5, 13.0, 11.0);
                s.line(b, (1.5, 6.0), (14.5, 6.0));
                s.line(b, (1.5, 10.0), (14.5, 10.0));
                s.line(b, (6.0, 2.5), (6.0, 13.5));
                s.line(b, (10.5, 2.5), (10.5, 13.5));
            }
        }
    }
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
        let space = Space {
            x: (bounds.width - side) / 2.0,
            y: (bounds.height - side) / 2.0,
            scale: side / 16.0,
        };
        let path = Path::new(|b| self.icon.trace(&space, b));
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(self.color)
                .with_width((side / 12.0).max(1.2)),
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
    fn every_icon_builds_a_path() {
        let space = Space {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
        };
        for icon in [
            Icon::PanelLeft,
            Icon::PanelRight,
            Icon::Back,
            Icon::Forward,
            Icon::NewNote,
            Icon::Search,
            Icon::Commands,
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
        ] {
            let mut segments = 0;
            let _ = Path::new(|b| {
                icon.trace(&space, b);
                segments += 1;
            });
            assert_eq!(segments, 1, "{icon:?}");
        }
    }
}
