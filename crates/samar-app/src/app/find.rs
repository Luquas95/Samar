//! Hledat a nahradit v otevřené poznámce (Ctrl+F, Ctrl+H): lišta nad editorem, zvýraznění
//! shod v textu, přeskakování mezi shodami a nahrazení jedné i všech (včetně regulárních výrazů).

use std::ops::Range;

use iced::Task;
use iced::widget::{Id, operation};
use samar_editor::{Search, SearchOptions};

use super::{Message, Samar};

pub(crate) fn input_id() -> Id {
    Id::new("find-input")
}

/// Přepínače voleb hledání.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Toggle {
    Regex,
    CaseSensitive,
    WholeWord,
}

/// Stav lišty hledání.
#[derive(Debug, Default)]
pub(crate) struct Find {
    pub(crate) query: String,
    pub(crate) replacement: String,
    pub(crate) options: SearchOptions,
    /// Ukázat i pole pro nahrazení (Ctrl+H).
    pub(crate) replace_visible: bool,
    matches: Vec<Range<usize>>,
    current: Option<usize>,
    /// Chyba v regulárním výrazu.
    pub(crate) error: Option<String>,
    /// Pro kterou verzi textu a poznámku jsou shody spočítané.
    stamp: Option<(u64, bool, Option<String>)>,
}

impl Find {
    pub(crate) fn count(&self) -> usize {
        self.matches.len()
    }

    /// Pořadí aktuální shody od jedné, je-li nějaká.
    pub(crate) fn position(&self) -> Option<usize> {
        self.current.map(|index| index + 1)
    }

    /// Dopočítá shody v `text`; aktuální je první od pozice `from` (dokola).
    fn recompute(&mut self, text: &str, from: usize) {
        self.error = None;
        let search = match Search::new(&self.query, self.options) {
            Ok(search) => search,
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
        };
        self.matches = search.map(|s| s.find_all(text)).unwrap_or_default();
        self.current = self
            .matches
            .iter()
            .position(|range| range.start >= from)
            .or(if self.matches.is_empty() {
                None
            } else {
                Some(0)
            });
    }

    fn search(&self) -> Option<Search> {
        Search::new(&self.query, self.options).ok().flatten()
    }
}

impl Samar {
    /// Otevře lištu (nebo ji jen přeostří); `replace` ukáže i pole pro nahrazení.
    pub(super) fn open_find(&mut self, replace: bool) -> Task<Message> {
        if self.workspace.as_ref().is_none_or(|ws| ws.note().is_none()) {
            return Task::none();
        }
        let selected = self
            .editor
            .selected_text()
            .filter(|text| !text.is_empty() && !text.contains('\n'));
        let mut find = self.find.take().unwrap_or_default();
        if let Some(text) = selected {
            find.query = text;
        }
        find.replace_visible |= replace;
        self.find = Some(find);
        self.refresh_find(true);
        self.editor.set_suspended(true);
        operation::focus(input_id())
    }

    pub(super) fn close_find(&mut self) {
        if self.find.take().is_some() {
            self.editor.set_highlights(Vec::new(), None);
        }
        self.editor.request_focus();
    }

    pub(super) fn find_input(&mut self, query: String) {
        if let Some(find) = &mut self.find {
            find.query = query;
        }
        self.refresh_find(true);
        self.select_current_match();
    }

    pub(super) fn toggle_find(&mut self, toggle: Toggle) {
        if let Some(find) = &mut self.find {
            match toggle {
                Toggle::Regex => find.options.regex = !find.options.regex,
                Toggle::CaseSensitive => find.options.case_sensitive = !find.options.case_sensitive,
                Toggle::WholeWord => find.options.whole_word = !find.options.whole_word,
            }
        }
        self.refresh_find(true);
        self.select_current_match();
    }

    /// Přeskočí na další (`delta` 1) nebo předchozí (-1) shodu, dokola.
    pub(super) fn step_find(&mut self, delta: isize) {
        let Some(find) = &mut self.find else {
            return;
        };
        let count = isize::try_from(find.matches.len()).unwrap_or(0);
        if count == 0 {
            return;
        }
        let current = find.current.and_then(|i| isize::try_from(i).ok());
        let next = match (current, delta) {
            (Some(i), delta) => (i + delta).rem_euclid(count),
            (None, d) if d < 0 => count - 1,
            (None, _) => 0,
        };
        find.current = usize::try_from(next).ok();
        self.select_current_match();
        self.publish_highlights();
    }

    /// Nahradí aktuální shodu a přeskočí na další.
    pub(super) fn replace_current(&mut self) {
        let Some(find) = &self.find else {
            return;
        };
        let (Some(index), Some(search)) = (find.current, find.search()) else {
            return;
        };
        let range = find.matches[index].clone();
        let text = self.editor.editor().text();
        let replacement = search.replacement(&text, range.clone(), &find.replacement);
        let resume = range.start + replacement.chars().count();
        self.editor.replace_range(range, &replacement);
        self.touched_by_find();
        self.refresh_find_from(resume);
        self.select_current_match();
    }

    pub(super) fn replace_all_matches(&mut self) {
        let Some(search) = self.find.as_ref().and_then(Find::search) else {
            return;
        };
        let template = self
            .find
            .as_ref()
            .map(|find| find.replacement.clone())
            .unwrap_or_default();
        let count = self.editor.replace_all(&search, &template);
        self.touched_by_find();
        self.refresh_find(true);
        if count > 0 {
            self.notice = Some(format!("Nahrazeno: {count}."));
        }
    }

    pub(super) fn set_replacement(&mut self, text: String) {
        if let Some(find) = &mut self.find {
            find.replacement = text;
        }
    }

    /// Úprava z hledání se ukládá jako každá jiná.
    fn touched_by_find(&mut self) {
        if self.workspace.as_ref().is_some_and(|ws| ws.can_autosave()) {
            self.autosave.touch(std::time::Instant::now());
        }
    }

    /// Po změně textu, poznámky nebo panelu přepočítá shody.
    pub(super) fn sync_find(&mut self) {
        let stamp = self.find_stamp();
        let stale = self
            .find
            .as_ref()
            .is_some_and(|find| find.stamp.as_ref() != Some(&stamp));
        if !stale {
            return;
        }
        // Při přepnutí panelu zmizí zvýraznění z editoru, který už není aktivní.
        if let Some(parked) = self
            .workspace
            .as_mut()
            .and_then(crate::workspace::Workspace::parked_editor_mut)
        {
            parked.set_highlights(Vec::new(), None);
        }
        let from = self.editor.editor().selection().start();
        self.refresh_find_from(from);
    }

    fn find_stamp(&self) -> (u64, bool, Option<String>) {
        let workspace = self.workspace.as_ref();
        (
            self.editor.editor().revision(),
            workspace.is_some_and(crate::workspace::Workspace::active_second),
            workspace
                .and_then(|ws| ws.note())
                .map(|note| note.relative().to_owned()),
        )
    }

    fn refresh_find(&mut self, from_selection: bool) {
        let from = if from_selection {
            self.editor.editor().selection().start()
        } else {
            0
        };
        self.refresh_find_from(from);
    }

    fn refresh_find_from(&mut self, from: usize) {
        let stamp = self.find_stamp();
        let text = self.editor.editor().text();
        if let Some(find) = &mut self.find {
            find.recompute(&text, from);
            find.stamp = Some(stamp);
        }
        self.publish_highlights();
    }

    fn publish_highlights(&mut self) {
        let (ranges, current) = self
            .find
            .as_ref()
            .map(|find| (find.matches.clone(), find.current))
            .unwrap_or_default();
        self.editor.set_highlights(ranges, current);
    }

    fn select_current_match(&mut self) {
        let range = self
            .find
            .as_ref()
            .and_then(|find| find.current.map(|i| find.matches[i].clone()));
        if let Some(range) = range {
            self.editor.select_range(range);
        }
    }
}

impl Samar {
    /// Lišta hledání nad editorem; `None`, když je zavřená.
    pub(crate) fn find_bar(&self) -> Option<iced::Element<'_, Message>> {
        use iced::widget::{button, column, container, row, text, text_input};
        use iced::{Alignment, Length};

        let find = self.find.as_ref()?;
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;

        let toggle = |label: &'static str, on: bool, toggle: Toggle| {
            let theme = self.theme.clone();
            button(text(label).font(font).size(size))
                .padding([2, 6])
                .on_press(Message::ToggleFind(toggle))
                .style(move |_, status| crate::style::flat_button(&theme, on, status))
        };
        let action = |label: &str, message: Message| {
            let theme = self.theme.clone();
            button(text(label.to_owned()).font(font).size(size))
                .padding([2, 6])
                .on_press(message)
                .style(move |_, status| crate::style::flat_button(&theme, false, status))
        };

        let status = match (&find.error, find.position()) {
            (Some(error), _) => text(error.clone())
                .font(font)
                .size(size)
                .color(crate::style::color(colors.error)),
            (None, Some(position)) => text(format!("{position}/{}", find.count()))
                .font(font)
                .size(size)
                .color(crate::style::color(colors.muted)),
            (None, None) if find.query.is_empty() => text("").font(font).size(size),
            (None, None) => text("0/0")
                .font(font)
                .size(size)
                .color(crate::style::color(colors.muted)),
        };
        let mut bar = column![
            row![
                text_input("Hledat…", &find.query)
                    .id(input_id())
                    .font(font)
                    .size(size)
                    .on_input(Message::FindInput)
                    .on_submit(Message::FindNext),
                status,
                toggle("Aa", find.options.case_sensitive, Toggle::CaseSensitive),
                toggle("ab", find.options.whole_word, Toggle::WholeWord),
                toggle(".*", find.options.regex, Toggle::Regex),
                action("▲", Message::FindPrevious),
                action("▼", Message::FindNext),
                action("×", Message::CloseFind),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(4);
        if find.replace_visible {
            bar = bar.push(
                row![
                    text_input("Nahradit čím…", &find.replacement)
                        .font(font)
                        .size(size)
                        .on_input(Message::ReplacementInput)
                        .on_submit(Message::ReplaceOne),
                    action("Nahradit", Message::ReplaceOne),
                    action("Nahradit vše", Message::ReplaceAll),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        Some(container(bar).padding([6, 12]).width(Length::Fill).into())
    }
}
