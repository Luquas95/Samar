//! Číselné pole s jednotkou uvnitř („13 px“), nebo bez ní (prázdná). Jednotka není součást textu: kreslí se za číslem,
//! jen dokud se do pole nepíše. Číslo je zarovnané k ní, takže stojí v celém sloupci pod sebou
//! a při psaní se neposune.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{self, Operation, Widget};
use iced::advanced::{Clipboard, Shell, overlay};
use iced::widget::{TextInput, text_input};
use iced::{
    Color, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle, Size, Vector, mouse,
};

use super::Message;

/// Okraj pole po stranách.
const PAD_X: f32 = 6.0;
/// Mezera mezi číslem a jednotkou.
const GAP: f32 = 4.0;

/// Místo na nejdelší jednotku („min“) při velikosti písma `size`.
fn room(size: f32) -> f32 {
    size * 1.9
}

/// Okraje číselného pole při velikosti písma `size`. Pole bez jednotky je má stejné, aby čísla
/// končila na stejné hraně.
pub(super) fn padding(size: f32) -> Padding {
    Padding {
        top: 4.0,
        bottom: 4.0,
        left: PAD_X,
        right: PAD_X + GAP + room(size),
    }
}

/// Pole s číslem `shown` a jednotkou.
pub(super) struct UnitField<'a> {
    field: Element<'a, Message>,
    shown: String,
    unit: &'static str,
    font: Font,
    size: f32,
    color: Color,
}

impl<'a> UnitField<'a> {
    /// Obalí pole s okraji [`padding`] zarovnané vpravo.
    pub(super) fn new(
        field: TextInput<'a, Message>,
        shown: &str,
        unit: &'static str,
        (font, size): (Font, f32),
        color: Color,
    ) -> Self {
        Self {
            field: field.into(),
            shown: shown.to_owned(),
            unit,
            font,
            size,
            color,
        }
    }

    /// Píše se právě do pole? Pak je v něm jen číslo.
    fn typing(tree: &widget::Tree) -> bool {
        type State = text_input::State<<iced::Renderer as text::Renderer>::Paragraph>;
        tree.children[0].state.downcast_ref::<State>().is_focused()
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for UnitField<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.field)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.field));
    }

    fn size(&self) -> Size<Length> {
        self.field.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.field.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.field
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
        if !Self::typing(tree) {
            let shown = format!("{} {}", self.shown, self.unit);
            operation.text(None, layout.bounds(), shown.trim_end());
        }
        self.field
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
        self.field.as_widget_mut().update(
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
        self.field.as_widget().mouse_interaction(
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
        self.field.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if Self::typing(tree) || self.unit.is_empty() {
            return;
        }
        let bounds = layout.bounds();
        renderer.fill_text(
            text::Text {
                content: self.unit.to_owned(),
                bounds: Size::new(room(self.size), bounds.height),
                size: Pixels(self.size),
                line_height: text::LineHeight::default(),
                font: self.font,
                align_x: text::Alignment::Default,
                align_y: iced::alignment::Vertical::Center,
                shaping: text::Shaping::default(),
                wrapping: text::Wrapping::None,
            },
            Point::new(
                bounds.x + bounds.width - PAD_X - room(self.size),
                bounds.center_y(),
            ),
            self.color,
            *viewport,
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
        self.field.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<UnitField<'a>> for Element<'a, Message> {
    fn from(field: UnitField<'a>) -> Self {
        Element::new(field)
    }
}
