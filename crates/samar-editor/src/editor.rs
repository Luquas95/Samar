use std::borrow::Cow;
use std::ops::Range;

use crate::buffer::{Buffer, Position};
use crate::history::{Change, CharClass, EditKind, History};
use crate::motion::{self, Movement};
use crate::selection::Selection;

mod lines;
pub use lines::{ListKind, looks_like_url};
mod multi;
mod smart;

/// Náhrada řádků po úpravě: řádky `first_line..first_line + removed_lines` původního textu
/// jsou teď řádky `first_line..first_line + inserted_lines`. Podle toho si widget
/// přepočítá sazbu jen pro změněné řádky, ne pro celý dokument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineEdit {
    pub first_line: usize,
    pub removed_lines: usize,
    pub inserted_lines: usize,
}

/// Úsek změněný [`Editor::replace_changed`]: začátek a délka společného konce.
struct Changed {
    start: usize,
    suffix: usize,
}

/// Editor jednoho dokumentu: text, výběr a historie změn.
#[derive(Debug, Default)]
pub struct Editor {
    buffer: Buffer,
    selection: Selection,
    /// Další kurzory a výběry (více kurzorů); primární je `selection`.
    extra: Vec<Selection>,
    /// Sloupec, který se drží při svislém pohybu přes kratší řádky.
    goal_column: Option<usize>,
    history: History,
    line_edits: Vec<LineEdit>,
    /// Zvyšuje se při každé změně textu (i undo a redo); slouží k poznání neuložených změn.
    revision: u64,
    /// Kolik mezer vloží Tab; 0 = tabulátor.
    indent_spaces: usize,
}

impl Editor {
    pub fn new(text: &str) -> Self {
        Self {
            buffer: Buffer::new(text),
            ..Self::default()
        }
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// Tab vloží `spaces` mezer místo tabulátoru (0 = tabulátor).
    pub fn set_indent_spaces(&mut self, spaces: usize) {
        self.indent_spaces = spaces.min(8);
    }

    pub fn indent_spaces(&self) -> usize {
        self.indent_spaces
    }

    /// Text jedné úrovně odsazení.
    pub(crate) fn indent_unit(&self) -> String {
        if self.indent_spaces == 0 {
            "\t".to_owned()
        } else {
            " ".repeat(self.indent_spaces)
        }
    }

    pub fn text(&self) -> String {
        self.buffer.to_string()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn cursor(&self) -> Position {
        self.buffer.position(self.selection.head)
    }

    pub fn selected_text(&self) -> Option<String> {
        if !self.extra.is_empty() {
            return self.joined_selected_text();
        }
        (!self.selection.is_empty()).then(|| self.buffer.slice(self.selection.range()))
    }

    /// Vrátí změny řádků od posledního volání, v pořadí, v jakém vznikly.
    pub fn drain_line_edits(&mut self) -> Vec<LineEdit> {
        std::mem::take(&mut self.line_edits)
    }

    // ---- výběr a pohyb ----

    /// Nastaví výběr (indexy se oříznou na dokument). Přeruší slučování úprav.
    pub fn set_selection(&mut self, anchor: usize, head: usize) {
        let len = self.buffer.len_chars();
        self.extra.clear();
        self.selection = Selection {
            anchor: anchor.min(len),
            head: head.min(len),
        };
        self.goal_column = None;
        self.history.seal();
    }

    pub fn select_all(&mut self) {
        self.set_selection(0, self.buffer.len_chars());
    }

    /// Rozsah slova kolem `index` (dvojklik).
    pub fn word_range(&self, index: usize) -> Range<usize> {
        motion::word_range(&self.buffer, index)
    }

    /// Rozsah řádku včetně koncového `\n` (trojklik).
    pub fn line_range(&self, index: usize) -> Range<usize> {
        let line = self.buffer.line_of(index);
        let start = self.buffer.line_start(line);
        let end = (start + self.buffer.line_len_chars(line) + 1).min(self.buffer.len_chars());
        start..end
    }

    /// Posune kurzor; s `extend` roztahuje výběr, jinak ho zruší.
    pub fn move_cursor(&mut self, movement: Movement, extend: bool) {
        if !self.extra.is_empty() {
            self.move_all(movement, extend);
            return;
        }
        let Selection { anchor, .. } = self.selection;
        let (target, goal) = self.target_of(self.selection, movement, extend, self.goal_column);
        self.selection = Selection {
            anchor: if extend { anchor } else { target },
            head: target,
        };
        self.goal_column = goal;
        self.history.seal();
    }

    /// Kam se přesune kurzor výběru při pohybu; druhá hodnota je cílový sloupec svislého pohybu.
    fn target_of(
        &self,
        selection: Selection,
        movement: Movement,
        extend: bool,
        goal_column: Option<usize>,
    ) -> (usize, Option<usize>) {
        let head = selection.head;
        let buffer = &self.buffer;
        let mut goal = None;
        let target = match movement {
            Movement::Left if !extend && !selection.is_empty() => selection.start(),
            Movement::Right if !extend && !selection.is_empty() => selection.end(),
            Movement::Left => motion::prev_grapheme(buffer, head),
            Movement::Right => motion::next_grapheme(buffer, head),
            Movement::WordLeft => motion::word_left(buffer, head),
            Movement::WordRight => motion::word_right(buffer, head),
            Movement::LineStart => buffer.line_start(buffer.line_of(head)),
            Movement::LineEnd => {
                let line = buffer.line_of(head);
                buffer.line_start(line) + buffer.line_len_chars(line)
            }
            Movement::DocStart => 0,
            Movement::DocEnd => buffer.len_chars(),
            Movement::Up | Movement::Down => {
                let position = buffer.position(head);
                let column = goal_column.unwrap_or(position.column);
                goal = Some(column);
                match movement {
                    Movement::Up if position.line == 0 => 0,
                    Movement::Down if position.line + 1 >= buffer.len_lines() => buffer.len_chars(),
                    Movement::Up => buffer.index(Position {
                        line: position.line - 1,
                        column,
                    }),
                    _ => buffer.index(Position {
                        line: position.line + 1,
                        column,
                    }),
                }
            }
        };
        (target, goal)
    }

    // ---- úpravy textu ----

    /// Vloží text na místo výběru (nebo kurzoru). Konce řádků se sjednotí na `\n`.
    pub fn insert(&mut self, text: &str) {
        let text = normalize_newlines(text);
        if text.is_empty() {
            return;
        }
        if !self.extra.is_empty() {
            self.insert_each(&text);
            return;
        }
        let mut chars = text.chars();
        let kind = match (chars.next(), chars.next()) {
            (Some(c), None) if c != '\n' && self.selection.is_empty() => {
                EditKind::Typing(CharClass::of(c))
            }
            _ => EditKind::Other,
        };
        self.replace(self.selection.range(), &text, kind);
    }

    /// Smaže výběr, jinak grafém před kurzorem.
    pub fn backspace(&mut self) {
        if !self.extra.is_empty() {
            self.delete_each(true, false);
            return;
        }
        if !self.selection.is_empty() {
            self.delete_selection();
            return;
        }
        let head = self.selection.head;
        if self.delete_empty_pair() {
            return;
        }
        let start = motion::prev_grapheme(&self.buffer, head);
        if start < head {
            self.replace(start..head, "", EditKind::Backspace);
        }
    }

    /// Smaže výběr, jinak grafém za kurzorem.
    pub fn delete(&mut self) {
        if !self.extra.is_empty() {
            self.delete_each(false, false);
            return;
        }
        if !self.selection.is_empty() {
            self.delete_selection();
            return;
        }
        let head = self.selection.head;
        let end = motion::next_grapheme(&self.buffer, head);
        if end > head {
            self.replace(head..end, "", EditKind::Delete);
        }
    }

    pub fn delete_word_backward(&mut self) {
        if !self.extra.is_empty() {
            self.delete_each(true, true);
            return;
        }
        if !self.selection.is_empty() {
            self.delete_selection();
            return;
        }
        let head = self.selection.head;
        let start = motion::word_left(&self.buffer, head);
        self.replace(start..head, "", EditKind::Other);
    }

    pub fn delete_word_forward(&mut self) {
        if !self.extra.is_empty() {
            self.delete_each(false, true);
            return;
        }
        if !self.selection.is_empty() {
            self.delete_selection();
            return;
        }
        let head = self.selection.head;
        let end = motion::word_right(&self.buffer, head);
        self.replace(head..end, "", EditKind::Other);
    }

    /// Smaže výběr a vrátí jeho text (vyjmout).
    pub fn delete_selection(&mut self) -> Option<String> {
        if !self.extra.is_empty() {
            let text = self.joined_selected_text()?;
            self.edit_each(|_, selection| {
                if selection.is_empty() {
                    multi::Edit::nothing(selection.head)
                } else {
                    multi::Edit::replace(selection.range(), String::new())
                }
            });
            return Some(text);
        }
        let text = self.selected_text()?;
        self.replace(self.selection.range(), "", EditKind::Other);
        Some(text)
    }

    /// Nahradí `range` textem `text` jednou úpravou (jedno undo) a kurzor dá za vložený text.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str) {
        let end = self.buffer.len_chars();
        self.replace(
            range.start.min(end)..range.end.min(end),
            &normalize_newlines(text),
            EditKind::Other,
        );
    }

    /// Nahradí všechny shody jednou úpravou (jedno undo); mění se jen úsek mezi první a poslední
    /// změnou. Vrací počet nahrazených shod.
    pub fn replace_all(&mut self, search: &crate::Search, template: &str) -> usize {
        let old = self.text();
        let (new, count) = search.replace_all(&old, template);
        if count == 0 || new == old {
            return count;
        }
        self.replace_changed(&old, &new);
        count
    }

    /// Nahradí celý text textem `new` (např. změna souboru na disku) jednou úpravou, takže ji
    /// jde vrátit a historie zůstane. Kurzor zůstane na své pozici (před změnou), nebo se
    /// posune o rozdíl délky (za ní).
    pub fn set_text(&mut self, new: &str) {
        let old = self.text();
        let new = normalize_newlines(new).into_owned();
        if new == old {
            return;
        }
        let selection = self.selection;
        let old_len = old.chars().count();
        let changed = self.replace_changed(&old, &new);
        let new_len = self.buffer.len_chars();
        let map = |index: usize| {
            if index <= changed.start {
                index
            } else if index >= old_len - changed.suffix {
                index + new_len - old_len
            } else {
                changed.start
            }
        };
        self.extra.clear();
        self.goal_column = None;
        self.selection = clamp(
            Selection {
                anchor: map(selection.anchor),
                head: map(selection.head),
            },
            new_len,
        );
    }

    /// Nahradí jen úsek mezi první a poslední odlišností `old` a `new` (jedno undo).
    fn replace_changed(&mut self, old: &str, new: &str) -> Changed {
        let new = normalize_newlines(new).into_owned();
        let prefix = old
            .chars()
            .zip(new.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take_while(|(a, b)| a == b)
            .count()
            .min(old.chars().count() - prefix)
            .min(new.chars().count() - prefix);
        let old_len = old.chars().count();
        let new_len = new.chars().count();
        let inserted: String = new
            .chars()
            .skip(prefix)
            .take(new_len - prefix - suffix)
            .collect();
        self.replace(prefix..old_len - suffix, &inserted, EditKind::Other);
        Changed {
            start: prefix,
            suffix,
        }
    }

    // ---- undo / redo ----

    /// Vrátí poslední skupinu změn. `false`, pokud není co vracet.
    pub fn undo(&mut self) -> bool {
        let Some(group) = self.history.pop_undo() else {
            return false;
        };
        for change in group.changes.iter().rev() {
            self.apply(change.at, change.inserted.chars().count(), &change.removed);
        }
        let len = self.buffer.len_chars();
        self.selection = clamp(group.before, len);
        self.extra = group.extra_before.iter().map(|s| clamp(*s, len)).collect();
        self.goal_column = None;
        self.history.push_redo(group);
        true
    }

    /// Znovu provede vrácenou skupinu změn. `false`, pokud není co opakovat.
    pub fn redo(&mut self) -> bool {
        let Some(group) = self.history.pop_redo() else {
            return false;
        };
        for change in &group.changes {
            self.apply(change.at, change.removed.chars().count(), &change.inserted);
        }
        let len = self.buffer.len_chars();
        self.selection = clamp(group.after, len);
        self.extra = group.extra_after.iter().map(|s| clamp(*s, len)).collect();
        self.goal_column = None;
        self.history.push_undo(group);
        true
    }

    // ---- vnitřek ----

    fn replace(&mut self, range: Range<usize>, text: &str, kind: EditKind) {
        let caret = Selection::caret(range.start + text.chars().count());
        self.replace_with(range, text, kind, caret);
    }

    /// Jako [`Editor::replace`], ale výběr po úpravě určí volající.
    fn replace_with(&mut self, range: Range<usize>, text: &str, kind: EditKind, after: Selection) {
        self.extra.clear();
        let before = self.selection;
        let removed = self.buffer.slice(range.clone());
        self.apply(range.start, range.len(), text);
        self.selection = after;
        self.goal_column = None;
        self.history.record(
            Change {
                at: range.start,
                removed,
                inserted: text.to_owned(),
            },
            kind,
            before,
            self.selection,
        );
    }

    /// Nahradí `remove` znaků od `at` textem `insert` a zapíše změnu řádků.
    fn apply(&mut self, at: usize, remove: usize, insert: &str) {
        let first_line = self.buffer.line_of(at);
        let last_removed_line = self.buffer.line_of(at + remove);
        self.buffer.remove(at..at + remove);
        self.buffer.insert(at, insert);
        self.revision += 1;
        let last_inserted_line = self.buffer.line_of(at + insert.chars().count());
        self.line_edits.push(LineEdit {
            first_line,
            removed_lines: last_removed_line - first_line + 1,
            inserted_lines: last_inserted_line - first_line + 1,
        });
    }
}

fn clamp(selection: Selection, len: usize) -> Selection {
    Selection {
        anchor: selection.anchor.min(len),
        head: selection.head.min(len),
    }
}

fn normalize_newlines(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}
