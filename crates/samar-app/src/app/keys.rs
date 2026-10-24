//! Globální zkratky navigace mezi taby a historií.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::mouse::Button;

use super::Message;

/// Zpráva pro stisk klávesy, nebo `None`, když to není zkratka navigace.
pub(super) fn shortcut(key: &Key, modifiers: Modifiers) -> Option<Message> {
    match key {
        Key::Named(Named::Tab) if modifiers.control() => {
            Some(Message::CycleTab(if modifiers.shift() { -1 } else { 1 }))
        }
        Key::Named(Named::ArrowLeft) if modifiers.alt() => Some(Message::HistoryBack),
        Key::Named(Named::ArrowRight) if modifiers.alt() => Some(Message::HistoryForward),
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
