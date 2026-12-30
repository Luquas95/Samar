//! Úkoly: řádky `- [ ]` s metadaty ve stylu pluginu Tasks (📅 ⏳ 🛫 ➕ ✅ ❌ 🔁 🆔 ⛔ a priority).

use std::ops::Range;

mod edit;
mod recurrence;
mod rrule;
mod status;
mod toggle;

#[cfg(test)]
mod tests;

pub use edit::{
    TaskFields, edit_task_line, move_task_to_heading, plain_task_text, priority_emoji,
    retag_task_line,
};
pub use recurrence::{MonthDay, Recurrence, Unit};
pub use status::{StatusKind, TaskStatus, TaskStatuses};
pub use toggle::{NewInstance, ToggleOptions, set_task_status, task_status_at, toggle_task};

/// Úkol v seznamu. Stav je libovolný znak mezi závorkami (`' '`, `x`, `/`, `-`…).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Task {
    pub status: char,
    /// Text úkolu bez metadat.
    pub title: String,
    /// Celý text za zaškrtávacím políčkem včetně metadat.
    pub text: String,
    /// Řádek v textu (od 0).
    pub line: usize,
    /// Rozsah řádku úkolu bez zalomení.
    pub range: Range<usize>,
    /// Hloubka vnoření v seznamech (0 = nejvyšší úroveň).
    pub depth: usize,
    /// Index nadřazeného úkolu v `Document::tasks`.
    pub parent: Option<usize>,
    pub due: Option<String>,
    pub scheduled: Option<String>,
    pub start: Option<String>,
    pub created: Option<String>,
    pub done: Option<String>,
    pub cancelled: Option<String>,
    pub priority: Option<Priority>,
    pub recurrence: Option<String>,
    pub id: Option<String>,
    pub depends_on: Option<String>,
    /// Text nadpisu sekce, ve které úkol je (bez značek).
    pub heading: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    Lowest,
    Low,
    Medium,
    High,
    Highest,
}

impl Task {
    /// Hotový úkol (`x` / `X`).
    pub fn is_done(&self) -> bool {
        matches!(self.status, 'x' | 'X')
    }

    /// ID úkolů, na kterých tento závisí (`⛔ abc, def`).
    pub fn dependencies(&self) -> Vec<String> {
        dependencies(self.depends_on.as_deref().unwrap_or_default())
    }

    /// Rozebrané pravidlo opakování, je-li platné.
    pub fn recurrence_rule(&self) -> Option<Recurrence> {
        Recurrence::parse(self.recurrence.as_deref()?)
    }
}

/// ID z hodnoty `⛔` (oddělená čárkou nebo mezerou).
pub fn dependencies(text: &str) -> Vec<String> {
    text.split([',', ' '])
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) const MARKERS: [&str; 14] = [
    "📅", "⏳", "🛫", "➕", "✅", "❌", "🔁", "🆔", "⛔", "🔺", "⏫", "🔼", "🔽", "⏬",
];

/// Úkol z položky seznamu začínající na `item.start`, nebo `None`, není-li to úkol.
pub(crate) fn parse_item(
    text: &str,
    item: Range<usize>,
    depth: usize,
    parent: Option<usize>,
) -> Option<Task> {
    let start = item.start;
    let line_end = text[start..]
        .find(['\n', '\r'])
        .map_or(text.len(), |n| start + n);
    let line = &text[start..line_end];
    let after_marker = strip_list_marker(line)?;
    let mut chars = after_marker.chars();
    if chars.next()? != '[' {
        return None;
    }
    let status = chars.next()?;
    if chars.next()? != ']' || !matches!(chars.next(), None | Some(' ' | '\t')) {
        return None;
    }
    let body = chars.as_str().trim();
    let line_number = text[..start].bytes().filter(|b| *b == b'\n').count();
    let mut task = Task {
        status,
        title: String::new(),
        text: body.to_owned(),
        line: line_number,
        range: start..line_end,
        depth,
        parent,
        ..Task::default()
    };
    metadata(body, &mut task);
    Some(task)
}

fn strip_list_marker(line: &str) -> Option<&str> {
    let rest = if let Some(rest) = line.strip_prefix(['-', '*', '+']) {
        rest
    } else {
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        line[digits..]
            .strip_prefix(['.', ')'])
            .filter(|_| digits > 0)?
    };
    rest.strip_prefix([' ', '\t']).map(str::trim_start)
}

pub(crate) fn metadata(body: &str, task: &mut Task) {
    let clean: String = body.replace('\u{fe0f}', "");
    let mut marks: Vec<(usize, &str)> = Vec::new();
    for marker in MARKERS {
        marks.extend(clean.match_indices(marker));
    }
    marks.sort_unstable();
    task.title = clean[..marks.first().map_or(clean.len(), |m| m.0)]
        .trim()
        .to_owned();
    for (n, (at, marker)) in marks.iter().enumerate() {
        let from = at + marker.len();
        let to = marks.get(n + 1).map_or(clean.len(), |m| m.0);
        let value = clean[from..to].trim();
        let first_word = value.split_whitespace().next().map(str::to_owned);
        let whole = (!value.is_empty()).then(|| value.to_owned());
        match *marker {
            "📅" => task.due = first_word,
            "⏳" => task.scheduled = first_word,
            "🛫" => task.start = first_word,
            "➕" => task.created = first_word,
            "✅" => task.done = first_word,
            "❌" => task.cancelled = first_word,
            "🔁" => task.recurrence = whole,
            "🆔" => task.id = first_word,
            "⛔" => task.depends_on = whole,
            "🔺" => task.priority = Some(Priority::Highest),
            "⏫" => task.priority = Some(Priority::High),
            "🔼" => task.priority = Some(Priority::Medium),
            "🔽" => task.priority = Some(Priority::Low),
            "⏬" => task.priority = Some(Priority::Lowest),
            _ => {}
        }
    }
}
