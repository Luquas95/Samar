//! Efekty tématu UFO (ADR 0057): hvězdné pozadí v prázdných plochách a tažný paprsek pod
//! ikonou sekce. Oba prvky jsou `canvas`, který si další snímky vyžádá sám a jen pomalu
//! (hvězdy), nebo jen po krátkou dobu po spuštění (paprsek); pohled se kvůli nim znovu
//! nesestavuje. S volbou „Omezit animace“ paprsek není a hvězdy stojí (neblikají).

use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Frame, Path, gradient};
use iced::{Color, Point, Rectangle, Size, mouse, window};

use crate::app::Message;

/// Odstup snímků poblikávání hvězd: pomalý pohyb nepotřebuje plnou snímkovou frekvenci.
const TWINKLE_STEP: Duration = Duration::from_millis(120);
/// Kolik čtverečních pixelů připadá na jednu hvězdu.
const AREA_PER_STAR: f32 = 7000.0;
/// Nejvíc hvězd v jedné ploše.
const MAX_STARS: usize = 260;
/// Délka záblesku tažného paprsku.
pub(crate) const BEAM: Duration = Duration::from_millis(650);

/// Stabilní pseudonáhodné číslo 0–1 z indexu (stejné hvězdy po každém vykreslení).
fn noise(index: u32, salt: u32) -> f32 {
    let mut x = index.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

/// Svislý pruh bez hvězd: sloupec textu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Clear {
    /// Od, do v pixelech od levého okraje plochy.
    Span(f32, f32),
    /// Sloupec dané šířky uprostřed plochy (poznámka s omezenou šířkou řádku).
    Center(f32),
}

impl Clear {
    fn span(self, width: f32) -> (f32, f32) {
        match self {
            Self::Span(from, to) => (from, to),
            Self::Center(column) => {
                let column = column.min(width);
                ((width - column) / 2.0, (width + column) / 2.0)
            }
        }
    }
}

/// Hvězdné pozadí. `keep_clear` je pruh, kde hvězdy nejsou: sloupec textu, nikdy pod ním.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stars {
    pub color: Color,
    pub keep_clear: Option<Clear>,
    pub epoch: Instant,
    /// Hvězdy stojí (Omezit animace): žádné další snímky, stálý jas.
    pub still: bool,
}

/// Poslední čas snímku, podle kterého hvězdy blikají.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Twinkle {
    now: Option<Instant>,
}

impl Stars {
    /// Hvězdy plochy o rozměru `size`: poloha, velikost a fáze blikání.
    fn layout(&self, size: Size) -> Vec<(Point, f32, f32, f32)> {
        let count = ((size.width * size.height / AREA_PER_STAR) as usize).min(MAX_STARS);
        (0..count as u32)
            .filter_map(|i| {
                let x = noise(i, 1) * size.width;
                let y = noise(i, 2) * size.height;
                if let Some((from, to)) = self.keep_clear.map(|clear| clear.span(size.width))
                    && x >= from - 12.0
                    && x <= to + 12.0
                {
                    return None;
                }
                let radius = 0.5 + noise(i, 3) * 1.1;
                let phase = noise(i, 4) * std::f32::consts::TAU;
                let speed = 0.25 + noise(i, 5) * 0.9;
                Some((Point::new(x, y), radius, phase, speed))
            })
            .collect()
    }
}

impl canvas::Program<Message> for Stars {
    type State = Twinkle;

    fn update(
        &self,
        state: &mut Twinkle,
        event: &canvas::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            canvas::Event::Window(window::Event::RedrawRequested(_)) if self.still => None,
            canvas::Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = Some(*now);
                Some(canvas::Action::request_redraw_at(*now + TWINKLE_STEP))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Twinkle,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let time = state
            .now
            .unwrap_or(self.epoch)
            .saturating_duration_since(self.epoch)
            .as_secs_f32();
        for (center, radius, phase, speed) in self.layout(bounds.size()) {
            let alpha = if self.still {
                0.25 + 0.45 * (0.5 + 0.5 * phase.sin())
            } else {
                0.25 + 0.45 * (0.5 + 0.5 * (time * speed + phase).sin())
            };
            frame.fill(
                &Path::circle(center, radius),
                Color {
                    a: self.color.a * alpha,
                    ..self.color
                },
            );
        }
        vec![frame.into_geometry()]
    }
}

/// Tažný paprsek: kužel světla shora dolů, který krátce vzplane a zhasne. `origin` je střed
/// horní hrany kuželu (pod ikonou), `since` kdy paprsek vzplál.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Beam {
    pub color: Color,
    pub origin: f32,
    /// Svislá poloha, odkud paprsek svítí (spodní okraj ikony); dolů sahá po okraj plátna.
    pub from: f32,
    pub since: Option<Instant>,
}

impl Beam {
    /// Jas paprsku (0–1) v čase `now`: rychle vzplane a pomalu zhasne.
    pub(crate) fn intensity(since: Instant, now: Instant) -> f32 {
        let t = now.saturating_duration_since(since).as_secs_f32() / BEAM.as_secs_f32();
        if t >= 1.0 {
            0.0
        } else if t < 0.2 {
            crate::bubble::ease(t / 0.2)
        } else {
            1.0 - crate::bubble::ease((t - 0.2) / 0.8)
        }
    }
}

impl canvas::Program<Message> for Beam {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &canvas::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let since = self.since?;
        match event {
            canvas::Event::Window(window::Event::RedrawRequested(now))
                if now.saturating_duration_since(since) < BEAM =>
            {
                Some(canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let Some(since) = self.since else {
            return Vec::new();
        };
        let glow = Beam::intensity(since, Instant::now());
        if glow <= 0.0 {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, bounds.size());
        // Krátký úzký kužel jen pod ikonou: od jejího spodního okraje po okraj plátna.
        let from = self.from.min(bounds.height);
        let top = 3.0;
        let bottom = 3.0 + (bounds.height - from);
        let cone = Path::new(|b| {
            b.move_to(Point::new(self.origin - top, from));
            b.line_to(Point::new(self.origin + top, from));
            b.line_to(Point::new(self.origin + bottom, bounds.height));
            b.line_to(Point::new(self.origin - bottom, bounds.height));
            b.close();
        });
        let light = gradient::Linear::new(Point::new(0.0, from), Point::new(0.0, bounds.height))
            .add_stop(
                0.0,
                Color {
                    a: 0.7 * glow,
                    ..self.color
                },
            )
            .add_stop(
                1.0,
                Color {
                    a: 0.0,
                    ..self.color
                },
            );
        frame.fill(&cone, light);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_are_stable_and_keep_the_text_column_clear() {
        let stars = Stars {
            color: Color::WHITE,
            keep_clear: Some(Clear::Span(200.0, 600.0)),
            epoch: Instant::now(),
            still: false,
        };
        let size = Size::new(800.0, 600.0);
        let first = stars.layout(size);
        assert_eq!(first, stars.layout(size));
        assert!(!first.is_empty());
        assert!(first.iter().all(|(p, ..)| p.x < 188.0 || p.x > 612.0));
        assert!(first.len() <= MAX_STARS);
        assert_eq!(Clear::Center(400.0).span(800.0), (200.0, 600.0));
        assert_eq!(Clear::Center(900.0).span(800.0), (0.0, 800.0));
    }

    #[test]
    fn the_beam_flares_up_and_fades_out() {
        let start = Instant::now();
        assert_eq!(Beam::intensity(start, start), 0.0);
        let peak = Beam::intensity(start, start + BEAM / 5);
        assert!((peak - 1.0).abs() < 1e-3, "{peak}");
        assert!(Beam::intensity(start, start + BEAM / 2) < peak);
        assert_eq!(Beam::intensity(start, start + BEAM), 0.0);
    }
}
