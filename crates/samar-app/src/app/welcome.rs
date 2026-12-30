//! Uvítací obrazovka bez vaultu (UX-02): ovládá se i klávesnicí. Šipky a Tab posouvají výběr
//! akce, Enter nebo mezerník ji spustí, číslice 1–9 spustí akci rovnou. Boční panely, lišty
//! a stavový řádek se na ní neukazují, nemají bez vaultu co nabídnout.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{column, container};
use iced::{Element, Length, Task};

use super::{Message, Samar};

impl Samar {
    /// Klávesa na uvítací obrazovce; `None` = uvítání není vidět nebo klávesa mu nepatří.
    pub(super) fn welcome_key(&mut self, key: &Key, modifiers: Modifiers) -> Option<Task<Message>> {
        if self.workspace.is_some()
            || self.mobile.compact()
            || self.prompt.is_some()
            || self.overlay.is_some()
            || self.settings.is_some()
            || modifiers.command()
            || modifiers.alt()
        {
            return None;
        }
        let actions = self.welcome_actions();
        if actions.is_empty() {
            return None;
        }
        let last = actions.len() - 1;
        let selected = self.welcome_selected.min(last);
        let pick = |index: usize| actions.get(index).map(|(_, _, message)| message.clone());
        let message = match key {
            Key::Named(Named::ArrowDown) => {
                self.welcome_selected = (selected + 1).min(last);
                None
            }
            Key::Named(Named::Tab) if !modifiers.shift() => {
                self.welcome_selected = if selected == last { 0 } else { selected + 1 };
                None
            }
            Key::Named(Named::ArrowUp) => {
                self.welcome_selected = selected.saturating_sub(1);
                None
            }
            Key::Named(Named::Tab) => {
                self.welcome_selected = if selected == 0 { last } else { selected - 1 };
                None
            }
            Key::Named(Named::Home) => {
                self.welcome_selected = 0;
                None
            }
            Key::Named(Named::End) => {
                self.welcome_selected = last;
                None
            }
            Key::Named(Named::Enter | Named::Space) => pick(selected),
            Key::Character(c) => {
                let digit = c.as_str().parse::<usize>().ok().filter(|d| *d >= 1)?;
                Some(pick(digit - 1)?)
            }
            _ => return None,
        };
        Some(message.map_or_else(Task::none, |message| self.update(message)))
    }

    /// Celé okno bez vaultu: jen uvítání a pod ním hlášky (chyba otevření vaultu).
    pub(super) fn welcome_screen(&self) -> Element<'_, Message> {
        let notices = (self.info.is_some() || self.notice.is_some())
            .then(|| self.status_line(move || self.notice_items()));
        column![
            container(self.welcome_view())
                .width(Length::Fill)
                .height(Length::Fill),
            container(column![].push(notices)).padding([4, 12]),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};

    use super::*;

    fn press(app: &mut Samar, key: Key) {
        let _ = app.update(Message::KeyPressed {
            key,
            modifiers: Modifiers::empty(),
            handled: false,
        });
    }

    #[test]
    fn arrows_and_tab_move_the_selection_and_stay_within_the_actions() {
        let mut app = crate::app::tests::app();
        let count = app.welcome_actions().len();
        assert!(count > 0);
        press(&mut app, Key::Named(Named::ArrowUp));
        assert_eq!(app.welcome_selected, 0);
        for _ in 0..count + 2 {
            press(&mut app, Key::Named(Named::ArrowDown));
        }
        assert_eq!(app.welcome_selected, count - 1);
        // Tab za poslední akcí skočí na první.
        press(&mut app, Key::Named(Named::Tab));
        assert_eq!(app.welcome_selected, 0);
    }

    #[test]
    fn digits_work_on_a_czech_keyboard_and_on_the_numeric_pad() {
        use iced::keyboard::key::{Code, Physical};
        let key = |text: &str, code: Code| {
            crate::app::keys::digit_key(&Key::Character(text.into()), &Physical::Code(code))
        };
        assert_eq!(key("+", Code::Digit1), Key::Character("1".into()));
        assert_eq!(key("š", Code::Digit3), Key::Character("3".into()));
        assert_eq!(key("2", Code::Numpad2), Key::Character("2".into()));
        assert_eq!(key("a", Code::KeyA), Key::Character("a".into()));
        // Bez Num Locku je klávesa numerického bloku pohyb, ne číslice.
        let end = Key::Named(Named::End);
        assert_eq!(
            crate::app::keys::digit_key(&end, &Physical::Code(Code::Numpad1)),
            end
        );
        // Číslo za poslední akcí nic nespustí. (Skutečnou akci test nespouští: první založí
        // vault v domovské složce.)
        let mut app = crate::app::tests::app();
        assert!(app.welcome_actions().len() < 9);
        assert!(
            app.welcome_key(&key("í", Code::Digit9), Modifiers::empty())
                .is_none()
        );
    }

    #[test]
    fn keys_do_nothing_on_the_welcome_once_a_vault_is_open() {
        let dir = crate::app::tests::vault_dir(&[("a.md", "A")]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(
            app.welcome_key(&Key::Named(Named::ArrowDown), Modifiers::empty())
                .is_none()
        );
    }
}
