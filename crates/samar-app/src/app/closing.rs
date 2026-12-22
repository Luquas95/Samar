//! Doběh zavírání (ADR 0057): zavřená nabídka, dialog nebo tab ještě 160 ms dobíhá, místo aby
//! zmizel hned.
//!
//! Stav zavřeného prvku už v aplikaci není, proto se před každou zprávou vezme kopie právě
//! otevřeného překryvného okna (jen když nějaké je) a seznam tabů. Když po zprávě okno nebo tab
//! zmizí, kopie se ještě chvíli kreslí v prvku [`Vanish`] nebo [`Collapse`], který na myš ani
//! klávesnici nereaguje a snímky si říká jen během doběhu. S volbou „Omezit animace“ se kopie
//! nebere a prvek zmizí hned.

use std::time::Instant;

use iced::Element;

use super::{Message, Prompt, Samar, editor_menu, importer, meta_edit, palette, scripts};
use super::{settings, task_dialog, templates};
use crate::motion::{self, Appear, AppearStyle, Collapse, Vanish};

/// Kopie překryvného okna, které se právě zavírá.
#[derive(Debug)]
pub(crate) enum Closing {
    EditorMenu(editor_menu::EditorMenu),
    /// Kontextové menu stromu (cesta položky).
    TreeMenu(String),
    Overlay(palette::Overlay),
    Prompt(Prompt),
    Settings(settings::SettingsWindow),
    Template(templates::TemplateDialog),
    Script(scripts::ScriptInputDialog),
    MetaEdit(meta_edit::MetaEdit),
    Importer(importer::Importer),
    Task(task_dialog::TaskDialog),
}

/// Tab, který se právě zavírá: kde byl a jak se jmenoval.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClosingTab {
    /// Byl v aktivní skupině tabů?
    pub active: bool,
    pub index: usize,
    pub label: String,
    pub since: Instant,
}

/// Taby obou skupin před zprávou: (je aktivní druhá skupina, aktivní skupina, odložená).
pub(crate) type TabLists = (bool, Vec<String>, Option<Vec<String>>);

/// Index jediného tabu, který z `before` ubyl (zbytek je beze změny a ve stejném pořadí).
fn removed_one(before: &[String], after: &[String]) -> Option<usize> {
    if before.len() != after.len() + 1 {
        return None;
    }
    let index = before
        .iter()
        .zip(after)
        .position(|(a, b)| a != b)
        .unwrap_or(after.len());
    (before[..index] == after[..index] && before[index + 1..] == after[index..]).then_some(index)
}

impl Samar {
    /// Kopie právě otevřeného překryvného okna (stejné pořadí jako ve `screen_view`).
    pub(super) fn closing_snapshot(&self) -> Option<Closing> {
        if self.look.reduced() {
            return None;
        }
        Some(if let Some(menu) = &self.editor_menu {
            Closing::EditorMenu(menu.clone())
        } else if let Some(path) = &self.menu {
            Closing::TreeMenu(path.clone())
        } else if let Some(overlay) = &self.overlay {
            Closing::Overlay(overlay.ghost())
        } else if let Some(prompt) = &self.prompt {
            Closing::Prompt(prompt.clone())
        } else if let Some(window) = &self.settings {
            Closing::Settings(window.clone())
        } else if let Some(dialog) = &self.template_dialog {
            Closing::Template(dialog.clone())
        } else if let Some(dialog) = &self.script_input {
            Closing::Script(dialog.clone())
        } else if let Some(dialog) = &self.meta_edit {
            Closing::MetaEdit(dialog.clone())
        } else if let Some(dialog) = &self.importer {
            Closing::Importer(dialog.clone())
        } else {
            Closing::Task(self.task_dialog.clone()?)
        })
    }

    /// Je otevřené nějaké překryvné okno?
    pub(super) fn overlay_open(&self) -> bool {
        self.editor_menu.is_some()
            || self.menu.is_some()
            || self.overlay.is_some()
            || self.prompt.is_some()
            || self.settings.is_some()
            || self.template_dialog.is_some()
            || self.script_input.is_some()
            || self.meta_edit.is_some()
            || self.importer.is_some()
            || self.task_dialog.is_some()
    }

    /// Taby obou skupin (jen s animacemi; jinak se doběh tabu nesleduje).
    pub(super) fn tab_lists(&self) -> Option<TabLists> {
        if self.look.reduced() {
            return None;
        }
        let workspace = self.workspace.as_ref()?;
        let paths = |tabs: &crate::tabs::Tabs| tabs.paths().map(str::to_owned).collect();
        Some((
            workspace.active_second(),
            paths(workspace.tabs()),
            workspace.parked().map(|group| paths(group.tabs())),
        ))
    }

    /// Po zprávě: zmizelo-li překryvné okno nebo jeden tab, začne jeho doběh.
    pub(super) fn track_closing(&mut self, before: Option<Closing>, tabs: Option<TabLists>) {
        let now = Instant::now();
        let short = self.look.short();
        if self
            .closing
            .as_ref()
            .is_some_and(|(_, since)| !motion::running(*since, now, short))
        {
            self.closing = None;
        }
        if self
            .closing_tab
            .as_ref()
            .is_some_and(|tab| !motion::running(tab.since, now, short))
        {
            self.closing_tab = None;
        }
        if self.overlay_open() {
            self.closing = None;
        } else if let Some(before) = before {
            self.closing = Some((before, now));
        }
        let (Some((second, active, parked)), Some((second_now, active_now, parked_now))) =
            (tabs, self.tab_lists())
        else {
            return;
        };
        if second != second_now || parked.is_some() != parked_now.is_some() {
            return;
        }
        let closed = removed_one(&active, &active_now)
            .map(|index| (true, index, &active[index]))
            .or_else(|| {
                let (before, after) = parked.as_ref().zip(parked_now.as_ref())?;
                removed_one(before, after).map(|index| (false, index, &before[index]))
            });
        if let Some((active, index, path)) = closed {
            self.closing_tab = Some(ClosingTab {
                active,
                index,
                label: crate::view::tab_name(path).to_owned(),
                since: now,
            });
        }
    }

    /// Zavírané překryvné okno, dokud dobíhá.
    pub(crate) fn closing_view(&self) -> Option<Element<'_, Message>> {
        let (closing, since) = self.closing.as_ref()?;
        if !motion::running(*since, Instant::now(), self.look.short()) {
            return None;
        }
        let ghost = match closing {
            Closing::EditorMenu(menu) => self.editor_menu_view(menu),
            Closing::TreeMenu(path) => self.tree_menu_view(path),
            Closing::Overlay(overlay) => self.overlay_view(overlay),
            Closing::Prompt(prompt) => self.prompt_view(prompt),
            Closing::Settings(window) => self.settings_view(window),
            Closing::Template(dialog) => self.template_dialog_view(dialog),
            Closing::Script(dialog) => self.script_input_view(dialog),
            Closing::MetaEdit(dialog) => self.meta_edit_view(dialog),
            Closing::Importer(dialog) => self.importer_view(dialog),
            Closing::Task(dialog) => self.task_dialog_view(dialog),
        };
        Some(Vanish::new(ghost, *since, self.look.short(), 8.0).into())
    }

    /// Zavíraný tab skupiny `active` na místě `index`, dokud dobíhá: zúží se na nulu.
    pub(crate) fn closing_tab_at<'a>(
        &'a self,
        active: bool,
        index: usize,
        tab: impl FnOnce(&str) -> Element<'a, Message>,
    ) -> Option<Element<'a, Message>> {
        let closing = self
            .closing_tab
            .as_ref()
            .filter(|closing| closing.active == active && closing.index == index)?;
        if !motion::running(closing.since, Instant::now(), self.look.short()) {
            return None;
        }
        // Obal `Appear` drží místo ve stromu prvků stejného druhu jako u tabů: tab, který se po
        // doběhu posune na toto místo, převezme jeho stav a znovu se neobjeví.
        let collapse = Collapse::new(tab(&closing.label), closing.since, self.look.short(), true);
        Some(
            Appear::new(
                collapse,
                AppearStyle {
                    cover: None,
                    slide: 0.0,
                },
                self.look.short(),
            )
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use crate::motion::SHORT;

    #[test]
    fn only_a_single_removed_tab_counts() {
        let list = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            removed_one(&list(&["a", "b", "c"]), &list(&["a", "c"])),
            Some(1)
        );
        assert_eq!(
            removed_one(&list(&["a", "b", "c"]), &list(&["a", "b"])),
            Some(2)
        );
        assert_eq!(removed_one(&list(&["a"]), &list(&[])), Some(0));
        assert_eq!(
            removed_one(&list(&["a", "b", "c"]), &list(&["c", "a"])),
            None
        );
        assert_eq!(removed_one(&list(&["a", "b", "c"]), &list(&["a"])), None);
        assert_eq!(removed_one(&list(&["a", "b"]), &list(&["a", "b"])), None);
    }

    #[test]
    fn a_closed_dialog_and_tab_run_out_then_disappear() {
        let dir = vault_dir(&[("a.md", "A"), ("b.md", "B")]);
        let mut app = app();
        app.look.reduce_system = false;
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenInNewTab("a.md".into()));
        let _ = app.update(Message::OpenInNewTab("b.md".into()));
        let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Palette));
        assert!(app.overlay.is_some() && app.closing.is_none());
        let _ = app.update(Message::OverlayClose);
        assert!(app.overlay.is_none());
        assert!(matches!(app.closing, Some((Closing::Overlay(_), _))));
        assert!(app.closing_view().is_some());
        // Nové okno doběh hned ukončí.
        let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Switcher));
        assert!(app.closing.is_none());
        let _ = app.update(Message::OverlayClose);

        let index = app
            .workspace
            .as_ref()
            .and_then(|ws| ws.tabs().active_index())
            .unwrap_or_default();
        let _ = app.update(Message::CloseTab(index));
        let closing = app.closing_tab.clone();
        assert!(
            closing
                .as_ref()
                .is_some_and(|tab| tab.active && tab.label == "b")
        );
        assert!(
            app.closing_tab_at(true, index, |_| iced::widget::Space::new().into())
                .is_some()
        );
        assert!(
            app.closing_tab_at(false, index, |_| iced::widget::Space::new().into())
                .is_none()
        );

        // Po doběhu se kopie zahodí při další zprávě.
        if let Some((_, since)) = &mut app.closing {
            *since -= SHORT * 2;
        }
        if let Some(tab) = &mut app.closing_tab {
            tab.since -= SHORT * 2;
        }
        assert!(app.closing_view().is_none());
        let _ = app.update(Message::Noop);
        assert!(app.closing.is_none() && app.closing_tab.is_none());
    }

    #[test]
    fn reduced_motion_closes_at_once() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        app.look.reduce_system = true;
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Palette));
        let _ = app.update(Message::OverlayClose);
        assert!(app.closing.is_none());
    }
}
