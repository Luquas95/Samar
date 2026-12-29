//! Pohled „Koš“ (smazané položky a historie verzí) (#225): koš vaultu (systémový i `.samar/trash`), historie
//! smazaných poznámek a verze poslední otevřené poznámky. Položky jde obnovit, smazat natrvalo
//! a u verzí ukázat rozdíl.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length};
use samar_core::deleted::Trashed;
use samar_core::history::{DiffLine, DiffRow, NoteHistory, Snapshot};

use super::{Message, Prompt, Samar};
use crate::art::Fit;
use crate::style;
use samar_theme::ArtSlot;

/// Jak dlouho pohled čeká na koš systému (UX-51): výpis prochází všechny připojené disky
/// a nedostupný síťový disk by jinak zastavil okno.
const SYSTEM_TRASH_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Odstup nevratné akce od vratných vedle ní.
const PURGE_GAP: f32 = 24.0;

/// Stav pohledu.
#[derive(Debug, Default)]
pub(crate) struct DeletedState {
    trashed: Vec<Trashed>,
    orphans: Vec<NoteHistory>,
    /// Poznámka, jejíž verze pohled ukazuje (aktivní při otevření pohledu).
    note: Option<String>,
    versions: Vec<Snapshot>,
    /// Zobrazený rozdíl.
    diff: Option<DiffView>,
    /// Koš systému při posledním načtení neodpověděl včas (nedostupný síťový disk).
    system_unavailable: bool,
}

/// Řádky kontextu kolem změny v rozdílu (UX-57, stejně jako na Androidu).
const DIFF_CONTEXT: usize = 3;

/// Zobrazený rozdíl: nadpis, řádky a rozbalené úseky beze změn (UX-57).
#[derive(Debug)]
struct DiffView {
    title: String,
    lines: Vec<DiffLine>,
    expanded: std::collections::BTreeSet<usize>,
}

impl DiffView {
    fn new(title: String, lines: Vec<DiffLine>) -> Self {
        Self {
            title,
            lines,
            expanded: std::collections::BTreeSet::new(),
        }
    }
}

/// Id posuvníku pohledu: po otevření rozdílu se odroluje nahoru, kde rozdíl je.
pub(crate) fn deleted_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("deleted-view")
}

#[derive(Debug, Clone)]
pub(crate) enum DeletedMessage {
    Refresh,
    Restore(usize),
    /// Zeptá se na smazání položky koše natrvalo.
    Purge(usize),
    /// Zeptá se na vysypání koše i historie smazaných poznámek.
    Empty,
    /// Rozdíl verze `.1` smazané poznámky `.0` proti předchozí verzi.
    ShowOrphan(usize, usize),
    RestoreOrphan(usize),
    /// Zeptá se na smazání historie smazané poznámky.
    ForgetOrphan(usize),
    /// Rozdíl verze proti aktuálnímu textu poznámky.
    ShowVersion(usize),
    RestoreVersion(usize),
    CloseDiff,
    /// Rozbalí sbalený úsek rozdílu začínající na daném řádku.
    ExpandDiff(usize),
}

/// Co se po potvrzení dotazu smaže nevratně. Položka se drží cestou a časem smazání, ne
/// pořadím: seznam se mohl mezitím načíst znovu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Purge {
    Item {
        path: String,
        deleted: Option<jiff::Timestamp>,
        is_dir: bool,
    },
    History {
        path: String,
        versions: usize,
    },
    All {
        items: usize,
        histories: usize,
    },
}

impl Purge {
    /// Otázka, vysvětlení a popisek potvrzení.
    pub(crate) fn question(&self) -> (String, String, &'static str) {
        use super::bars::plural;
        match self {
            Self::Item { path, is_dir, .. } => (
                format!("Smazat „{path}“ natrvalo?"),
                if *is_dir {
                    "Složka zmizí z koše i se vším, co v ní je. Vrátit to nejde.".to_owned()
                } else {
                    "Soubor zmizí z koše. Vrátit to nejde.".to_owned()
                },
                "Smazat natrvalo",
            ),
            Self::History { path, versions } => (
                format!("Smazat historii poznámky „{path}“?"),
                format!(
                    "Zmizí {} smazané poznámky. Vrátit to nejde.",
                    plural(
                        *versions,
                        "uložená verze",
                        "uložené verze",
                        "uložených verzí"
                    )
                ),
                "Smazat historii",
            ),
            Self::All { items, histories } => (
                "Vysypat koš a historii smazaných poznámek?".to_owned(),
                format!(
                    "Natrvalo zmizí {} v koši a historie {}. Vrátit to nejde.",
                    plural(*items, "položka", "položky", "položek"),
                    plural(
                        *histories,
                        "smazané poznámky",
                        "smazaných poznámek",
                        "smazaných poznámek"
                    )
                ),
                "Vysypat",
            ),
        }
    }
}

/// Čas pro popisek (UTC → místní).
fn local_time(time: jiff::Timestamp) -> String {
    crate::clock::local(time)
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

impl Samar {
    /// Otevře pohled; verze ukazuje u poznámky, která byla aktivní.
    pub(super) fn open_deleted_view(&mut self) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if let Some(note) = workspace.note().map(|n| n.relative().to_owned()) {
            self.deleted.note = Some(note);
        }
        self.notice = workspace.open_deleted_view(&mut self.editor).err();
        self.settle_autosave();
        self.deleted_refresh();
    }

    /// Po smazání nebo obnově mimo pohled: znovu načte seznam, jen když je tab „Koš“ otevřený
    /// (výpis koše systému může trvat).
    pub(super) fn refresh_open_deleted_view(&mut self) {
        let open = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.tabs().index_of(crate::workspace::DELETED_VIEW).is_some());
        if open {
            self.deleted_refresh();
        }
    }

    fn deleted_refresh(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let vault = workspace.vault();
        let state = &mut self.deleted;
        (state.trashed, state.system_unavailable) =
            samar_core::deleted::list_bounded(vault, SYSTEM_TRASH_LIMIT);
        state.orphans = samar_core::history::orphans(vault);
        state.versions = state
            .note
            .as_deref()
            .map(|note| samar_core::history::snapshots(vault, note))
            .unwrap_or_default();
    }

    /// Cesty položek v koši, jak je pohled ukazuje (pro testy).
    #[cfg(test)]
    pub(crate) fn deleted_items(&self) -> Vec<String> {
        self.deleted
            .trashed
            .iter()
            .map(|item| item.path.clone())
            .collect()
    }

    pub(super) fn deleted_message(&mut self, message: DeletedMessage) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let vault = workspace.vault().clone();
        let state = &mut self.deleted;
        let mut restored = None;
        let result: Result<(), String> = match message {
            DeletedMessage::Refresh => Ok(()),
            DeletedMessage::CloseDiff => {
                state.diff = None;
                return;
            }
            DeletedMessage::ExpandDiff(start) => {
                if let Some(diff) = &mut state.diff {
                    diff.expanded.insert(start);
                }
                return;
            }
            DeletedMessage::Restore(index) => match state.trashed.get(index) {
                Some(item) => samar_core::deleted::restore(&vault, item).map(|path| {
                    restored = Some(path);
                }),
                None => Ok(()),
            },
            // Nevratné mazání se vždy zeptá; provede ho až `purge_confirmed`.
            DeletedMessage::Purge(index) => {
                let what = state.trashed.get(index).map(|item| Purge::Item {
                    path: item.path.clone(),
                    deleted: item.deleted,
                    is_dir: item.is_dir,
                });
                self.ask_purge(what);
                return;
            }
            DeletedMessage::Empty => {
                let what = Purge::All {
                    items: state.trashed.len(),
                    histories: state.orphans.len(),
                };
                self.ask_purge(Some(what));
                return;
            }
            DeletedMessage::ShowOrphan(index, version) => {
                if let Some(history) = state.orphans.get(index) {
                    let text = |i: usize| {
                        history
                            .versions
                            .get(i)
                            .and_then(|s| s.read().ok())
                            .unwrap_or_default()
                    };
                    let title = format!(
                        "{} · změny ve verzi {}",
                        history.path,
                        history.versions[version].time.strftime("%Y-%m-%d %H:%M")
                    );
                    state.diff = Some(DiffView::new(
                        title,
                        samar_core::history::diff(&text(version + 1), &text(version)),
                    ));
                }
                return;
            }
            DeletedMessage::RestoreOrphan(index) => match state.orphans.get(index) {
                Some(history) => match history.versions.first() {
                    Some(latest) => {
                        samar_core::history::restore_deleted(&vault, &history.path, latest)
                            .map(|path| restored = Some(path))
                    }
                    None => Ok(()),
                },
                None => Ok(()),
            },
            DeletedMessage::ForgetOrphan(index) => {
                let what = state.orphans.get(index).map(|history| Purge::History {
                    path: history.path.clone(),
                    versions: history.versions.len(),
                });
                self.ask_purge(what);
                return;
            }
            DeletedMessage::ShowVersion(index) => {
                if let (Some(note), Some(version)) = (&state.note, state.versions.get(index)) {
                    let old = version.read().unwrap_or_default();
                    let current =
                        std::fs::read_to_string(vault.root().join(note)).unwrap_or_default();
                    let title = format!(
                        "{note} · verze {} → aktuální text",
                        version.time.strftime("%Y-%m-%d %H:%M")
                    );
                    state.diff = Some(DiffView::new(
                        title,
                        samar_core::history::diff(&old, &current),
                    ));
                }
                return;
            }
            DeletedMessage::RestoreVersion(index) => {
                if let (Some(note), Some(version)) =
                    (state.note.clone(), state.versions.get(index).cloned())
                {
                    // Obnoví se v editoru jako jedna úprava (jde vrátit Ctrl+Z).
                    self.open_note(&note);
                    self.restore_snapshot(&version.file);
                }
                return;
            }
        };
        if let Err(error) = result {
            self.notice = Some(error);
        }
        if let Some(workspace) = &mut self.workspace {
            workspace.refresh_tree();
        }
        self.deleted_refresh();
        // Pohled zůstane otevřený (obnovuje se často víc položek); poznámka je ve stromu.
        if let Some(path) = restored {
            // Rámeček fokusu stromu nezůstane na řádku, kam se posunul po smazání (UX-62).
            self.tree_cursor_to_restored(&path);
            self.inform(format!("Obnoveno: {path}"));
        }
    }

    /// Otevře dotaz na nevratné smazání.
    fn ask_purge(&mut self, what: Option<Purge>) {
        let Some(what) = what else {
            return;
        };
        self.notice = None;
        self.prompt = Some(Prompt::ConfirmPurge(what));
        self.editor.set_suspended(true);
    }

    /// Potvrzené nevratné smazání z koše nebo historie.
    pub(super) fn purge_confirmed(&mut self, what: &Purge) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let vault = workspace.vault().clone();
        let state = &mut self.deleted;
        let result = match what {
            Purge::Item { path, deleted, .. } => state
                .trashed
                .iter()
                .find(|item| item.path == *path && item.deleted == *deleted)
                .map_or(Ok(()), |item| {
                    samar_core::deleted::purge(&vault, std::slice::from_ref(item))
                }),
            Purge::History { path, .. } => {
                state.diff = None;
                samar_core::history::forget(&vault, path)
            }
            Purge::All { .. } => {
                let trash = samar_core::deleted::purge(&vault, &state.trashed);
                let histories = state
                    .orphans
                    .iter()
                    .try_for_each(|h| samar_core::history::forget(&vault, &h.path));
                state.diff = None;
                trash.and(histories)
            }
        };
        self.notice = result.err();
        self.deleted_refresh();
    }

    /// Odkaz, který maže natrvalo: barva `error` a odstup od vratných akcí vedle.
    fn purge_link<'a>(&'a self, label: &str, message: DeletedMessage) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let link = button(
            text(label.to_owned())
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([2, 0])
        .on_press(Message::Deleted(message))
        .style(move |_, status| {
            let mut look = style::flat_button(&theme, false, status);
            look.text_color = style::color(theme.colors.error);
            look
        });
        container(link)
            .padding(iced::Padding::ZERO.left(PURGE_GAP))
            .into()
    }

    /// Obsah tabu „Koš“.
    pub(crate) fn deleted_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let state = &self.deleted;
        let msg = Message::Deleted;
        let gap = || Space::new().height(Length::Fixed(14.0));

        let mut header = row![
            self.label("Koš", colors.accent),
            self.label("a historie verzí", colors.muted),
            Space::new().width(Length::Fixed(16.0)),
            self.small_link("Obnovit seznam", false, msg(DeletedMessage::Refresh)),
        ]
        .spacing(14)
        .align_y(iced::Alignment::Center);
        if !state.trashed.is_empty() || !state.orphans.is_empty() {
            header = header.push(self.purge_link("Vysypat…", DeletedMessage::Empty));
        }

        let mut body = column![header].spacing(6);
        // Rozdíl je nahoře (UX-57): seznamy koše a verzí můžou být dlouhé.
        if let Some(diff) = &state.diff {
            body = body.push(gap()).push(self.diff_view(diff));
        }

        body = body.push(gap()).push(self.label("V koši", colors.accent));
        if state.system_unavailable {
            body = body.push(self.label(
                "Koš systému neodpověděl (asi nedostupný síťový disk), seznam ukazuje jen \
                 položky z koše vaultu. Zkus „Obnovit seznam“ později.",
                colors.warning,
            ));
        }
        if state.trashed.is_empty() {
            body = body.push(self.label("Koš vaultu je prázdný.", colors.muted));
        }
        for (index, item) in state.trashed.iter().enumerate() {
            let mut detail = Vec::new();
            if let Some(time) = item.deleted {
                detail.push(local_time(time));
            }
            detail.push(if item.in_system_trash() {
                "koš systému".to_owned()
            } else {
                ".samar/trash".to_owned()
            });
            if item.is_dir {
                detail.push("složka".to_owned());
            }
            body = body.push(
                row![
                    self.label(item.path.clone(), colors.fg),
                    self.label(detail.join(" · "), colors.muted),
                    self.small_link("Obnovit", false, msg(DeletedMessage::Restore(index))),
                    self.purge_link("Smazat natrvalo…", DeletedMessage::Purge(index)),
                ]
                .spacing(14)
                .align_y(iced::Alignment::Center),
            );
        }

        body = body
            .push(gap())
            .push(self.label("Historie smazaných poznámek", colors.accent));
        if state.orphans.is_empty() {
            body = body.push(self.label("Žádná.", colors.muted));
        }
        for (index, history) in state.orphans.iter().enumerate() {
            let newest = history
                .versions
                .first()
                .map(|s| s.time.strftime("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            let count = super::bars::plural(history.versions.len(), "verze", "verze", "verzí");
            body = body.push(
                row![
                    self.label(history.path.clone(), colors.fg),
                    self.label(format!("{count} · poslední {newest}"), colors.muted),
                    self.small_link("Rozdíl", false, msg(DeletedMessage::ShowOrphan(index, 0))),
                    self.small_link(
                        "Obnovit poslední verzi",
                        false,
                        msg(DeletedMessage::RestoreOrphan(index)),
                    ),
                    self.purge_link("Smazat historii…", DeletedMessage::ForgetOrphan(index)),
                ]
                .spacing(14)
                .align_y(iced::Alignment::Center),
            );
        }

        if let Some(note) = &state.note {
            body = body
                .push(gap())
                .push(self.label(format!("Verze poznámky {note}"), colors.accent));
            if state.versions.is_empty() {
                body = body.push(self.label("Poznámka zatím nemá uložené verze.", colors.muted));
            }
            for (index, version) in state.versions.iter().enumerate() {
                body = body.push(
                    row![
                        self.label(
                            version.time.strftime("%Y-%m-%d %H:%M:%S").to_string(),
                            colors.fg
                        ),
                        self.small_link(
                            "Rozdíl proti aktuální",
                            false,
                            msg(DeletedMessage::ShowVersion(index)),
                        ),
                        self.small_link(
                            "Obnovit",
                            false,
                            msg(DeletedMessage::RestoreVersion(index))
                        ),
                    ]
                    .spacing(14)
                    .align_y(iced::Alignment::Center),
                );
            }
        }

        // Prázdný koš (ani historie smazaných, ani rozdíl): v tématu s ilustracemi (UFO) pod
        // textem mimozemšťan u koše, jen když se do volného místa vejde.
        let art = (state.trashed.is_empty()
            && state.orphans.is_empty()
            && state.diff.is_none()
            && state.versions.is_empty())
        .then(|| {
            self.placed(
                ArtSlot::EmptyTrash,
                Fit::Natural(1.0),
                iced::alignment::Horizontal::Center,
            )
        })
        .flatten();
        let list = scrollable(body.padding([0, 4]).width(Length::Fill))
            .id(deleted_scroll_id())
            .width(Length::Fill)
            .height(if art.is_some() {
                Length::Shrink
            } else {
                Length::Fill
            });
        let content: Element<'_, Message> = if art.is_some() {
            column![list, Space::new().height(24), self.spare_art(art, None)].into()
        } else {
            list.into()
        };
        container(content)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Rozdíl verzí se sbalenými úseky beze změn a počtem přidaných a odebraných řádků (UX-57).
    fn diff_view(&self, diff: &DiffView) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let msg = Message::Deleted;
        let (added, removed) = samar_core::history::diff_stats(&diff.lines);
        let mut head = row![self.label(diff.title.clone(), colors.accent)]
            .spacing(14)
            .align_y(iced::Alignment::Center);
        if added + removed > 0 {
            head = head
                .push(self.label(format!("+{added}"), colors.accent))
                .push(self.label(format!("−{removed}"), colors.error));
        }
        head = head.push(self.small_link("Zavřít rozdíl", false, msg(DeletedMessage::CloseDiff)));
        let mut lines = column![].spacing(0);
        if added + removed == 0 {
            lines = lines.push(self.label("Beze změn.", colors.muted));
        }
        let mono = |content: String, color| {
            text(content)
                .font(iced::Font::MONOSPACE)
                .size(self.theme.font.size)
                .color(style::color(color))
        };
        for row in samar_core::history::fold_diff(&diff.lines, DIFF_CONTEXT, &diff.expanded) {
            match row {
                DiffRow::Line(index) => {
                    let (sign, content, color) = match &diff.lines[index] {
                        DiffLine::Same(l) => ("  ", l, colors.muted),
                        DiffLine::Added(l) => ("+ ", l, colors.accent),
                        DiffLine::Removed(l) => ("− ", l, colors.error),
                    };
                    lines = lines.push(mono(format!("{sign}{content}"), color));
                }
                DiffRow::Folded { start, count } => {
                    let label = format!(
                        "  … {} beze změn (rozbalit)",
                        super::bars::plural(count, "řádek", "řádky", "řádků")
                    );
                    lines = lines.push(self.small_link(
                        &label,
                        false,
                        msg(DeletedMessage::ExpandDiff(start)),
                    ));
                }
            }
        }
        column![head, container(lines).padding([6, 10])]
            .spacing(6)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::PromptEnter;
    use crate::app::tests::{app, vault_dir};
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};

    /// Vault s jednou položkou v `.samar/trash` a s historií smazané poznámky.
    fn open() -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", "A"), (".samar/trash/stará.md", "text")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let vault = app.workspace.as_ref().unwrap().vault().clone();
        samar_core::history::record(
            &vault,
            "pryč.md",
            None,
            "verze",
            crate::clock::now(),
            samar_core::history::HistorySettings::default(),
        )
        .unwrap();
        let _ = app.update(Message::OpenDeletedView);
        // Koš systému do testu nepatří: položka se bere z koše vaultu.
        app.deleted.trashed.retain(|item| !item.in_system_trash());
        assert_eq!(app.deleted.trashed.len(), 1);
        assert_eq!(app.deleted.orphans.len(), 1);
        (dir, app)
    }

    fn enter(app: &mut Samar) {
        let _ = app.update(Message::KeyPressed {
            key: Key::Named(Named::Enter),
            modifiers: Modifiers::empty(),
            handled: false,
        });
    }

    #[test]
    fn deleting_for_good_asks_with_the_name_and_enter_cancels() {
        for message in [
            DeletedMessage::Purge(0),
            DeletedMessage::ForgetOrphan(0),
            DeletedMessage::Empty,
        ] {
            let (dir, mut app) = open();
            let trashed = dir.path().join(".samar/trash/stará.md");
            let _ = app.update(Message::Deleted(message.clone()));
            assert_eq!(app.prompt_enter(), Some(PromptEnter::Cancel), "{message:?}");
            enter(&mut app);
            assert!(app.prompt.is_none(), "{message:?}");
            assert!(trashed.exists() && app.deleted.orphans.len() == 1);
        }
        let (_dir, mut app) = open();
        let _ = app.update(Message::Deleted(DeletedMessage::Purge(0)));
        let Some(Prompt::ConfirmPurge(what)) = &app.prompt else {
            panic!("dotaz není otevřený");
        };
        assert_eq!(what.question().0, "Smazat „stará.md“ natrvalo?");
    }

    #[test]
    fn a_confirmed_question_deletes_only_what_it_named() {
        let (dir, mut app) = open();
        let trashed = dir.path().join(".samar/trash/stará.md");
        let _ = app.update(Message::Deleted(DeletedMessage::Purge(0)));
        let _ = app.update(Message::PromptSubmit);
        assert!(!trashed.exists());
        assert_eq!(app.deleted.orphans.len(), 1, "historie zůstala");
        let _ = app.update(Message::Deleted(DeletedMessage::ForgetOrphan(0)));
        let _ = app.update(Message::PromptSubmit);
        assert!(app.deleted.orphans.is_empty());
        assert!(app.prompt.is_none() && app.notice.is_none());
    }
}
