//! Ovládání okna Nastavení klávesnicí: kruh fokusu.
//!
//! Tlačítka, přepínače ani rozbalovací nabídky Icedu klávesnici neumějí. Každý ovládací prvek
//! Nastavení je proto zabalený do zastávky [`Stop`] (nabídka je sama zastávkou, [`Select`]), která
//! se hlásí jako prvek s fokusem stejně jako textové pole, a když ho má, kreslí kolem sebe
//! rámeček.
//!
//! - **Seznam zastávek** se nikde nevypisuje ručně: je to pořadí, v jakém [`DialogFocus`] potká
//!   zastávky a pole ve vykresleném dialogu. Nový prvek stačí obalit přes [`Samar::stop`].
//! - **Stav okna** ([`Ring`]) si pamatuje, která zastávka fokus má, a poslední pořadí. Když
//!   prvek po překreslení zmizí nebo se posune, fokus se vrátí na něj, jinak na nejbližší další.
//! - **Klávesy:** Tab vyřizuje aplikace (`settings_tab`), mezerník, Enter a šipky vlevo a vpravo
//!   zastávka sama. Šipky nahoru a dolů na stránce hlídá [`Arrows`], ať nepřepínají oddíly.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::operation::{
    Focusable, Operation, Outcome, Scrollable, scrollable::AbsoluteOffset,
};
use iced::advanced::widget::{self, Id, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::overlay::menu;
use iced::widget::pick_list;
use iced::{
    Border, Color, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle, Size, Task,
    Vector, mouse, touch,
};

use super::settings::{SettingsMessage, dialog_id};
use super::{Message, Prompt, Samar};
use crate::style;

/// Tloušťka rámečku fokusu a jeho odstup od prvku.
const RING_WIDTH: f32 = 2.0;
const RING_GAP: f32 = 2.0;
/// Místo, které po odrolování zůstane nad a pod prvkem s fokusem.
const REVEAL_MARGIN: f32 = 24.0;

/// Id zastávky: druh prvku a čeho se týká (klíč volby, modul, vault).
pub(super) fn stop_id(kind: &str, key: impl std::fmt::Display) -> Id {
    Id::from(format!("settings-stop-{kind}-{key}"))
}

/// Id dialogu nad Nastavením (potvrzovací dotaz).
pub(crate) fn prompt_dialog_id() -> Id {
    Id::new("settings-prompt")
}

/// Kruh fokusu ve stavu okna Nastavení.
#[derive(Debug, Default)]
pub(super) struct Ring {
    /// Zastávka, která má fokus; `None` = nic, nebo textové pole (to si ho drží samo).
    pub(super) at: Option<Id>,
    /// Pořadí prvků při posledním průchodu dialogem.
    pub(super) order: Vec<Id>,
    /// Prvek, kterému se má fokus dát po překreslení.
    pub(super) next: Option<Id>,
    /// Okno se změnilo: ověřit, že prvek s fokusem ještě existuje.
    pub(super) check: bool,
    /// Nad oknem je dotaz a prvky pod ním už fokus ztratily.
    pub(super) covered: bool,
}

impl Ring {
    /// Drží fokus zastávka, takže se okno ovládá klávesnicí, přejde po překreslení na `id`.
    pub(super) fn follow(&mut self, id: Id) {
        if self.at.is_some() {
            self.next = Some(id);
        }
    }
}

/// Kde je fokus a jaké prvky dialog má; hlásí ho [`DialogFocus`] po přesunu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FocusReport {
    /// Zastávka s fokusem; `None` = fokus má textové pole.
    pub(super) at: Option<Id>,
    pub(super) order: Vec<Id>,
}

impl From<FocusReport> for Message {
    fn from(report: FocusReport) -> Self {
        Self::Settings(SettingsMessage::RingMoved(report))
    }
}

/// Testy pouštějí operace bez výsledku.
#[cfg(test)]
impl From<FocusReport> for () {
    fn from(_report: FocusReport) {}
}

/// Klávesy bez Ctrl, Alt a Super; ty patří zkratkám aplikace.
fn plain(modifiers: Modifiers) -> bool {
    !(modifiers.control() || modifiers.alt() || modifiers.logo())
}

/// Mezerník nebo Enter.
pub(super) fn activates(key: &Key) -> bool {
    match key {
        Key::Named(Named::Enter | Named::Space) => true,
        Key::Character(text) => text.as_str() == " ",
        _ => false,
    }
}

/// Stisk levého tlačítka nebo prstu.
fn pressed(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
    )
}

/// Značka v operacích: hned za ní se hlásí zastávka, ne textové pole.
struct StopMark;

/// Fokus zastávky; id hlídá, že po překreslení nepřejde na jiný prvek na stejném místě.
#[derive(Debug)]
struct Focus {
    id: Id,
    focused: bool,
}

impl Focus {
    fn new(id: &Id) -> Self {
        Self {
            id: id.clone(),
            focused: false,
        }
    }

    /// Převezme id prvku; `true` = na tomto místě je jiný prvek než dřív.
    fn retarget(&mut self, id: &Id) -> bool {
        if self.id == *id {
            return false;
        }
        *self = Self::new(id);
        true
    }

    /// Klik fokus dá (`over`), klik jinam vezme; okno se o tom dozví.
    fn press(&mut self, over: bool, tracked: bool, shell: &mut Shell<'_, Message>) {
        if self.focused == over {
            return;
        }
        self.focused = over;
        shell.request_redraw();
        if tracked {
            shell.publish(Message::Settings(SettingsMessage::RingPressed(
                self.id.clone(),
                over,
            )));
        }
    }
}

impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

/// Zastávka kruhu fokusu kolem ovládacího prvku.
pub(super) struct Stop<'a> {
    id: Id,
    content: Element<'a, Message>,
    /// Mezerník a Enter.
    activate: Option<Message>,
    left: Option<Message>,
    right: Option<Message>,
    up: Option<Message>,
    down: Option<Message>,
    color: Color,
    radius: f32,
    /// Odstup vnější hrany rámečku od prvku.
    gap: f32,
    /// Hlásí klik oknu Nastavení (dotaz nad ním ne, kruh Nastavení na něj počká).
    tracked: bool,
}

impl<'a> Stop<'a> {
    fn new(id: Id, content: Element<'a, Message>, color: Color) -> Self {
        Self {
            id,
            content,
            activate: None,
            left: None,
            right: None,
            up: None,
            down: None,
            color,
            radius: style::RADIUS_ROW,
            gap: RING_GAP,
            tracked: true,
        }
    }

    pub(super) fn on_activate(mut self, message: Option<Message>) -> Self {
        self.activate = message;
        self
    }

    /// Šipky vlevo a vpravo: předchozí a další možnost.
    pub(super) fn on_sides(mut self, left: Option<Message>, right: Option<Message>) -> Self {
        self.left = left;
        self.right = right;
        self
    }

    pub(super) fn on_vertical(mut self, up: Option<Message>, down: Option<Message>) -> Self {
        self.up = up;
        self.down = down;
        self
    }

    /// Rámeček uvnitř prvku, kde by ho okraj posuvné plochy ořízl.
    pub(super) fn inset(mut self) -> Self {
        self.gap = 0.0;
        self
    }

    fn untracked(mut self) -> Self {
        self.tracked = false;
        self
    }

    fn enabled(&self) -> bool {
        [
            &self.activate,
            &self.left,
            &self.right,
            &self.up,
            &self.down,
        ]
        .into_iter()
        .any(Option::is_some)
    }

    fn message(&self, key: &Key) -> Option<&Message> {
        match key {
            Key::Named(Named::ArrowLeft) => self.left.as_ref(),
            Key::Named(Named::ArrowRight) => self.right.as_ref(),
            Key::Named(Named::ArrowUp) => self.up.as_ref(),
            Key::Named(Named::ArrowDown) => self.down.as_ref(),
            key if activates(key) => self.activate.as_ref(),
            _ => None,
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Stop<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Focus::new(&self.id))
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.state.downcast_mut::<Focus>().retarget(&self.id);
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

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<Focus>();
        // Zašedlý prvek se přeskočí; fokus mu ale zůstane, ať během čekání neuteče jinam.
        if self.enabled() || state.focused {
            operation.custom(Some(&self.id), layout.bounds(), &mut StopMark);
            operation.focusable(Some(&self.id), layout.bounds(), state);
        }
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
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
        let state = tree.state.downcast_mut::<Focus>();
        if pressed(event) {
            let over = self.enabled() && cursor.is_over(layout.bounds());
            state.press(over, self.tracked, shell);
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat,
            ..
        }) = event
            && state.focused
            && !shell.is_event_captured()
            && plain(*modifiers)
        {
            // Podržená klávesa akci neopakuje; šipky ano.
            if *repeat && activates(key) {
                shell.capture_event();
            } else if let Some(message) = self.message(key) {
                shell.publish(message.clone());
                shell.capture_event();
            }
        }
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
        if tree.state.downcast_ref::<Focus>().focused {
            // Vlastní vrstva: rámeček je nad obsahem prvku.
            renderer.with_layer(*viewport, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: layout.bounds().expand(self.gap),
                        border: Border {
                            color: self.color,
                            width: RING_WIDTH,
                            radius: (self.radius + self.gap).into(),
                        },
                        ..renderer::Quad::default()
                    },
                    Color::TRANSPARENT,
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
}

impl<'a> From<Stop<'a>> for Element<'a, Message> {
    fn from(stop: Stop<'a>) -> Self {
        Element::new(stop)
    }
}

/// Obal, ve kterém šipky nahoru a dolů patří prvku s fokusem: krokují číslo, nebo nedělají nic
/// (jinak by přepnuly oddíl Nastavení). Bez fokusu uvnitř je propustí.
pub(super) struct Arrows<'a> {
    content: Element<'a, Message>,
    up: Option<Message>,
    down: Option<Message>,
}

impl<'a> Arrows<'a> {
    pub(super) fn new(
        content: impl Into<Element<'a, Message>>,
        up: Option<Message>,
        down: Option<Message>,
    ) -> Self {
        Self {
            content: content.into(),
            up,
            down,
        }
    }
}

/// Má některý prvek uvnitř fokus?
struct HasFocus(bool);

impl Operation for HasFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Arrows<'_> {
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

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
            return;
        };
        let message = match key {
            Key::Named(Named::ArrowUp) => &self.up,
            Key::Named(Named::ArrowDown) => &self.down,
            _ => return,
        };
        if shell.is_event_captured() || !plain(*modifiers) {
            return;
        }
        let mut focus = HasFocus(false);
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut focus);
        if focus.0 {
            if let Some(message) = message {
                shell.publish(message.clone());
            }
            shell.capture_event();
        }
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Arrows<'a>> for Element<'a, Message> {
    fn from(arrows: Arrows<'a>) -> Self {
        Element::new(arrows)
    }
}

/// Rozbalovací nabídka ovládaná myší i klávesnicí. Vypadá jako `pick_list` (stejné styly
/// i seznam), ten ale klávesnicí otevřít ani procházet nejde.
///
/// Esc vyřizuje aplikace (`escape_step`): zvýší `epoch` a nabídka se zavře beze změny.
pub(super) struct Select<'a, T> {
    id: Id,
    options: Vec<T>,
    selected: Option<T>,
    on_select: Box<dyn Fn(T) -> Message + 'a>,
    epoch: usize,
    font: Font,
    size: f32,
    padding: Padding,
    style: pick_list::StyleFn<'a, iced::Theme>,
    menu_style: menu::StyleFn<'a, iced::Theme>,
}

/// Stav nabídky.
struct SelectState {
    focus: Focus,
    menu: menu::State,
    open: bool,
    hovered: Option<usize>,
    epoch: usize,
    status: Option<pick_list::Status>,
}

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;

impl<T: Clone + ToString + PartialEq> Select<'_, T> {
    fn position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.options.iter().position(|option| option == selected)
    }

    fn line_height(&self) -> f32 {
        text::LineHeight::default()
            .to_absolute(Pixels(self.size))
            .into()
    }

    fn text<C>(&self, content: C, bounds: Size) -> text::Text<C, Font> {
        text::Text {
            content,
            bounds,
            size: Pixels(self.size),
            line_height: text::LineHeight::default(),
            font: self.font,
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Center,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::default(),
        }
    }

    fn open(&self, state: &mut SelectState, shell: &mut Shell<'_, Message>) {
        state.open = true;
        state.hovered = self.position();
        shell.publish(Message::Settings(SettingsMessage::Menu(true)));
        shell.capture_event();
    }

    fn close(state: &mut SelectState, shell: &mut Shell<'_, Message>) {
        state.open = false;
        shell.publish(Message::Settings(SettingsMessage::Menu(false)));
        shell.capture_event();
    }

    /// Klávesa v nabídce s fokusem.
    fn key(
        &self,
        state: &mut SelectState,
        key: &Key,
        repeat: bool,
        shell: &mut Shell<'_, Message>,
    ) {
        if activates(key) && repeat {
            shell.capture_event();
            return;
        }
        if !state.open {
            if activates(key) || matches!(key, Key::Named(Named::ArrowDown)) {
                self.open(state, shell);
            }
            return;
        }
        let last = self.options.len().saturating_sub(1);
        let target = match (key, state.hovered) {
            (Key::Named(Named::ArrowDown), Some(index)) => (index + 1).min(last),
            (Key::Named(Named::ArrowUp), Some(index)) => index.saturating_sub(1).min(last),
            (Key::Named(Named::ArrowDown | Named::Home), _) => 0,
            (Key::Named(Named::ArrowUp | Named::End), _) => last,
            (key, hovered) => {
                if activates(key) {
                    // Potvrzení dosavadní hodnoty nic nezapisuje.
                    match hovered.and_then(|index| self.options.get(index)) {
                        Some(option) if self.selected.as_ref() != Some(option) => {
                            state.open = false;
                            shell.publish((self.on_select)(option.clone()));
                            shell.capture_event();
                        }
                        _ => Self::close(state, shell),
                    }
                }
                return;
            }
        };
        state.hovered = Some(target);
        shell.request_redraw();
        shell.capture_event();
    }
}

impl<T: Clone + ToString + PartialEq> Widget<Message, iced::Theme, iced::Renderer>
    for Select<'_, T>
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SelectState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SelectState {
            focus: Focus::new(&self.id),
            menu: menu::State::default(),
            open: false,
            hovered: None,
            epoch: self.epoch,
            status: None,
        })
    }

    fn diff(&self, tree: &mut widget::Tree) {
        let state = tree.state.downcast_mut::<SelectState>();
        if state.focus.retarget(&self.id) || state.epoch != self.epoch {
            state.open = false;
            state.epoch = self.epoch;
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let height = self.line_height();
        let widest = self
            .options
            .iter()
            .map(|option| {
                let label = option.to_string();
                let text = self.text(label.as_str(), Size::new(f32::INFINITY, height));
                Paragraph::with_text(text).min_width()
            })
            .fold(0.0, f32::max);
        // Vpravo je místo na šipku.
        let intrinsic = Size::new(widest + self.size + self.padding.left, height);
        layout::Node::new(
            limits
                .width(Length::Shrink)
                .shrink(self.padding)
                .resolve(Length::Shrink, Length::Shrink, intrinsic)
                .expand(self.padding),
        )
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        _renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<SelectState>();
        operation.custom(Some(&self.id), layout.bounds(), &mut StopMark);
        operation.focusable(Some(&self.id), layout.bounds(), &mut state.focus);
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
        let state = tree.state.downcast_mut::<SelectState>();
        let over = cursor.is_over(layout.bounds());
        if pressed(event) {
            state.focus.press(over, true, shell);
            // Klik na položku si vzal seznam; sem dojde jen klik mimo něj.
            if state.open {
                Self::close(state, shell);
            } else if over {
                self.open(state, shell);
            }
        } else if let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat,
            ..
        }) = event
            && state.focus.focused
            && !shell.is_event_captured()
            && plain(*modifiers)
        {
            self.key(state, key, *repeat, shell);
        }
        // Fokus má stejný rámeček jako otevřená nabídka a textové pole.
        let status = if state.open || state.focus.focused {
            pick_list::Status::Opened { is_hovered: over }
        } else if over {
            pick_list::Status::Hovered
        } else {
            pick_list::Status::Active
        };
        if state.status != Some(status) {
            state.status = Some(status);
            shell.request_redraw();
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
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<SelectState>();
        let status = match state.status {
            _ if state.open || state.focus.focused => {
                pick_list::Status::Opened { is_hovered: false }
            }
            Some(status) => status,
            None => pick_list::Status::Active,
        };
        let look = (self.style)(theme, status);
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: look.border,
                ..renderer::Quad::default()
            },
            look.background,
        );
        let height = self.line_height();
        renderer.fill_text(
            text::Text {
                font: <iced::Renderer as text::Renderer>::ICON_FONT,
                align_x: text::Alignment::Right,
                shaping: text::Shaping::Basic,
                ..self.text(
                    <iced::Renderer as text::Renderer>::ARROW_DOWN_ICON.to_string(),
                    Size::new(bounds.width, height),
                )
            },
            Point::new(
                bounds.x + bounds.width - self.padding.right,
                bounds.center_y(),
            ),
            look.handle_color,
            *viewport,
        );
        if let Some(selected) = &self.selected {
            let room = Size::new(bounds.width - self.padding.x(), height);
            renderer.fill_text(
                self.text(selected.to_string(), room),
                Point::new(bounds.x + self.padding.left, bounds.center_y()),
                look.text_color,
                *viewport,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let state = tree.state.downcast_mut::<SelectState>();
        if !state.open {
            return None;
        }
        let bounds = layout.bounds();
        let on_select = &self.on_select;
        let open = &mut state.open;
        let menu = menu::Menu::new(
            &mut state.menu,
            &self.options,
            &mut state.hovered,
            move |option| {
                *open = false;
                on_select(option)
            },
            None,
            &self.menu_style,
        )
        .width(bounds.width)
        .padding(self.padding)
        .font(self.font)
        .text_size(self.size);
        Some(menu.overlay(
            layout.position() + translation,
            *viewport,
            bounds.height,
            Length::Shrink,
        ))
    }
}

impl<'a, T: Clone + ToString + PartialEq + 'a> From<Select<'a, T>> for Element<'a, Message> {
    fn from(select: Select<'a, T>) -> Self {
        Element::new(select)
    }
}

/// Klávesnice jen pro prvky otevřeného dialogu: prvek mimo něj ji vždy ztratí, uvnitř se případně
/// posune a za posledním prvkem začne znovu od prvního. Prvek mimo výřez odroluje do pohledu.
#[derive(Debug)]
pub(super) struct DialogFocus {
    dialog: Id,
    pass: Pass,
    /// Následující průchod do hloubky vede do dialogu.
    entering: bool,
    inside: bool,
    /// Posuvná plocha, do které vede následující průchod, a ta, ve které průchod je.
    ahead: Option<Scroller>,
    scroller: Option<Scroller>,
    /// Následující prvek s fokusem je zastávka, ne textové pole.
    mark: bool,
    /// Prvky dialogu, které už průchod viděl: id a jestli je to zastávka.
    seen: Vec<(Option<Id>, bool)>,
    focused: Option<usize>,
    reveal: Option<(Id, f32)>,
}

#[derive(Debug, Clone)]
struct Scroller {
    id: Option<Id>,
    bounds: Rectangle,
    content: f32,
    offset: f32,
}

#[derive(Debug)]
enum Pass {
    /// Jen odebrat klávesnici polím mimo dialog.
    Keep,
    /// O jeden prvek dál, s `true` zpět.
    Step(bool),
    /// Na daný prvek, je-li v dialogu.
    Go(Id),
    /// Nemá-li fokus nic, vrátit ho prvku `at`, jinak nejbližšímu z pořadí `order`.
    Restore { at: Id, order: Vec<Id> },
    /// Dát klávesnici prvku s tímto pořadím.
    Move(usize),
}

impl DialogFocus {
    fn new(dialog: Id, pass: Pass) -> Self {
        Self {
            dialog,
            pass,
            entering: false,
            inside: false,
            ahead: None,
            scroller: None,
            mark: false,
            seen: Vec::new(),
            focused: None,
            reveal: None,
        }
    }

    pub(super) fn keep() -> Self {
        Self::new(dialog_id(), Pass::Keep)
    }

    /// Další prvek Nastavení, s `back` předchozí.
    pub(super) fn step(back: bool) -> Self {
        Self::new(dialog_id(), Pass::Step(back))
    }

    /// Totéž v dotazu nad Nastavením.
    pub(super) fn step_in_prompt(back: bool) -> Self {
        Self::new(prompt_dialog_id(), Pass::Step(back))
    }

    pub(super) fn go(id: Id) -> Self {
        Self::new(dialog_id(), Pass::Go(id))
    }

    pub(super) fn restore(at: Id, order: Vec<Id>) -> Self {
        Self::new(dialog_id(), Pass::Restore { at, order })
    }

    fn position(&self, id: &Id) -> Option<usize> {
        self.seen
            .iter()
            .position(|(seen, _)| seen.as_ref() == Some(id))
    }

    /// Kam klávesnici dát podle toho, co první průchod viděl.
    fn target(&self) -> Option<usize> {
        let count = self.seen.len();
        if count == 0 {
            return None;
        }
        match &self.pass {
            Pass::Keep | Pass::Move(_) => None,
            Pass::Step(back) => Some(match (self.focused, back) {
                (Some(index), false) => (index + 1) % count,
                (Some(index), true) => (index + count - 1) % count,
                (None, false) => 0,
                (None, true) => count - 1,
            }),
            Pass::Go(id) => self.position(id),
            Pass::Restore { .. } if self.focused.is_some() => None,
            Pass::Restore { at, order } => self.position(at).or_else(|| {
                let old = order.iter().position(|id| id == at)?;
                let after = order[old + 1..].iter();
                let before = order[..old].iter().rev();
                after.chain(before).find_map(|id| self.position(id))
            }),
        }
    }

    /// Posun plochy, ve které prvek je, aby byl celý vidět; `None` = už je.
    fn reveal(&self, bounds: Rectangle) -> Option<(Id, f32)> {
        let scroller = self.scroller.as_ref()?;
        let id = scroller.id.clone()?;
        let view = scroller.bounds;
        let top = bounds.y - scroller.offset - REVEAL_MARGIN;
        let bottom = bounds.y + bounds.height - scroller.offset + REVEAL_MARGIN;
        let moved = if top < view.y || bottom - top > view.height {
            scroller.offset + top - view.y
        } else if bottom > view.y + view.height {
            scroller.offset + bottom - view.y - view.height
        } else {
            return None;
        };
        let moved = moved.clamp(0.0, (scroller.content - view.height).max(0.0));
        ((moved - scroller.offset).abs() > 0.5).then_some((id, moved))
    }
}

impl<T: From<FocusReport> + 'static> Operation<T> for DialogFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let outside = self.inside;
        let scroller = self.scroller.clone();
        self.inside |= std::mem::take(&mut self.entering);
        if let Some(ahead) = self.ahead.take() {
            self.scroller = Some(ahead);
        }
        operate(self);
        self.inside = outside;
        self.scroller = scroller;
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle) {
        self.entering = id == Some(&self.dialog);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.ahead = Some(Scroller {
            id: id.cloned(),
            bounds,
            content: content_bounds.height,
            offset: translation.y,
        });
    }

    fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn std::any::Any) {
        self.mark = state.is::<StopMark>();
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        let stop = std::mem::take(&mut self.mark);
        if !self.inside {
            if state.is_focused() {
                state.unfocus();
            }
            return;
        }
        let index = self.seen.len();
        self.seen.push((id.cloned(), stop));
        match self.pass {
            Pass::Move(target) if target == index => {
                state.focus();
                self.focused = Some(index);
                self.reveal = self.reveal(bounds);
            }
            Pass::Move(_) if state.is_focused() => state.unfocus(),
            _ if state.is_focused() => self.focused = Some(index),
            _ => {}
        }
    }

    fn finish(&self) -> Outcome<T> {
        if !matches!(self.pass, Pass::Move(_)) {
            return match self.target() {
                Some(target) => {
                    Outcome::Chain(Box::new(Self::new(self.dialog.clone(), Pass::Move(target))))
                }
                None => Outcome::None,
            };
        }
        // Dotaz nad Nastavením kruh okna nemění: po zavření se fokus vrátí, kde byl.
        let report = (self.dialog == dialog_id()).then(|| FocusReport {
            at: self
                .focused
                .and_then(|index| self.seen.get(index))
                .filter(|(_, stop)| *stop)
                .and_then(|(id, _)| id.clone()),
            order: self.seen.iter().filter_map(|(id, _)| id.clone()).collect(),
        });
        match (&self.reveal, report) {
            (Some((id, offset)), report) => Outcome::Chain(Box::new(Reveal {
                id: id.clone(),
                offset: *offset,
                report,
            })),
            (None, Some(report)) => Outcome::Some(T::from(report)),
            (None, None) => Outcome::None,
        }
    }
}

/// Posune plochu k prvku, který dostal fokus, a pak o něm dá vědět.
struct Reveal {
    id: Id,
    offset: f32,
    report: Option<FocusReport>,
}

impl<T: From<FocusReport> + 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.id) {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(self.offset),
            });
        }
    }

    fn finish(&self) -> Outcome<T> {
        match &self.report {
            Some(report) => Outcome::Some(T::from(report.clone())),
            None => Outcome::None,
        }
    }
}

/// Zpráva předchozí a další možnosti kolem vybrané; bez vybrané je další ta první.
pub(super) fn neighbours<T>(
    options: &[T],
    current: Option<usize>,
    message: impl Fn(&T) -> Message,
) -> (Option<Message>, Option<Message>) {
    let next = current.map_or(0, |index| index + 1);
    let previous = current.and_then(|index| index.checked_sub(1));
    (
        previous.and_then(|index| options.get(index)).map(&message),
        options.get(next).map(&message),
    )
}

impl Samar {
    /// Zastávka bez akcí; doplní je `on_activate`, `on_sides` a `on_vertical`.
    pub(super) fn bare_stop<'a>(
        &self,
        id: Id,
        content: impl Into<Element<'a, Message>>,
    ) -> Stop<'a> {
        Stop::new(id, content.into(), style::color(self.theme.colors.accent))
    }

    /// Ovládací prvek Nastavení v kruhu fokusu: mezerník a Enter pošlou `message`, tedy totéž
    /// co klik. Bez zprávy je prvek zašedlý a Tab ho přeskočí.
    pub(super) fn stop<'a>(
        &self,
        id: Id,
        content: impl Into<Element<'a, Message>>,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        self.bare_stop(id, content).on_activate(message).into()
    }

    /// Textový odkaz s bublinou v kruhu fokusu.
    pub(super) fn stop_link<'a>(
        &'a self,
        id: Id,
        label: &str,
        active: bool,
        message: Message,
        tip: String,
    ) -> Element<'a, Message> {
        let link = self.with_tip(self.link_small(label, active, message.clone()), tip);
        self.stop(id, link, Some(message))
    }

    /// Je otevřený dotaz nad Nastavením? Dotaz na neuložené údaje dobíhá i po jeho zavření.
    pub(crate) fn prompt_over_settings(&self) -> bool {
        self.prompt.as_ref().is_some_and(|prompt| {
            self.settings.is_some() || matches!(prompt, Prompt::UnsavedSettings { .. })
        })
    }

    /// Tab a šipky do stran v dotazu nad Nastavením krouží mezi jeho tlačítky.
    pub(super) fn settings_prompt_key(
        &self,
        key: &Key,
        modifiers: Modifiers,
        handled: bool,
    ) -> Option<Task<Message>> {
        if !self.prompt_over_settings() || self.overlay.is_some() || !plain(modifiers) {
            return None;
        }
        let back = match key {
            Key::Named(Named::Tab) => modifiers.shift(),
            Key::Named(Named::ArrowLeft) if !handled => true,
            Key::Named(Named::ArrowRight) if !handled => false,
            _ => return None,
        };
        Some(widget::operate(DialogFocus::step_in_prompt(back)))
    }

    /// Tlačítko dotazu nad Nastavením; dotaz jinde se nemění.
    pub(crate) fn prompt_stop<'a>(
        &self,
        content: Element<'a, Message>,
        message: Message,
    ) -> Element<'a, Message> {
        if !self.prompt_over_settings() {
            return content;
        }
        let id = Id::from(format!("settings-prompt-{message:?}"));
        self.bare_stop(id, content)
            .on_activate(Some(message))
            .untracked()
            .into()
    }

    /// Rozbalovací nabídka Nastavení.
    pub(super) fn select<'a, T: Clone + ToString + PartialEq + 'a>(
        &self,
        id: Id,
        epoch: usize,
        options: Vec<T>,
        selected: Option<T>,
        on_select: impl Fn(T) -> Message + 'a,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let menu_theme = self.theme.clone();
        Select {
            id,
            options,
            selected,
            on_select: Box::new(on_select),
            epoch,
            font: self.ui_font.font,
            size: self.theme.font.size,
            padding: [5, 10].into(),
            style: Box::new(move |_, status| style::select(&theme, status)),
            menu_style: Box::new(move |_| style::select_menu(&menu_theme)),
        }
        .into()
    }
}
