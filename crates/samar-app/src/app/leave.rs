//! Obal textového pole nebo zastávky (`focus_ring::Stop`), který ohlásí, že uživatel pole opustil: klikl jinam, nebo fokus dostal
//! jiný prvek. Escape ohlásí zvlášť, pole ho bere jako odchod bez uložení, stejně tak Tab a Shift+Tab. Iced sám o ztrátě
//! fokusu zprávu neposílá.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::widget::{self, Id, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::{Element, Event, Length, Rectangle, Size, Vector, mouse};

use super::Message;

pub(super) struct Leave<'a> {
    content: Element<'a, Message>,
    /// Pole ztratilo fokus.
    left: Message,
    /// Escape v poli.
    cancelled: Message,
    /// Tab a Shift+Tab v poli.
    next: Message,
    previous: Message,
}

impl<'a> Leave<'a> {
    pub(super) fn new(
        content: impl Into<Element<'a, Message>>,
        left: Message,
        cancelled: Message,
        step: impl Fn(bool) -> Message,
    ) -> Self {
        Self {
            content: content.into(),
            left,
            cancelled,
            next: step(false),
            previous: step(true),
        }
    }
}

/// Měl obsah fokus po poslední události?
#[derive(Default)]
struct Focused(bool);

/// Zjistí, jestli má některý prvek uvnitř fokus.
struct Probe(bool);

impl Operation for Probe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Leave<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focused>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Focused::default())
    }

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
        let content = self.content.as_widget_mut();
        content.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let mut probe = Probe(false);
        content.operate(&mut tree.children[0], layout, renderer, &mut probe);
        if probe.0
            && !shell.is_event_captured()
            && let Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Tab),
                modifiers,
                ..
            }) = event
            && super::focus_ring::plain(*modifiers)
        {
            shell.publish(if modifiers.shift() {
                self.previous.clone()
            } else {
                self.next.clone()
            });
            shell.capture_event();
        }
        // Pole pustí Escape samo a ohlásí se níž; zastávka si fokus drží.
        if probe.0
            && !shell.is_event_captured()
            && let Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) = event
        {
            shell.publish(self.cancelled.clone());
            shell.capture_event();
        }
        let state = tree.state.downcast_mut::<Focused>();
        let before = std::mem::replace(&mut state.0, probe.0);
        if before && !probe.0 {
            let escape = matches!(
                event,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                })
            );
            shell.publish(if escape {
                self.cancelled.clone()
            } else {
                self.left.clone()
            });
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

impl<'a> From<Leave<'a>> for Element<'a, Message> {
    fn from(leave: Leave<'a>) -> Self {
        Element::new(leave)
    }
}
