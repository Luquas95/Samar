//! Pohled „Smazané a historie“ (#225): koš vaultu (systémový i `.samar/trash`), historie
//! smazaných poznámek a verze poslední otevřené poznámky. Položky jde obnovit, smazat natrvalo
//! a u verzí ukázat rozdíl.

use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Element, Length};
use samar_core::deleted::Trashed;
use samar_core::history::{DiffLine, NoteHistory, Snapshot};

use super::{Message, Samar};
use crate::style;

/// Jak dlouho pohled čeká na koš systému (UX-51): výpis prochází všechny připojené disky
/// a nedostupný síťový disk by jinak zastavil okno.
const SYSTEM_TRASH_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Stav pohledu.
#[derive(Debug, Default)]
pub(crate) struct DeletedState {
    trashed: Vec<Trashed>,
    orphans: Vec<NoteHistory>,
    /// Poznámka, jejíž verze pohled ukazuje (aktivní při otevření pohledu).
    note: Option<String>,
    versions: Vec<Snapshot>,
    /// Nadpis a řádky zobrazeného rozdílu.
    diff: Option<(String, Vec<DiffLine>)>,
    /// První klik na „Vysypat“ jen žádá potvrzení.
    confirm_empty: bool,
    /// Koš systému při posledním načtení neodpověděl včas (nedostupný síťový disk).
    system_unavailable: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum DeletedMessage {
    Refresh,
    Restore(usize),
    Purge(usize),
    Empty,
    CancelEmpty,
    /// Rozdíl verze `.1` smazané poznámky `.0` proti předchozí verzi.
    ShowOrphan(usize, usize),
    RestoreOrphan(usize),
    ForgetOrphan(usize),
    /// Rozdíl verze proti aktuálnímu textu poznámky.
    ShowVersion(usize),
    RestoreVersion(usize),
    CloseDiff,
}

/// Čas pro popisek (UTC → místní).
fn local_time(time: chrono::DateTime<chrono::Utc>) -> String {
    time.with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M")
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

    /// Po smazání nebo obnově mimo pohled: znovu načte seznam, jen když je tab „Smazané
    /// a historie“ otevřený (výpis koše systému může trvat).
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
        state.confirm_empty = false;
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
            DeletedMessage::CancelEmpty => {
                state.confirm_empty = false;
                return;
            }
            DeletedMessage::Restore(index) => match state.trashed.get(index) {
                Some(item) => samar_core::deleted::restore(&vault, item).map(|path| {
                    restored = Some(path);
                }),
                None => Ok(()),
            },
            DeletedMessage::Purge(index) => match state.trashed.get(index) {
                Some(item) => samar_core::deleted::purge(&vault, std::slice::from_ref(item)),
                None => Ok(()),
            },
            DeletedMessage::Empty if !state.confirm_empty => {
                state.confirm_empty = true;
                return;
            }
            DeletedMessage::Empty => {
                let trash = samar_core::deleted::purge(&vault, &state.trashed);
                let histories = state
                    .orphans
                    .iter()
                    .try_for_each(|h| samar_core::history::forget(&vault, &h.path));
                state.diff = None;
                trash.and(histories)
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
                        history.versions[version].time.format("%Y-%m-%d %H:%M")
                    );
                    state.diff = Some((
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
            DeletedMessage::ForgetOrphan(index) => match state.orphans.get(index) {
                Some(history) => {
                    state.diff = None;
                    samar_core::history::forget(&vault, &history.path)
                }
                None => Ok(()),
            },
            DeletedMessage::ShowVersion(index) => {
                if let (Some(note), Some(version)) = (&state.note, state.versions.get(index)) {
                    let old = version.read().unwrap_or_default();
                    let current =
                        std::fs::read_to_string(vault.root().join(note)).unwrap_or_default();
                    let title = format!(
                        "{note} · verze {} → aktuální text",
                        version.time.format("%Y-%m-%d %H:%M")
                    );
                    state.diff = Some((title, samar_core::history::diff(&old, &current)));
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
            self.inform(format!("Obnoveno: {path}"));
        }
    }

    /// Obsah tabu „Smazané a historie“.
    pub(crate) fn deleted_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let state = &self.deleted;
        let msg = Message::Deleted;
        let gap = || Space::new().height(Length::Fixed(14.0));

        let mut header = row![
            self.label("Smazané a historie", colors.accent),
            Space::new().width(Length::Fixed(16.0)),
            self.small_link("Obnovit seznam", false, msg(DeletedMessage::Refresh)),
        ]
        .spacing(14)
        .align_y(iced::Alignment::Center);
        if !state.trashed.is_empty() || !state.orphans.is_empty() {
            header = if state.confirm_empty {
                header
                    .push(self.label(
                        "Smazat natrvalo vše v koši i historii smazaných poznámek?",
                        colors.warning,
                    ))
                    .push(self.small_link("Ano, vysypat", true, msg(DeletedMessage::Empty)))
                    .push(self.small_link("Zpět", false, msg(DeletedMessage::CancelEmpty)))
            } else {
                header.push(self.small_link("Vysypat…", false, msg(DeletedMessage::Empty)))
            };
        }

        let mut body = column![header].spacing(6);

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
                    self.small_link("Smazat natrvalo", false, msg(DeletedMessage::Purge(index))),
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
                .map(|s| s.time.format("%Y-%m-%d %H:%M").to_string())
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
                    self.small_link(
                        "Smazat historii",
                        false,
                        msg(DeletedMessage::ForgetOrphan(index)),
                    ),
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
                            version.time.format("%Y-%m-%d %H:%M:%S").to_string(),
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

        if let Some((title, lines)) = &state.diff {
            body = body.push(gap()).push(
                row![
                    self.label(title.clone(), colors.accent),
                    self.small_link("Zavřít rozdíl", false, msg(DeletedMessage::CloseDiff)),
                ]
                .spacing(14),
            );
            let mut diff = column![].spacing(0);
            let changed = lines.iter().any(|l| !matches!(l, DiffLine::Same(_)));
            if !changed {
                diff = diff.push(self.label("Beze změn.", colors.muted));
            }
            for line in lines {
                let (sign, content, color) = match line {
                    DiffLine::Same(l) => ("  ", l, colors.muted),
                    DiffLine::Added(l) => ("+ ", l, colors.accent),
                    DiffLine::Removed(l) => ("− ", l, colors.error),
                };
                diff = diff.push(
                    text(format!("{sign}{content}"))
                        .font(iced::Font::MONOSPACE)
                        .size(self.theme.font.size)
                        .color(style::color(color)),
                );
            }
            body = body.push(container(diff).padding([6, 10]));
        }

        container(scrollable(body.padding([0, 4])).height(Length::Fill))
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
