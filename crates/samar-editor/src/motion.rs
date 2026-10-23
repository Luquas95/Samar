use unicode_segmentation::GraphemeCursor;

use crate::buffer::Buffer;
use crate::history::CharClass;

/// Pohyb kurzoru, který model zvládne sám. Svislý pohyb po vizuálních (zalomených) řádcích
/// počítá widget ze sazby a výsledek zadá přes `Editor::set_selection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    Left,
    Right,
    /// O logický řádek výš (na prvním řádku na začátek dokumentu).
    Up,
    /// O logický řádek níž (na posledním řádku na konec dokumentu).
    Down,
    LineStart,
    LineEnd,
    WordLeft,
    WordRight,
    DocStart,
    DocEnd,
}

/// Hranice grafémového shluku před `index` (např. „á“ zapsané jako a + čárka je jeden shluk).
pub(crate) fn prev_grapheme(buffer: &Buffer, index: usize) -> usize {
    if index == 0 {
        return 0;
    }
    let position = buffer.position(index);
    if position.column == 0 {
        return index - 1;
    }
    let line = buffer.line_text(position.line);
    let byte = byte_of_column(&line, position.column);
    let boundary = GraphemeCursor::new(byte, line.len(), true)
        .prev_boundary(&line, 0)
        .ok()
        .flatten()
        .unwrap_or(0);
    index - (position.column - line[..boundary].chars().count())
}

/// Hranice grafémového shluku za `index`.
pub(crate) fn next_grapheme(buffer: &Buffer, index: usize) -> usize {
    if index >= buffer.len_chars() {
        return buffer.len_chars();
    }
    let position = buffer.position(index);
    let line = buffer.line_text(position.line);
    if position.column >= line.chars().count() {
        return index + 1;
    }
    let byte = byte_of_column(&line, position.column);
    let boundary = GraphemeCursor::new(byte, line.len(), true)
        .next_boundary(&line, 0)
        .ok()
        .flatten()
        .unwrap_or(line.len());
    index + (line[..boundary].chars().count() - position.column)
}

pub(crate) fn word_left(buffer: &Buffer, index: usize) -> usize {
    let mut i = index.min(buffer.len_chars());
    if i == 0 {
        return 0;
    }
    if buffer.char_at(i - 1) == Some('\n') {
        return i - 1;
    }
    while i > 0 && is_blank(buffer.char_at(i - 1)) {
        i -= 1;
    }
    if let Some(class) = i
        .checked_sub(1)
        .and_then(|j| buffer.char_at(j))
        .map(CharClass::of)
    {
        while i > 0 && buffer.char_at(i - 1).map(CharClass::of) == Some(class) {
            i -= 1;
        }
    }
    i
}

pub(crate) fn word_right(buffer: &Buffer, index: usize) -> usize {
    let len = buffer.len_chars();
    let mut i = index.min(len);
    if i == len {
        return len;
    }
    if buffer.char_at(i) == Some('\n') {
        return i + 1;
    }
    while i < len && is_blank(buffer.char_at(i)) {
        i += 1;
    }
    if let Some(class) = buffer.char_at(i).map(CharClass::of) {
        while i < len && buffer.char_at(i).map(CharClass::of) == Some(class) {
            i += 1;
        }
    }
    i
}

/// Mezera nebo tabulátor (ne konec řádku).
fn is_blank(c: Option<char>) -> bool {
    c.is_some_and(|c| c != '\n' && c.is_whitespace())
}

/// Rozsah slova (nebo souvislého úseku stejné třídy) kolem `index`, pro dvojklik.
pub(crate) fn word_range(buffer: &Buffer, index: usize) -> std::ops::Range<usize> {
    let len = buffer.len_chars();
    let index = index.min(len);
    let class_at = |i: usize| buffer.char_at(i).filter(|c| *c != '\n').map(CharClass::of);
    let anchor = if class_at(index).is_some() {
        Some(index)
    } else {
        index.checked_sub(1).filter(|i| class_at(*i).is_some())
    };
    let Some(anchor) = anchor else {
        return index..index;
    };
    let class = class_at(anchor);
    let mut start = anchor;
    while start > 0 && class_at(start - 1) == class {
        start -= 1;
    }
    let mut end = anchor;
    while end < len && class_at(end) == class {
        end += 1;
    }
    start..end
}

fn byte_of_column(line: &str, column: usize) -> usize {
    line.char_indices()
        .nth(column)
        .map_or(line.len(), |(byte, _)| byte)
}
