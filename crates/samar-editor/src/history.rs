use crate::selection::Selection;

/// Jedna elementární změna textu: na `at` se odebral řetězec `removed` a vložil `inserted`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
}

impl Change {
    fn removed_chars(&self) -> usize {
        self.removed.chars().count()
    }

    fn inserted_chars(&self) -> usize {
        self.inserted.chars().count()
    }
}

/// Třída znaku pro slučování psaní: změna třídy začne novou položku undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CharClass {
    Word,
    Space,
    Other,
}

impl CharClass {
    pub fn of(c: char) -> Self {
        if c.is_alphanumeric() || c == '_' {
            Self::Word
        } else if c.is_whitespace() {
            Self::Space
        } else {
            Self::Other
        }
    }
}

/// Druh úpravy; určuje, zda se slučuje s předchozí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    /// Psaní jednoho znaku; souvislé psaní stejné třídy se slučuje.
    Typing(CharClass),
    /// Souvislé mazání zpět (Backspace).
    Backspace,
    /// Souvislé mazání dopředu (Delete).
    Delete,
    /// Cokoli jiného (vložení, nahrazení výběru, mazání slov…): vždy samostatná položka.
    Other,
}

/// Skupina změn, kterou vrátí jedno undo.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub changes: Vec<Change>,
    pub before: Selection,
    pub after: Selection,
    /// Další kurzory před a po úpravě (více kurzorů), aby je undo a redo vrátily (#213).
    pub extra_before: Vec<Selection>,
    pub extra_after: Vec<Selection>,
}

/// Nejvýš tolik položek undo; starší se zapomenou (#214).
const MAX_GROUPS: usize = 1000;
/// Nejvýš tolik znaků textu (odebraného i vloženého) v historii undo.
const MAX_CHARS: usize = 8_000_000;

#[derive(Debug, Default)]
pub(crate) struct History {
    undo: Vec<Group>,
    redo: Vec<Group>,
    /// Druh poslední úpravy, dokud ji nepřeruší pohyb kurzoru nebo undo.
    open: Option<EditKind>,
}

impl Group {
    fn chars(&self) -> usize {
        self.changes
            .iter()
            .map(|change| change.removed.len() + change.inserted.len())
            .sum()
    }
}

impl History {
    /// Zapomene nejstarší položky nad limit počtu a velikosti; poslední zůstane vždy.
    fn trim(&mut self) {
        if self.undo.len() > MAX_GROUPS {
            let extra = self.undo.len() - MAX_GROUPS;
            self.undo.drain(..extra);
        }
        let mut total: usize = self.undo.iter().map(Group::chars).sum();
        let mut drop = 0;
        while total > MAX_CHARS && drop + 1 < self.undo.len() {
            total -= self.undo[drop].chars();
            drop += 1;
        }
        self.undo.drain(..drop);
    }

    /// Spojí dvě poslední položky undo do jedné (doprovodná úprava, např. přečíslování).
    pub fn join_last(&mut self) {
        if self.undo.len() < 2 {
            return;
        }
        if let (Some(last), Some(previous)) = (self.undo.pop(), self.undo.last_mut()) {
            previous.changes.extend(last.changes);
            previous.after = last.after;
            previous.extra_after = last.extra_after;
        }
        self.open = None;
    }

    /// Další úprava už se neslučuje s předchozí (pohyb kurzoru, změna výběru…).
    pub fn seal(&mut self) {
        self.open = None;
    }

    pub fn record(&mut self, change: Change, kind: EditKind, before: Selection, after: Selection) {
        self.redo.clear();
        let mergeable = self.open == Some(kind)
            && !matches!(kind, EditKind::Other)
            && self
                .undo
                .last()
                .and_then(|group| group.changes.last())
                .is_some_and(|last| adjacent(last, &change, kind));
        if mergeable && let Some(group) = self.undo.last_mut() {
            group.changes.push(change);
            group.after = after;
        } else {
            self.undo.push(Group {
                changes: vec![change],
                before,
                after,
                extra_before: Vec::new(),
                extra_after: Vec::new(),
            });
            self.trim();
        }
        self.open = Some(kind);
    }

    /// Několik změn jako jedna položka undo (úprava na více kurzorech).
    pub fn record_group(
        &mut self,
        changes: Vec<Change>,
        (before, extra_before): (Selection, Vec<Selection>),
        (after, extra_after): (Selection, Vec<Selection>),
    ) {
        self.redo.clear();
        self.undo.push(Group {
            changes,
            before,
            after,
            extra_before,
            extra_after,
        });
        self.trim();
        self.open = None;
    }

    pub fn pop_undo(&mut self) -> Option<Group> {
        self.open = None;
        self.undo.pop()
    }

    pub fn pop_redo(&mut self) -> Option<Group> {
        self.open = None;
        self.redo.pop()
    }

    pub fn push_redo(&mut self, group: Group) {
        self.redo.push(group);
    }

    pub fn push_undo(&mut self, group: Group) {
        self.undo.push(group);
    }
}

/// Navazuje `next` těsně na `last` tak, aby šlo obě změny vrátit jedním undo?
fn adjacent(last: &Change, next: &Change, kind: EditKind) -> bool {
    match kind {
        EditKind::Typing(_) => {
            last.removed.is_empty()
                && next.removed.is_empty()
                && last.at + last.inserted_chars() == next.at
        }
        EditKind::Backspace => next.at + next.removed_chars() == last.at,
        EditKind::Delete => next.at == last.at,
        EditKind::Other => false,
    }
}
