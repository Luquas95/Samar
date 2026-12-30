//! Kořen okna, který hlídá stisknuté klávesy a stisky posílá aplikaci jako zkratky.
//!
//! Klávesa, která dokončila nahrávání zkratky, zavřela Nastavení, vyřídila dotaz nebo vybrala
//! v paletě, bývá ještě chvíli dole a systém její stisk opakuje. Dokud ji uživatel nepustí, její
//! opakování nedostanou prvky ani aplikace: jinak by spustilo čerstvou zkratku, potvrdilo další
//! dotaz nebo odřádkovalo v editoru. Jiné klávesy platí hned, ať se při rychlém psaní neztratí
//! písmeno stisknuté dřív, než uživatel pustí Enter.

use std::cell::RefCell;
use std::rc::Rc;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::event::Status;
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{self, Modifiers};
use iced::{Element, Event, Length, Rectangle, Size, Vector, mouse, window};

use super::Message;
use super::keys::KeyFilter;

/// Klávesy, které jsou právě dole, a z nich ty, jejichž opakování se zahazuje.
#[derive(Debug, Default)]
pub(super) struct Held {
    down: Vec<Physical>,
    waiting: Vec<Physical>,
}

impl Held {
    /// Opakování kláves, které jsou teď dole, se zahodí, dokud je uživatel nepustí.
    pub(super) fn wait(&mut self) {
        self.waiting.clone_from(&self.down);
    }

    /// Zapíše událost; `true` = je to stisk, který se má zahodit.
    fn track(&mut self, event: &Event) -> bool {
        match event {
            // Uvolnění mimo okno se nedozvíme.
            Event::Window(window::Event::Unfocused) => {
                self.down.clear();
                self.waiting.clear();
                false
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                self.keep(|key| still_down(key, *modifiers));
                false
            }
            Event::Keyboard(keyboard::Event::KeyReleased { physical_key, .. }) => {
                self.keep(|key| key != physical_key);
                false
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                physical_key,
                modifiers,
                repeat,
                ..
            }) => {
                self.keep(|key| still_down(key, *modifiers));
                // Nový stisk téže klávesy: její uvolnění se ztratilo.
                if !repeat {
                    self.keep(|key| key != physical_key);
                }
                if !self.down.contains(physical_key) {
                    self.down.push(*physical_key);
                }
                self.waiting.contains(physical_key)
            }
            _ => false,
        }
    }

    fn keep(&mut self, keep: impl Fn(&Physical) -> bool) {
        self.down.retain(&keep);
        self.waiting.retain(&keep);
    }
}

/// Může být klávesa dole, když platí tyto modifikátory? O jiné než modifikátoru to nic neříká.
fn still_down(key: &Physical, modifiers: Modifiers) -> bool {
    let Physical::Code(code) = key else {
        return true;
    };
    match code {
        Code::ControlLeft | Code::ControlRight => modifiers.control(),
        Code::ShiftLeft | Code::ShiftRight => modifiers.shift(),
        Code::AltLeft | Code::AltRight => modifiers.alt(),
        Code::SuperLeft | Code::SuperRight => modifiers.logo(),
        _ => true,
    }
}

/// Obal celého okna. Stisk dostanou nejdřív prvky, pak ho `filter` převede na zprávu aplikace.
pub(super) struct Keyboard<'a> {
    content: Element<'a, Message>,
    held: Rc<RefCell<Held>>,
    filter: KeyFilter,
}

impl<'a> Keyboard<'a> {
    pub(super) fn new(
        content: Element<'a, Message>,
        held: Rc<RefCell<Held>>,
        filter: KeyFilter,
    ) -> Self {
        Self {
            content,
            held,
            filter,
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Keyboard<'_> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.held.borrow_mut().track(event) {
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if let Event::Keyboard(event) = event {
            let status = if shell.is_event_captured() {
                Status::Captured
            } else {
                Status::Ignored
            };
            if let Some(message) = (self.filter)(event, status) {
                shell.publish(message);
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a> From<Keyboard<'a>> for Element<'a, Message> {
    fn from(keyboard: Keyboard<'a>) -> Self {
        Element::new(keyboard)
    }
}
