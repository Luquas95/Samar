//! Doplňování při psaní `[[`: poznámky a aliasy, `#` nadpisy a `^` bloky. Nabídka se bere
//! z indexu na pozadí; popup se kreslí přes editor u kurzoru.

use std::ops::Range;
use std::time::Instant;

use iced::widget::{button, column, container, text};
use iced::{Element, Length, Padding};
use samar_core::rank;
use samar_index::{Answer, Lookup, NoteSuggestion, Outline};
use samar_md::{CompletionKind, completion_at};

use super::links::Pending;
use super::{Message, Samar};
use crate::style;

/// Kolik návrhů se ukáže najednou.
const VISIBLE: usize = 8;
const ROW_HEIGHT: f32 = 24.0;
const WIDTH: f32 = 340.0;

/// Jeden návrh: co se ukáže a co se vloží mezi `[[` a `]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Item {
    pub label: String,
    pub detail: String,
    pub insert: String,
}

/// Rozepsaný odkaz a nabídka k němu.
#[derive(Debug)]
pub(super) struct Completion {
    kind: CompletionKind,
    note: String,
    query: String,
    /// Úsek v indexech znaků modelu, který návrh nahradí.
    replace: Range<usize>,
    items: Vec<Item>,
    selected: usize,
    /// Číslo dotazu do indexu, na který se čeká.
    request: u64,
    /// Nabídka emoji po `:`; návrhy se berou ze vestavěných dat, ne z indexu.
    emoji: bool,
}

impl Completion {
    /// Je co nabízet?
    pub(super) fn is_visible(&self) -> bool {
        !self.items.is_empty()
    }
}

impl Samar {
    /// Přepočítá doplňování podle toho, kde stojí kurzor. Volá se po každé akci v editoru.
    pub(super) fn refresh_completion(&mut self) {
        let context = self.completion_context();
        let Some((kind, note, query, replace)) = context else {
            self.refresh_emoji_completion();
            return;
        };
        if let Some(open) = &mut self.completion
            && !open.emoji
            && open.kind == kind
            && open.note == note
            && open.query == query
        {
            open.replace = replace;
            return;
        }
        let from = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned())
            .unwrap_or_default();
        let lookup = match kind {
            CompletionKind::Note => Lookup::Suggest {
                query: query.clone(),
                limit: VISIBLE,
            },
            CompletionKind::Heading | CompletionKind::Block => Lookup::Fragments {
                from,
                target: note.clone(),
            },
        };
        // Dokud odpověď nedorazí, zůstává předchozí nabídka, ať popup nebliká.
        let (items, selected) = self.completion.take().map_or((Vec::new(), 0), |c| {
            if c.emoji {
                (Vec::new(), 0)
            } else {
                (c.items, c.selected)
            }
        });
        let request = self.ask_index(lookup, Pending::Complete).unwrap_or(0);
        self.completion = Some(Completion {
            kind,
            note,
            query,
            replace,
            items,
            selected,
            request,
            emoji: false,
        });
        self.sync_completion_keys();
    }

    /// Nabídka emoji, když kurzor stojí za `:` a aspoň dvěma znaky názvu (`:smi`). Dvojtečka
    /// uprostřed slova (`12:30`, `http://`) nabídku neotevře.
    fn refresh_emoji_completion(&mut self) {
        if !self.module_on(super::modules::EMOJI) {
            self.close_completion();
            return;
        }
        let Some((query, replace)) = self.emoji_context() else {
            self.close_completion();
            return;
        };
        let items: Vec<Item> = samar_core::search_emoji(&query, VISIBLE * 2)
            .into_iter()
            .map(|hit| Item {
                label: format!("{}  :{}:", hit.emoji, hit.shortcode),
                detail: hit.name.to_owned(),
                insert: hit.emoji.to_owned(),
            })
            .collect();
        if items.is_empty() {
            self.close_completion();
            return;
        }
        let selected = self
            .completion
            .as_ref()
            .filter(|c| c.emoji && c.query == query)
            .map_or(0, |c| c.selected.min(items.len() - 1));
        self.completion = Some(Completion {
            kind: CompletionKind::Note,
            note: String::new(),
            query,
            replace,
            items,
            selected,
            request: 0,
            emoji: true,
        });
        self.sync_completion_keys();
    }

    /// Dotaz a úsek (`:dotaz` v indexech znaků) rozepsaného emoji pod kurzorem.
    fn emoji_context(&self) -> Option<(String, Range<usize>)> {
        if !self.formatting.emoji || !self.editor.is_editable() {
            return None;
        }
        let selection = self.editor.editor().selection();
        if selection.anchor != selection.head {
            return None;
        }
        let position = self.editor.editor().cursor();
        let buffer = self.editor.editor().buffer();
        let line: Vec<char> = buffer.line_text(position.line).chars().collect();
        let cursor = position.column.min(line.len());
        let word = |c: &char| c.is_alphanumeric() || matches!(c, '_' | '+' | '-');
        let start = line[..cursor].iter().rposition(|c| !word(c))?;
        if line[start] != ':' {
            return None;
        }
        let query: String = line[start + 1..cursor].iter().collect();
        let before = start.checked_sub(1).map(|i| line[i]);
        if query.chars().count() < 2 || before.is_some_and(|c| c.is_alphanumeric() || c == ':') {
            return None;
        }
        let line_start = buffer.line_start(position.line);
        Some((query, line_start + start..line_start + cursor))
    }

    /// Typ, poznámka, dotaz a úsek textu rozepsaného odkazu pod kurzorem.
    fn completion_context(&self) -> Option<(CompletionKind, String, String, Range<usize>)> {
        if !self.editor.is_editable() || self.workspace.as_ref()?.note().is_none() {
            return None;
        }
        let selection = self.editor.editor().selection();
        if selection.anchor != selection.head {
            return None;
        }
        let position = self.editor.editor().cursor();
        let buffer = self.editor.editor().buffer();
        let line = buffer.line_text(position.line);
        let byte = line
            .char_indices()
            .nth(position.column)
            .map_or(line.len(), |(b, _)| b);
        let found = completion_at(&line, byte)?;
        let line_start = buffer.line_start(position.line);
        let start = line_start + line[..found.replace.start].chars().count();
        Some((found.kind, found.note, found.query, start..selection.head))
    }

    pub(super) fn close_completion(&mut self) {
        if self.completion.take().is_some() {
            self.sync_completion_keys();
        }
    }

    /// Editor přepouští šipky, Enter, Tab a Escape aplikaci, dokud je nabídka vidět.
    fn sync_completion_keys(&mut self) {
        let visible = self.completion.as_ref().is_some_and(Completion::is_visible);
        self.editor.set_intercepts_keys(visible);
    }

    /// Odpověď indexu na dotaz z [`Self::refresh_completion`].
    pub(super) fn completion_answered(&mut self, id: u64, answer: Answer) {
        let Some(open) = &mut self.completion else {
            return;
        };
        if open.request != id {
            return;
        }
        open.items = match answer {
            Answer::Suggestions(notes) => notes.iter().flat_map(note_items).collect(),
            Answer::Outline(outline) => outline_items(open.kind, &open.query, &outline),
            _ => return,
        };
        open.selected = open.selected.min(open.items.len().saturating_sub(1));
        self.sync_completion_keys();
    }

    pub(super) fn move_completion(&mut self, delta: isize) {
        if let Some(open) = &mut self.completion
            && !open.items.is_empty()
        {
            let len = open.items.len() as isize;
            open.selected = (open.selected as isize + delta).rem_euclid(len) as usize;
        }
    }

    /// Vloží vybraný (nebo `index`-tý) návrh a dopíše `]]`, pokud tam ještě nejsou.
    pub(super) fn accept_completion(&mut self, index: Option<usize>) {
        let Some(open) = self.completion.take() else {
            return;
        };
        self.sync_completion_keys();
        let Some(item) = open.items.get(index.unwrap_or(open.selected)) else {
            return;
        };
        if open.emoji {
            // Rozepsané `:dotaz` se nahradí znakem emoji.
            self.editor
                .replace_range(open.replace.clone(), &item.insert);
            let caret = open.replace.start + item.insert.chars().count();
            self.editor.select_range(caret..caret);
            self.touch_autosave();
            return;
        }
        let buffer = self.editor.editor().buffer();
        let end = open.replace.end;
        let closed = buffer.slice(end..(end + 2).min(buffer.len_chars())) == "]]";
        let (text, caret) = insertion(&item.insert, closed);
        self.editor.replace_range(open.replace.start..end, &text);
        let caret = open.replace.start + caret + if closed { 2 } else { 0 };
        self.editor.select_range(caret..caret);
        self.touch_autosave();
    }

    /// Po úpravě z aplikace (ne z widgetu) naplánuje automatické uložení.
    pub(super) fn touch_autosave(&mut self) {
        if self
            .workspace
            .as_ref()
            .is_some_and(crate::workspace::Workspace::can_autosave)
        {
            self.autosave.touch(Instant::now());
        }
    }

    /// Popup s nabídkou u kurzoru aktivního editoru; ve stejném rozměru jako editor.
    pub(crate) fn completion_popup(&self) -> Option<Element<'_, Message>> {
        let open = self.completion.as_ref().filter(|c| c.is_visible())?;
        let cursor = self.editor.cursor_rect()?;
        let viewport = self.editor.viewport();
        let rows = open.items.len().min(VISIBLE);
        let height = rows as f32 * ROW_HEIGHT + 8.0;
        let below = cursor.y + cursor.height + 2.0;
        let top = if below + height > viewport.height {
            (cursor.y - height - 2.0).max(0.0)
        } else {
            below
        };
        let left = cursor.x.min((viewport.width - WIDTH).max(0.0));

        let colors = &self.theme.colors;
        let first = (open.selected + 1).saturating_sub(VISIBLE);
        let mut list = column![];
        for (index, item) in open.items.iter().enumerate().skip(first).take(VISIBLE) {
            let active = index == open.selected;
            let theme = self.theme.clone();
            let mut content = column![
                text(item.label.clone())
                    .font(self.ui_font.font)
                    .size(self.theme.font.size)
            ];
            if !item.detail.is_empty() {
                content = content.push(self.label(item.detail.clone(), colors.muted));
            }
            let row = button(content)
                .padding([2, 8])
                .width(Length::Fill)
                .on_press(Message::CompletionPick(index))
                .style(move |_, status| style::flat_button(&theme, active, status));
            list = list.push(row);
        }
        let border = style::color(colors.border);
        let background = style::color(colors.bg);
        let panel = container(list)
            .width(Length::Fixed(WIDTH))
            .padding([4, 0])
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(background)),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            });
        Some(
            container(panel)
                .padding(Padding {
                    top,
                    left,
                    right: 0.0,
                    bottom: 0.0,
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        )
    }
}

/// Návrhy pro jednu poznámku: ona sama, nebo alias, který dotaz trefil.
fn note_items(note: &NoteSuggestion) -> Option<Item> {
    Some(match &note.alias {
        Some(alias) => Item {
            label: alias.clone(),
            detail: format!("alias · {}", note.path),
            insert: format!("{}|{alias}", note.link),
        },
        None => Item {
            label: note.link.clone(),
            detail: if note.title == note.link {
                String::new()
            } else {
                note.title.clone()
            },
            insert: note.link.clone(),
        },
    })
}

fn outline_items(kind: CompletionKind, query: &str, outline: &Outline) -> Vec<Item> {
    match kind {
        CompletionKind::Heading => rank(query, &outline.headings, |h| h.as_str(), VISIBLE * 4)
            .into_iter()
            .map(|(heading, _)| Item {
                label: heading.clone(),
                detail: String::new(),
                insert: heading.clone(),
            })
            .collect(),
        CompletionKind::Block => rank(query, &outline.blocks, |b| b.id.as_str(), VISIBLE * 4)
            .into_iter()
            .map(|(block, _)| Item {
                label: block.preview.clone(),
                detail: format!("^{}", block.id),
                insert: block.id.clone(),
            })
            .collect(),
        CompletionKind::Note => Vec::new(),
    }
}

/// Text, který nahradí rozepsaný dotaz, a posun kurzoru v něm. `closed`: `]]` už za kurzorem jsou.
fn insertion(insert: &str, closed: bool) -> (String, usize) {
    let len = insert.chars().count();
    if closed {
        (insert.to_owned(), len)
    } else {
        (format!("{insert}]]"), len + 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor_view::Action;
    use samar_index::BlockSuggestion;

    fn app_with_note(text: &str) -> (tempfile::TempDir, Samar) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Úvod.md"), text).unwrap();
        let (mut app, _) = Samar::with_theme_path(None, "");
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.open_note("Úvod.md");
        (dir, app)
    }

    fn suggestion(link: &str) -> NoteSuggestion {
        NoteSuggestion {
            path: format!("{link}.md"),
            title: link.into(),
            link: link.into(),
            alias: None,
        }
    }

    #[test]
    fn typing_after_double_brackets_offers_notes_and_accepting_closes_the_link() {
        let (_dir, mut app) = app_with_note("");
        let _ = app.update(Message::Editor(Action::Insert("Viz [[Sa".into())));
        let open = app.completion.as_ref().expect("nabídka se otevře");
        assert_eq!(
            (open.kind, open.query.as_str()),
            (CompletionKind::Note, "Sa")
        );
        let id = open.request;
        // Dokud nepřijde odpověď indexu, není co ukázat ani zachytávat.
        assert!(!app.editor.intercepts_keys());

        app.completion_answered(id, Answer::Suggestions(vec![suggestion("Samar")]));
        assert!(app.editor.intercepts_keys());
        app.accept_completion(None);
        assert_eq!(app.editor.editor().text(), "Viz [[Samar]]");
        assert_eq!(
            app.editor.editor().selection().head,
            "Viz [[Samar]]".chars().count()
        );
        assert!(app.completion.is_none());
        assert!(!app.editor.intercepts_keys());
    }

    #[test]
    fn existing_closing_brackets_are_reused_and_other_text_closes_the_popup() {
        let (_dir, mut app) = app_with_note("[[Sa]] dál");
        app.editor.select_range(4..4);
        let _ = app.update(Message::Editor(Action::Insert("m".into())));
        let id = app.completion.as_ref().expect("nabídka").request;
        app.completion_answered(id, Answer::Suggestions(vec![suggestion("Samar")]));
        app.accept_completion(None);
        assert_eq!(app.editor.editor().text(), "[[Samar]] dál");
        assert_eq!(
            app.editor.editor().selection().head,
            "[[Samar]]".chars().count()
        );

        let _ = app.update(Message::Editor(Action::Insert("[[x".into())));
        assert!(app.completion.is_some());
        let _ = app.update(Message::Editor(Action::Insert("]]".into())));
        assert!(app.completion.is_none());
    }

    #[test]
    fn closing_brackets_are_added_only_when_missing() {
        assert_eq!(insertion("Samar", false), ("Samar]]".to_owned(), 7));
        assert_eq!(insertion("Samar", true), ("Samar".to_owned(), 5));
    }

    #[test]
    fn aliases_insert_the_note_with_the_alias() {
        let note = NoteSuggestion {
            path: "Projekty/Samar.md".into(),
            title: "Samar".into(),
            link: "Samar".into(),
            alias: Some("Notes".into()),
        };
        let item = note_items(&note).unwrap();
        assert_eq!(item.insert, "Samar|Notes");
        assert_eq!(item.label, "Notes");
        let plain = NoteSuggestion {
            alias: None,
            ..note
        };
        assert_eq!(note_items(&plain).unwrap().insert, "Samar");
    }

    #[test]
    fn headings_and_blocks_are_filtered_by_the_query() {
        let outline = Outline {
            headings: vec!["Úvod".into(), "Cíl".into(), "Konec".into()],
            blocks: vec![BlockSuggestion {
                id: "ab".into(),
                preview: "Odstavec".into(),
            }],
        };
        let headings = outline_items(CompletionKind::Heading, "ci", &outline);
        assert_eq!(headings.len(), 1);
        assert_eq!(headings[0].insert, "Cíl");
        assert_eq!(
            outline_items(CompletionKind::Heading, "", &outline).len(),
            3
        );
        let blocks = outline_items(CompletionKind::Block, "a", &outline);
        assert_eq!(blocks[0].insert, "ab");
        assert_eq!(blocks[0].detail, "^ab");
    }
}
