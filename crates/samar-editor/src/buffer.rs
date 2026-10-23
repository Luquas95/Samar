use std::fmt;
use std::ops::Range;

use ropey::Rope;

/// Pozice v dokumentu: řádek a sloupec, oboje od nuly, sloupec ve znacích.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Textový obsah dokumentu v ropě. Řádky se dělí jen podle `\n`; za posledním `\n`
/// vždy následuje (případně prázdný) řádek, takže `len_lines() >= 1`.
#[derive(Debug, Clone, Default)]
pub struct Buffer {
    rope: Rope,
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
        }
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn char_at(&self, index: usize) -> Option<char> {
        self.rope.get_char(index)
    }

    /// Text řádku bez koncového `\n`; mimo dokument prázdný řetězec.
    pub fn line_text(&self, line: usize) -> String {
        let Some(slice) = self.rope.get_line(line) else {
            return String::new();
        };
        let mut text = slice.to_string();
        if text.ends_with('\n') {
            text.pop();
        }
        text
    }

    /// Délka řádku ve znacích bez koncového `\n`.
    pub fn line_len_chars(&self, line: usize) -> usize {
        let Some(slice) = self.rope.get_line(line) else {
            return 0;
        };
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len - 1
        } else {
            len
        }
    }

    /// Index prvního znaku řádku (řádek se ořízne na poslední).
    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_char(line.min(self.len_lines() - 1))
    }

    pub fn line_of(&self, index: usize) -> usize {
        self.rope.char_to_line(index.min(self.len_chars()))
    }

    pub fn position(&self, index: usize) -> Position {
        let index = index.min(self.len_chars());
        let line = self.rope.char_to_line(index);
        Position {
            line,
            column: index - self.rope.line_to_char(line),
        }
    }

    /// Opak [`Buffer::position`]; mimo dokument se pozice ořízne.
    pub fn index(&self, position: Position) -> usize {
        let line = position.line.min(self.len_lines() - 1);
        self.line_start(line) + position.column.min(self.line_len_chars(line))
    }

    pub fn slice(&self, range: Range<usize>) -> String {
        let end = range.end.min(self.len_chars());
        let start = range.start.min(end);
        self.rope.slice(start..end).to_string()
    }

    pub(crate) fn insert(&mut self, index: usize, text: &str) {
        self.rope.insert(index.min(self.len_chars()), text);
    }

    pub(crate) fn remove(&mut self, range: Range<usize>) {
        let end = range.end.min(self.len_chars());
        let start = range.start.min(end);
        self.rope.remove(start..end);
    }
}

impl fmt::Display for Buffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for chunk in self.rope.chunks() {
            f.write_str(chunk)?;
        }
        Ok(())
    }
}
