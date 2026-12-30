//! Úprava úkolu po polích: řádek se rozebere na [`TaskFields`] (popis, stav, priorita, data,
//! opakování, ID, závislosti) a znovu se sestaví v pořadí pluginu Tasks. Používá ho dialog
//! úkolu, odložení a rychlá změna priority.

use jiff::Span;
use jiff::civil::Date;

use super::toggle::task_status_at;
use super::{MARKERS, Priority};

const DATE_FORMAT: &str = "%Y-%m-%d";

/// Pole úkolu. Data jsou text (`RRRR-MM-DD`), aby se zachovala i neplatná hodnota z poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFields {
    pub status: char,
    /// Popis bez metadat (může obsahovat tagy a odkazy).
    pub description: String,
    pub priority: Option<Priority>,
    pub recurrence: Option<String>,
    pub created: Option<String>,
    pub start: Option<String>,
    pub scheduled: Option<String>,
    pub due: Option<String>,
    pub cancelled: Option<String>,
    pub done: Option<String>,
    pub id: Option<String>,
    pub depends_on: Vec<String>,
    /// ID bloku `^abc` na konci řádku.
    pub block_id: Option<String>,
}

impl Default for TaskFields {
    fn default() -> Self {
        Self {
            status: ' ',
            description: String::new(),
            priority: None,
            recurrence: None,
            created: None,
            start: None,
            scheduled: None,
            due: None,
            cancelled: None,
            done: None,
            id: None,
            depends_on: Vec::new(),
            block_id: None,
        }
    }
}

/// Emoji priority.
pub fn priority_emoji(priority: Priority) -> &'static str {
    match priority {
        Priority::Highest => "🔺",
        Priority::High => "⏫",
        Priority::Medium => "🔼",
        Priority::Low => "🔽",
        Priority::Lowest => "⏬",
    }
}

impl TaskFields {
    /// Rozebere řádek úkolu; vrací předponu (odsazení, citace, odrážka a `[`) a pole.
    pub fn from_line(line: &str) -> Option<(String, Self)> {
        let (at, status) = task_status_at(line)?;
        let prefix = line[..at].to_owned();
        let body = line[at + status.len_utf8() + 1..].replace('\u{fe0f}', "");
        let mut fields = Self {
            status,
            ..Self::default()
        };
        let mut body = body.trim().to_owned();
        if let Some(space) = body.rfind(" ^") {
            let id = &body[space + 2..];
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                fields.block_id = Some(id.to_owned());
                body.truncate(space);
            }
        }
        let mut marks: Vec<(usize, &str)> = MARKERS
            .iter()
            .flat_map(|marker| body.match_indices(marker))
            .collect();
        marks.sort_unstable();
        let mut description = body[..marks.first().map_or(body.len(), |m| m.0)]
            .trim()
            .to_owned();
        let mut extra = Vec::new();
        for (n, (at, marker)) in marks.iter().enumerate() {
            let to = marks.get(n + 1).map_or(body.len(), |m| m.0);
            let value = body[at + marker.len()..to].trim();
            let mut words = value.split_whitespace();
            let first = words.next().map(str::to_owned);
            let rest: Vec<&str> = words.collect();
            let mut single = |slot: &mut Option<String>| {
                *slot = first.clone();
                extra.extend(rest.iter().map(|w| (*w).to_owned()));
            };
            match *marker {
                "📅" => single(&mut fields.due),
                "⏳" => single(&mut fields.scheduled),
                "🛫" => single(&mut fields.start),
                "➕" => single(&mut fields.created),
                "✅" => single(&mut fields.done),
                "❌" => single(&mut fields.cancelled),
                "🆔" => single(&mut fields.id),
                "🔁" => fields.recurrence = (!value.is_empty()).then(|| value.to_owned()),
                "⛔" => fields.depends_on = super::dependencies(value),
                emoji => {
                    fields.priority = PRIORITIES
                        .iter()
                        .find(|(e, _)| *e == emoji)
                        .map(|(_, p)| *p);
                    extra.extend(value.split_whitespace().map(str::to_owned));
                }
            }
        }
        // Text za metadaty (typicky tagy) patří k popisu, aby se neztratil.
        for word in extra {
            if !description.is_empty() {
                description.push(' ');
            }
            description.push_str(&word);
        }
        fields.description = description;
        Some((prefix, fields))
    }

    /// Text řádku s předponou `prefix` (z [`TaskFields::from_line`], nebo `- [`).
    pub fn render(&self, prefix: &str) -> String {
        let mut out = format!("{prefix}{}] {}", self.status, self.description.trim());
        let mut push = |marker: &str, value: Option<&str>| {
            if let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) {
                out.push(' ');
                out.push_str(marker);
                out.push(' ');
                out.push_str(value);
            }
        };
        push("🆔", self.id.as_deref());
        let depends = self.depends_on.join(",");
        push("⛔", Some(depends.as_str()));
        if let Some(priority) = self.priority {
            out.push(' ');
            out.push_str(priority_emoji(priority));
        }
        let mut push = |marker: &str, value: &Option<String>| {
            if let Some(value) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                out.push(' ');
                out.push_str(marker);
                out.push(' ');
                out.push_str(value);
            }
        };
        push("🔁", &self.recurrence);
        push("➕", &self.created);
        push("🛫", &self.start);
        push("⏳", &self.scheduled);
        push("📅", &self.due);
        push("❌", &self.cancelled);
        push("✅", &self.done);
        if let Some(block) = &self.block_id {
            out.push_str(" ^");
            out.push_str(block);
        }
        out
    }

    /// Odloží úkol o `days` dní: posune termín (jinak naplánování, jinak začátek) od
    /// pozdějšího z dneška a současného data. Vrací posunuté pole, nebo `None`, nemá-li úkol
    /// žádné z těchto dat.
    pub fn postpone(&mut self, days: u64, today: Date) -> Option<&'static str> {
        let (slot, name) = if self.due.is_some() {
            (&mut self.due, "📅")
        } else if self.scheduled.is_some() {
            (&mut self.scheduled, "⏳")
        } else if self.start.is_some() {
            (&mut self.start, "🛫")
        } else {
            return None;
        };
        let current = slot
            .as_deref()
            .and_then(|d| Date::strptime(DATE_FORMAT, d).ok())
            .unwrap_or(today);
        let days = Span::new().try_days(i64::try_from(days).ok()?).ok()?;
        let next = current.max(today).checked_add(days).ok()?;
        *slot = Some(next.strftime(DATE_FORMAT).to_string());
        Some(name)
    }

    /// Zvýší (`up`) nebo sníží prioritu o stupeň; bez priority je výchozí střed (žádná).
    pub fn shift_priority(&mut self, up: bool) {
        // Pořadí od nejnižší: ⏬ 🔽 (žádná) 🔼 ⏫ 🔺.
        const LADDER: [Option<Priority>; 6] = [
            Some(Priority::Lowest),
            Some(Priority::Low),
            None,
            Some(Priority::Medium),
            Some(Priority::High),
            Some(Priority::Highest),
        ];
        let at = LADDER.iter().position(|p| *p == self.priority).unwrap_or(2);
        let next = if up {
            (at + 1).min(LADDER.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.priority = LADDER[next];
    }
}

const PRIORITIES: [(&str, Priority); 5] = [
    ("🔺", Priority::Highest),
    ("⏫", Priority::High),
    ("🔼", Priority::Medium),
    ("🔽", Priority::Low),
    ("⏬", Priority::Lowest),
];

/// Upraví úkol na řádku funkcí `change`; vrací nový text řádku, nebo `None`, není-li na řádku
/// úkol nebo `change` vrátí `false`.
pub fn edit_task_line(line: &str, change: impl FnOnce(&mut TaskFields) -> bool) -> Option<String> {
    let (prefix, mut fields) = TaskFields::from_line(line)?;
    change(&mut fields).then(|| fields.render(&prefix))
}

/// Text z cizího zdroje (kalendářová služba) upravený tak, aby se dal vložit do řádku úkolu
/// jako popis nebo hodnota pole: jeden řádek bez řídicích znaků, bez značek metadat úkolu
/// (`📅`, `✅`, priority…) a bez ID bloku `^abc` na konci. Bez toho by zalomení řádku ve službě
/// vložilo do poznámky další řádky a značka v názvu by úkolu změnila pole.
pub fn plain_task_text(text: &str) -> String {
    let mut clean: String = text
        .chars()
        .filter(|c| *c != '\u{fe0f}')
        .map(|c| match c {
            '\u{85}' | '\u{2028}' | '\u{2029}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    for marker in MARKERS {
        clean = clean.replace(marker, " ");
    }
    let mut words: Vec<&str> = clean.split_whitespace().collect();
    while let Some(last) = words.last()
        && let Some(id) = last.strip_prefix('^')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        words.pop();
    }
    words.join(" ")
}

/// Vymění tag úkolu: odebere `#from` (je-li) a přidá `#to` (je-li) na konec popisu. Tag se
/// porovnává bez ohledu na velikost písmen. Vrací nový řádek, nebo `None`, není-li to úkol.
pub fn retag_task_line(line: &str, from: Option<&str>, to: Option<&str>) -> Option<String> {
    edit_task_line(line, |fields| {
        let mut words: Vec<String> = fields
            .description
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if let Some(from) = from {
            let from = from.trim_start_matches('#').to_lowercase();
            words.retain(|w| w.strip_prefix('#').map(str::to_lowercase) != Some(from.clone()));
        }
        if let Some(to) = to {
            let to = to.trim_start_matches('#');
            let present = words.iter().any(|w| {
                w.strip_prefix('#')
                    .is_some_and(|t| t.eq_ignore_ascii_case(to))
            });
            if !to.is_empty() && !present {
                words.push(format!("#{to}"));
            }
        }
        fields.description = words.join(" ");
        true
    })
}

/// Přesune řádek úkolu `line` (i s hlouběji odsazenými řádky pod ním) na konec sekce nadpisu
/// s textem `heading` ve stejné poznámce. Vrací nový text, nebo `None`, když nadpis neexistuje
/// nebo úkol už v sekci je.
pub fn move_task_to_heading(text: &str, line: usize, heading: &str) -> Option<String> {
    let separator = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let level = |l: &str| {
        let hashes = l.bytes().take_while(|b| *b == b'#').count();
        ((1..=6).contains(&hashes) && l[hashes..].starts_with(' ')).then_some(hashes)
    };
    let title = |l: &str| l.trim_start_matches('#').trim().to_owned();
    let target = lines
        .iter()
        .position(|l| level(l).is_some() && title(l) == heading.trim())?;
    let target_level = level(lines[target])?;
    let section_end = lines
        .iter()
        .enumerate()
        .skip(target + 1)
        .find(|(_, l)| level(l).is_some_and(|lv| lv <= target_level))
        .map_or(lines.len(), |(n, _)| n);
    let task = lines.get(line)?;
    task_status_at(task)?;
    if (target..section_end).contains(&line) {
        return None;
    }
    let indent = task.len() - task.trim_start().len();
    let block_end = lines
        .iter()
        .enumerate()
        .skip(line + 1)
        .find(|(_, l)| l.trim().is_empty() || l.len() - l.trim_start().len() <= indent)
        .map_or(lines.len(), |(n, _)| n);
    // Za poslední neprázdný řádek sekce.
    let mut insert_at = section_end;
    while insert_at > target + 1 && lines[insert_at - 1].trim().is_empty() {
        insert_at -= 1;
    }
    let block: Vec<&str> = lines[line..block_end].to_vec();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    for (n, l) in lines.iter().enumerate() {
        if n == insert_at {
            if insert_at == target + 1 {
                out.push("");
            }
            out.extend(block.iter().copied());
        }
        if !(line..block_end).contains(&n) {
            out.push(l);
        }
    }
    if insert_at >= lines.len() {
        out.extend(block);
    }
    Some(out.join(separator))
}
