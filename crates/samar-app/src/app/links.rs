//! Sledování odkazů: klik v režimu čtení a Ctrl+klik otevřou cíl (v novém tabu), případně
//! skočí na nadpis nebo blok. Cíl se rozpoznává v indexu na pozadí, odpověď přijde jako událost.

use std::collections::HashMap;

use samar_index::{Answer, Lookup};

use super::Samar;
use crate::editor_view::LinkRequest;

/// Na co se čeká z indexu.
#[derive(Debug)]
pub(super) enum Pending {
    /// Rozpoznání cíle odkazu, který uživatel otevřel.
    Follow {
        new_tab: bool,
        heading: Option<String>,
        block: Option<String>,
    },
    /// Nabídka doplňování `[[`.
    Complete,
}

/// Otevřené dotazy do indexu podle čísla; odpověď se spáruje podle `id`.
#[derive(Debug, Default)]
pub(super) struct Lookups {
    next: u64,
    pending: HashMap<u64, Pending>,
}

impl Samar {
    /// Vyšle dotaz do indexu a zapamatuje si, co s odpovědí. Vrací jeho číslo, když index běží.
    pub(super) fn ask_index(&mut self, lookup: Lookup, pending: Pending) -> Option<u64> {
        let indexer = self.indexer.as_ref()?;
        self.lookups.next += 1;
        let id = self.lookups.next;
        self.lookups.pending.insert(id, pending);
        indexer.lookup(id, lookup);
        Some(id)
    }

    /// Otevře cíl odkazu, na který uživatel kliknul.
    pub(super) fn follow_link(&mut self, request: LinkRequest) {
        let LinkRequest { link, new_tab } = request;
        if link.target.is_empty() {
            // `[[#Nadpis]]`: odkaz v rámci stejné poznámky.
            self.jump_to_fragment(link.heading.as_deref(), link.block.as_deref());
            return;
        }
        let pending = Pending::Follow {
            new_tab,
            heading: link.heading,
            block: link.block,
        };
        if self
            .ask_index(Lookup::Resolve(link.target), pending)
            .is_none()
        {
            self.notice = Some("Index vaultu neběží, odkaz nejde otevřít.".into());
        }
    }

    /// Zpracuje odpověď indexu, která patří některému z čekajících dotazů.
    pub(super) fn index_answered(&mut self, id: u64, answer: Result<Answer, String>) {
        let Some(pending) = self.lookups.pending.remove(&id) else {
            return;
        };
        let answer = match answer {
            Ok(answer) => answer,
            Err(error) => {
                self.notice = Some(error);
                return;
            }
        };
        if matches!(pending, Pending::Complete) {
            self.completion_answered(id, answer);
            return;
        }
        let (
            Pending::Follow {
                new_tab,
                heading,
                block,
            },
            Answer::Resolved(path),
        ) = (pending, answer)
        else {
            return;
        };
        match path {
            Some(path) => {
                if new_tab {
                    self.open_note_in_new_tab(&path);
                } else {
                    self.open_note(&path);
                }
                self.jump_to_fragment(heading.as_deref(), block.as_deref());
            }
            None => self.notice = Some("Cíl odkazu v tomto vaultu neexistuje.".into()),
        }
    }

    fn jump_to_fragment(&mut self, heading: Option<&str>, block: Option<&str>) {
        if (heading.is_some() || block.is_some()) && !self.editor.goto_fragment(heading, block) {
            self.notice = Some("Nadpis nebo blok z odkazu v poznámce není.".into());
        }
    }
}
