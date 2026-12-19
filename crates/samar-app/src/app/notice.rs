//! Hlášky ve stavovém řádku (UX-23). Dva druhy:
//!
//! - **Chyba** (`Samar::notice`): barva `error`, zůstane, dokud ji uživatel nezavře (×) nebo ji
//!   nepřepíše jiná chyba.
//! - **Informace** (`Samar::info`, [`Samar::inform`]): průběh a výsledek akce („Exportováno…“,
//!   „Obnoveno…“), barva `fg`, sama zmizí po [`INFO_FOR`].
//!
//! Obě se kreslí na jeden řádek; delší text se ořízne a celý je v tooltipu.

use std::time::{Duration, Instant};

use iced::widget::{button, row, text};
use iced::{Element, Font};

use super::{Message, Samar};
use crate::style;

/// Jak dlouho je informační hláška vidět.
pub(crate) const INFO_FOR: Duration = Duration::from_secs(5);
/// Jak často se kontroluje, jestli informace nevypršela.
pub(crate) const INFO_TICK: Duration = Duration::from_millis(500);
/// Nejvýš tolik znaků hlášky se vejde do stavového řádku; zbytek je v tooltipu.
const MAX_CHARS: usize = 90;

/// Informační hláška a kdy zmizí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Info {
    pub(crate) text: String,
    until: Instant,
}

impl Samar {
    /// Text hlášky pro testy: informace, jinak chyba, jinak prázdný.
    #[cfg(test)]
    pub(crate) fn message(&self) -> String {
        self.info
            .as_ref()
            .map(|info| info.text.clone())
            .or_else(|| self.notice.clone())
            .unwrap_or_default()
    }

    /// Ukáže informační hlášku (sama zmizí). Případná chyba zůstává vidět vedle ní.
    pub(crate) fn inform(&mut self, message: impl Into<String>) {
        self.info = Some(Info {
            text: message.into(),
            until: Instant::now() + INFO_FOR,
        });
    }

    /// Skryje informaci, které vypršel čas.
    pub(super) fn expire_info(&mut self, now: Instant) {
        if self.info.as_ref().is_some_and(|info| now >= info.until) {
            self.info = None;
        }
    }

    /// Hlášky pro stavový řádek: informace (`fg`) a chyba (`error`) s tlačítkem ×.
    pub(crate) fn notice_items(&self, font: Font, size: f32) -> Vec<Element<'_, Message>> {
        let colors = &self.theme.colors;
        let mut items = Vec::new();
        if let Some(info) = &self.info {
            items.push(self.one_line(&info.text, style::color(colors.fg), font, size));
        }
        if let Some(error) = &self.notice {
            let theme = self.theme.clone();
            let close = button(text("×").font(font).size(size))
                .padding([0, 4])
                .on_press(Message::DismissNotice)
                .style(move |_, status| style::flat_button(&theme, true, status));
            items.push(
                // Křížek před textem: zůstane vidět, i když se dlouhý text do řádku nevejde.
                row![
                    self.with_tip(close, "Zavřít hlášku".to_owned()),
                    self.one_line(error, style::color(colors.error), font, size),
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center)
                .into(),
            );
        }
        items
    }

    /// Text na jeden řádek; delší se zkrátí a celý je v tooltipu.
    fn one_line(
        &self,
        message: &str,
        color: iced::Color,
        font: Font,
        size: f32,
    ) -> Element<'_, Message> {
        let line = message.lines().next().unwrap_or_default();
        let short = shorten(line);
        let label = text(short.clone())
            .font(font)
            .size(size)
            .color(color)
            .wrapping(text::Wrapping::None);
        if short == message {
            label.into()
        } else {
            self.with_tip(label, message.to_owned())
        }
    }
}

/// Zkrátí text na [`MAX_CHARS`] znaků s výpustkou.
fn shorten(line: &str) -> String {
    if line.chars().count() <= MAX_CHARS {
        return line.to_owned();
    }
    let mut short: String = line.chars().take(MAX_CHARS - 1).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_expires_but_an_error_stays_until_dismissed() {
        let mut app = crate::app::tests::app();
        app.inform("Exportováno");
        app.notice = Some("Uložení selhalo".into());
        let start = Instant::now();
        app.expire_info(start);
        assert!(app.info.is_some());
        let _ = app.update(Message::Tick(start + INFO_FOR + Duration::from_millis(1)));
        assert!(app.info.is_none());
        assert_eq!(app.notice.as_deref(), Some("Uložení selhalo"));
        let _ = app.update(Message::DismissNotice);
        assert!(app.notice.is_none());
    }

    #[test]
    fn long_messages_are_shortened_to_one_line() {
        assert_eq!(shorten("krátká"), "krátká");
        let long = "x".repeat(200);
        let short = shorten(&long);
        assert_eq!(short.chars().count(), MAX_CHARS);
        assert!(short.ends_with('…'));
    }
}
