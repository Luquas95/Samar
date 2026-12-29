//! Fulltext v levém panelu (#288, UX-21): výsledky zůstanou vidět vedle poznámky, místo aby
//! zmizely s plovoucím oknem. Pro každou nalezenou poznámku je počet shod a řádky, kde jsou;
//! klik na řádek otevře poznámku a vybere shodu na něm, `F3` skočí na další.
//!
//! Hledá index (stejný dotaz jako plovoucí okno); řádky a počty se dopočítají z textu
//! nalezených poznámek mimo vlákno rozhraní. Na úzkém displeji (mobilní rozložení) zůstává
//! plovoucí okno.

use std::path::PathBuf;

use iced::widget::{button, column, container, rich_text, row, scrollable, span, text, text_input};
use iced::{Alignment, Element, Length, Task};
use samar_core::fold_text;
use samar_index::SearchHit;

use super::{Area, Message, Samar};
use crate::icons::{self, Icon};
use crate::style;

/// Id pole dotazu v panelu.
pub(crate) fn search_input_id() -> iced::widget::Id {
    iced::widget::Id::new("side-search-input")
}

/// Bit, kterým se odpovědi indexu pro panel liší od odpovědí plovoucímu oknu.
const PANEL_SEARCH: u64 = 1 << 62;
/// Kolik poznámek panel ukáže.
const NOTE_LIMIT: usize = 50;
/// Kolik řádků se shodou se ukáže u jedné poznámky.
const LINE_LIMIT: usize = 6;
/// Nejdelší ukázka řádku ve znacích.
const SNIPPET_CHARS: usize = 90;

/// Zprávy hledání v panelu.
#[derive(Debug, Clone)]
pub(crate) enum SearchMessage {
    Input(String),
    /// Enter v poli: otevře první výsledek.
    Submit,
    /// Řádky se shodou spočítané na pozadí pro dotaz `id`.
    Lines(u64, Vec<NoteLines>),
    /// Otevřít poznámku na řádku (0 = první řádek) a vybrat shodu.
    Open {
        path: String,
        line: usize,
    },
    Close,
}

/// Shody v jedné poznámce: počet a první řádky (číslo řádku od 0, ukázka).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteLines {
    pub path: String,
    pub count: usize,
    pub lines: Vec<(usize, String)>,
    /// Co se v řádcích hledalo (po [`fold_text`]); podle toho se shody zvýrazní.
    pub needle: String,
}

/// Výsledek hledání v panelu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub path: String,
    /// Úryvek z indexu, dokud nejsou spočítané řádky (nebo když slovo v textu není doslova).
    pub snippet: String,
    pub count: Option<usize>,
    pub lines: Vec<(usize, String)>,
    pub needle: String,
}

/// Stav hledání v panelu.
#[derive(Debug, Clone, Default)]
pub(crate) struct SideSearch {
    pub query: String,
    id: u64,
    waiting: bool,
    pub found: Vec<Found>,
}

/// Ukázka řádku kolem první shody `needle` (po [`fold_text`]), nejvýš `SNIPPET_CHARS` znaků.
fn snippet(line: &str, needle: &str) -> String {
    let line = line.trim();
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= SNIPPET_CHARS {
        return line.to_owned();
    }
    let folded = fold_text(line);
    // Pozice shody ve znacích (převod zachová jejich počet).
    let at = folded
        .find(needle)
        .map_or(0, |byte| folded[..byte].chars().count());
    let start = at.saturating_sub(SNIPPET_CHARS / 3);
    let end = (start + SNIPPET_CHARS).min(chars.len());
    let start = end.saturating_sub(SNIPPET_CHARS);
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

/// Rozdělí ukázku na úseky; `true` = shoda s `needle` (po [`fold_text`]).
fn match_runs(snippet: &str, needle: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = snippet.chars().collect();
    let folded: Vec<char> = fold_text(snippet).chars().collect();
    let needle: Vec<char> = needle.chars().collect();
    let mut runs: Vec<(String, bool)> = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while at < chars.len() {
        if !needle.is_empty() && folded[at..].starts_with(&needle) {
            if !plain.is_empty() {
                runs.push((std::mem::take(&mut plain), false));
            }
            runs.push((chars[at..at + needle.len()].iter().collect(), true));
            at += needle.len();
        } else {
            plain.push(chars[at]);
            at += 1;
        }
    }
    if !plain.is_empty() {
        runs.push((plain, false));
    }
    runs
}

/// Úryvek z indexu bez prázdných řádků, rozdělený na úseky; `true` = nalezené slovo.
fn index_runs(snippet: &str) -> Vec<(String, bool)> {
    let lines: Vec<&str> = snippet
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    super::palette::snippet_runs(&lines.join(" "))
}

/// Řádky se shodou a jejich počet v textu `text` pro fulltextový dotaz `query`. Porovnává se
/// jako v indexu, bez ohledu na diakritiku a velikost písmen.
pub(crate) fn note_lines(path: &str, text: &str, query: &str) -> NoteLines {
    let mut lines = Vec::new();
    let mut count = 0;
    let needle = super::find::find_query(query, text)
        .map(|q| fold_text(&q))
        .unwrap_or_default();
    if !needle.is_empty() {
        for (index, line) in text.lines().enumerate() {
            let hits = fold_text(line).matches(needle.as_str()).count();
            if hits == 0 {
                continue;
            }
            count += hits;
            if lines.len() < LINE_LIMIT {
                lines.push((index, snippet(line, &needle)));
            }
        }
    }
    NoteLines {
        path: path.to_owned(),
        count,
        lines,
        needle,
    }
}

/// Spočítá řádky se shodou pro nalezené poznámky (čte soubory, volá se mimo vlákno rozhraní).
fn count_lines(root: PathBuf, paths: Vec<String>, query: String) -> Vec<NoteLines> {
    paths
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(root.join(&path)).ok()?;
            Some(note_lines(&path, &text, &query))
        })
        .collect()
}

impl Samar {
    /// Hledání v panelu místo plovoucího okna; `None` = panel ho neukáže (mobilní rozložení,
    /// bez vaultu), pak zůstane plovoucí okno.
    pub(super) fn open_side_search(&mut self) -> Option<Task<Message>> {
        if self.mobile.compact() || self.workspace.is_none() {
            return None;
        }
        if !self.side_panel_shown(Area::LeftPanel) || self.panel_closing(Area::LeftPanel) {
            self.toggle_side_panel(Area::LeftPanel);
        }
        if self.side_search.is_none() {
            self.side_search = Some(SideSearch::default());
        }
        // Klávesnice patří poli dotazu, ne editoru.
        self.editor.set_suspended(true);
        Some(iced::widget::operation::focus(search_input_id()))
    }

    pub(super) fn side_search_message(&mut self, message: SearchMessage) -> Task<Message> {
        match message {
            SearchMessage::Input(query) => self.side_search_input(query),
            SearchMessage::Submit => {
                let first = self
                    .side_search
                    .as_ref()
                    .and_then(|search| search.found.first())
                    .map(|found| (found.path.clone(), found.lines.first().map(|l| l.0)));
                if let Some((path, line)) = first {
                    self.open_found(&path, line.unwrap_or(0));
                }
            }
            SearchMessage::Lines(id, notes) => self.side_search_lines(id, notes),
            SearchMessage::Open { path, line } => self.open_found(&path, line),
            SearchMessage::Close => {
                self.side_search = None;
                self.editor.request_focus();
            }
        }
        Task::none()
    }

    /// Nový dotaz: zeptá se indexu (odpověď přijde do `side_search_found`).
    pub(super) fn side_search_input(&mut self, query: String) {
        let Some(search) = &mut self.side_search else {
            return;
        };
        search.query = query;
        search.id += 1;
        search.waiting = !search.query.trim().is_empty();
        if !search.waiting {
            search.found.clear();
        }
        if let (true, Some(indexer)) = (search.waiting, &self.indexer) {
            indexer.search(PANEL_SEARCH | search.id, &search.query, NOTE_LIMIT);
        }
    }

    /// Patří odpověď indexu hledání v panelu? Pak ji zpracuje a vrátí úlohu, která dopočítá
    /// řádky se shodou; `None` = odpověď je pro plovoucí okno.
    pub(super) fn side_search_found(
        &mut self,
        id: u64,
        hits: &Result<Vec<SearchHit>, String>,
    ) -> Option<Task<Message>> {
        if id & PANEL_SEARCH == 0 {
            return None;
        }
        let root = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.vault().root().to_owned());
        let search = self.side_search.as_mut()?;
        if search.id != id & !PANEL_SEARCH {
            return Some(Task::none());
        }
        search.waiting = false;
        match hits {
            Ok(hits) => {
                search.found = hits
                    .iter()
                    .map(|hit| Found {
                        path: hit.path.clone(),
                        snippet: hit.snippet.clone(),
                        count: None,
                        lines: Vec::new(),
                        needle: String::new(),
                    })
                    .collect();
            }
            Err(error) => {
                search.found.clear();
                self.notice = Some(error.clone());
                return Some(Task::none());
            }
        }
        let root = root?;
        let paths: Vec<String> = search.found.iter().map(|f| f.path.clone()).collect();
        let query = search.query.clone();
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("samar-search-lines".into())
            .spawn(move || {
                let _ = tx.send(count_lines(root, paths, query));
            });
        Some(Task::perform(
            async move { rx.await.unwrap_or_default() },
            move |notes| Message::SideSearch(SearchMessage::Lines(id & !PANEL_SEARCH, notes)),
        ))
    }

    fn side_search_lines(&mut self, id: u64, notes: Vec<NoteLines>) {
        let Some(search) = &mut self.side_search else {
            return;
        };
        if search.id != id {
            return;
        }
        for note in notes {
            if let Some(found) = search.found.iter_mut().find(|f| f.path == note.path) {
                found.count = Some(note.count);
                found.lines = note.lines;
                found.needle = note.needle;
            }
        }
    }

    /// Otevře nalezenou poznámku a vybere shodu na řádku `line` (nebo první za ním).
    fn open_found(&mut self, path: &str, line: usize) {
        let Some(query) = self.side_search.as_ref().map(|s| s.query.clone()) else {
            return;
        };
        self.open_note(path);
        let text = self.editor.editor().text();
        // Hledání v editoru počítá pozice ve znacích, ne v bajtech.
        let offset: usize = text
            .split_inclusive('\n')
            .take(line)
            .map(|line| line.chars().count())
            .sum();
        self.find_fulltext_match_from(&query, offset);
    }

    /// Hledání v levém panelu: pole dotazu, souhrn a výsledky po poznámkách.
    pub(crate) fn side_search_view<'a>(&'a self, search: &'a SideSearch) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let theme = self.theme.clone();
        let input = text_input("Hledat v poznámkách…", &search.query)
            .id(search_input_id())
            .font(self.ui_font.font)
            .size(size)
            .padding([5, 8])
            .on_input(|query| Message::SideSearch(SearchMessage::Input(query)))
            .on_submit(Message::SideSearch(SearchMessage::Submit))
            .style(move |_, status| style::field(&theme, status));
        let close = self.with_tip(
            self.small_icon_button(Icon::Close, Message::SideSearch(SearchMessage::Close)),
            "Zavřít hledání a ukázat strom".to_owned(),
        );
        let head = row![container(input).width(Length::Fill), close]
            .spacing(4)
            .align_y(Alignment::Center);
        let matches: usize = search.found.iter().filter_map(|f| f.count).sum();
        let summary = if search.query.trim().is_empty() {
            "Napište, co hledáte; výsledky zůstanou tady.".to_owned()
        } else if search.waiting {
            "Hledám…".to_owned()
        } else if search.found.is_empty() {
            "Nic nenalezeno.".to_owned()
        } else {
            format!(
                "{} · {}",
                notes_count(search.found.len()),
                matches_count(matches)
            )
        };
        let mut list = column![].spacing(6);
        for found in &search.found {
            list = list.push(self.found_view(found));
        }
        let theme = self.theme.clone();
        let base = self.theme();
        column![
            head,
            text(summary)
                .font(self.ui_font.font)
                .size(size - 1.0)
                .color(style::color(c.muted)),
            scrollable(container(list).padding(iced::Padding {
                right: 12.0,
                ..iced::Padding::ZERO
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status)),
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    }

    /// Jedna nalezená poznámka: název s počtem shod a řádky se shodou.
    fn found_view<'a>(&'a self, found: &'a Found) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Semibold;
        let name = found.path.strip_suffix(".md").unwrap_or(&found.path);
        let first = found.lines.first().map_or(0, |line| line.0);
        // Shoda jen v názvu nemá v textu co počítat.
        let count = found.count.filter(|count| *count > 0).map(|count| {
            text(count.to_string())
                .size(size - 2.0)
                .color(style::color(c.muted))
        });
        let theme = self.theme.clone();
        let title = button(
            row![
                icons::decor(Icon::Note, style::color(c.muted), size.round()),
                text(name.to_owned())
                    .font(bold)
                    .size(size)
                    .color(style::color(c.heading))
                    .width(Length::Fill),
            ]
            .push(count)
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([2, 6])
        .width(Length::Fill)
        .on_press(Message::SideSearch(SearchMessage::Open {
            path: found.path.clone(),
            line: first,
        }))
        .style(move |_, status| hover_row(&theme, status));
        // Celá cesta v bublině: název bez složky by stejně pojmenované poznámky nerozlišil.
        let mut note = column![self.with_tip(title, found.path.clone())].spacing(1);
        if found.lines.is_empty() {
            let runs = index_runs(&found.snippet);
            if !runs.is_empty() {
                note = note.push(container(self.quoted(runs)).padding([0, 6]));
            }
        }
        for (line, snippet) in &found.lines {
            let theme = self.theme.clone();
            let row = button(self.quoted(match_runs(snippet, &found.needle)))
                .padding(iced::Padding {
                    top: 2.0,
                    bottom: 2.0,
                    left: 26.0,
                    right: 6.0,
                })
                .width(Length::Fill)
                .on_press(Message::SideSearch(SearchMessage::Open {
                    path: found.path.clone(),
                    line: *line,
                }))
                .style(move |_, status| hover_row(&theme, status));
            note = note.push(self.with_tip(
                row,
                format!("Řádek {} (Enter = první, F3 = další)", line + 1),
            ));
        }
        note.into()
    }

    /// Ukázka textu se zvýrazněnými shodami.
    fn quoted<'a>(&self, runs: Vec<(String, bool)>) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Semibold;
        let spans: Vec<text::Span<'a, ()>> = runs
            .into_iter()
            .map(|(run, matched)| {
                if matched {
                    span(run).font(bold).color(style::color(c.accent))
                } else {
                    span(run).color(style::color(c.fg))
                }
            })
            .collect();
        rich_text(spans)
            .font(self.ui_font.font)
            .size(self.theme.font.size - 1.0)
            .into()
    }

    /// Malé tlačítko s ikonou (zavření hledání).
    fn small_icon_button(&self, icon: Icon, message: Message) -> Element<'_, Message> {
        let theme = self.theme.clone();
        let size = self.theme.font.size;
        button(icons::glyph(
            icon,
            style::color(self.theme.colors.muted),
            size.round(),
        ))
        .padding(6)
        .on_press(message)
        .style(move |_, status| hover_row(&theme, status))
        .into()
    }

    /// Je hledání v panelu otevřené (ikona Hledat je pak aktivní)?
    pub(crate) fn side_search_open(&self) -> bool {
        self.side_search.is_some() && !self.mobile.compact()
    }
}

/// „3 poznámky“ podle českého skloňování.
fn notes_count(count: usize) -> String {
    match count {
        1 => "1 poznámka".to_owned(),
        2..=4 => format!("{count} poznámky"),
        _ => format!("{count} poznámek"),
    }
}

/// „5 shod“ podle českého skloňování.
fn matches_count(count: usize) -> String {
    match count {
        1 => "1 shoda".to_owned(),
        2..=4 => format!("{count} shody"),
        _ => format!("{count} shod"),
    }
}

/// Plochý řádek, při najetí podbarvený barvou výběru.
fn hover_row(theme: &samar_theme::Theme, status: button::Status) -> button::Style {
    let mut style = style::flat_button(theme, false, status);
    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        style.background = Some(style::color(theme.colors.selection).into());
    }
    style.border.radius = style::RADIUS_ROW.into();
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn lines_with_the_match_are_counted_and_quoted() {
        let text = "# Plán\nNic\nZákladní plán a další plán\nkonec PLÁN";
        let found = note_lines("a.md", text, "plán");
        assert_eq!(found.count, 4);
        let lines: Vec<usize> = found.lines.iter().map(|l| l.0).collect();
        assert_eq!(lines, [0, 2, 3]);
        assert_eq!(found.lines[1].1, "Základní plán a další plán");
        let none = note_lines("a.md", text, "xyz");
        assert_eq!((none.count, none.lines.len()), (0, 0));
        let long = format!("{} hledané {}", "a".repeat(200), "b".repeat(200));
        let cut = snippet(&long, &fold_text("hledané"));
        assert!(cut.contains("hledané") && cut.starts_with('…') && cut.ends_with('…'));
        assert!(cut.chars().count() <= SNIPPET_CHARS + 2);
        assert_eq!(notes_count(3), "3 poznámky");
        assert_eq!(matches_count(7), "7 shod");
    }

    #[test]
    fn a_query_without_diacritics_counts_marks_and_selects_the_match() {
        let text = "Nic\n\nPrvní úkol a ÚKOLY\ndalší ukol\n";
        let found = note_lines("a.md", text, "ukol");
        assert_eq!(found.count, 3);
        assert_eq!(found.lines.iter().map(|l| l.0).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(
            match_runs(&found.lines[0].1, &found.needle),
            [
                ("První ".to_owned(), false),
                ("úkol".to_owned(), true),
                (" a ".to_owned(), false),
                ("ÚKOL".to_owned(), true),
                ("Y".to_owned(), false),
            ]
        );
        assert_eq!(
            index_runs("první\n\n  \n[úkol]"),
            [("první ".to_owned(), false), ("úkol".to_owned(), true)]
        );

        let dir = vault_dir(&[("a.md", text)]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.side_search = Some(SideSearch {
            query: "ukol".into(),
            ..SideSearch::default()
        });
        let _ = app.update(Message::SideSearch(SearchMessage::Open {
            path: "a.md".into(),
            line: 2,
        }));
        assert_eq!(app.editor.editor().selected_text().as_deref(), Some("úkol"));
        assert_eq!(
            app.find.as_ref().map(super::super::find::Find::count),
            Some(3)
        );
        // Nahrazení počítá se stejnými shodami, jaké jsou zvýrazněné.
        let _ = app.update(Message::ReplacementInput("věc".into()));
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(
            app.editor.editor().text(),
            "Nic\n\nPrvní věc a věcY\ndalší věc\n"
        );
    }

    #[test]
    fn search_opens_in_the_panel_and_a_match_line_opens_the_note_there() {
        let dir = vault_dir(&[
            ("a.md", "první\n\ndruhý hledaný\ntřetí hledaný"),
            ("b.md", "B"),
        ]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenOverlay(
            super::super::palette::OverlayKind::Search,
        ));
        assert!(app.overlay.is_none());
        assert!(app.side_search_open());
        let _ = app.update(Message::SideSearch(SearchMessage::Input("hledaný".into())));
        // Odpověď indexu a řádky přijdou jako zprávy; tady je doplníme přímo.
        let id = app.side_search.as_ref().map_or(0, |s| s.id);
        let hits = Ok(vec![SearchHit {
            path: "a.md".into(),
            title: "a".into(),
            snippet: "druhý [hledaný]".into(),
        }]);
        let task = app.side_search_found(PANEL_SEARCH | id, &hits);
        assert!(task.is_some());
        let text = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        let lines = note_lines("a.md", &text, "hledaný");
        let _ = app.update(Message::SideSearch(SearchMessage::Lines(id, vec![lines])));
        let found = app
            .side_search
            .as_ref()
            .map(|s| s.found.clone())
            .unwrap_or_default();
        assert_eq!(found[0].count, Some(2));
        let _ = app.update(Message::SideSearch(SearchMessage::Open {
            path: "a.md".into(),
            line: 3,
        }));
        // Otevřená poznámka, vybraná shoda na řádku 4, výsledky zůstaly v panelu.
        let editor = app.editor.editor();
        assert_eq!(editor.selected_text().as_deref(), Some("hledaný"));
        let start = editor.selection().start();
        let third = editor.text().chars().count() - "hledaný".chars().count();
        assert_eq!(start, third);
        assert!(app.side_search_open());
        // Odpověď pro plovoucí okno panel nezpracuje.
        assert!(app.side_search_found(1, &Ok(Vec::new())).is_none());
        let _ = app.update(Message::SideSearch(SearchMessage::Close));
        assert!(!app.side_search_open());
    }
}
