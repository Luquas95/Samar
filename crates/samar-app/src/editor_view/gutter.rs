//! Čísla řádků vlevo od editoru (volba `editor.line-numbers`). Sloupec je samostatný prvek
//! vedle widgetu editoru, takže ho neposouvá vodorovný posun ani posun širokých tabulek a kódu
//! (ADR 0053); svislé polohy bere z rozložení editoru ([`EditorState::line_numbers`]), takže
//! sedí i se zalamováním, skládáním a vykreslenými bloky Live Preview.

use iced::advanced::text::Alignment;
use iced::widget::canvas::{self, Frame, Text};
use iced::{Color, Element, Font, Length, Pixels, Point, Rectangle, alignment, mouse};

use super::EditorState;

/// Velikost čísel vůči písmu editoru.
const SCALE: f32 = 0.85;

#[derive(Debug)]
struct LineNumbers {
    /// Číslo řádku a svislý střed jeho prvního vykresleného řádku.
    rows: Vec<(usize, f32)>,
    /// Řádek s kurzorem (od jedné) má výraznější barvu.
    current: usize,
    color: Color,
    current_color: Color,
    font: Font,
    size: f32,
    /// Pravý okraj čísel od levého okraje sloupce.
    right: f32,
}

impl<Message> canvas::Program<Message> for LineNumbers {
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
        for (number, middle) in &self.rows {
            if *middle < 0.0 || *middle > bounds.height {
                continue;
            }
            frame.fill_text(Text {
                content: number.to_string(),
                position: Point::new(self.right, *middle),
                color: if *number == self.current {
                    self.current_color
                } else {
                    self.color
                },
                size: Pixels(self.size),
                font: self.font,
                align_x: Alignment::Right,
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

/// Šířka sloupce pro dokument s `lines` řádky písmem velikosti `size` (aspoň na dvě číslice).
fn gutter_width(lines: usize, size: f32) -> f32 {
    let digits = lines.max(1).to_string().len().max(2) as f32;
    digits * size * SCALE * 0.62 + size * 1.2
}

/// Sloupec s čísly viditelných řádků editoru `state`; `color` je barva čísel, `current_color`
/// barva čísla řádku s kurzorem.
pub fn line_numbers<'a, Message: 'a>(
    state: &EditorState,
    color: Color,
    current_color: Color,
) -> Element<'a, Message> {
    let (rows, lines) = state.line_numbers();
    let width = gutter_width(lines, state.font_size());
    let size = state.font_size() * SCALE;
    canvas::Canvas::new(LineNumbers {
        rows,
        current: state.cursor_line() + 1,
        color,
        current_color,
        font: state.font(),
        size,
        right: width - state.font_size() * 0.6,
    })
    .width(Length::Fixed(width))
    .height(Length::Fill)
    .into()
}
