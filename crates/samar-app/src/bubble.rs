//! Bublina s popisem (ADR 0056): společný prvek pro všechny bubliny aplikace.
//!
//! Po najetí myší a prodlevě se pod prvkem (nebo nad ním, když se dolů nevejde) objeví
//! popis a zkratka neproporcionálním písmem. Objevení i zmizení je krátké prolnutí s posunem
//! o pár pixelů (ADR 0057); s volbou „Omezit animace“ se bublina ukáže a schová hned.
//!
//! Bublina se kreslí sama (obdélník a dva texty), ne jako vnořený prvek, aby šla průhlednost
//! měnit bez nového sestavení pohledu. Časování drží stav prvku a překreslení si vyžádá
//! jen během prolnutí; v klidu se nic nepřekresluje.

use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::{self, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::{
    Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Shadow, Size, Vector,
    mouse, window,
};

use crate::app::Message;

/// Vnitřní okraj bubliny.
const PADDING: Vector = Vector::new(8.0, 5.0);
/// Největší šířka bubliny; delší popis se v ní zalomí.
const MAX_WIDTH: f32 = 480.0;
/// Nejmenší odstup bubliny od levé a pravé hrany okna.
const EDGE: f32 = 2.0;
/// Mezera mezi prvkem a bublinou.
const GAP: f32 = 6.0;
/// Mezera mezi popisem a zkratkou.
const SHORTCUT_GAP: f32 = 8.0;
/// O kolik pixelů se bublina při objevení posune na své místo.
const SLIDE: f32 = 4.0;

/// Barvy a tvar bubliny podle tématu.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BubbleStyle {
    pub background: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    /// Záře tématu (UFO); `None` = jen jemný stín.
    pub glow: Option<Color>,
    pub radius: f32,
}

/// Časování bubliny: prodleva před objevením a délka prolnutí (nula = bez animace).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Timing {
    pub delay: Duration,
    pub fade: Duration,
}

/// Prvek s bublinou.
pub(crate) struct Bubble<'a> {
    content: Element<'a, Message>,
    label: String,
    shortcut: Option<String>,
    font: Font,
    mono: Font,
    size: f32,
    style: BubbleStyle,
    timing: Timing,
}

impl std::fmt::Debug for Bubble<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bubble")
            .field("label", &self.label)
            .field("shortcut", &self.shortcut)
            .finish_non_exhaustive()
    }
}

impl<'a> Bubble<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        content: impl Into<Element<'a, Message>>,
        label: String,
        shortcut: Option<String>,
        font: Font,
        size: f32,
        style: BubbleStyle,
        timing: Timing,
    ) -> Self {
        Self {
            content: content.into(),
            label,
            shortcut,
            font,
            mono: Font::MONOSPACE,
            size,
            style,
            timing,
        }
    }
}

/// Stav bubliny jednoho prvku.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum State {
    #[default]
    Idle,
    /// Ukazatel je nad prvkem od `since`, bublina čeká na prodlevu.
    Waiting { since: Instant },
    /// Bublina se ukazuje od `since`; `leaving` = ukazatel odešel a bublina mizí.
    Shown {
        since: Instant,
        leaving: Option<Instant>,
    },
    /// Na prvek se kliklo: bublina se znovu neukáže, dokud ukazatel neodejde.
    Pressed,
}

/// Plynulý náběh i doběh (ease-in-out, kubický).
pub(crate) fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Podíl uplynulé doby z `duration` (0–1); nulová doba = hotovo.
fn progress(since: Instant, now: Instant, duration: Duration) -> f32 {
    if duration.is_zero() {
        return 1.0;
    }
    (now.saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
}

impl State {
    /// Viditelnost bubliny (0–1) v čase `now`.
    fn opacity(self, now: Instant, fade: Duration) -> f32 {
        match self {
            Self::Idle | Self::Waiting { .. } | Self::Pressed => 0.0,
            Self::Shown { since, leaving } => {
                let shown = ease(progress(since, now, fade));
                match leaving {
                    Some(left) => shown * (1.0 - ease(progress(left, now, fade))),
                    None => shown,
                }
            }
        }
    }

    /// Další stav po události: `hovered` = ukazatel je nad prvkem. Vrací nový stav a kdy
    /// se má znovu překreslit (`None` = není potřeba).
    fn step(self, hovered: bool, now: Instant, timing: Timing) -> (Self, Option<Instant>) {
        let fade = timing.fade;
        match (self, hovered) {
            (Self::Idle, false) => (self, None),
            (Self::Pressed, true) => (self, None),
            (Self::Pressed, false) => (Self::Idle, None),
            (Self::Idle, true) if timing.delay.is_zero() => (
                Self::Shown {
                    since: now,
                    leaving: None,
                },
                Some(now),
            ),
            (Self::Idle, true) => (Self::Waiting { since: now }, Some(now + timing.delay)),
            (Self::Waiting { .. }, false) => (Self::Idle, None),
            (Self::Waiting { since }, true) => {
                if now.saturating_duration_since(since) >= timing.delay {
                    (
                        Self::Shown {
                            since: now,
                            leaving: None,
                        },
                        Some(now),
                    )
                } else {
                    (self, Some(since + timing.delay))
                }
            }
            (Self::Shown { since, leaving }, true) => {
                // Návrat ukazatele během mizení: bublina se vrátí z aktuální průhlednosti.
                let since = match leaving {
                    Some(_) => {
                        let current = self.opacity(now, fade);
                        now.checked_sub(fade.mul_f32(current)).unwrap_or(now)
                    }
                    None => since,
                };
                let next = self.redraw_after(now, fade, since);
                (
                    Self::Shown {
                        since,
                        leaving: None,
                    },
                    next,
                )
            }
            (Self::Shown { since, leaving }, false) => {
                let left = leaving.unwrap_or(now);
                if progress(left, now, fade) >= 1.0 {
                    (Self::Idle, None)
                } else {
                    (
                        Self::Shown {
                            since,
                            leaving: Some(left),
                        },
                        Some(now),
                    )
                }
            }
        }
    }

    /// Má se během objevování překreslit další snímek?
    fn redraw_after(self, now: Instant, fade: Duration, since: Instant) -> Option<Instant> {
        (progress(since, now, fade) < 1.0).then_some(now)
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Bubble<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Mouse(_) | Event::Window(window::Event::RedrawRequested(_)) = event {
            let state = tree.state.downcast_mut::<State>();
            let now = Instant::now();
            // Klik bublinu schová a do odchodu ukazatele ji neukáže: akce proběhla, popis by
            // jen překážel (a po přestavbě rozložení by vyskočil nad jiným prvkem).
            let pressed = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
            let over = cursor.is_over(layout.bounds());
            let before = *state;
            let (next, redraw) = if pressed && over {
                (State::Pressed, None)
            } else if pressed {
                (State::Idle, None)
            } else {
                before.step(over, now, self.timing)
            };
            let was_open = matches!(before, State::Shown { .. });
            let is_open = matches!(next, State::Shown { .. });
            *state = next;
            if was_open != is_open {
                shell.invalidate_layout();
                shell.request_redraw();
            }
            if let Some(at) = redraw {
                if at <= now {
                    shell.request_redraw();
                } else {
                    shell.request_redraw_at(at);
                }
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let state = *tree.state.downcast_ref::<State>();
        let content = self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        );
        let bubble = matches!(state, State::Shown { .. }).then(|| {
            overlay::Element::new(Box::new(Overlay {
                anchor: layout.bounds() + translation,
                label: &self.label,
                shortcut: self.shortcut.as_deref(),
                font: self.font,
                mono: self.mono,
                size: self.size,
                style: self.style,
                state,
                fade: self.timing.fade,
            }))
        });
        match (content, bubble) {
            (None, None) => None,
            (Some(one), None) | (None, Some(one)) => Some(one),
            (Some(content), Some(bubble)) => {
                Some(overlay::Group::with_children(vec![content, bubble]).overlay())
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        // Značka pro kontrolu, že ikony v ovládacích prvcích mají bublinu (ADR 0056).
        operation.container(Some(&widget::Id::new(BUBBLE_ID)), layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
    }
}

/// Značka prvku s bublinou v operacích nad stromem prvků (test `tip_audit`).
pub(crate) const BUBBLE_ID: &str = "samar-bubble";

impl<'a> From<Bubble<'a>> for Element<'a, Message> {
    fn from(bubble: Bubble<'a>) -> Self {
        Element::new(bubble)
    }
}

/// Vykreslená bublina nad ostatními prvky.
struct Overlay<'b> {
    anchor: Rectangle,
    label: &'b str,
    shortcut: Option<&'b str>,
    font: Font,
    mono: Font,
    size: f32,
    style: BubbleStyle,
    state: State,
    fade: Duration,
}

impl Overlay<'_> {
    fn text(&self, content: &str, font: Font, size: f32) -> text::Text<String, Font> {
        text::Text {
            content: content.to_owned(),
            bounds: Size::INFINITE,
            size: Pixels(size),
            line_height: text::LineHeight::default(),
            font,
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        }
    }

    /// Popis zalomený na šířku `width`; i uvnitř dlouhého slova (cesta, adresa).
    fn label_text(&self, width: f32) -> text::Text<String, Font> {
        text::Text {
            bounds: Size::new(width, f32::INFINITY),
            wrapping: text::Wrapping::WordOrGlyph,
            ..self.text(self.label, self.font, self.size)
        }
    }

    fn measure(text: &text::Text<String, Font>) -> Size {
        <iced::Renderer as text::Renderer>::Paragraph::with_text(text::Text {
            content: text.content.as_str(),
            bounds: text.bounds,
            size: text.size,
            line_height: text.line_height,
            font: text.font,
            align_x: text.align_x,
            align_y: text.align_y,
            shaping: text.shaping,
            wrapping: text.wrapping,
        })
        .min_bounds()
    }

    fn shortcut_size(&self) -> f32 {
        (self.size - 1.5).max(10.0)
    }

    /// Místo bubliny v okně velikosti `bounds`: pod prvkem, a když se tam nevejde, nad ním.
    /// Druhá hodnota je šířka, na kterou se popis zalamuje.
    fn place(&self, bounds: Size) -> (Rectangle, f32) {
        let shortcut = self
            .shortcut
            .map(|keys| Self::measure(&self.text(keys, self.mono, self.shortcut_size())));
        let beside = shortcut.map_or(0.0, |size| size.width + SHORTCUT_GAP) + 2.0 * PADDING.x;
        let room = MAX_WIDTH.min(bounds.width - 2.0 * EDGE);
        let label_width = (room - beside).max(1.0);
        let label = Self::measure(&self.label_text(label_width));
        let width = label.width + beside;
        let height = label.height.max(shortcut.map_or(0.0, |s| s.height)) + 2.0 * PADDING.y;
        let x = (self.anchor.center_x() - width / 2.0)
            .min(bounds.width - width - EDGE)
            .max(EDGE);
        let below = self.anchor.y + self.anchor.height + GAP + height <= bounds.height;
        let y = if below {
            self.anchor.y + self.anchor.height + GAP
        } else {
            (self.anchor.y - GAP - height).max(0.0)
        };
        let place = Rectangle::new(Point::new(x, y), Size::new(width, height));
        (place, label_width)
    }
}

impl overlay::Overlay<Message, iced::Theme, iced::Renderer> for Overlay<'_> {
    fn layout(&mut self, _renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let (place, label_width) = self.place(bounds);
        // Kreslí jiná instance než ta, která rozložení počítala: šířku zalomení jí předá uzel.
        let label = layout::Node::new(Size::new(label_width, place.height));
        layout::Node::with_children(place.size(), vec![label]).move_to(place.position())
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let opacity = self.state.opacity(Instant::now(), self.fade);
        if opacity <= 0.0 {
            return;
        }
        let fade = |color: Color| Color {
            a: color.a * opacity,
            ..color
        };
        // Bublina dojede z místa u prvku na své místo.
        let below = layout.bounds().y >= self.anchor.y;
        let slide = (1.0 - opacity) * SLIDE * if below { -1.0 } else { 1.0 };
        let bounds = layout.bounds() + Vector::new(0.0, slide);
        let shadow = match self.style.glow {
            Some(glow) => Shadow {
                color: fade(Color { a: 0.55, ..glow }),
                offset: Vector::ZERO,
                blur_radius: 12.0,
            },
            None => Shadow {
                color: fade(Color::from_rgba(0.0, 0.0, 0.0, 0.18)),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 6.0,
            },
        };
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: fade(self.style.border),
                    width: 1.0,
                    radius: self.style.radius.into(),
                },
                shadow,
                snap: true,
            },
            fade(self.style.background),
        );
        let label_width = layout
            .children()
            .next()
            .map_or(MAX_WIDTH, |label| label.bounds().width);
        let label = self.label_text(label_width);
        let label_size = Self::measure(&label);
        // Text se kreslí do konečného rámečku: s nekonečnými mezemi by ho renderer zalomil.
        // Šířka je stejná jako při měření, ať se zalomí na týchž místech.
        renderer.fill_text(
            text::Text {
                bounds: Size::new(label_width, label_size.height + 1.0),
                ..label
            },
            Point::new(bounds.x + PADDING.x, bounds.y + PADDING.y),
            fade(self.style.text),
            bounds,
        );
        if let Some(keys) = self.shortcut {
            let keys = self.text(keys, self.mono, self.shortcut_size());
            let measured = Self::measure(&keys);
            renderer.fill_text(
                text::Text {
                    bounds: Size::new(measured.width + 1.0, measured.height + 1.0),
                    ..keys
                },
                Point::new(
                    bounds.x + PADDING.x + label_size.width + SHORTCUT_GAP,
                    bounds.y + PADDING.y + (label_size.height - measured.height).max(0.0) / 2.0,
                ),
                fade(self.style.muted),
                bounds,
            );
        }
    }

    fn index(&self) -> f32 {
        // Nad nabídkami a dialogy (ty mají výchozí 1.0).
        2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMING: Timing = Timing {
        delay: Duration::from_millis(500),
        fade: Duration::from_millis(150),
    };

    #[test]
    fn the_bubble_waits_for_the_delay_then_fades_in_and_out() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let (state, redraw) = State::Idle.step(true, start, TIMING);
        assert!(matches!(state, State::Waiting { .. }));
        assert_eq!(redraw, Some(ms(500)));
        let (state, _) = state.step(true, ms(200), TIMING);
        assert!(matches!(state, State::Waiting { .. }));
        let (state, redraw) = state.step(true, ms(500), TIMING);
        assert!(matches!(state, State::Shown { leaving: None, .. }));
        assert!(redraw.is_some());
        assert!(state.opacity(ms(500), TIMING.fade) < 0.01);
        assert!((state.opacity(ms(650), TIMING.fade) - 1.0).abs() < 1e-6);
        // V klidu (bublina plně vidět) se nic nepřekresluje.
        let (state, redraw) = state.step(true, ms(700), TIMING);
        assert_eq!(redraw, None);
        let (state, redraw) = state.step(false, ms(800), TIMING);
        assert!(matches!(
            state,
            State::Shown {
                leaving: Some(_),
                ..
            }
        ));
        assert!(redraw.is_some());
        let half = state.opacity(ms(875), TIMING.fade);
        assert!(half > 0.2 && half < 0.8, "{half}");
        let (state, redraw) = state.step(false, ms(1000), TIMING);
        assert_eq!(state, State::Idle);
        assert_eq!(redraw, None);
    }

    #[test]
    fn after_a_click_the_bubble_waits_until_the_pointer_leaves() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let (state, redraw) = State::Pressed.step(true, ms(2000), TIMING);
        assert_eq!((state, redraw), (State::Pressed, None));
        let (state, _) = state.step(false, ms(2100), TIMING);
        assert_eq!(state, State::Idle);
        let (state, _) = state.step(true, ms(2200), TIMING);
        assert!(matches!(state, State::Waiting { .. }));
    }

    #[test]
    fn leaving_before_the_delay_shows_nothing() {
        let start = Instant::now();
        let (state, _) = State::Idle.step(true, start, TIMING);
        let (state, redraw) = state.step(false, start + Duration::from_millis(100), TIMING);
        assert_eq!(state, State::Idle);
        assert_eq!(redraw, None);
    }

    #[test]
    fn without_animation_the_bubble_appears_and_hides_at_once() {
        let instant = Timing {
            delay: Duration::ZERO,
            fade: Duration::ZERO,
        };
        let now = Instant::now();
        let (state, _) = State::Idle.step(true, now, instant);
        assert!((state.opacity(now, instant.fade) - 1.0).abs() < 1e-6);
        let (state, _) = state.step(false, now, instant);
        assert_eq!(state, State::Idle);
    }

    #[test]
    fn a_long_label_wraps_and_stays_inside_the_window() {
        let window = Size::new(900.0, 600.0);
        let place = |label: &str, window: Size| {
            let color = Color::BLACK;
            let overlay = Overlay {
                anchor: Rectangle::new(Point::new(300.0, 560.0), Size::new(500.0, 20.0)),
                label,
                shortcut: None,
                font: Font::default(),
                mono: Font::MONOSPACE,
                size: 13.0,
                style: BubbleStyle {
                    background: color,
                    border: color,
                    text: color,
                    muted: color,
                    glow: None,
                    radius: 6.0,
                },
                state: State::default(),
                fade: Duration::ZERO,
            };
            overlay.place(window).0
        };
        let short = place("Zavřít hlášku", window);
        assert!(short.width < 200.0 && short.height < 40.0, "{short:?}");
        // Slova i jedno dlouhé slovo (cesta).
        for label in ["dlouhá hláška ".repeat(40), "/slozka".repeat(60)] {
            for window in [window, Size::new(400.0, 600.0)] {
                let place = place(&label, window);
                assert!(place.height > 3.0 * 13.0, "{place:?}");
                assert!(place.width <= MAX_WIDTH + 0.5, "{place:?}");
                assert!(place.x >= 0.0 && place.y >= 0.0, "{place:?}");
                assert!(place.x + place.width <= window.width + 0.5, "{place:?}");
                assert!(place.y + place.height <= window.height, "{place:?}");
            }
        }
    }

    #[test]
    fn easing_starts_and_ends_smoothly() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!((ease(0.5) - 0.5).abs() < 1e-6);
        assert!(ease(0.1) < 0.1 && ease(0.9) > 0.9);
    }
}
