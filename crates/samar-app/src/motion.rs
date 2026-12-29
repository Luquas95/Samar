//! Krátké animace rozhraní, které běží samy v prvku (ADR 0057): podbarvení aktivní položky,
//! přepínač s jezdcem a objevení nového prvku.
//!
//! Každý prvek si pamatuje čas poslední změny ve svém stavu a během animace si vyžádá další
//! snímek; v klidu nic nepřekresluje. Pohled se kvůli animaci znovu nesestavuje. Nulová délka
//! animace (volba „Omezit animace“) znamená okamžitou změnu.

use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{self, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::{Border, Color, Element, Event, Length, Rectangle, Shadow, Size, Vector, mouse, window};

use crate::app::Message;
use crate::bubble::ease;

/// Délka běžné animace (přepnutí, objevení).
pub(crate) const SHORT: Duration = Duration::from_millis(160);
/// Délka delší animace (panel, prolnutí tématu).
pub(crate) const LONG: Duration = Duration::from_millis(220);
/// Perioda „dýchání“ záře (UFO).
const BREATH: Duration = Duration::from_millis(2600);
/// Odstup snímků dýchající záře; pomalá změna nepotřebuje plnou snímkovou frekvenci.
const BREATH_STEP: Duration = Duration::from_millis(66);

/// Podíl uplynulé doby (0–1) s plynulým náběhem i doběhem; nulová doba = hotovo.
pub(crate) fn eased(since: Instant, now: Instant, duration: Duration) -> f32 {
    if duration.is_zero() {
        return 1.0;
    }
    ease(now.saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32())
}

/// Síla dýchající záře v čase `now` (0,45–1).
pub(crate) fn breath(now: Instant, epoch: Instant) -> f32 {
    let phase = now.saturating_duration_since(epoch).as_secs_f32() / BREATH.as_secs_f32();
    0.725 + 0.275 * (phase * std::f32::consts::TAU).sin()
}

/// Přechod mezi dvěma úrovněmi (0 = neaktivní, 1 = aktivní), který si prvek drží ve stavu.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Level {
    target: bool,
    from: f32,
    since: Option<Instant>,
}

impl Level {
    fn new(target: bool) -> Self {
        Self {
            target,
            from: if target { 1.0 } else { 0.0 },
            since: None,
        }
    }

    fn value(&self, now: Instant, duration: Duration) -> f32 {
        let to = if self.target { 1.0 } else { 0.0 };
        match self.since {
            None => to,
            Some(since) => self.from + (to - self.from) * eased(since, now, duration),
        }
    }

    /// Nastaví nový cíl; vrací, zda animace běží a má se překreslovat.
    fn retarget(&mut self, target: bool, now: Instant, duration: Duration) -> bool {
        if target != self.target {
            self.from = self.value(now, duration);
            self.target = target;
            self.since = Some(now);
        }
        self.running(now, duration)
    }

    fn running(&self, now: Instant, duration: Duration) -> bool {
        self.since
            .is_some_and(|since| now.saturating_duration_since(since) < duration)
    }
}

/// Vzhled podbarvení aktivní položky.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HighlightStyle {
    /// Plocha aktivní položky.
    pub fill: Color,
    /// Plocha při najetí myší na neaktivní položku (`None` = žádná).
    pub hover: Option<Color>,
    /// Čára dole (aktivní tab); `None` = žádná.
    pub underline: Option<Color>,
    /// Záře aktivní položky (UFO); `None` = žádná.
    pub glow: Option<Color>,
    /// Záře „dýchá“ (UFO bez omezení animací).
    pub breathe: bool,
    pub radius: f32,
}

/// Stav podbarvení: úroveň aktivity a zda je nad prvkem ukazatel.
#[derive(Debug, Clone, Copy)]
struct HighlightState {
    level: Level,
    hovered: bool,
}

/// Prvek s podbarvením, které se při změně aktivní položky plynule prolne.
pub(crate) struct Highlight<'a> {
    content: Element<'a, Message>,
    active: bool,
    style: HighlightStyle,
    duration: Duration,
    epoch: Instant,
}

impl std::fmt::Debug for Highlight<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Highlight")
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

impl<'a> Highlight<'a> {
    pub(crate) fn new(
        content: impl Into<Element<'a, Message>>,
        active: bool,
        style: HighlightStyle,
        duration: Duration,
        epoch: Instant,
    ) -> Self {
        Self {
            content: content.into(),
            active,
            style,
            duration,
            epoch,
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Highlight<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn state(&self) -> tree::State {
        tree::State::new(HighlightState {
            level: Level::new(self.active),
            hovered: false,
        })
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HighlightState>()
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
        let now = Instant::now();
        let state = tree.state.downcast_mut::<HighlightState>();
        if state.level.retarget(self.active, now, self.duration) {
            shell.request_redraw();
        } else if self.active
            && self.style.breathe
            && self.style.glow.is_some()
            && let Event::Window(window::Event::RedrawRequested(_)) = event
        {
            shell.request_redraw_at(now + BREATH_STEP);
        }
        // Plocha při najetí: překreslit jen při vstupu a odchodu ukazatele.
        let hovered = self.style.hover.is_some() && cursor.is_over(layout.bounds());
        if hovered != state.hovered {
            state.hovered = hovered;
            shell.request_redraw();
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
        let now = Instant::now();
        let bounds = layout.bounds();
        let level = tree
            .state
            .downcast_ref::<HighlightState>()
            .level
            .value(now, self.duration);
        let s = self.style;
        let hovered = cursor.is_over(bounds);
        if let Some(hover) = s.hover.filter(|_| hovered && level < 1.0) {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border {
                        radius: s.radius.into(),
                        ..Border::default()
                    },
                    ..renderer::Quad::default()
                },
                Color {
                    a: hover.a * (1.0 - level),
                    ..hover
                },
            );
        }
        if level > 0.0 {
            let strength = if s.breathe {
                breath(now, self.epoch)
            } else {
                1.0
            };
            let shadow = match s.glow {
                Some(glow) => Shadow {
                    color: Color {
                        a: 0.6 * level * strength,
                        ..glow
                    },
                    offset: Vector::ZERO,
                    blur_radius: 10.0 * strength,
                },
                None => Shadow::default(),
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border {
                        radius: s.radius.into(),
                        ..Border::default()
                    },
                    shadow,
                    snap: true,
                },
                Color {
                    a: s.fill.a * level,
                    ..s.fill
                },
            );
            if let Some(line) = s.underline {
                // Čára roste od středu.
                let width = bounds.width * level;
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: bounds.x + (bounds.width - width) / 2.0,
                            y: bounds.y + bounds.height - 2.0,
                            width,
                            height: 2.0,
                        },
                        ..renderer::Quad::default()
                    },
                    line,
                );
            }
        }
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
}

impl<'a> From<Highlight<'a>> for Element<'a, Message> {
    fn from(highlight: Highlight<'a>) -> Self {
        Element::new(highlight)
    }
}

/// Barvy přepínače.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SwitchStyle {
    pub track_off: Color,
    pub track_on: Color,
    pub knob_off: Color,
    pub knob_on: Color,
    pub glow: Option<Color>,
    /// Obrys nedostupného přepínače; vypnutý ho nemá, má plnou dráhu.
    pub outline: Option<Color>,
}

impl SwitchStyle {
    /// Přepínač, který teď měnit nejde: dráha je jen obrys barvy `outline`, zapnutý se pozná
    /// podle polohy a zbytku barvy jezdce.
    pub(crate) fn unavailable(self, outline: Color) -> Self {
        Self {
            track_off: Color::TRANSPARENT,
            track_on: Color::TRANSPARENT,
            knob_off: outline,
            knob_on: Color {
                a: 0.45,
                ..self.track_on
            },
            glow: None,
            outline: Some(outline),
        }
    }
}

/// Rozměr přepínače s jezdcem.
const SWITCH: Size = Size::new(34.0, 20.0);

/// Přepínač s jezdcem, který při změně plynule přejede.
pub(crate) struct Switch<'a> {
    on: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> Message + 'a>>,
    style: SwitchStyle,
    duration: Duration,
}

impl std::fmt::Debug for Switch<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Switch")
            .field("on", &self.on)
            .finish_non_exhaustive()
    }
}

impl<'a> Switch<'a> {
    pub(crate) fn new(on: bool, style: SwitchStyle, duration: Duration) -> Self {
        Self {
            on,
            on_toggle: None,
            style,
            duration,
        }
    }

    pub(crate) fn on_toggle(mut self, message: impl Fn(bool) -> Message + 'a) -> Self {
        self.on_toggle = Some(Box::new(message));
        self
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Switch<'_> {
    fn state(&self) -> tree::State {
        tree::State::new(Level::new(self.on))
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Level>()
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SWITCH.width), Length::Fixed(SWITCH.height))
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(
            Length::Fixed(SWITCH.width),
            Length::Fixed(SWITCH.height),
            SWITCH,
        ))
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let now = Instant::now();
        let level = tree.state.downcast_mut::<Level>();
        if level.retarget(self.on, now, self.duration) {
            shell.request_redraw();
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        | Event::Touch(iced::touch::Event::FingerPressed { .. }) = event
            && cursor.is_over(layout.bounds())
            && let Some(on_toggle) = &self.on_toggle
        {
            shell.publish(on_toggle(!self.on));
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.on_toggle.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let t = tree
            .state
            .downcast_ref::<Level>()
            .value(Instant::now(), self.duration);
        let s = self.style;
        let mix = |a: Color, b: Color| Color {
            r: a.r + (b.r - a.r) * t,
            g: a.g + (b.g - a.g) * t,
            b: a.b + (b.b - a.b) * t,
            a: a.a + (b.a - a.a) * t,
        };
        let bounds = layout.bounds();
        let radius = bounds.height / 2.0;
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    radius: radius.into(),
                    width: if s.outline.is_some() { 1.0 } else { 0.0 },
                    color: s.outline.unwrap_or(Color::TRANSPARENT),
                },
                shadow: match s.glow {
                    Some(glow) => Shadow {
                        color: Color { a: 0.6 * t, ..glow },
                        offset: Vector::ZERO,
                        blur_radius: 8.0,
                    },
                    None => Shadow::default(),
                },
                snap: true,
            },
            mix(s.track_off, s.track_on),
        );
        let inset = 3.0;
        let side = bounds.height - 2.0 * inset;
        let left = bounds.x + inset;
        let right = bounds.x + bounds.width - inset - side;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: left + (right - left) * t,
                    y: bounds.y + inset,
                    width: side,
                    height: side,
                },
                border: Border {
                    radius: (side / 2.0).into(),
                    ..Border::default()
                },
                ..renderer::Quad::default()
            },
            mix(s.knob_off, s.knob_on),
        );
    }
}

impl<'a> From<Switch<'a>> for Element<'a, Message> {
    fn from(switch: Switch<'a>) -> Self {
        Element::new(switch)
    }
}

/// Jak se nový prvek objeví.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AppearStyle {
    /// Barva plochy pod prvkem: na začátku prvek zakrývá a postupně zmizí (prolnutí).
    pub cover: Option<Color>,
    /// O kolik pixelů prvek dojede shora na své místo.
    pub slide: f32,
}

/// Prvek, který se po vzniku plynule objeví (rozbalená složka, nový tab, dialog).
pub(crate) struct Appear<'a> {
    content: Element<'a, Message>,
    style: AppearStyle,
    duration: Duration,
    /// Klíč obsahu: když se změní, prvek se objeví znovu (jiný oddíl na stejném místě).
    key: Option<u64>,
}

impl std::fmt::Debug for Appear<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Appear").finish_non_exhaustive()
    }
}

impl<'a> Appear<'a> {
    pub(crate) fn new(
        content: impl Into<Element<'a, Message>>,
        style: AppearStyle,
        duration: Duration,
    ) -> Self {
        Self {
            content: content.into(),
            style,
            duration,
            key: None,
        }
    }

    /// Prvek se objeví znovu, kdykoli se `key` změní. Strom prvků si stav na stejném místě
    /// nechá i se změněným klíčem `keyed_column` (stejný počet dětí), proto klíč hlídá prvek.
    pub(crate) fn key(mut self, key: &str) -> Self {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hasher);
        self.key = Some(hasher.finish());
        self
    }
}

/// Kdy prvek vznikl (a s jakým klíčem obsahu).
#[derive(Debug, Clone, Copy)]
struct Born(Instant, Option<u64>);

impl Widget<Message, iced::Theme, iced::Renderer> for Appear<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        if self.key.is_some() {
            let born = tree.state.downcast_mut::<Born>();
            if born.1 != self.key {
                *born = Born(Instant::now(), self.key);
            }
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn state(&self) -> tree::State {
        tree::State::new(Born(Instant::now(), self.key))
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Born>()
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
        let Born(born, _) = *tree.state.downcast_ref::<Born>();
        if Instant::now().saturating_duration_since(born) < self.duration {
            shell.request_redraw();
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
        let Born(born, _) = *tree.state.downcast_ref::<Born>();
        let t = eased(born, Instant::now(), self.duration);
        let child = &tree.children[0];
        let offset = Vector::new(0.0, -(1.0 - t) * self.style.slide);
        renderer.with_translation(offset, |renderer| {
            self.content
                .as_widget()
                .draw(child, renderer, theme, style, layout, cursor, viewport);
        });
        if let Some(cover) = self.style.cover.filter(|_| t < 1.0) {
            let bounds = layout.bounds();
            // Vlastní vrstva: plocha musí být nad textem prvku, ne pod ním.
            renderer.with_layer(bounds, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        ..renderer::Quad::default()
                    },
                    Color {
                        a: cover.a * (1.0 - t),
                        ..cover
                    },
                );
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
}

impl<'a> From<Appear<'a>> for Element<'a, Message> {
    fn from(appear: Appear<'a>) -> Self {
        Element::new(appear)
    }
}

/// Je doběh, který začal v `since`, ještě v běhu?
pub(crate) fn running(since: Instant, now: Instant, duration: Duration) -> bool {
    now.saturating_duration_since(since) < duration
}

/// Ohraničení viditelného obsahu prvku: sjednocení listů rozložení, které mají plochu a nejsou
/// přes celou plochu prvku (výplň `Fill` kolem plovoucí nabídky nebo dialogu se nepočítá).
fn content_bounds(layout: Layout<'_>, root: Rectangle) -> Option<Rectangle> {
    let mut children = layout.children().peekable();
    if children.peek().is_none() {
        let bounds = layout.bounds();
        let whole =
            (bounds.width - root.width).abs() < 0.5 && (bounds.height - root.height).abs() < 0.5;
        return (bounds.width > 0.5 && bounds.height > 0.5 && !whole).then_some(bounds);
    }
    children
        .filter_map(|child| content_bounds(child, root))
        .reduce(|a, b| a.union(&b))
}

/// Prvek, který právě zmizel (zavřená nabídka nebo dialog, ADR 0057): ještě chvíli se kreslí,
/// odjede o pár pixelů nahoru a zároveň se „sroluje“ odspodu. Na myš ani klávesnici nereaguje
/// a operace (fokus, posun) se ho netýkají; po doběhu nic nekreslí a nepřekresluje.
pub(crate) struct Vanish<'a> {
    content: Element<'a, Message>,
    since: Instant,
    duration: Duration,
    slide: f32,
}

impl std::fmt::Debug for Vanish<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vanish").finish_non_exhaustive()
    }
}

impl<'a> Vanish<'a> {
    pub(crate) fn new(
        content: impl Into<Element<'a, Message>>,
        since: Instant,
        duration: Duration,
        slide: f32,
    ) -> Self {
        Self {
            content: content.into(),
            since,
            duration,
            slide,
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Vanish<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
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
        _tree: &mut widget::Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && running(self.since, *now, self.duration)
        {
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let t = eased(self.since, Instant::now(), self.duration);
        if t >= 1.0 {
            return;
        }
        let root = layout.bounds();
        // Plocha nabídky nebo dialogu s rezervou na okraj a rámeček; roluje se odspodu.
        let Some(panel) = content_bounds(layout, root) else {
            return;
        };
        let panel = panel.expand(16.0);
        let clip = Rectangle {
            height: panel.height * (1.0 - t),
            ..panel
        };
        let offset = Vector::new(0.0, -t * self.slide);
        renderer.with_layer(clip + offset, |renderer| {
            renderer.with_translation(offset, |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    layout,
                    mouse::Cursor::Unavailable,
                    viewport,
                );
            });
        });
    }
}

impl<'a> From<Vanish<'a>> for Element<'a, Message> {
    fn from(vanish: Vanish<'a>) -> Self {
        Element::new(vanish)
    }
}

/// Prvek, který zmizel z řady nebo sloupce (zavřený tab, výběr vaultu): jeho místo se během
/// doběhu plynule zúží na nulu, obsah se ořízne. Na myš ani klávesnici nereaguje.
pub(crate) struct Collapse<'a> {
    content: Element<'a, Message>,
    since: Instant,
    duration: Duration,
    /// Zužuje se šířka (tab v řadě), jinak výška (položka ve sloupci).
    horizontal: bool,
}

impl std::fmt::Debug for Collapse<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collapse")
            .field("horizontal", &self.horizontal)
            .finish_non_exhaustive()
    }
}

impl<'a> Collapse<'a> {
    pub(crate) fn new(
        content: impl Into<Element<'a, Message>>,
        since: Instant,
        duration: Duration,
        horizontal: bool,
    ) -> Self {
        Self {
            content: content.into(),
            since,
            duration,
            horizontal,
        }
    }

    /// Kolik z původní velikosti zbývá (1 = celá, 0 = zmizel).
    fn remaining(&self, now: Instant) -> f32 {
        1.0 - eased(self.since, now, self.duration)
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Collapse<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let full = child.size();
        let left = self.remaining(Instant::now());
        let size = if self.horizontal {
            Size::new(full.width * left, full.height)
        } else {
            Size::new(full.width, full.height * left)
        };
        layout::Node::with_children(size, vec![child])
    }

    fn update(
        &mut self,
        _tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let bounds = layout.bounds();
        let left = if self.horizontal {
            bounds.width
        } else {
            bounds.height
        };
        // Místo se zužuje: rozložení se musí každý snímek přepočítat, a po doběhu ještě
        // jednou, ať po prvku nezůstane úzký proužek.
        if running(self.since, *now, self.duration) || left > 0.0 {
            shell.invalidate_layout();
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 0.5
            || bounds.height < 0.5
            || !running(self.since, Instant::now(), self.duration)
        {
            return;
        }
        let Some(child) = layout.children().next() else {
            return;
        };
        renderer.with_layer(bounds, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                mouse::Cursor::Unavailable,
                viewport,
            );
        });
    }
}

impl<'a> From<Collapse<'a>> for Element<'a, Message> {
    fn from(collapse: Collapse<'a>) -> Self {
        Element::new(collapse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyed_appear_starts_again_when_its_key_changes() {
        let style = AppearStyle {
            cover: None,
            slide: 6.0,
        };
        let appear = |key: &str| -> Appear<'static> {
            Appear::new(iced::widget::Space::new(), style, SHORT).key(key)
        };
        let first = appear("general");
        let mut tree = widget::Tree {
            tag: first.tag(),
            state: first.state(),
            children: first.children(),
        };
        let born = |tree: &widget::Tree| tree.state.downcast_ref::<Born>().0;
        let start = born(&tree);
        std::thread::sleep(Duration::from_millis(5));
        appear("general").diff(&mut tree);
        assert_eq!(born(&tree), start, "stejný klíč: stav zůstane");
        appear("editor").diff(&mut tree);
        assert!(born(&tree) > start, "jiný klíč: prvek se objeví znovu");
    }

    #[test]
    fn a_level_moves_smoothly_to_its_new_target() {
        let start = Instant::now();
        let mut level = Level::new(false);
        assert_eq!(level.value(start, SHORT), 0.0);
        assert!(level.retarget(true, start, SHORT));
        let middle = level.value(start + SHORT / 2, SHORT);
        assert!(middle > 0.3 && middle < 0.7, "{middle}");
        assert_eq!(level.value(start + SHORT, SHORT), 1.0);
        assert!(!level.running(start + SHORT, SHORT));
        // Změna uprostřed animace pokračuje z aktuální úrovně, neskočí.
        let mut level = Level::new(false);
        level.retarget(true, start, SHORT);
        let at = start + SHORT / 2;
        let before = level.value(at, SHORT);
        level.retarget(false, at, SHORT);
        assert!((level.value(at, SHORT) - before).abs() < 1e-6);
    }

    #[test]
    fn without_animation_the_level_jumps() {
        let now = Instant::now();
        let mut level = Level::new(false);
        assert!(!level.retarget(true, now, Duration::ZERO));
        assert_eq!(level.value(now, Duration::ZERO), 1.0);
    }

    #[test]
    fn breathing_stays_in_its_range() {
        let epoch = Instant::now();
        for step in 0..40 {
            let value = breath(epoch + BREATH_STEP * step, epoch);
            assert!((0.44..=1.0).contains(&value), "{value}");
        }
    }
}
