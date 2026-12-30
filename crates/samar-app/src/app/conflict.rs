//! Konflikt otevřené poznámky se souborem na disku: pruh přes šířku editoru nad textem. Řekne, co
//! se stalo a že se do vyřešení neukládá, a nabídne obě verze. Klávesnice se do něj dostane přes
//! `Shift+F6`, mezi tlačítky chodí Tab a šipky, Escape vrátí klávesnici editoru.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{Id, column, container, row};
use iced::{Element, Length, Task};

use super::focus_ring::{DialogFocus, plain, stop_id};
use super::{Message, Samar};
use crate::style;
use crate::workspace::{Problem, Resolution};
use samar_core::Conflict;

fn bar_id() -> Id {
    Id::new("conflict-bar")
}

/// Vezme fokus tlačítkům pruhu, aby Enter nepatřil jim, ale tomu, kdo klávesnici dostal.
pub(super) fn release_focus() -> Task<Message> {
    iced::widget::operation::focus(Id::new("conflict-nothing"))
}

impl Samar {
    /// Konflikt otevřené poznámky s diskem.
    pub(super) fn conflict(&self) -> Option<Conflict> {
        match self.workspace.as_ref()?.note()?.problem()? {
            Problem::Conflict(conflict) => Some(*conflict),
            Problem::Failed(_) => None,
        }
    }

    /// Dá klávesnici prvnímu tlačítku pruhu.
    pub(super) fn focus_conflict(&mut self) -> Task<Message> {
        self.conflict_focus = true;
        self.editor.set_suspended(true);
        iced::advanced::widget::operate(DialogFocus::step_in(bar_id(), false))
    }

    /// Klávesa v pruhu; `None` = pruhu nepatří.
    pub(super) fn conflict_key(
        &mut self,
        key: &Key,
        modifiers: Modifiers,
        handled: bool,
    ) -> Option<Task<Message>> {
        if !self.conflict_focus
            || handled
            || !plain(modifiers)
            || self.overlay_open()
            || self.settings.is_some()
        {
            return None;
        }
        let back = match key {
            Key::Named(Named::Tab) => modifiers.shift(),
            Key::Named(Named::ArrowLeft) => true,
            Key::Named(Named::ArrowRight) => false,
            Key::Named(Named::Escape) => {
                self.conflict_focus = false;
                self.editor.request_focus();
                return Some(release_focus());
            }
            _ => return None,
        };
        Some(iced::advanced::widget::operate(DialogFocus::step_in(
            bar_id(),
            back,
        )))
    }

    /// Pruh nad textem; `None` = poznámka s diskem v konfliktu není.
    pub(crate) fn conflict_bar(&self) -> Option<Element<'_, Message>> {
        let colors = &self.theme.colors;
        let (sentence, choices): (_, &[(&str, &str, Resolution)]) = match self.conflict()? {
            Conflict::Modified => (
                "Soubor na disku mezitím změnil jiný program. Dokud nevybereš, která verze \
                 platí, poznámka se neukládá.",
                &[
                    (
                        "Nechat moji verzi",
                        "Uložit text z editoru; přepsaná verze z disku zůstane v historii verzí",
                        Resolution::OverwriteDisk,
                    ),
                    (
                        "Načíst verzi z disku",
                        "Nahradit text v editoru; tvoje verze zůstane v historii verzí",
                        Resolution::LoadFromDisk,
                    ),
                ],
            ),
            Conflict::Deleted => (
                "Soubor na disku mezitím někdo smazal. Dokud ho neuložíš znovu, poznámka se \
                 neukládá.",
                &[(
                    "Uložit znovu",
                    "Znovu vytvořit soubor s textem z editoru",
                    Resolution::OverwriteDisk,
                )],
            ),
        };
        let mut buttons = row![].spacing(12);
        for (label, tip, resolution) in choices {
            let message = Message::Resolve(*resolution);
            let face = self.vault_button(label, (*tip).to_owned(), false, Some(message.clone()));
            buttons = buttons.push(
                self.bare_stop(stop_id("conflict", label), face)
                    .on_activate(Some(message))
                    .untracked(),
            );
        }
        let border = style::color(colors.warning);
        let background = style::color(colors.bars);
        let bar = container(
            column![
                self.label(sentence, colors.warning),
                buttons.wrap().vertical_spacing(8.0),
            ]
            .spacing(8),
        )
        .id(bar_id())
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(background.into()),
            border: iced::Border {
                color: border,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        });
        Some(bar.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use crate::editor_view::Action;

    /// Poznámka upravená v editoru i na disku.
    fn conflicted() -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", "původní")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let _ = app.update(Message::Editor(Action::Insert("moje ".into())));
        std::fs::write(dir.path().join("a.md"), "cizí text").unwrap();
        let _ = app.update(Message::SaveNow);
        assert_eq!(app.conflict(), Some(Conflict::Modified));
        assert!(app.conflict_bar().is_some());
        (dir, app)
    }

    fn versions(app: &Samar) -> Vec<String> {
        let vault = app.workspace.as_ref().unwrap().vault();
        samar_core::history::snapshots(vault, "a.md")
            .iter()
            .map(|version| version.read().unwrap())
            .collect()
    }

    #[test]
    fn either_choice_keeps_the_replaced_version_in_history() {
        let (dir, mut app) = conflicted();
        let _ = app.update(Message::Resolve(Resolution::OverwriteDisk));
        assert!(app.conflict_bar().is_none());
        let disk = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        assert_eq!(disk, "moje původní");
        assert!(versions(&app).contains(&"cizí text".to_owned()));

        let (_dir, mut app) = conflicted();
        let _ = app.update(Message::Resolve(Resolution::LoadFromDisk));
        assert_eq!(app.editor.editor().text(), "cizí text");
        assert!(versions(&app).contains(&"moje původní".to_owned()));
    }

    #[test]
    fn the_keyboard_reaches_the_bar_and_leaves_it() {
        let (_dir, mut app) = conflicted();
        let _ = app.update(Message::FocusTree);
        assert!(app.conflict_focus && app.editor.is_suspended());
        let escape = Message::KeyPressed {
            key: Key::Named(Named::Escape),
            modifiers: Modifiers::empty(),
            handled: false,
        };
        let _ = app.update(escape);
        assert!(!app.conflict_focus && !app.editor.is_suspended());
        // Další Shift+F6 pokračuje do stromu.
        let _ = app.update(Message::FocusTree);
        let _ = app.update(Message::FocusTree);
        assert!(!app.conflict_focus && app.tree_has_focus());
    }
}
