//! Dotyk v editoru (fáze 10, ADR 0039): rozpoznání klepnutí, dlouhého stisku, tažení a švihnutí
//! z událostí prstu. Čistý automat bez Icedu a hodin: čas dodává volající, takže se testuje přesně.
//!
//! - **klepnutí** (prst se nepohnul): umístí kurzor, jako klik myší;
//! - **tažení** (prst se pohnul dřív než vypršel dlouhý stisk): posouvá text;
//! - **dlouhý stisk** (prst stojí): vybere slovo a další tažení rozšiřuje výběr;
//! - **švihnutí** (rychlé převážně vodorovné tažení): přepíná panely.

use std::time::{Duration, Instant};

use iced::Point;

/// Jak daleko se smí prst pohnout, aby to ještě bylo klepnutí nebo stisk (v bodech).
pub const SLOP: f32 = 10.0;
/// Jak dlouho musí prst stát, aby to byl dlouhý stisk.
pub const LONG_PRESS: Duration = Duration::from_millis(450);
/// Nejkratší vodorovná dráha švihnutí.
pub const SWIPE_DISTANCE: f32 = 80.0;
/// Nejdelší doba švihnutí.
pub const SWIPE_TIME: Duration = Duration::from_millis(400);

/// Co z gesta vyplynulo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// Klepnutí na bod.
    Tap(Point),
    /// Dlouhý stisk na bod: vybrat slovo.
    LongPress(Point),
    /// Prst táhne výběr do bodu.
    Select(Point),
    /// Posun obsahu o tolik bodů (kladné = prst jde dolů, obsah se posune zpět nahoru).
    Scroll(f32),
    /// Konec tažení výběru.
    SelectEnd,
    /// Švihnutí doprava (`1`) nebo doleva (`-1`).
    Swipe(i8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Čeká se, co prst udělá.
    Pending,
    Scrolling,
    Selecting,
}

#[derive(Debug, Clone, Copy)]
struct Finger {
    id: u64,
    start: Point,
    last: Point,
    since: Instant,
    mode: Mode,
}

/// Automat jednoho prstu; další prsty se ignorují, dokud první neodejde.
#[derive(Debug, Default)]
pub struct Touch {
    finger: Option<Finger>,
}

fn distance(a: Point, b: Point) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

impl Touch {
    /// Je prst na displeji?
    pub fn is_down(&self) -> bool {
        self.finger.is_some()
    }

    /// Patří prst `id` editoru (začal v něm a ještě se nezvedl)?
    pub fn tracks(&self, id: u64) -> bool {
        self.finger.is_some_and(|f| f.id == id)
    }

    /// Kdy se má zavolat [`Touch::tick`], aby se poznal dlouhý stisk.
    pub fn long_press_due(&self) -> Option<Instant> {
        self.finger
            .filter(|f| f.mode == Mode::Pending)
            .map(|f| f.since + LONG_PRESS)
    }

    pub fn pressed(&mut self, id: u64, at: Point, now: Instant) {
        if self.finger.is_none() {
            self.finger = Some(Finger {
                id,
                start: at,
                last: at,
                since: now,
                mode: Mode::Pending,
            });
        }
    }

    /// Čas běží: stojí-li prst dost dlouho, je to dlouhý stisk.
    pub fn tick(&mut self, now: Instant) -> Vec<Gesture> {
        match &mut self.finger {
            Some(f) if f.mode == Mode::Pending && now >= f.since + LONG_PRESS => {
                f.mode = Mode::Selecting;
                vec![Gesture::LongPress(f.last)]
            }
            _ => Vec::new(),
        }
    }

    pub fn moved(&mut self, id: u64, at: Point, now: Instant) -> Vec<Gesture> {
        let mut out = self.tick(now);
        let Some(f) = &mut self.finger else {
            return out;
        };
        if f.id != id {
            return out;
        }
        let previous = f.last;
        f.last = at;
        match f.mode {
            Mode::Pending => {
                if distance(f.start, at) > SLOP {
                    f.mode = Mode::Scrolling;
                    out.push(Gesture::Scroll(at.y - f.start.y));
                }
            }
            Mode::Scrolling => out.push(Gesture::Scroll(at.y - previous.y)),
            Mode::Selecting => out.push(Gesture::Select(at)),
        }
        out
    }

    pub fn released(&mut self, id: u64, at: Point, now: Instant) -> Vec<Gesture> {
        let mut out = self.tick(now);
        let Some(f) = self.finger else {
            return out;
        };
        if f.id != id {
            return out;
        }
        self.finger = None;
        match f.mode {
            Mode::Pending => out.push(Gesture::Tap(at)),
            Mode::Selecting => out.push(Gesture::SelectEnd),
            Mode::Scrolling => {
                let (dx, dy) = (at.x - f.start.x, at.y - f.start.y);
                if dx.abs() >= SWIPE_DISTANCE
                    && dx.abs() > 2.0 * dy.abs()
                    && now.duration_since(f.since) <= SWIPE_TIME
                {
                    out.push(Gesture::Swipe(if dx > 0.0 { 1 } else { -1 }));
                }
            }
        }
        out
    }

    /// Dotyk byl přerušen (např. systémem).
    pub fn cancelled(&mut self, id: u64) -> bool {
        match self.finger {
            Some(f) if f.id == id => {
                let selecting = f.mode == Mode::Selecting;
                self.finger = None;
                selecting
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Point {
        Point::new(x, y)
    }

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_short_still_touch_is_a_tap() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(50.0, 60.0), t0);
        assert!(touch.is_down());
        assert!(touch.moved(1, p(53.0, 62.0), after(t0, 50)).is_empty());
        assert_eq!(
            touch.released(1, p(53.0, 62.0), after(t0, 120)),
            [Gesture::Tap(p(53.0, 62.0))]
        );
        assert!(!touch.is_down());
    }

    #[test]
    fn dragging_scrolls_and_does_not_tap() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(100.0, 300.0), t0);
        assert_eq!(
            touch.moved(1, p(100.0, 270.0), after(t0, 40)),
            [Gesture::Scroll(-30.0)]
        );
        assert_eq!(
            touch.moved(1, p(100.0, 250.0), after(t0, 60)),
            [Gesture::Scroll(-20.0)]
        );
        assert!(touch.released(1, p(100.0, 250.0), after(t0, 80)).is_empty());
    }

    #[test]
    fn a_long_press_selects_and_further_dragging_extends_the_selection() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(10.0, 10.0), t0);
        assert_eq!(touch.long_press_due(), Some(after(t0, 450)));
        assert!(touch.tick(after(t0, 300)).is_empty());
        assert_eq!(
            touch.tick(after(t0, 460)),
            [Gesture::LongPress(p(10.0, 10.0))]
        );
        assert_eq!(touch.long_press_due(), None);
        // Dlouhý stisk se nezopakuje.
        assert!(touch.tick(after(t0, 900)).is_empty());
        assert_eq!(
            touch.moved(1, p(80.0, 12.0), after(t0, 950)),
            [Gesture::Select(p(80.0, 12.0))]
        );
        assert_eq!(
            touch.released(1, p(80.0, 12.0), after(t0, 1000)),
            [Gesture::SelectEnd]
        );
    }

    #[test]
    fn moving_or_releasing_late_still_triggers_a_pending_long_press() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(10.0, 10.0), t0);
        // Událost přišla až po vypršení stisku (časovač se zpozdil).
        let gestures = touch.released(1, p(10.0, 10.0), after(t0, 600));
        assert_eq!(
            gestures,
            [Gesture::LongPress(p(10.0, 10.0)), Gesture::SelectEnd]
        );
    }

    #[test]
    fn a_fast_horizontal_drag_is_a_swipe() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(40.0, 300.0), t0);
        let _ = touch.moved(1, p(120.0, 305.0), after(t0, 60));
        let out = touch.released(1, p(220.0, 310.0), after(t0, 120));
        assert_eq!(out, [Gesture::Swipe(1)]);

        touch.pressed(2, p(300.0, 300.0), t0);
        let _ = touch.moved(2, p(200.0, 301.0), after(t0, 50));
        assert_eq!(
            touch.released(2, p(150.0, 302.0), after(t0, 100)),
            [Gesture::Swipe(-1)]
        );
    }

    #[test]
    fn slow_or_diagonal_drags_are_not_swipes() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(40.0, 300.0), t0);
        let _ = touch.moved(1, p(120.0, 300.0), after(t0, 100));
        assert!(
            touch
                .released(1, p(220.0, 300.0), after(t0, 900))
                .is_empty()
        );
        touch.pressed(2, p(40.0, 300.0), t0);
        let _ = touch.moved(2, p(120.0, 380.0), after(t0, 50));
        assert!(
            touch
                .released(2, p(160.0, 420.0), after(t0, 100))
                .is_empty()
        );
        // Krátká dráha.
        touch.pressed(3, p(40.0, 300.0), t0);
        let _ = touch.moved(3, p(70.0, 300.0), after(t0, 30));
        assert!(touch.released(3, p(90.0, 300.0), after(t0, 60)).is_empty());
    }

    #[test]
    fn only_the_first_finger_counts() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(10.0, 10.0), t0);
        touch.pressed(2, p(200.0, 200.0), t0);
        assert!(touch.moved(2, p(300.0, 300.0), after(t0, 10)).is_empty());
        assert!(touch.released(2, p(300.0, 300.0), after(t0, 20)).is_empty());
        assert!(touch.is_down());
        assert_eq!(
            touch.released(1, p(10.0, 10.0), after(t0, 30)),
            [Gesture::Tap(p(10.0, 10.0))]
        );
    }

    #[test]
    fn cancelling_ends_a_selection_drag() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        touch.pressed(1, p(10.0, 10.0), t0);
        let _ = touch.tick(after(t0, 500));
        assert!(touch.cancelled(1));
        assert!(!touch.is_down());
        assert!(!touch.cancelled(1));
    }

    #[test]
    fn tracks_only_the_finger_that_started_here() {
        let t0 = Instant::now();
        let mut touch = Touch::default();
        // Prst, který začal mimo editor (stavový řádek), editoru nepatří.
        assert!(!touch.tracks(7));
        touch.pressed(1, p(10.0, 10.0), t0);
        assert!(touch.tracks(1));
        assert!(!touch.tracks(2));
        let _ = touch.released(1, p(10.0, 10.0), after(t0, 20));
        assert!(!touch.tracks(1));
    }
}
