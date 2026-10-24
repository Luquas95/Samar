//! Globální zkratky navigace mezi taby a historií.

use iced::event::Status;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::mouse::Button;

use super::Message;
use super::palette::OverlayKind;

/// Zpráva pro stisk klávesy, který už dostaly widgety (`status`). Zkratky nepřebíjejí to, co
/// zpracoval editor nebo textové pole, jen Escape a šipky nahoru a dolů ovládají okno i z pole pro dotaz, které je bere.
pub(super) fn key_pressed(key: &Key, modifiers: Modifiers, status: Status) -> Option<Message> {
    match (key, status) {
        (Key::Named(Named::Escape), _) => Some(Message::OverlayClose),
        (Key::Named(Named::ArrowUp), _) if !modifiers.alt() => Some(Message::OverlayMove(-1)),
        (Key::Named(Named::ArrowDown), _) if !modifiers.alt() => Some(Message::OverlayMove(1)),
        (_, Status::Ignored) => shortcut(key, modifiers),
        _ => None,
    }
}

/// Zpráva pro stisk klávesy, nebo `None`, když to není zkratka navigace.
pub(super) fn shortcut(key: &Key, modifiers: Modifiers) -> Option<Message> {
    match key {
        Key::Named(Named::Tab) if modifiers.control() => {
            Some(Message::CycleTab(if modifiers.shift() { -1 } else { 1 }))
        }
        Key::Named(Named::ArrowLeft) if modifiers.alt() => Some(Message::HistoryBack),
        Key::Named(Named::ArrowRight) if modifiers.alt() => Some(Message::HistoryForward),
        Key::Character(character)
            if modifiers.command() && modifiers.shift() && character.eq_ignore_ascii_case("f") =>
        {
            Some(Message::OpenOverlay(OverlayKind::Search))
        }
        Key::Character(character)
            if modifiers.command() && !modifiers.shift() && character.eq_ignore_ascii_case("o") =>
        {
            Some(Message::OpenOverlay(OverlayKind::Switcher))
        }
        Key::Character(character)
            if modifiers.command() && !modifiers.shift() && character.eq_ignore_ascii_case("p") =>
        {
            Some(Message::OpenOverlay(OverlayKind::Palette))
        }
        Key::Character(character)
            if modifiers.command() && !modifiers.shift() && character.eq_ignore_ascii_case("t") =>
        {
            Some(Message::OpenHome)
        }
        Key::Character(character)
            if modifiers.command() && !modifiers.shift() && character.eq_ignore_ascii_case("w") =>
        {
            Some(Message::CloseActiveTab)
        }
        _ => None,
    }
}

/// Postranní tlačítka myši (button8 a button9) procházejí historii.
pub(super) fn mouse_button(button: Button) -> Option<Message> {
    match button {
        Button::Back => Some(Message::HistoryBack),
        Button::Forward => Some(Message::HistoryForward),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(text: &str) -> Key {
        Key::Character(text.into())
    }

    #[test]
    fn escape_closes_overlay_even_when_a_widget_took_the_key() {
        let escape = Key::Named(Named::Escape);
        assert!(matches!(
            key_pressed(&escape, Modifiers::empty(), Status::Captured),
            Some(Message::OverlayClose)
        ));
        let tab = Key::Named(Named::Tab);
        assert!(key_pressed(&tab, Modifiers::CTRL, Status::Captured).is_none());
        assert!(key_pressed(&tab, Modifiers::CTRL, Status::Ignored).is_some());
    }

    #[test]
    fn arrows_move_overlay_selection_even_when_the_input_took_them() {
        let down = Key::Named(Named::ArrowDown);
        assert!(matches!(
            key_pressed(&down, Modifiers::empty(), Status::Captured),
            Some(Message::OverlayMove(1))
        ));
        assert!(key_pressed(&down, Modifiers::ALT, Status::Captured).is_none());
    }

    #[test]
    fn ctrl_tab_cycles_tabs() {
        let tab = Key::Named(Named::Tab);
        assert!(matches!(
            shortcut(&tab, Modifiers::CTRL),
            Some(Message::CycleTab(1))
        ));
        assert!(matches!(
            shortcut(&tab, Modifiers::CTRL | Modifiers::SHIFT),
            Some(Message::CycleTab(-1))
        ));
        assert!(shortcut(&tab, Modifiers::empty()).is_none());
    }

    #[test]
    fn ctrl_shift_f_opens_fulltext() {
        assert!(matches!(
            shortcut(&character("F"), Modifiers::CTRL | Modifiers::SHIFT),
            Some(Message::OpenOverlay(OverlayKind::Search))
        ));
        assert!(shortcut(&character("f"), Modifiers::CTRL).is_none());
    }

    #[test]
    fn ctrl_t_opens_home_tab() {
        assert!(matches!(
            shortcut(&character("t"), Modifiers::CTRL),
            Some(Message::OpenHome)
        ));
    }

    #[test]
    fn ctrl_w_closes_tab() {
        assert!(matches!(
            shortcut(&character("w"), Modifiers::CTRL),
            Some(Message::CloseActiveTab)
        ));
        assert!(shortcut(&character("w"), Modifiers::empty()).is_none());
    }

    #[test]
    fn alt_arrows_walk_history() {
        assert!(matches!(
            shortcut(&Key::Named(Named::ArrowLeft), Modifiers::ALT),
            Some(Message::HistoryBack)
        ));
        assert!(matches!(
            shortcut(&Key::Named(Named::ArrowRight), Modifiers::ALT),
            Some(Message::HistoryForward)
        ));
        assert!(shortcut(&Key::Named(Named::ArrowLeft), Modifiers::empty()).is_none());
    }

    #[test]
    fn side_mouse_buttons_walk_history() {
        assert!(matches!(
            mouse_button(Button::Back),
            Some(Message::HistoryBack)
        ));
        assert!(matches!(
            mouse_button(Button::Forward),
            Some(Message::HistoryForward)
        ));
        assert!(mouse_button(Button::Left).is_none());
    }
}
