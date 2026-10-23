use std::ops::Range;

/// Výběr: `anchor` je pevný konec, `head` je konec s kurzorem. Prázdný výběr je jen kurzor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub const fn caret(index: usize) -> Self {
        Self {
            anchor: index,
            head: index,
        }
    }

    pub const fn is_empty(self) -> bool {
        self.anchor == self.head
    }

    pub fn start(self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn range(self) -> Range<usize> {
        self.start()..self.end()
    }
}
