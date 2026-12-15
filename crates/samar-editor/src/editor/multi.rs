//! Více kurzorů: přidání kurzoru, výběr dalšího výskytu a úpravy provedené na všech výběrech
//! najednou (jedno undo). Primární výběr je `Editor::selection`, ostatní jsou v `extra`.

use std::ops::Range;

use super::{Editor, Selection, motion};
use crate::history::Change;
use crate::{Movement, Search, SearchOptions};

/// Úprava jednoho výběru: nahradit `range` textem `text`, kurzor skončí po `caret` znacích
/// vloženého textu.
#[derive(Debug, Clone)]
pub(super) struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
}

impl Edit {
    pub fn replace(range: Range<usize>, text: String) -> Self {
        let caret = text.chars().count();
        Self { range, text, caret }
    }

    pub fn nothing(at: usize) -> Self {
        Self {
            range: at..at,
            text: String::new(),
            caret: 0,
        }
    }
}

impl Editor {
    /// Je víc než jeden kurzor?
    pub fn has_multiple_cursors(&self) -> bool {
        !self.extra.is_empty()
    }

    /// Všechny výběry vzestupně (první je nejvíc vlevo), bez překryvů.
    pub fn selections(&self) -> Vec<Selection> {
        self.merged()
            .into_iter()
            .map(|(selection, _)| selection)
            .collect()
    }

    /// Pro testy: přidá další výběr `anchor..head`.
    #[cfg(test)]
    pub(crate) fn extra_for_test(&mut self, anchor: usize, head: usize) {
        self.extra.clear();
        self.extra.push(Selection { anchor, head });
    }

    /// Zruší všechny kurzory kromě primárního.
    pub fn collapse_cursors(&mut self) {
        self.extra.clear();
    }

    /// Výběry vzestupně se sloučenými překryvy; `true` označuje primární.
    fn merged(&self) -> Vec<(Selection, bool)> {
        let mut all: Vec<(Selection, bool)> = self
            .extra
            .iter()
            .map(|s| (*s, false))
            .chain(std::iter::once((self.selection, true)))
            .collect();
        all.sort_by_key(|(s, primary)| (s.start(), s.end(), *primary));
        let mut merged: Vec<(Selection, bool)> = Vec::new();
        for (selection, primary) in all {
            match merged.last_mut() {
                Some((last, last_primary))
                    if selection.start() < last.end()
                        || (selection.start() == last.end()
                            && (selection.is_empty() || last.is_empty())) =>
                {
                    let start = last.start().min(selection.start());
                    let end = last.end().max(selection.end());
                    // Sloučený výběr zachová směr primárního.
                    *last = if primary && selection.anchor > selection.head {
                        Selection {
                            anchor: end,
                            head: start,
                        }
                    } else {
                        Selection {
                            anchor: start,
                            head: end,
                        }
                    };
                    *last_primary |= primary;
                }
                _ => merged.push((selection, primary)),
            }
        }
        merged
    }

    /// Uloží sloučené výběry zpět jako primární a ostatní.
    fn set_merged(&mut self, merged: Vec<(Selection, bool)>) {
        self.extra.clear();
        for (selection, primary) in merged {
            if primary {
                self.selection = selection;
            } else {
                self.extra.push(selection);
            }
        }
    }

    /// Přidá kurzor na `index`; stane se primárním.
    pub fn add_cursor(&mut self, index: usize) {
        let index = index.min(self.buffer.len_chars());
        self.extra.push(self.selection);
        self.selection = Selection::caret(index);
        self.goal_column = None;
        self.history.seal();
        let merged = self.merged();
        self.set_merged(merged);
    }

    /// Přidá kurzor o řádek výš (`-1`) nebo níž (`1`) ve stejném sloupci jako primární.
    pub fn add_cursor_vertical(&mut self, delta: isize) {
        let position = self.buffer.position(self.selection.head);
        let line = if delta < 0 {
            position.line.checked_sub(1)
        } else {
            Some(position.line + 1).filter(|line| *line < self.buffer.len_lines())
        };
        let Some(line) = line else {
            return;
        };
        let column = self.goal_column.unwrap_or(position.column);
        let index = self.buffer.index(crate::Position { line, column });
        self.add_cursor(index);
        self.goal_column = Some(column);
    }

    /// Ctrl+D: bez výběru vybere slovo pod kurzorem, jinak přidá výběr dalšího výskytu
    /// vybraného textu (dokola). Vrací, zda se něco změnilo.
    pub fn select_next_occurrence(&mut self) -> bool {
        if self.selection.is_empty() {
            let range = motion::word_range(&self.buffer, self.selection.head);
            if range.is_empty() {
                return false;
            }
            self.set_selection(range.start, range.end);
            return true;
        }
        let Some(needle) = self.selected_primary_text() else {
            return false;
        };
        let options = SearchOptions {
            case_sensitive: true,
            ..SearchOptions::default()
        };
        let Ok(Some(search)) = Search::new(&needle, options) else {
            return false;
        };
        let found = search.find_all(&self.text());
        let taken = self.selections();
        let after = taken.iter().map(|s| s.end()).max().unwrap_or(0);
        let free = |range: &&Range<usize>| {
            taken
                .iter()
                .all(|s| range.end <= s.start() || range.start >= s.end())
        };
        let next = found
            .iter()
            .filter(free)
            .find(|range| range.start >= after)
            .or_else(|| found.iter().find(free));
        let Some(next) = next else {
            return false;
        };
        let (start, end) = (next.start, next.end);
        self.extra.push(self.selection);
        self.selection = Selection {
            anchor: start,
            head: end,
        };
        self.goal_column = None;
        self.history.seal();
        let merged = self.merged();
        self.set_merged(merged);
        true
    }

    fn selected_primary_text(&self) -> Option<String> {
        (!self.selection.is_empty()).then(|| self.buffer.slice(self.selection.range()))
    }

    /// Text všech neprázdných výběrů, odděleně novými řádky (kopírování).
    pub(super) fn joined_selected_text(&self) -> Option<String> {
        let parts: Vec<String> = self
            .merged()
            .into_iter()
            .filter(|(s, _)| !s.is_empty())
            .map(|(s, _)| self.buffer.slice(s.range()))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    /// Posune všechny kurzory; výběry se sloučí, když se potkají.
    pub(super) fn move_all(&mut self, movement: Movement, extend: bool) {
        let merged = self.merged();
        let mut moved = Vec::with_capacity(merged.len());
        for (selection, primary) in merged {
            let target = self.target_of(selection, movement, extend, None).0;
            let next = Selection {
                anchor: if extend { selection.anchor } else { target },
                head: target,
            };
            moved.push((next, primary));
        }
        self.extra.clear();
        self.selection = moved
            .iter()
            .find(|(_, primary)| *primary)
            .map_or(self.selection, |(s, _)| *s);
        self.extra = moved
            .iter()
            .filter(|(_, primary)| !*primary)
            .map(|(s, _)| *s)
            .collect();
        let merged = self.merged();
        self.set_merged(merged);
        self.goal_column = None;
        self.history.seal();
    }

    /// Provede úpravu každého výběru najednou (jedno undo). `make` vrátí úpravu výběru.
    pub(super) fn edit_each(&mut self, make: impl Fn(&Editor, Selection) -> Edit) {
        let merged = self.merged();
        let edits: Vec<(Edit, bool)> = merged
            .iter()
            .map(|(selection, primary)| (make(self, *selection), *primary))
            .collect();
        self.apply_edits(edits);
    }

    fn apply_edits(&mut self, edits: Vec<(Edit, bool)>) {
        let before = (self.selection, self.extra.clone());
        // Výsledné výběry: začátek úpravy posunutý o změny délky všech předchozích úprav.
        let mut delta: isize = 0;
        let mut after: Vec<(Selection, bool)> = Vec::new();
        for (edit, primary) in &edits {
            let start = usize::try_from(edit.range.start as isize + delta).unwrap_or(0);
            after.push((Selection::caret(start + edit.caret), *primary));
            delta += edit.text.chars().count() as isize - edit.range.len() as isize;
        }
        // Aplikace odzadu, aby se pozice dřívějších úprav neposouvaly.
        let mut changes = Vec::new();
        for (edit, _) in edits.iter().rev() {
            if edit.range.is_empty() && edit.text.is_empty() {
                continue;
            }
            let removed = self.buffer.slice(edit.range.clone());
            self.apply(edit.range.start, edit.range.len(), &edit.text);
            changes.push(Change {
                at: edit.range.start,
                removed,
                inserted: edit.text.clone(),
            });
        }
        self.goal_column = None;
        let primary_after = after
            .iter()
            .find(|(_, primary)| *primary)
            .map_or(self.selection, |(s, _)| *s);
        self.extra.clear();
        self.selection = primary_after;
        self.extra = after
            .iter()
            .filter(|(_, primary)| !*primary)
            .map(|(s, _)| *s)
            .collect();
        let merged = self.merged();
        self.set_merged(merged);
        if !changes.is_empty() {
            self.history
                .record_group(changes, before, (self.selection, self.extra.clone()));
        }
    }

    /// Nahrazení textu na všech kurzorech; při stejném počtu řádků vloženého textu a kurzorů
    /// dostane každý kurzor jeden řádek.
    pub(super) fn insert_each(&mut self, text: &str) {
        let count = self.merged().len();
        let lines: Vec<&str> = text.split('\n').collect();
        let per_cursor = lines.len() == count && count > 1;
        let lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        let whole = text.to_owned();
        let order: Vec<Selection> = self.merged().into_iter().map(|(s, _)| s).collect();
        self.edit_each(|_, selection| {
            let chosen = if per_cursor {
                let index = order.iter().position(|s| *s == selection).unwrap_or(0);
                lines[index].clone()
            } else {
                whole.clone()
            };
            Edit::replace(selection.range(), chosen)
        });
    }

    /// Smazání (Backspace, Delete, slova) na všech kurzorech.
    pub(super) fn delete_each(&mut self, backward: bool, word: bool) {
        self.edit_each(|editor, selection| {
            if !selection.is_empty() {
                return Edit::replace(selection.range(), String::new());
            }
            let head = selection.head;
            let target = match (backward, word) {
                (true, false) => motion::prev_grapheme(&editor.buffer, head),
                (false, false) => motion::next_grapheme(&editor.buffer, head),
                (true, true) => motion::word_left(&editor.buffer, head),
                (false, true) => motion::word_right(&editor.buffer, head),
            };
            if target == head {
                Edit::nothing(head)
            } else {
                Edit::replace(target.min(head)..target.max(head), String::new())
            }
        });
    }

    /// Enter na všech kurzorech.
    pub(super) fn newline_each(&mut self) {
        self.edit_each(|editor, selection| editor.newline_edit(selection));
    }
}
