//! Animované logo na uvítací obrazovce: kapka dopadne na hladinu a rozběhnou se vlnky (#147).
//!
//! Kreslí se na `canvas` podle souřadnic `assets/logo/samar.svg` (prostor 100 × 100). Radiální
//! přechody SVG nahrazují lineární, rozostření a odlesky na hladině se vynechávají. Po doběhnutí
//! animace zůstane statické logo a canvas už nežádá další snímky.

use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Frame, Path, Stroke, gradient};
use iced::{Color, Point, Rectangle, Vector, mouse, window};

use crate::app::Message;

/// Pád kapky do dopadu.
const FALL: f32 = 0.55;
/// Rozestup startu jednotlivých vlnek.
const RIPPLE_GAP: f32 = 0.12;
/// Jak dlouho se jedna vlnka rozbíhá.
const RIPPLE: f32 = 0.8;
/// O kolik jednotek (z 100) nad svým místem kapka začíná padat.
const DROP_HEIGHT: f32 = 40.0;

/// Celá animace v sekundách.
pub(crate) const TOTAL: f32 = FALL + 2.0 * RIPPLE_GAP + RIPPLE;

/// Vlnka: vnější elipsa (střed, poloosy), tloušťka pruhu, barvy zleva doprava a krytí.
struct Ripple {
    center: (f32, f32),
    radii: (f32, f32),
    width: f32,
    colors: [u32; 3],
    alpha: f32,
}

/// Vlnky od nejbližší k nejvzdálenější (pořadí rozběhu), podle `samar.svg`.
const RIPPLES: [Ripple; 3] = [
    Ripple {
        center: (50.0, 83.5),
        radii: (19.3, 4.1),
        width: 1.4,
        colors: [0xf59e0b, 0x22c55e, 0x3b82f6],
        alpha: 1.0,
    },
    Ripple {
        center: (50.0, 85.4),
        radii: (35.1, 7.6),
        width: 1.8,
        colors: [0xec4899, 0x06b6d4, 0xa855f7],
        alpha: 0.75,
    },
    Ripple {
        center: (50.0, 87.5),
        radii: (46.4, 10.9),
        width: 1.2,
        colors: [0xa855f7, 0xf59e0b, 0x06b6d4],
        alpha: 0.3,
    },
];

/// Stav jednoho snímku: posun kapky (v jednotkách loga), její krytí a rozběh vlnek (0–1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    pub drop_offset: f32,
    pub drop_alpha: f32,
    pub ripples: [f32; 3],
}

impl Pose {
    /// Snímek v čase `t` sekund od začátku animace.
    pub(crate) fn at(t: f32) -> Self {
        let fall = (t / FALL).clamp(0.0, 1.0);
        // Volný pád: zrychluje (kvadraticky), krytí naběhne během první třetiny.
        let drop_offset = -DROP_HEIGHT * (1.0 - fall * fall);
        let drop_alpha = (fall * 3.0).min(1.0);
        let mut ripples = [0.0; 3];
        for (i, ripple) in ripples.iter_mut().enumerate() {
            let start = FALL + RIPPLE_GAP * i as f32;
            let q = ((t - start) / RIPPLE).clamp(0.0, 1.0);
            // Rychlý rozběh, pomalé doznění.
            *ripple = 1.0 - (1.0 - q).powi(3);
        }
        Self {
            drop_offset,
            drop_alpha,
            ripples,
        }
    }

    /// Statické logo po doběhnutí animace.
    pub(crate) fn rest() -> Self {
        Self::at(TOTAL)
    }
}

/// Canvas s logem. `animate` = při prvním vykreslení přehrát dopad kapky.
pub(crate) struct Logo {
    pub animate: bool,
}

#[derive(Default)]
pub(crate) struct Clock {
    start: Option<Instant>,
    now: Option<Instant>,
}

impl Clock {
    fn elapsed(&self) -> f32 {
        match (self.start, self.now) {
            (Some(start), Some(now)) => now.duration_since(start).as_secs_f32(),
            _ => 0.0,
        }
    }
}

impl canvas::Program<Message> for Logo {
    type State = Clock;

    fn update(
        &self,
        clock: &mut Clock,
        event: &canvas::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if !self.animate {
            return None;
        }
        let canvas::Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let start = *clock.start.get_or_insert(*now);
        clock.now = Some(*now);
        (now.duration_since(start) < Duration::from_secs_f32(TOTAL))
            .then(canvas::Action::request_redraw)
    }

    fn draw(
        &self,
        clock: &Clock,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let pose = if self.animate {
            Pose::at(clock.elapsed())
        } else {
            Pose::rest()
        };
        let mut frame = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let space = Space {
            origin: Vector::new((bounds.width - side) / 2.0, (bounds.height - side) / 2.0),
            scale: side / 100.0,
        };
        draw_ripples(&mut frame, space, &pose);
        draw_drop(&mut frame, space, &pose);
        vec![frame.into_geometry()]
    }
}

/// Převod z prostoru loga (100 × 100) do pixelů canvasu. Ručně, protože transformace `Frame`
/// nepřepočítá tloušťku tahů ani body přechodů.
#[derive(Clone, Copy)]
struct Space {
    origin: Vector,
    scale: f32,
}

impl Space {
    fn point(self, x: f32, y: f32) -> Point {
        Point::new(x * self.scale, y * self.scale) + self.origin
    }

    fn len(self, value: f32) -> f32 {
        value * self.scale
    }
}

fn rgb(hex: u32, alpha: f32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::from_rgba8(r, g, b, alpha)
}

/// Vlnky odzadu dopředu, aby bližší překryla vzdálenější.
fn draw_ripples(frame: &mut Frame, space: Space, pose: &Pose) {
    for (ripple, &q) in RIPPLES.iter().zip(&pose.ripples).rev() {
        if q <= 0.0 {
            continue;
        }
        let (cx, cy) = ripple.center;
        let scale = 0.15 + 0.85 * q;
        let (rx, ry) = (ripple.radii.0 * scale, ripple.radii.1 * scale);
        let alpha = ripple.alpha * q;
        let path = Path::new(|p| {
            p.ellipse(canvas::path::arc::Elliptical {
                center: space.point(cx, cy),
                radii: Vector::new(space.len(rx), space.len(ry)),
                rotation: iced::Radians(0.0),
                start_angle: iced::Radians(0.0),
                end_angle: iced::Radians(std::f32::consts::TAU),
            });
        });
        let [left, middle, right] = ripple.colors;
        let fill = gradient::Linear::new(space.point(cx - rx, cy), space.point(cx + rx, cy))
            .add_stop(0.0, rgb(left, alpha))
            .add_stop(0.5, rgb(middle, alpha))
            .add_stop(1.0, rgb(right, alpha));
        frame.stroke(
            &path,
            Stroke {
                style: canvas::Style::Gradient(fill.into()),
                width: space.len(ripple.width),
                ..Stroke::default()
            },
        );
    }
}

/// Kapka: `M50 6 C50 6 72 36 72 50 A22 22 0 0 1 28 50 C28 36 50 6 50 6Z`, oblouk jako dvě
/// čtvrtkružnice z Bézierových křivek.
fn draw_drop(frame: &mut Frame, space: Space, pose: &Pose) {
    let alpha = pose.drop_alpha;
    if alpha <= 0.0 {
        return;
    }
    let dy = pose.drop_offset;
    let at = |x: f32, y: f32| space.point(x, y + dy);
    // Kontrolní bod čtvrtkružnice o poloměru 22.
    let k = 22.0 * 0.552_284_8;
    let body = Path::new(|p| {
        p.move_to(at(50.0, 6.0));
        p.bezier_curve_to(at(50.0, 6.0), at(72.0, 36.0), at(72.0, 50.0));
        p.bezier_curve_to(at(72.0, 50.0 + k), at(50.0 + k, 72.0), at(50.0, 72.0));
        p.bezier_curve_to(at(50.0 - k, 72.0), at(28.0, 50.0 + k), at(28.0, 50.0));
        p.bezier_curve_to(at(28.0, 36.0), at(50.0, 6.0), at(50.0, 6.0));
        p.close();
    });
    let fill = gradient::Linear::new(at(40.0, 20.0), at(56.0, 72.0))
        .add_stop(0.0, rgb(0x7da7d7, alpha))
        .add_stop(0.35, rgb(0x326fd1, alpha))
        .add_stop(0.7, rgb(0x1942b8, alpha))
        .add_stop(1.0, rgb(0x141f47, alpha));
    frame.fill(&body, fill);
    frame.stroke(
        &body,
        Stroke::default()
            .with_color(rgb(0x0f1f4d, 0.5 * alpha))
            .with_width(space.len(0.8)),
    );
    // Odlesky: hlavní oblouk, bod a spodní odraz.
    let shine = Path::new(|p| {
        p.move_to(at(41.0, 27.0));
        p.quadratic_curve_to(at(33.0, 39.0), at(33.0, 49.0));
    });
    frame.stroke(
        &shine,
        Stroke::default()
            .with_color(rgb(0xffffff, 0.9 * alpha))
            .with_width(space.len(3.6))
            .with_line_cap(canvas::LineCap::Round),
    );
    frame.fill(
        &Path::circle(at(36.3, 55.0), space.len(1.8)),
        rgb(0xffffff, 0.8 * alpha),
    );
    let reflection = Path::new(|p| {
        p.move_to(at(63.0, 56.0));
        p.quadratic_curve_to(at(61.0, 63.0), at(54.0, 66.0));
    });
    frame.stroke(
        &reflection,
        Stroke::default()
            .with_color(rgb(0xe0f2fe, 0.55 * alpha))
            .with_width(space.len(2.0))
            .with_line_cap(canvas::LineCap::Round),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drop_falls_before_the_ripples_start() {
        let start = Pose::at(0.0);
        assert_eq!(start.drop_offset, -DROP_HEIGHT);
        assert_eq!(start.drop_alpha, 0.0);
        assert_eq!(start.ripples, [0.0; 3]);

        let impact = Pose::at(FALL);
        assert_eq!(impact.drop_offset, 0.0);
        assert_eq!(impact.drop_alpha, 1.0);
        assert_eq!(impact.ripples, [0.0; 3]);
    }

    #[test]
    fn ripples_run_one_after_another() {
        let pose = Pose::at(FALL + RIPPLE_GAP + 0.05);
        assert!(pose.ripples[0] > pose.ripples[1]);
        assert!(pose.ripples[1] > 0.0);
        assert_eq!(pose.ripples[2], 0.0);
    }

    #[test]
    fn the_animation_ends_in_the_static_logo() {
        let rest = Pose::rest();
        assert_eq!(rest.drop_offset, 0.0);
        assert_eq!(rest.drop_alpha, 1.0);
        assert_eq!(rest.ripples, [1.0; 3]);
        assert_eq!(Pose::at(TOTAL + 5.0), rest);
    }

    #[test]
    fn the_drop_accelerates() {
        let a = Pose::at(FALL * 0.25).drop_offset - Pose::at(0.0).drop_offset;
        let b = Pose::at(FALL).drop_offset - Pose::at(FALL * 0.75).drop_offset;
        assert!(b > a);
    }
}
