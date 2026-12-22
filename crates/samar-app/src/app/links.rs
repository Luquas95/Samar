//! Sledování odkazů: klik v režimu čtení a Ctrl+klik otevřou cíl (v novém tabu), případně
//! skočí na nadpis nebo blok. Cíl se rozpoznává v indexu na pozadí, odpověď přijde jako událost.

use std::collections::HashMap;

use samar_index::{Answer, Lookup};

use super::Samar;
use crate::editor_view::{EmbedQuery, Embedded, LinkRequest};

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
    /// Obsah embedu poznámky v editoru.
    Embed(EmbedQuery),
    /// Obsah náhledu odkazu po najetí myší.
    Preview,
    /// Jedna část pravého panelu s odkazy.
    Panel(super::panel::Part),
    /// Tagy vaultu a poznámky vybraného tagu (panel tagů).
    Tags,
    TagFiles,
    /// Úkoly vaultu (závislosti, pohledy na úkoly).
    Tasks,
    /// Stránky vaultu pro skripty.
    Pages,
    /// Poznámky a odkazy pro graf.
    GraphPages,
    GraphLinks,
    /// Data widgetů plochy Domů: nedávné poznámky, úryvek poznámky, graf okolí.
    HomeRecent,
    HomeExcerpt,
    HomeGraphPages,
    HomeGraphLinks,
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
        let LinkRequest {
            link,
            new_tab,
            source,
        } = request;
        // Odkaz mimo vault a soubor, který Samar nezobrazí, otevře systém (#215). Sem se
        // dostane jen klik nebo příkaz uživatele, nikdy obsah poznámky sám.
        if samar_md::is_external(&link.target) {
            match crate::system::open_url(&link.target) {
                Ok(()) => self.inform(format!("Otevřeno v systému: {}", link.target)),
                Err(error) => self.notice = Some(error),
            }
            return;
        }
        if crate::system::is_foreign_file(&link.target) {
            self.open_foreign_file(&link.target);
            return;
        }
        if link.target.is_empty() {
            // `[[#Nadpis]]`: odkaz v rámci stejné poznámky; v panelu embedu v rámci vložené.
            if !source.is_empty() {
                if new_tab {
                    self.open_note_in_new_tab(&source);
                } else {
                    self.open_note(&source);
                }
            }
            self.jump_to_fragment(link.heading.as_deref(), link.block.as_deref());
            return;
        }
        let pending = Pending::Follow {
            new_tab,
            heading: link.heading,
            block: link.block,
        };
        // Odkaz v panelu embedu se hledá od vložené poznámky.
        let from = if source.is_empty() {
            self.open_note_path()
        } else {
            source
        };
        let lookup = Lookup::Resolve {
            from,
            target: link.target,
        };
        if self.ask_index(lookup, pending).is_none() {
            self.notice = Some("Index vaultu neběží, odkaz nejde otevřít.".into());
        }
    }

    /// Soubor ve vaultu, který Samar nezobrazí (obrázek, archiv, dokument kanceláře…): otevře
    /// ho výchozí aplikace systému. Spustitelné soubory odmítne.
    pub(super) fn open_foreign_file(&mut self, target: &str) {
        let Some(path) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.vault().find_file(target))
        else {
            self.notice = Some("Cíl odkazu v tomto vaultu neexistuje.".into());
            return;
        };
        match crate::system::open_file(&path) {
            Ok(()) => self.inform(format!("Otevřeno v systému: {target}")),
            Err(error) => self.notice = Some(error),
        }
    }

    /// Poznámky se změnily: obsah embedů se načte znovu, dosavadní zůstává vidět.
    pub(super) fn reload_embeds(&mut self) {
        self.editor.refresh_embeds();
        self.request_embeds();
    }

    /// Zeptá se indexu na obsah embedů poznámek, které editor ještě nezná.
    pub(super) fn request_embeds(&mut self) {
        let open = self.open_note_path();
        for query in self.editor.wanted_embeds() {
            // Embed uvnitř vložené poznámky se hledá od ní (#271).
            let from = if query.from.is_empty() {
                open.clone()
            } else {
                query.from.clone()
            };
            let lookup = Lookup::Excerpt {
                from,
                target: query.key.target.clone(),
                heading: query.key.heading.clone(),
                block: query.key.block.clone(),
            };
            self.ask_index(lookup, Pending::Embed(query));
        }
    }

    /// Cesta otevřené poznámky ve vaultu (prázdná bez poznámky).
    fn open_note_path(&self) -> String {
        self.workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned())
            .unwrap_or_default()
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
        let pending = match pending {
            Pending::Complete => return self.completion_answered(id, answer),
            Pending::Preview => return self.preview_answered(id, answer),
            Pending::Panel(part) => return self.panel_answered(part, id, answer),
            Pending::Tags | Pending::TagFiles => return self.tags_answered(id, answer),
            Pending::Tasks => return self.tasks_answered(id, answer),
            Pending::Pages => return self.pages_answered(id, answer),
            Pending::GraphPages | Pending::GraphLinks => return self.graph_answered(id, answer),
            Pending::HomeRecent
            | Pending::HomeExcerpt
            | Pending::HomeGraphPages
            | Pending::HomeGraphLinks => return self.home_answered(id, answer),
            Pending::Embed(query) => {
                if let Answer::Excerpt(excerpt) = answer {
                    self.editor.set_embed(
                        query,
                        excerpt.map(|e| Embedded {
                            path: e.path,
                            title: e.title,
                            text: e.text,
                            fragment_missing: e.fragment_missing,
                            line: e.line,
                        }),
                    );
                    // Náhled embedu může obsahovat další embedy (#271): načtou se hned.
                    self.request_embeds();
                }
                return;
            }
            follow @ Pending::Follow { .. } => follow,
        };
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
