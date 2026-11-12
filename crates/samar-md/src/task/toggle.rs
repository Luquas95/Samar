//! Změna stavu úkolu na řádku: přepíše znak stavu, doplní nebo odebere datum dokončení
//! (`✅`) a zrušení (`❌`) a u opakovaného úkolu (`🔁`) vloží novou instanci s posunutými daty.
//! Pracuje nad jedním řádkem; editor výsledek použije jako jednu úpravu (jedno undo).

use chrono::NaiveDate;

use super::recurrence::Recurrence;
use super::status::{StatusKind, TaskStatuses};
use super::{Task, metadata};

/// Kam se vloží nová instance opakovaného úkolu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewInstance {
    /// Nad dokončený úkol (výchozí, jako Tasks).
    #[default]
    Above,
    Below,
}

/// Nastavení dokončování úkolů.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToggleOptions {
    /// Dnešní datum (místní čas).
    pub today: NaiveDate,
    /// Doplnit `✅ datum` při dokončení.
    pub done_date: bool,
    /// Doplnit `❌ datum` při zrušení.
    pub cancelled_date: bool,
    pub new_instance: NewInstance,
}

impl ToggleOptions {
    pub fn new(today: NaiveDate) -> Self {
        Self {
            today,
            done_date: true,
            cancelled_date: true,
            new_instance: NewInstance::Above,
        }
    }
}

const DATE_FORMAT: &str = "%Y-%m-%d";

/// Úkol na řádku: bajtová pozice znaku stavu a znak. Řádek může být odsazený a v citaci nebo
/// calloutu (`> - [ ] …`).
pub fn task_status_at(line: &str) -> Option<(usize, char)> {
    let mut at = 0;
    loop {
        let rest = &line[at..];
        let trimmed = rest.trim_start_matches([' ', '\t']);
        at += rest.len() - trimmed.len();
        if trimmed.starts_with('>') {
            at += 1;
        } else {
            break;
        }
    }
    let rest = &line[at..];
    let marker = if rest.starts_with(['-', '*', '+']) {
        1
    } else {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) || !rest[digits..].starts_with(['.', ')']) {
            return None;
        }
        digits + 1
    };
    let after = &rest[marker..];
    let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
    if spaces == 0 {
        return None;
    }
    let open = at + marker + spaces;
    let mut chars = line[open..].char_indices();
    if chars.next()?.1 != '[' {
        return None;
    }
    let (offset, status) = chars.next()?;
    let (close, bracket) = chars.next()?;
    if bracket != ']'
        || !matches!(
            line[open + close + 1..].chars().next(),
            None | Some(' ' | '\t')
        )
    {
        return None;
    }
    Some((open + offset, status))
}

/// Přepne úkol na řádku na další stav (klik na zaškrtávátko). Vrací nový text řádku (u opakování
/// i s novou instancí, oddělenou `\n`), nebo `None`, není-li na řádku úkol.
pub fn toggle_task(line: &str, statuses: &TaskStatuses, options: &ToggleOptions) -> Option<String> {
    let (_, status) = task_status_at(line)?;
    set_task_status(line, statuses.next(status), statuses, options)
}

/// Nastaví úkolu na řádku stav `symbol`; vrací nový text řádku jako [`toggle_task`].
pub fn set_task_status(
    line: &str,
    symbol: char,
    statuses: &TaskStatuses,
    options: &ToggleOptions,
) -> Option<String> {
    let (at, old) = task_status_at(line)?;
    let old_kind = statuses.kind(old);
    let new_kind = statuses.kind(symbol);
    let prefix = &line[..at];
    let body_start = at + old.len_utf8() + 1;
    let body = &line[body_start..];
    let today = options.today.format(DATE_FORMAT).to_string();

    let mut new_body = body.to_owned();
    if old_kind == StatusKind::Done && new_kind != StatusKind::Done {
        new_body = remove_meta(&new_body, "✅");
    }
    if old_kind == StatusKind::Cancelled && new_kind != StatusKind::Cancelled {
        new_body = remove_meta(&new_body, "❌");
    }
    let completed = new_kind == StatusKind::Done && old_kind != StatusKind::Done;
    if completed && options.done_date && find_meta(&new_body, "✅").is_none() {
        new_body = append_meta(&new_body, &format!("✅ {today}"));
    }
    if new_kind == StatusKind::Cancelled
        && old_kind != StatusKind::Cancelled
        && options.cancelled_date
        && find_meta(&new_body, "❌").is_none()
    {
        new_body = append_meta(&new_body, &format!("❌ {today}"));
    }
    let changed = format!("{prefix}{symbol}]{new_body}");
    if !completed {
        return Some(changed);
    }
    let Some(next) = next_instance(prefix, body, statuses.next(symbol), statuses, options) else {
        return Some(changed);
    };
    Some(match options.new_instance {
        NewInstance::Above => format!("{next}\n{changed}"),
        NewInstance::Below => format!("{changed}\n{next}"),
    })
}

/// Nová instance opakovaného úkolu: otevřený stav, data posunutá podle pravidla, bez `✅`/`❌`,
/// `➕` na dnešek. `None`, nemá-li úkol platné opakování.
fn next_instance(
    prefix: &str,
    body: &str,
    after_done: char,
    statuses: &TaskStatuses,
    options: &ToggleOptions,
) -> Option<String> {
    let mut task = empty_task();
    metadata(body.trim(), &mut task);
    let rule = Recurrence::parse(task.recurrence.as_deref()?)?;
    let date = |value: &Option<String>| {
        value
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, DATE_FORMAT).ok())
    };
    let base = date(&task.due)
        .or_else(|| date(&task.scheduled))
        .or_else(|| date(&task.start));
    let mut text = remove_meta(&remove_meta(body, "✅"), "❌");
    if let Some(base) = base {
        let from = if rule.when_done { options.today } else { base };
        let next = rule.next(from)?;
        let delta = next.signed_duration_since(base);
        for (marker, value) in [
            ("📅", &task.due),
            ("⏳", &task.scheduled),
            ("🛫", &task.start),
        ] {
            if let Some(old) = date(value)
                && let Some(new) = old.checked_add_signed(delta)
            {
                text = replace_meta(&text, marker, &new.format(DATE_FORMAT).to_string());
            }
        }
    }
    if find_meta(&text, "➕").is_some() {
        let today = options.today.format(DATE_FORMAT).to_string();
        text = replace_meta(&text, "➕", &today);
    }
    let status = if statuses.kind(after_done).is_open() {
        after_done
    } else {
        ' '
    };
    Some(format!("{prefix}{status}]{text}"))
}

fn empty_task() -> Task {
    Task {
        status: ' ',
        title: String::new(),
        text: String::new(),
        line: 0,
        range: 0..0,
        depth: 0,
        parent: None,
        due: None,
        scheduled: None,
        start: None,
        created: None,
        done: None,
        cancelled: None,
        priority: None,
        recurrence: None,
        id: None,
        depends_on: None,
    }
}

/// Rozsah značky (i s variačním selektorem) a hodnoty za ní (data nebo slova bez značek).
fn find_meta(body: &str, marker: &str) -> Option<std::ops::Range<usize>> {
    let start = body.find(marker)?;
    let mut end = start + marker.len();
    if body[end..].starts_with('\u{fe0f}') {
        end += '\u{fe0f}'.len_utf8();
    }
    let rest = &body[end..];
    let value = rest.trim_start();
    let word = value
        .split_whitespace()
        .next()
        .filter(|w| NaiveDate::parse_from_str(w, DATE_FORMAT).is_ok());
    if let Some(word) = word {
        end += rest.len() - value.len() + word.len();
    }
    Some(start..end)
}

/// Odebere značku i s hodnotou a mezerou před ní.
fn remove_meta(body: &str, marker: &str) -> String {
    let Some(range) = find_meta(body, marker) else {
        return body.to_owned();
    };
    let before = body[..range.start].trim_end_matches([' ', '\t']);
    format!("{before}{}", &body[range.end..])
}

/// Nahradí datum za značkou.
fn replace_meta(body: &str, marker: &str, value: &str) -> String {
    let Some(range) = find_meta(body, marker) else {
        return body.to_owned();
    };
    format!(
        "{}{marker} {value}{}",
        &body[..range.start],
        &body[range.end..]
    )
}

/// Přidá metadata na konec řádku, před případné ID bloku `^id`.
fn append_meta(body: &str, meta: &str) -> String {
    let trimmed = body.trim_end();
    if let Some(at) = trimmed.rfind(" ^") {
        let id = &trimmed[at + 2..];
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return format!("{} {meta}{}", &trimmed[..at], &trimmed[at..]);
        }
    }
    if trimmed.is_empty() {
        format!(" {meta}")
    } else {
        format!("{trimmed} {meta}")
    }
}
