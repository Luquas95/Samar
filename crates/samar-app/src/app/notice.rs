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
pub(super) const MAX_CHARS: usize = 90;

/// Bublina „Zpět“ u odebrané položky seznamu.
pub(super) const UNDO_ITEM_TIP: &str = "Vrátit odebranou položku na její místo";

/// Informační hláška a kdy zmizí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Info {
    pub(crate) text: String,
    until: Instant,
    /// Cesta právě smazané položky: hláška nabídne „Zpět“, které ji vrátí z koše (UX-17).
    pub(crate) undo_trash: Option<String>,
    /// Hláška o odebrané položce seznamu v Nastavení: „Zpět“ ji vrátí.
    pub(crate) undo_item: bool,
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

    /// Provede akci, která hlášku přepisuje (otevření poznámky). Neselže-li, dřívější hláška
    /// zůstane.
    pub(super) fn keeping_notice<T>(&mut self, action: impl FnOnce(&mut Self) -> T) -> T {
        let earlier = self.notice.take();
        let result = action(self);
        if self.notice.is_none() {
            self.notice = earlier;
        }
        result
    }

    /// Ukáže informační hlášku (sama zmizí). Případná chyba zůstává vidět vedle ní.
    pub(crate) fn inform(&mut self, message: impl Into<String>) {
        self.info = Some(Info {
            text: message.into(),
            until: Instant::now() + INFO_FOR,
            undo_trash: None,
            undo_item: false,
        });
    }

    /// Hláška o odebrané položce seznamu v Nastavení s tlačítkem „Zpět“.
    pub(super) fn inform_removed_item(&mut self, message: String) {
        self.info = Some(Info {
            text: message,
            until: Instant::now() + INFO_FOR * 2,
            undo_trash: None,
            undo_item: true,
        });
    }

    /// Maže se přímo, bez koše (`[files] delete-to = "direct"`)?
    pub(crate) fn deletes_directly(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(crate::workspace::Workspace::deletes_directly)
    }

    /// Co udělá Enter v otevřeném dotazu (`None` = dotaz není, nebo má vlastní ovládání).
    pub(crate) fn prompt_enter(&self) -> Option<super::PromptEnter> {
        self.prompt.as_ref()?.enter(self.deletes_directly())
    }

    /// Hláška o smazání do koše s tlačítkem „Zpět“; vydrží déle než běžná informace. Při přímém
    /// mazání je to běžná informace bez „Zpět“, není odkud vracet.
    pub(crate) fn inform_trashed(&mut self, path: &str) {
        let message = format!("Smazáno: {path}");
        if self.deletes_directly() {
            self.inform(message);
        } else {
            self.info = Some(Info {
                text: message,
                until: Instant::now() + INFO_FOR * 2,
                undo_trash: Some(path.to_owned()),
                undo_item: false,
            });
        }
        // Otevřený pohled „Koš“ ukáže novou položku koše hned.
        self.refresh_open_deleted_view();
    }

    /// Vrátí z koše položku `path` smazanou naposledy („Zpět“ v hlášce, Ctrl+Z ve stromu).
    pub(super) fn undo_trash(&mut self, path: &str) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let vault = workspace.vault().clone();
        let item = samar_core::deleted::find(&vault, path);
        let result = match item {
            Some(item) => samar_core::deleted::restore(&vault, &item),
            None => Err(format!("„{path}“ už v koši není.")),
        };
        workspace.refresh_tree();
        self.refresh_open_deleted_view();
        match result {
            Ok(restored) => {
                self.inform(format!("Obnoveno: {restored}"));
                self.tree_cursor_to_restored(&restored);
            }
            Err(error) => {
                self.info = None;
                self.notice = Some(error);
            }
        }
    }

    /// Skryje informaci a potvrzení kopírování v Nastavení, kterým vypršel čas.
    pub(super) fn expire_info(&mut self, now: Instant) {
        if self.info.as_ref().is_some_and(|info| now >= info.until) {
            self.info = None;
        }
        if let Some(window) = &mut self.settings {
            window.copied.take_if(|(_, until)| now >= *until);
        }
    }

    /// Hlášky pro stavový řádek: informace (`fg`) a chyba (`error`) s tlačítkem ×.
    pub(crate) fn notice_items(&self, font: Font, size: f32) -> Vec<Element<'_, Message>> {
        let colors = &self.theme.colors;
        let mut items = Vec::new();
        if let Some(info) = &self.info {
            items.push(self.one_line(&info.text, style::color(colors.fg), font, size));
            let undo = match &info.undo_trash {
                Some(path) => Some((
                    Message::UndoTrash(path.clone()),
                    "Vrátit z koše (Ctrl+Z ve stromu)",
                )),
                None => info
                    .undo_item
                    .then_some((Message::UndoListItem, UNDO_ITEM_TIP)),
            };
            if let Some((message, tip)) = undo {
                let theme = self.theme.clone();
                let undo = button(text("Zpět").font(font).size(size))
                    .padding([0, 6])
                    .on_press(message)
                    .style(move |_, status| style::primary_button(&theme, status));
                items.push(self.with_tip(undo, tip.to_owned()));
            }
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

    /// Text na jeden řádek; delší se zkrátí a celý je v tooltipu. Na úzkém displeji celý text.
    pub(crate) fn one_line(
        &self,
        message: &str,
        color: iced::Color,
        font: Font,
        size: f32,
    ) -> Element<'_, Message> {
        if self.mobile.compact() {
            // Úzký displej nemá bublinu: hláška se ukáže celá a zalomí se.
            return text(message.to_owned())
                .font(font)
                .size(size)
                .color(color)
                .into();
        }
        let line = message.lines().next().unwrap_or_default();
        let short = shorten(line, MAX_CHARS);
        let label = text(short.clone())
            .font(font)
            .size(size)
            .color(color)
            .wrapping(text::Wrapping::None);
        if short == message {
            label.into()
        } else {
            self.with_bubble(label, message.to_owned(), None)
        }
    }
}

/// Spojí hlášky do jedné: nejdřív všechny věty (první řádky), pod ně podrobnosti.
pub(super) fn join_messages<'a>(messages: impl IntoIterator<Item = &'a str>) -> String {
    let mut sentences = Vec::new();
    let mut details = Vec::new();
    for message in messages {
        match message.split_once('\n') {
            Some((sentence, detail)) => {
                sentences.push(sentence);
                details.push(detail);
            }
            None => sentences.push(message),
        }
    }
    let mut joined = sentences.join(" ");
    for detail in details {
        joined.push('\n');
        joined.push_str(detail);
    }
    joined
}

/// Zkrátí text na `max` znaků s výpustkou.
pub(super) fn shorten(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_owned();
    }
    let mut short: String = line.chars().take(max.saturating_sub(1)).collect();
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
    fn joined_messages_start_with_sentences_and_keep_details_below() {
        assert_eq!(join_messages(["První.", "Druhá."]), "První. Druhá.");
        assert_eq!(
            join_messages(["První.\ncesta\nvýpis", "Druhá.", "Třetí.\njiný"]),
            "První. Druhá. Třetí.\ncesta\nvýpis\njiný"
        );
    }

    #[test]
    fn long_messages_are_shortened_to_one_line() {
        assert_eq!(shorten("krátká", MAX_CHARS), "krátká");
        let long = "x".repeat(200);
        let short = shorten(&long, MAX_CHARS);
        assert_eq!(short.chars().count(), MAX_CHARS);
        assert!(short.ends_with('…'));
    }
}
