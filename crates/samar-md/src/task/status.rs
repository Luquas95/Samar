//! Stavy úkolů: znak mezi závorkami `[ ]`, jeho druh a stav, na který se přepne klikem.
//! Výchozí sada odpovídá pluginu Tasks (` `, `x`, `/`, `-`) doplněné o běžné stavy z motivů
//! Obsidianu (`>`, `<`, `?`, `!`); vlastní stavy přidá `[[tasks.status]]` v `config.toml`.

/// Druh stavu; podle něj se úkol počítá jako otevřený, hotový nebo zrušený.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusKind {
    /// Otevřený (`[ ]` a neznámé znaky).
    Todo,
    /// Rozpracovaný (`[/]`), stále otevřený.
    InProgress,
    /// Hotový (`[x]`).
    Done,
    /// Zrušený (`[-]`).
    Cancelled,
    /// Není úkol: v seznamech úkolů se nezobrazuje (např. poznámka v seznamu).
    NonTask,
}

impl StatusKind {
    /// Název v konfiguraci (`kind = "in-progress"`).
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "todo" => Self::Todo,
            "in-progress" | "in_progress" => Self::InProgress,
            "done" => Self::Done,
            "cancelled" | "canceled" => Self::Cancelled,
            "non-task" | "non_task" => Self::NonTask,
            _ => return None,
        })
    }

    /// Úkol tohoto druhu je ještě k udělání.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Todo | Self::InProgress)
    }

    /// Úkol je uzavřený (hotový nebo zrušený).
    pub fn is_closed(self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }
}

/// Jeden stav: znak, název, druh a znak, na který se přepne klikem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStatus {
    pub symbol: char,
    pub name: String,
    pub kind: StatusKind,
    pub next: char,
}

impl TaskStatus {
    pub fn new(symbol: char, name: &str, kind: StatusKind, next: char) -> Self {
        Self {
            symbol,
            name: name.to_owned(),
            kind,
            next,
        }
    }
}

/// Sada stavů vaultu. Neznámý znak je otevřený úkol, který se klikem dokončí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStatuses {
    statuses: Vec<TaskStatus>,
}

impl Default for TaskStatuses {
    fn default() -> Self {
        use StatusKind::{Cancelled, Done, InProgress, NonTask, Todo};
        Self {
            statuses: vec![
                TaskStatus::new(' ', "K udělání", Todo, 'x'),
                TaskStatus::new('x', "Hotovo", Done, ' '),
                TaskStatus::new('X', "Hotovo", Done, ' '),
                TaskStatus::new('/', "Rozpracováno", InProgress, 'x'),
                TaskStatus::new('-', "Zrušeno", Cancelled, ' '),
                TaskStatus::new('>', "Odloženo", Todo, 'x'),
                TaskStatus::new('<', "Naplánováno", Todo, 'x'),
                TaskStatus::new('?', "Otázka", Todo, 'x'),
                TaskStatus::new('!', "Důležité", Todo, 'x'),
                TaskStatus::new('"', "Citát", NonTask, '"'),
            ],
        }
    }
}

impl TaskStatuses {
    /// Výchozí sada doplněná (nebo přepsaná) vlastními stavy se stejným znakem.
    pub fn with(custom: impl IntoIterator<Item = TaskStatus>) -> Self {
        let mut set = Self::default();
        for status in custom {
            match set.statuses.iter_mut().find(|s| s.symbol == status.symbol) {
                Some(existing) => *existing = status,
                None => set.statuses.push(status),
            }
        }
        set
    }

    /// Stav podle znaku; neznámý znak je otevřený úkol se jménem podle znaku.
    pub fn get(&self, symbol: char) -> TaskStatus {
        self.statuses
            .iter()
            .find(|s| s.symbol == symbol)
            .cloned()
            .unwrap_or_else(|| TaskStatus::new(symbol, &symbol.to_string(), StatusKind::Todo, 'x'))
    }

    pub fn kind(&self, symbol: char) -> StatusKind {
        self.get(symbol).kind
    }

    /// Znak, na který se stav přepne klikem.
    pub fn next(&self, symbol: char) -> char {
        self.get(symbol).next
    }

    /// Všechny známé stavy v pořadí (výchozí, pak vlastní).
    pub fn all(&self) -> &[TaskStatus] {
        &self.statuses
    }
}
