//! Dotaz na úkoly v bloku ` ```tasks ` (syntaxe pluginu Tasks): jeden pokyn na řádek.
//!
//! - **Filtry** (všechny musí platit): `done`, `not done`, `due before tomorrow`,
//!   `scheduled in this week`, `has start date`, `priority is above medium`,
//!   `description includes text`, `path includes Projekty`, `tag includes #práce`,
//!   `heading includes`, `is recurring`, `is blocked`, `status.type is IN_PROGRESS`,
//!   `exclude sub-items` a jejich spojení `(…) AND (…)`, `(…) OR (…)`, `NOT (…)`.
//! - **Řazení:** `sort by due|scheduled|start|done|created|happens|priority|status|path|filename|
//!   description|heading|recurring|tag [reverse]`; nakonec výchozí pořadí (druh stavu, termín,
//!   priorita, cesta, řádek).
//! - **Seskupení:** `group by filename|folder|path|root|heading|backlink|status|status.type|
//!   priority|due|…|happens|recurring|tags [reverse]`.
//! - **Rozsah a vzhled:** `limit N`, `limit groups N`, `short mode`, `hide backlink`,
//!   `hide task count`, `hide due date` (a další pole), `explain`.
//! - `{{query.file.path}}`, `{{query.file.folder}}` a `{{query.file.filename}}` se nahradí
//!   cestou poznámky s blokem. Řádky s `#` na začátku jsou komentáře.

mod dates;
mod filter;

#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

use chrono::NaiveDate;
use samar_core::TaskOptions;
use samar_index::IndexedTask;
use samar_md::{Priority, StatusKind, TaskStatus, TaskStatuses, priority_emoji};

pub use dates::parse_date;
pub use filter::{DateField, Filter};
use filter::{filename, parse_filter, priority_rank, to_priority};

/// Stavy úkolů vaultu: výchozí sada doplněná o `[[tasks.status]]` z nastavení. Stav
/// s neznámým druhem se přeskočí a do `warnings` přibude varování. Bez `next` se hotový
/// a zrušený stav přepne na ` `, ostatní na `x`. Společné pro desktop i Android.
pub fn vault_statuses(options: &TaskOptions, warnings: &mut Vec<String>) -> TaskStatuses {
    let custom: Vec<TaskStatus> = options
        .statuses
        .iter()
        .filter_map(|def| {
            let Some(kind) = StatusKind::parse(&def.kind) else {
                warnings.push(format!("Úkoly: neznámý druh stavu „{}“.", def.kind));
                return None;
            };
            let next = def.next.unwrap_or(if kind.is_closed() { ' ' } else { 'x' });
            Some(TaskStatus::new(def.symbol, &def.name, kind, next))
        })
        .collect();
    TaskStatuses::with(custom)
}

/// Kontext dotazu: dnešek, poznámka s blokem, stavy vaultu.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub today: NaiveDate,
    /// Cesta poznámky s blokem (pro `{{query.file.path}}`).
    pub file: Option<&'a str>,
    pub statuses: &'a TaskStatuses,
}

/// Úkol s dopočtenými údaji, nad kterými dotaz běží.
#[derive(Debug, Clone)]
pub(crate) struct TaskView<'a> {
    pub task: &'a IndexedTask,
    pub kind: StatusKind,
    pub status_name: String,
    pub tags: Vec<String>,
    pub blocked: bool,
    pub blocking: bool,
}

/// Klíč řazení.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Date(DateField),
    Priority,
    Status,
    StatusName,
    Path,
    Filename,
    Description,
    Heading,
    Recurring,
    Tag,
}

/// Klíč seskupení.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupKey {
    Filename,
    Folder,
    Path,
    Root,
    Heading,
    Backlink,
    StatusName,
    StatusKind,
    Priority,
    Date(DateField),
    Recurring,
    Tags,
}

/// Pole, která se dají ve výsledku skrýt (`hide due date`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Priority,
    Recurrence,
    Created,
    Start,
    Scheduled,
    Due,
    Cancelled,
    Done,
    Id,
    DependsOn,
    Tags,
}

/// Rozebraný dotaz.
#[derive(Debug, Clone, Default)]
pub struct TaskQuery {
    filters: Vec<Filter>,
    sorts: Vec<(SortKey, bool)>,
    groups: Vec<(GroupKey, bool)>,
    limit: Option<usize>,
    group_limit: Option<usize>,
    /// Skrytá pole ve výsledku.
    pub hidden: HashSet<Field>,
    /// Krátký režim: jen popis a emoji polí bez hodnot.
    pub short: bool,
    /// Neukazovat, ze které poznámky úkol je.
    pub hide_backlink: bool,
    /// Neukazovat počet nalezených úkolů.
    pub hide_count: bool,
    /// Ukázat vysvětlení dotazu.
    pub explain: bool,
    /// Řádky dotazu, kterým Samar nerozumí.
    pub errors: Vec<String>,
    /// Pokyny dotazu pro `explain` (přeložené).
    pub lines: Vec<String>,
}

/// Skupina výsledku: názvy skupin na každé úrovni seskupení a indexy úkolů ve vstupu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub names: Vec<String>,
    pub tasks: Vec<usize>,
}

/// Výsledek dotazu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QueryResult {
    pub groups: Vec<Group>,
    /// Počet úkolů ve výsledku (po omezení).
    pub total: usize,
}

const HIDE_FIELDS: [(&str, Field); 13] = [
    ("priority", Field::Priority),
    ("recurrence rule", Field::Recurrence),
    ("created date", Field::Created),
    ("start date", Field::Start),
    ("scheduled date", Field::Scheduled),
    ("due date", Field::Due),
    ("cancelled date", Field::Cancelled),
    ("done date", Field::Done),
    ("id", Field::Id),
    ("depends on", Field::DependsOn),
    ("tags", Field::Tags),
    ("tag", Field::Tags),
    ("recurrence", Field::Recurrence),
];

/// Volby vzhledu pluginu Tasks, které Samar nemá a tiše přijme.
const IGNORED_LAYOUT: [&str; 7] = [
    "edit button",
    "postpone button",
    "urgency",
    "tree",
    "toolbar",
    "on completion",
    "status",
];

impl TaskQuery {
    /// Rozebere text bloku `tasks`.
    pub fn parse(source: &str, context: &Context) -> Self {
        let mut query = Self::default();
        for raw in source.lines() {
            let line = substitute(raw.trim(), context.file);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            query.lines.push(line.clone());
            if let Err(error) = query.instruction(&line, context.today) {
                query.errors.push(error);
            }
        }
        query
    }

    fn instruction(&mut self, line: &str, today: NaiveDate) -> Result<(), String> {
        let lower = line.to_lowercase();
        let unknown = || format!("neznámý pokyn „{line}“");
        if let Some(rest) = lower.strip_prefix("sort by ") {
            let (key, reverse) = reversed(rest);
            self.sorts
                .push((sort_key(key).ok_or_else(unknown)?, reverse));
        } else if let Some(rest) = lower.strip_prefix("group by ") {
            let (key, reverse) = reversed(rest);
            self.groups
                .push((group_key(key).ok_or_else(unknown)?, reverse));
        } else if let Some(rest) = lower.strip_prefix("limit groups ") {
            self.group_limit = Some(count(rest).ok_or_else(unknown)?);
        } else if let Some(rest) = lower.strip_prefix("limit ") {
            self.limit = Some(count(rest).ok_or_else(unknown)?);
        } else if lower == "short mode" || lower == "short" {
            self.short = true;
        } else if lower == "full mode" || lower == "full" {
            self.short = false;
        } else if lower == "explain" {
            self.explain = true;
        } else if lower == "ignore global query" {
        } else if let Some(rest) = lower
            .strip_prefix("hide ")
            .map(|r| (r, true))
            .or_else(|| lower.strip_prefix("show ").map(|r| (r, false)))
            .map(|(rest, hide)| (rest.trim(), hide))
        {
            let (what, hide) = rest;
            match what {
                "backlink" | "backlinks" => self.hide_backlink = hide,
                "task count" => self.hide_count = hide,
                other => {
                    if let Some((_, field)) = HIDE_FIELDS.iter().find(|(name, _)| *name == other) {
                        if hide {
                            self.hidden.insert(*field);
                        } else {
                            self.hidden.remove(field);
                        }
                    } else if !IGNORED_LAYOUT.contains(&other) {
                        return Err(unknown());
                    }
                }
            }
        } else {
            self.filters.push(parse_filter(line, today)?);
        }
        Ok(())
    }

    /// Spustí dotaz nad úkoly vaultu.
    pub fn run(&self, tasks: &[IndexedTask], context: &Context) -> QueryResult {
        let views = views(tasks, context.statuses);
        let mut selected: Vec<usize> = (0..views.len())
            .filter(|i| self.filters.iter().all(|f| f.matches(&views[*i])))
            .collect();
        selected.sort_by(|a, b| self.compare(&views[*a], &views[*b]));
        if let Some(limit) = self.limit {
            selected.truncate(limit);
        }
        let mut groups: Vec<Group> = Vec::new();
        if self.groups.is_empty() {
            if !selected.is_empty() {
                groups.push(Group {
                    names: Vec::new(),
                    tasks: selected.clone(),
                });
            }
        } else {
            // Klíč skupiny (řadící hodnota a název) na každé úrovni; úkol s více tagy je ve více
            // skupinách.
            let mut keyed: Vec<(Vec<(GroupSort, String)>, usize)> = Vec::new();
            for index in &selected {
                for key in self.group_keys(&views[*index], context.statuses) {
                    keyed.push((key, *index));
                }
            }
            keyed.sort_by(|(a, _), (b, _)| {
                a.iter()
                    .zip(b.iter())
                    .zip(self.groups.iter())
                    .map(|(((sa, _), (sb, _)), (_, reverse))| {
                        let order = sa.cmp(sb);
                        if *reverse { order.reverse() } else { order }
                    })
                    .find(|order| order.is_ne())
                    .unwrap_or(Ordering::Equal)
            });
            for (key, index) in keyed {
                let names: Vec<String> = key.into_iter().map(|(_, name)| name).collect();
                match groups.last_mut() {
                    Some(group) if group.names == names => group.tasks.push(index),
                    _ => groups.push(Group {
                        names,
                        tasks: vec![index],
                    }),
                }
            }
        }
        if let Some(limit) = self.group_limit {
            for group in &mut groups {
                group.tasks.truncate(limit);
            }
        }
        let total = groups
            .iter()
            .flat_map(|g| g.tasks.iter())
            .collect::<BTreeSet<_>>()
            .len();
        QueryResult { groups, total }
    }

    fn compare(&self, a: &TaskView, b: &TaskView) -> Ordering {
        let defaults = [
            (SortKey::Status, false),
            (SortKey::Date(DateField::Due), false),
            (SortKey::Priority, false),
            (SortKey::Path, false),
        ];
        self.sorts
            .iter()
            .chain(defaults.iter())
            .map(|(key, reverse)| {
                let order = sort_order(*key, a, b);
                if *reverse { order.reverse() } else { order }
            })
            .find(|order| order.is_ne())
            .unwrap_or_else(|| a.task.line.cmp(&b.task.line))
    }

    fn group_keys(
        &self,
        view: &TaskView,
        statuses: &TaskStatuses,
    ) -> Vec<Vec<(GroupSort, String)>> {
        let mut keys: Vec<Vec<(GroupSort, String)>> = vec![Vec::new()];
        for (key, _) in &self.groups {
            let values = group_values(*key, view, statuses);
            keys = keys
                .into_iter()
                .flat_map(|prefix| {
                    values.iter().map(move |value| {
                        let mut key = prefix.clone();
                        key.push(value.clone());
                        key
                    })
                })
                .collect();
        }
        keys
    }
}

/// Řadící hodnota skupiny: číslo (priorita, stav), datum (bez data na konci) nebo text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GroupSort {
    Number(u8),
    Date(Option<NaiveDate>),
    Text(String),
}

fn group_values(
    key: GroupKey,
    view: &TaskView,
    statuses: &TaskStatuses,
) -> Vec<(GroupSort, String)> {
    let t = view.task;
    let text = |value: String| vec![(GroupSort::Text(collate(&value)), value)];
    match key {
        GroupKey::Filename => text(filename(&t.path).to_owned()),
        GroupKey::Folder => text(match folder_of(&t.path) {
            "" => "/".to_owned(),
            folder => format!("{folder}/"),
        }),
        GroupKey::Path => text(t.path.trim_end_matches(".md").to_owned()),
        GroupKey::Root => text(match root_of(&t.path) {
            "" => "/".to_owned(),
            root => format!("{root}/"),
        }),
        GroupKey::Heading => text(t.heading.clone().unwrap_or_else(|| "(bez nadpisu)".into())),
        GroupKey::Backlink => text(match &t.heading {
            Some(heading) => format!("{} › {heading}", filename(&t.path)),
            None => filename(&t.path).to_owned(),
        }),
        GroupKey::StatusName => {
            let status = statuses.get(t.status);
            text(format!("{}: {}", status.symbol, status.name))
        }
        GroupKey::StatusKind => vec![(
            GroupSort::Number(kind_rank(view.kind)),
            kind_name(view.kind).to_owned(),
        )],
        GroupKey::Priority => {
            let priority = t.priority.and_then(to_priority);
            vec![(
                GroupSort::Number(5 - priority_rank(priority)),
                priority_name(priority).to_owned(),
            )]
        }
        GroupKey::Date(field) => {
            let date = field.date(view);
            let name = date.map_or_else(
                || "Bez data".to_owned(),
                |d| format!("{} {}", d.format("%Y-%m-%d"), weekday_name(d)),
            );
            vec![(GroupSort::Date(date.or(Some(NaiveDate::MAX))), name)]
        }
        GroupKey::Recurring => {
            let recurring = t.recurrence.is_some();
            vec![(
                GroupSort::Number(u8::from(!recurring)),
                if recurring {
                    "Opakovaný"
                } else {
                    "Neopakovaný"
                }
                .to_owned(),
            )]
        }
        GroupKey::Tags => {
            if view.tags.is_empty() {
                vec![(
                    GroupSort::Text("\u{10ffff}".into()),
                    "(bez tagů)".to_owned(),
                )]
            } else {
                view.tags
                    .iter()
                    .map(|tag| (GroupSort::Text(collate(tag)), format!("#{tag}")))
                    .collect()
            }
        }
    }
}

fn weekday_name(date: NaiveDate) -> &'static str {
    use chrono::Datelike;
    match date.weekday() {
        chrono::Weekday::Mon => "pondělí",
        chrono::Weekday::Tue => "úterý",
        chrono::Weekday::Wed => "středa",
        chrono::Weekday::Thu => "čtvrtek",
        chrono::Weekday::Fri => "pátek",
        chrono::Weekday::Sat => "sobota",
        chrono::Weekday::Sun => "neděle",
    }
}

/// Název priority pro seskupení.
pub fn priority_name(priority: Option<Priority>) -> &'static str {
    match priority {
        Some(Priority::Highest) => "Nejvyšší priorita",
        Some(Priority::High) => "Vysoká priorita",
        Some(Priority::Medium) => "Střední priorita",
        None => "Bez priority",
        Some(Priority::Low) => "Nízká priorita",
        Some(Priority::Lowest) => "Nejnižší priorita",
    }
}

/// Název druhu stavu.
pub fn kind_name(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::InProgress => "Rozpracováno",
        StatusKind::Todo => "K udělání",
        StatusKind::Done => "Hotovo",
        StatusKind::Cancelled => "Zrušeno",
        StatusKind::NonTask => "Není úkol",
    }
}

fn kind_rank(kind: StatusKind) -> u8 {
    match kind {
        StatusKind::InProgress => 0,
        StatusKind::Todo => 1,
        StatusKind::Done => 2,
        StatusKind::Cancelled => 3,
        StatusKind::NonTask => 4,
    }
}

fn sort_order(key: SortKey, a: &TaskView, b: &TaskView) -> Ordering {
    let (ta, tb) = (a.task, b.task);
    match key {
        // Bez data až na konec.
        SortKey::Date(field) => match (field.date(a), field.date(b)) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
        SortKey::Priority => priority_rank(tb.priority.and_then(to_priority))
            .cmp(&priority_rank(ta.priority.and_then(to_priority))),
        SortKey::Status => kind_rank(a.kind).cmp(&kind_rank(b.kind)),
        SortKey::StatusName => a.status_name.cmp(&b.status_name),
        SortKey::Path => collate(&ta.path).cmp(&collate(&tb.path)),
        SortKey::Filename => collate(filename(&ta.path)).cmp(&collate(filename(&tb.path))),
        SortKey::Description => collate(&ta.title).cmp(&collate(&tb.title)),
        SortKey::Heading => ta
            .heading
            .as_deref()
            .map(collate)
            .cmp(&tb.heading.as_deref().map(collate)),
        SortKey::Recurring => tb.recurrence.is_some().cmp(&ta.recurrence.is_some()),
        SortKey::Tag => a.tags.first().cmp(&b.tags.first()),
    }
}

fn sort_key(word: &str) -> Option<SortKey> {
    Some(match word {
        "priority" => SortKey::Priority,
        "status" | "status.type" => SortKey::Status,
        "status.name" => SortKey::StatusName,
        "path" => SortKey::Path,
        "filename" => SortKey::Filename,
        "description" => SortKey::Description,
        "heading" => SortKey::Heading,
        "recurring" => SortKey::Recurring,
        "tag" | "tags" => SortKey::Tag,
        other => SortKey::Date(DateField::parse(other)?),
    })
}

fn group_key(word: &str) -> Option<GroupKey> {
    Some(match word {
        "filename" => GroupKey::Filename,
        "folder" => GroupKey::Folder,
        "path" => GroupKey::Path,
        "root" => GroupKey::Root,
        "heading" => GroupKey::Heading,
        "backlink" => GroupKey::Backlink,
        "status" | "status.name" => GroupKey::StatusName,
        "status.type" => GroupKey::StatusKind,
        "priority" => GroupKey::Priority,
        "recurring" | "recurrence" => GroupKey::Recurring,
        "tags" | "tag" => GroupKey::Tags,
        other => GroupKey::Date(DateField::parse(other)?),
    })
}

/// `due reverse` → (`due`, true).
fn reversed(rest: &str) -> (&str, bool) {
    let rest = rest.trim();
    match rest.strip_suffix(" reverse") {
        Some(key) => (key.trim(), true),
        None => (rest, false),
    }
}

/// `5`, `to 5 tasks`.
fn count(rest: &str) -> Option<usize> {
    let rest = rest.trim();
    let rest = rest.strip_prefix("to ").unwrap_or(rest);
    let rest = rest
        .strip_suffix(" tasks")
        .or_else(|| rest.strip_suffix(" task"))
        .unwrap_or(rest);
    rest.trim().parse().ok()
}

/// Nahradí `{{query.file.path}}`, `{{query.file.folder}}` a `{{query.file.filename}}`.
fn substitute(line: &str, file: Option<&str>) -> String {
    if !line.contains("{{") {
        return line.to_owned();
    }
    let path = file.unwrap_or_default();
    line.replace("{{query.file.path}}", path)
        .replace("{{query.file.folder}}", folder_of(path))
        .replace(
            "{{query.file.filename}}",
            path.rsplit('/').next().unwrap_or(path),
        )
}

/// Klíč pro řazení textu podle české abecedy: bez velikosti písmen, čárky a kroužky se
/// neliší od základního písmene, `č`, `ř`, `š`, `ž` jsou až za `c`, `r`, `s`, `z`.
pub fn collate(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'á' | 'à' | 'â' | 'ä' => key.push('a'),
            'é' | 'ě' | 'è' | 'ê' | 'ë' => key.push('e'),
            'í' | 'ì' | 'î' | 'ï' => key.push('i'),
            'ó' | 'ò' | 'ô' | 'ö' => key.push('o'),
            'ú' | 'ů' | 'ù' | 'û' | 'ü' => key.push('u'),
            'ý' => key.push('y'),
            'ď' => key.push('d'),
            'ť' => key.push('t'),
            'ň' => key.push('n'),
            'ĺ' | 'ľ' => key.push('l'),
            'č' => key.push_str("c~"),
            'ř' => key.push_str("r~"),
            'š' => key.push_str("s~"),
            'ž' => key.push_str("z~"),
            other => key.push(other),
        }
    }
    key
}

/// Složka cesty bez koncového lomítka (`""` v kořeni).
pub(crate) fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// První složka cesty (`""` v kořeni).
pub(crate) fn root_of(path: &str) -> &str {
    path.split_once('/').map_or("", |(root, _)| root)
}

/// Název souboru bez složek a přípony `.md`.
pub fn stem_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// Tagy v textu úkolu (`#práce`, `#projekt/samar`), bez `#`.
pub fn tags_of(text: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        if c == '#' && (previous.is_whitespace() || at == 0) {
            let tag: String = text[at + 1..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
                .collect();
            if !tag.is_empty() && !tag.chars().all(|c| c.is_ascii_digit()) {
                tags.push(tag);
            }
        }
        previous = c;
    }
    tags
}

/// Úkoly s dopočteným druhem stavu, tagy a blokováním.
fn views<'a>(tasks: &'a [IndexedTask], statuses: &TaskStatuses) -> Vec<TaskView<'a>> {
    let open = |task: &IndexedTask| statuses.kind(task.status).is_open();
    let open_ids: HashSet<&str> = tasks
        .iter()
        .filter(|t| open(t))
        .filter_map(|t| t.id.as_deref())
        .collect();
    let awaited: HashSet<&str> = tasks
        .iter()
        .filter(|t| open(t))
        .flat_map(|t| t.depends_on.iter().map(String::as_str))
        .collect();
    tasks
        .iter()
        .map(|task| {
            let status = statuses.get(task.status);
            let is_open = status.kind.is_open();
            TaskView {
                task,
                kind: status.kind,
                status_name: status.name,
                tags: tags_of(&task.text),
                blocked: is_open
                    && task
                        .depends_on
                        .iter()
                        .any(|id| open_ids.contains(id.as_str())),
                blocking: is_open && task.id.as_deref().is_some_and(|id| awaited.contains(id)),
            }
        })
        .collect()
}

/// Text úkolu pro výsledek: popis a viditelná pole (v krátkém režimu jen emoji).
pub fn task_line(task: &IndexedTask, query: &TaskQuery) -> String {
    let mut out = task.title.clone();
    if query.hidden.contains(&Field::Tags) {
        let tags = tags_of(&out);
        for tag in tags {
            out = out.replace(&format!("#{tag}"), "");
        }
        out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let mut push = |field: Field, marker: &str, value: Option<&str>| {
        if query.hidden.contains(&field) {
            return;
        }
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            out.push(' ');
            out.push_str(marker);
            if !query.short && !marker.is_empty() {
                out.push(' ');
                out.push_str(value);
            } else if marker.is_empty() {
                out.push_str(value);
            }
        }
    };
    let priority = task.priority.and_then(to_priority).map(priority_emoji);
    push(Field::Priority, "", priority);
    push(Field::Recurrence, "🔁", task.recurrence.as_deref());
    push(Field::Created, "➕", task.created.as_deref());
    push(Field::Start, "🛫", task.start.as_deref());
    push(Field::Scheduled, "⏳", task.scheduled.as_deref());
    push(Field::Due, "📅", task.due.as_deref());
    push(Field::Cancelled, "❌", task.cancelled.as_deref());
    push(Field::Done, "✅", task.done.as_deref());
    push(Field::Id, "🆔", task.id.as_deref());
    let depends = task.depends_on.join(",");
    push(Field::DependsOn, "⛔", Some(depends.as_str()));
    out
}
