//! Pravý panel: zpětné odkazy, nepropojené zmínky a odchozí odkazy otevřené poznámky.
//! Data dodává index na pozadí; panel se obnoví při změně poznámky a po každé změně indexu.

use iced::widget::{Id, column, container, row, scrollable};
use iced::{Element, Length, Padding, Task};
use samar_index::{Answer, Backlink, Lookup, Mention, OutgoingLink};

use super::bars::PanelTab;
use super::links::Pending;
use super::{Message, Samar};
use crate::art::Fit;
use crate::style;
use samar_theme::ArtSlot;

/// Posuvná část pravého panelu: klávesnice k ní odroluje řádek s fokusem (UX-04).
pub(crate) fn panel_scroll_id() -> Id {
    Id::new("panel-scroll")
}

/// Pořadí záložek panelu (šipky vlevo a vpravo mezi nimi přepínají).
const TABS: [(PanelTab, &str, &str); 5] = [
    (
        PanelTab::Links,
        "Odkazy",
        "Zpětné a odchozí odkazy a nepropojené zmínky poznámky",
    ),
    (
        PanelTab::Outline,
        "Osnova",
        "Nadpisy poznámky; kliknutí skočí na nadpis",
    ),
    (
        PanelTab::Properties,
        "Vlastnosti",
        "Vlastnosti poznámky (frontmatter)",
    ),
    (PanelTab::Tags, "Tagy", "Tagy ve vaultu s počty poznámek"),
    (
        PanelTab::Calendar,
        "Kalendář",
        "Kalendář s denními poznámkami",
    ),
];

/// Nejvíc nepropojených zmínek v panelu.
const MENTION_LIMIT: usize = 50;

/// Která část panelu čeká na odpověď.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Backlinks,
    Mentions,
    Outgoing,
}

/// Obsah panelu pro jednu poznámku.
#[derive(Debug, Default)]
pub(super) struct Panel {
    /// Poznámka, ke které data patří.
    path: String,
    /// Čísla dotazů, na jejichž odpověď se čeká (zpětné odkazy, zmínky, odchozí).
    requests: [u64; 3],
    backlinks: Vec<Backlink>,
    mentions: Vec<Mention>,
    outgoing: Vec<OutgoingLink>,
}

impl Samar {
    /// Znovu se zeptá indexu na odkazy aktivní poznámky; bez poznámky panel vyprázdní.
    pub(super) fn refresh_panel(&mut self) {
        let Some(path) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned())
        else {
            self.panel = Panel::default();
            return;
        };
        if self.panel.path != path {
            // Jiná poznámka: staré řádky nemají zůstat vidět, dokud nepřijdou nové.
            self.panel = Panel {
                path: path.clone(),
                ..Panel::default()
            };
        }
        let asks = [
            (Part::Backlinks, Lookup::Backlinks(path.clone())),
            (
                Part::Mentions,
                Lookup::Mentions {
                    path: path.clone(),
                    limit: MENTION_LIMIT,
                },
            ),
            (Part::Outgoing, Lookup::Outgoing(path)),
        ];
        for (part, lookup) in asks {
            if let Some(id) = self.ask_index(lookup, Pending::Panel(part)) {
                self.panel.requests[part as usize] = id;
            }
        }
        self.refresh_tags();
    }

    pub(super) fn panel_answered(&mut self, part: Part, id: u64, answer: Answer) {
        if self.panel.requests[part as usize] != id {
            return;
        }
        match (part, answer) {
            (Part::Backlinks, Answer::Backlinks(links)) => self.panel.backlinks = links,
            (Part::Mentions, Answer::Mentions(mentions)) => self.panel.mentions = mentions,
            (Part::Outgoing, Answer::Outgoing(mut links)) => {
                // Index vynechává složku šablon (a `[index] exclude`): odkaz na takovou
                // poznámku zadaný celou cestou (`[[Šablony/kniha]]`) není neexistující.
                if let Some(workspace) = &self.workspace {
                    let vault = workspace.vault();
                    for link in links.iter_mut().filter(|link| link.resolved.is_none()) {
                        let target = link.target.trim();
                        if target.is_empty() {
                            continue;
                        }
                        let note = if target.to_lowercase().ends_with(".md") {
                            target.to_owned()
                        } else {
                            format!("{target}.md")
                        };
                        if vault.resolve(&note).is_ok_and(|path| path.is_file()) {
                            link.resolved = Some(note);
                        }
                    }
                }
                // Neexistující cíle editor kreslí tlumeně (UX-10).
                let missing = links
                    .iter()
                    .filter(|link| link.resolved.is_none() && link.kind != "embed")
                    .map(|link| link.target.trim().to_lowercase())
                    .collect();
                self.editor.set_missing_links(missing);
                self.panel.outgoing = links;
            }
            _ => {}
        }
    }

    /// Obsah pravého panelu.
    pub(crate) fn right_panel(&self) -> Element<'_, Message> {
        // Záložky vypnutých modulů (osnova, vlastnosti, tagy) se neukazují.
        let mut tabs = row![].spacing(10);
        for (tab, name, tip) in TABS {
            if self.panel_tab_enabled(tab) {
                tabs = tabs.push(self.with_tip(
                    self.link_small(name, self.panel_tab == tab, Message::PanelTab(tab)),
                    tip.to_owned(),
                ));
            }
        }
        // Tab Úkoly, Graf nebo Domů nejsou poznámka: odkazy, osnova a vlastnosti poslední
        // otevřené poznámky by tu byly zastaralé.
        let view_active = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.tabs().active_path())
            .is_none_or(|path| path.is_empty() || crate::workspace::is_view(path));
        // Dokument (kresba, PDF, plátno) poznámka není a vlastnosti nemá (UX-33).
        let document_active = !view_active
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.note().is_none());
        let content = match self.panel_tab {
            PanelTab::Links | PanelTab::Outline | PanelTab::Properties if view_active => {
                self.label("Aktivní tab není poznámka.", self.theme.colors.muted)
            }
            PanelTab::Outline | PanelTab::Properties if document_active => self.label(
                "Tento soubor není poznámka, osnovu ani vlastnosti nemá.",
                self.theme.colors.muted,
            ),
            PanelTab::Links => self.links_panel(),
            PanelTab::Outline => self.outline_view(),
            PanelTab::Properties => self.properties_view(),
            PanelTab::Tags => self.tags_view(),
            PanelTab::Calendar => self.daily_calendar_view(),
        };
        let theme = self.theme.clone();
        let base = self.theme();
        // U poznámky může být pod obsahem ilustrace tématu (UFO), jen ve volném místě: obsah
        // dostane místo první, obrázek se ukáže, jen když se do zbytku vejde.
        let art = (!view_active && !document_active)
            .then(|| {
                self.placed(
                    ArtSlot::SidePanel,
                    Fit::Natural(0.75),
                    iced::alignment::Horizontal::Right,
                )
            })
            .flatten();
        // Pod obsahem ilustrace a hvězdy tématu, jen ve volném místě.
        let spare = self.panel_spare(art);
        let list = scrollable(content)
            .id(panel_scroll_id())
            .width(Length::Fill)
            .height(if spare.is_some() {
                Length::Shrink
            } else {
                Length::Fill
            })
            .style(move |_, status| style::scroll(&theme, &base, status));
        let panel = column![
            container(tabs.wrap().vertical_spacing(2.0)).padding(Padding {
                bottom: 8.0,
                ..Padding::ZERO
            }),
            list,
        ]
        .push(spare);
        self.padded_panel(panel)
    }

    /// Zpětné odkazy, nepropojené zmínky a odchozí odkazy otevřené poznámky.
    fn links_panel(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        if self.panel.path.is_empty() {
            return self.label("Žádná poznámka", colors.muted);
        }
        let mut body = column![].spacing(2);
        // Pořadové číslo položky, na kterou se dá přejít klávesnicí (`panel_items`).
        let mut item = 0;
        let mut next = || {
            item += 1;
            item - 1
        };

        body = body.push(self.section("Zpětné odkazy", self.panel.backlinks.len()));
        for (path, count) in grouped(&self.panel.backlinks) {
            let label = if count > 1 {
                format!("{} ({count})", note_name(&path))
            } else {
                note_name(&path).to_owned()
            };
            body = body.push(self.panel_focus_frame(self.row(label, Some(path)), next()));
        }

        body = body.push(self.section("Nepropojené zmínky", self.panel.mentions.len()));
        for mention in &self.panel.mentions {
            body = body.push(self.panel_focus_frame(
                self.row(
                    note_name(&mention.path).to_owned(),
                    Some(mention.path.clone()),
                ),
                next(),
            ));
            body = body.push(self.label(mention.snippet.clone(), colors.muted));
        }

        body = body.push(self.section("Odchozí odkazy", self.panel.outgoing.len()));
        for link in &self.panel.outgoing {
            let mut label = link.target.clone();
            if let Some(heading) = &link.heading {
                label = format!("{label}#{heading}");
            } else if let Some(block) = &link.block {
                label = format!("{label}#^{block}");
            }
            if label.is_empty() {
                label = "(tato poznámka)".to_owned();
            }
            match &link.resolved {
                Some(path) if link.attachment => {
                    body = body.push(self.panel_focus_frame(
                        self.link(label, false, Message::OpenAttachment(path.clone())),
                        next(),
                    ));
                }
                Some(path) => {
                    body = body
                        .push(self.panel_focus_frame(self.row(label, Some(path.clone())), next()));
                }
                None => {
                    body = body.push(self.label(format!("{label} (neexistuje)"), colors.warning))
                }
            }
        }

        body.into()
    }

    fn section(&self, title: &str, count: usize) -> Element<'_, Message> {
        container(self.label(format!("{title} · {count}"), self.theme.colors.accent))
            .padding([8, 0])
            .into()
    }

    fn row(&self, label: String, target: Option<String>) -> Element<'_, Message> {
        match target {
            Some(path) => self.link(label, false, Message::OpenNote(path)),
            None => self.label(label, self.theme.colors.muted),
        }
    }

    /// Má pravý panel klávesnici (Shift+F6, UX-04)? Jen dokud ji nevzal editor ani nic nad ním.
    pub(crate) fn panel_has_focus(&self) -> bool {
        self.panel_cursor.is_some()
            && self.side_panel_shown(super::Area::RightPanel)
            && self.editor.is_suspended()
            && self.prompt.is_none()
            && self.overlay.is_none()
            && self.menu.is_none()
            && self.editor_menu.is_none()
            && self.settings.is_none()
            && self.find.is_none()
    }

    /// Přesune klávesnici do pravého panelu na první položku.
    pub(super) fn focus_panel(&mut self) {
        self.panel_cursor = Some(0);
        self.tree_focus = false;
        self.editor.set_suspended(true);
    }

    /// Položka panelu s fokusem klávesnice je orámovaná barvou zvýraznění (jako ve stromu).
    pub(crate) fn panel_focus_frame<'a>(
        &self,
        content: Element<'a, Message>,
        index: usize,
    ) -> Element<'a, Message> {
        if !self.panel_has_focus() || self.panel_cursor != Some(index) {
            return content;
        }
        let accent = style::color(self.theme.colors.accent);
        container(content)
            .style(move |_| container::Style {
                border: iced::Border {
                    color: accent,
                    width: 1.0,
                    radius: 2.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Co udělají položky aktivní záložky panelu v pořadí zobrazení (cíle Enteru). Záložky
    /// bez seznamu (vlastnosti, tagy, kalendář) nemají nic.
    pub(crate) fn panel_items(&self) -> Vec<Message> {
        let view_active = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.tabs().active_path())
            .is_none_or(|path| path.is_empty() || crate::workspace::is_view(path));
        let note = !view_active
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.note().is_some());
        match self.panel_tab {
            PanelTab::Links if !view_active && !self.panel.path.is_empty() => {
                let backlinks = grouped(&self.panel.backlinks)
                    .into_iter()
                    .map(|(path, _)| Message::OpenNote(path));
                let mentions = self
                    .panel
                    .mentions
                    .iter()
                    .map(|mention| Message::OpenNote(mention.path.clone()));
                let outgoing = self.panel.outgoing.iter().filter_map(|link| {
                    let path = link.resolved.clone()?;
                    Some(if link.attachment {
                        Message::OpenAttachment(path)
                    } else {
                        Message::OpenNote(path)
                    })
                });
                backlinks.chain(mentions).chain(outgoing).collect()
            }
            PanelTab::Outline if note => self
                .editor
                .outline()
                .into_iter()
                .map(|(line, _, _)| Message::GotoLine(line))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Klávesa v pravém panelu (UX-04): šipky nahoru a dolů, Home a End posouvají fokus po
    /// položkách, vlevo a vpravo přepínají záložky, Enter položku otevře a vrátí klávesnici
    /// editoru, Escape a Tab ji vrátí hned. `None` = klávesa panelu nepatří.
    pub(super) fn panel_key(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<Task<Message>> {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;
        if !self.panel_has_focus() || modifiers.alt() || modifiers.command() {
            return None;
        }
        let Key::Named(named) = key else {
            return None;
        };
        let items = self.panel_items();
        let at = self.panel_cursor.unwrap_or(0);
        let last = items.len().saturating_sub(1);
        let moved = match named {
            Named::ArrowUp => Some(at.saturating_sub(1)),
            Named::ArrowDown => Some((at + 1).min(last)),
            Named::Home => Some(0),
            Named::End => Some(last),
            _ => None,
        };
        if let Some(index) = moved {
            self.panel_cursor = Some(index);
            // Poměrná poloha položky drží řádek ve viditelné části panelu.
            let fraction = index as f32 / last.max(1) as f32;
            return Some(iced::widget::operation::snap_to(
                panel_scroll_id(),
                iced::widget::operation::RelativeOffset {
                    x: None,
                    y: Some(fraction),
                },
            ));
        }
        match named {
            Named::ArrowLeft | Named::ArrowRight => {
                let enabled: Vec<PanelTab> = TABS
                    .iter()
                    .map(|(tab, ..)| *tab)
                    .filter(|tab| self.panel_tab_enabled(*tab))
                    .collect();
                let current = enabled
                    .iter()
                    .position(|tab| *tab == self.panel_tab)
                    .unwrap_or(0);
                let next = if *named == Named::ArrowRight {
                    (current + 1) % enabled.len().max(1)
                } else {
                    (current + enabled.len().max(1) - 1) % enabled.len().max(1)
                };
                if let Some(tab) = enabled.get(next).copied() {
                    let task = self.update(Message::PanelTab(tab));
                    self.panel_cursor = Some(0);
                    return Some(task);
                }
            }
            Named::Enter => {
                let message = items.get(at).cloned()?;
                self.leave_panel();
                return Some(self.update(message));
            }
            Named::Escape | Named::Tab => self.leave_panel(),
            _ => return None,
        }
        Some(Task::none())
    }

    /// Vrátí klávesnici z panelu editoru.
    pub(super) fn leave_panel(&mut self) {
        self.panel_cursor = None;
        self.editor.request_focus();
    }

    fn padded_panel<'a>(&self, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        container(content)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Zpětné odkazy po poznámkách: cesta a počet odkazů z ní.
fn grouped(backlinks: &[Backlink]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for link in backlinks {
        match out.last_mut() {
            Some((path, count)) if *path == link.path => *count += 1,
            _ => out.push((link.path.clone(), 1)),
        }
    }
    out
}

fn note_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backlink(path: &str) -> Backlink {
        Backlink {
            path: path.into(),
            kind: "wiki".into(),
            pos: 0,
            heading: None,
            block: None,
        }
    }

    #[test]
    fn backlinks_are_grouped_by_note() {
        let links = [backlink("A.md"), backlink("A.md"), backlink("B/C.md")];
        assert_eq!(
            grouped(&links),
            [("A.md".to_owned(), 2), ("B/C.md".to_owned(), 1)]
        );
        assert_eq!(note_name("B/C.md"), "C");
    }

    #[test]
    fn the_panel_follows_the_open_note_and_ignores_stale_answers() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("A.md"), "[[B]]").unwrap();
        std::fs::write(dir.path().join("B.md"), "x").unwrap();
        let (mut app, _) = Samar::with_theme_path(None, "");
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(app.panel.path.is_empty());

        app.open_note("A.md");
        assert_eq!(app.panel.path, "A.md");
        let ids = app.panel.requests;
        assert!(ids.iter().all(|id| *id > 0), "{ids:?}");

        let link = OutgoingLink {
            kind: "wiki".into(),
            target: "B".into(),
            heading: None,
            block: None,
            alias: None,
            pos: 0,
            resolved: Some("B.md".into()),
            attachment: false,
        };
        app.panel_answered(
            Part::Outgoing,
            ids[2] + 50,
            Answer::Outgoing(vec![link.clone()]),
        );
        assert!(
            app.panel.outgoing.is_empty(),
            "odpověď na cizí dotaz se zahodí"
        );
        app.panel_answered(Part::Outgoing, ids[2], Answer::Outgoing(vec![link]));
        assert_eq!(app.panel.outgoing.len(), 1);

        app.open_note("B.md");
        assert_eq!(app.panel.path, "B.md");
        assert!(app.panel.outgoing.is_empty(), "řádky staré poznámky zmizí");
    }
}
