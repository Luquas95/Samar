//! Filtry dotazu na úkoly: jednoduché filtry pluginu Tasks a jejich spojování `AND`, `OR`,
//! `NOT` se závorkami (`(due today) OR (priority is high)`).

use chrono::NaiveDate;
use samar_md::{Priority, StatusKind};

use super::dates::{Span, parse_date};
use super::{TaskView, folder_of, root_of, stem_of};

/// Datum úkolu, podle kterého se filtruje, řadí nebo seskupuje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateField {
    Due,
    Scheduled,
    Start,
    Done,
    Created,
    Cancelled,
    /// Kterékoli z: začátek, naplánováno, termín (pro řazení nejdřívější).
    Happens,
}

impl DateField {
    pub(super) fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "due" => Self::Due,
            "scheduled" => Self::Scheduled,
            "start" | "starts" => Self::Start,
            "done" => Self::Done,
            "created" => Self::Created,
            "cancelled" | "canceled" => Self::Cancelled,
            "happens" => Self::Happens,
            _ => return None,
        })
    }

    /// Data úkolu v tomto poli (u `happens` všechna tři).
    pub(super) fn dates(self, task: &TaskView) -> Vec<NaiveDate> {
        let t = task.task;
        let fields: &[&Option<String>] = match self {
            Self::Due => &[&t.due],
            Self::Scheduled => &[&t.scheduled],
            Self::Start => &[&t.start],
            Self::Done => &[&t.done],
            Self::Created => &[&t.created],
            Self::Cancelled => &[&t.cancelled],
            Self::Happens => &[&t.start, &t.scheduled, &t.due],
        };
        fields
            .iter()
            .filter_map(|value| value.as_deref())
            .filter_map(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
            .collect()
    }

    /// Datum pro řazení a seskupení (u `happens` nejdřívější).
    pub(super) fn date(self, task: &TaskView) -> Option<NaiveDate> {
        self.dates(task).into_iter().min()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateOp {
    Before,
    After,
    On,
    OnOrBefore,
    OnOrAfter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextField {
    Description,
    Path,
    Filename,
    Folder,
    Root,
    Heading,
    Tag,
    StatusName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorityOp {
    Is,
    IsNot,
    Above,
    Below,
}

/// Jednoduchý filtr (jeden řádek dotazu bez `AND`/`OR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leaf {
    /// `done` (uzavřené a neúkoly) / `not done` (otevřené).
    Done(bool),
    StatusKind(StatusKind, bool),
    Date(DateField, DateOp, Span),
    HasDate(DateField, bool),
    Priority(PriorityOp, Option<Priority>),
    Text {
        field: TextField,
        includes: bool,
        needle: String,
    },
    HasTags(bool),
    Recurring(bool),
    Blocked(bool),
    Blocking(bool),
    HasId(bool),
    /// `exclude sub-items`: jen úkoly na nejvyšší úrovni seznamu.
    TopLevel,
}

/// Filtr: list nebo jejich spojení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    Leaf(Leaf),
    Not(Box<Filter>),
    And(Vec<Filter>),
    Or(Vec<Filter>),
}

impl Filter {
    pub(super) fn matches(&self, task: &TaskView) -> bool {
        match self {
            Self::Leaf(leaf) => leaf.matches(task),
            Self::Not(inner) => !inner.matches(task),
            Self::And(all) => all.iter().all(|f| f.matches(task)),
            Self::Or(any) => any.iter().any(|f| f.matches(task)),
        }
    }
}

/// Pořadí priority od nejvyšší: 🔺 ⏫ 🔼 (žádná) 🔽 ⏬. Vyšší číslo = vyšší priorita.
pub(super) fn priority_rank(priority: Option<Priority>) -> u8 {
    match priority {
        Some(Priority::Highest) => 5,
        Some(Priority::High) => 4,
        Some(Priority::Medium) => 3,
        None => 2,
        Some(Priority::Low) => 1,
        Some(Priority::Lowest) => 0,
    }
}

impl Leaf {
    fn matches(&self, task: &TaskView) -> bool {
        let t = task.task;
        match self {
            Self::Done(done) => !task.kind.is_open() == *done,
            Self::StatusKind(kind, is) => (task.kind == *kind) == *is,
            Self::Date(field, op, (from, to)) => field.dates(task).iter().any(|d| match op {
                DateOp::Before => d < from,
                DateOp::After => d > to,
                DateOp::On => d >= from && d <= to,
                DateOp::OnOrBefore => d <= to,
                DateOp::OnOrAfter => d >= from,
            }),
            Self::HasDate(field, has) => !field.dates(task).is_empty() == *has,
            Self::Priority(op, priority) => {
                let own = priority_rank(t.priority.and_then(to_priority));
                let other = priority_rank(*priority);
                match op {
                    PriorityOp::Is => own == other,
                    PriorityOp::IsNot => own != other,
                    PriorityOp::Above => own > other,
                    PriorityOp::Below => own < other,
                }
            }
            Self::Text {
                field,
                includes,
                needle,
            } => {
                let haystacks: Vec<String> = match field {
                    TextField::Description => vec![t.title.clone()],
                    TextField::Path => vec![t.path.clone()],
                    TextField::Filename => vec![t.path.rsplit('/').next().unwrap_or("").to_owned()],
                    TextField::Folder => vec![folder_of(&t.path).to_owned()],
                    TextField::Root => vec![root_of(&t.path).to_owned()],
                    TextField::Heading => t.heading.iter().cloned().collect(),
                    TextField::Tag => task.tags.clone(),
                    TextField::StatusName => vec![task.status_name.clone()],
                };
                let found = haystacks
                    .iter()
                    .any(|h| h.to_lowercase().contains(needle.as_str()));
                found == *includes
            }
            Self::HasTags(has) => !task.tags.is_empty() == *has,
            Self::Recurring(is) => t.recurrence.is_some() == *is,
            Self::Blocked(is) => task.blocked == *is,
            Self::Blocking(is) => task.blocking == *is,
            Self::HasId(has) => t.id.is_some() == *has,
            Self::TopLevel => t.depth == 0,
        }
    }
}

/// Priorita z čísla v indexu (`samar_md::Priority as u8`).
pub(super) fn to_priority(value: u8) -> Option<Priority> {
    Some(match value {
        0 => Priority::Lowest,
        1 => Priority::Low,
        2 => Priority::Medium,
        3 => Priority::High,
        4 => Priority::Highest,
        _ => return None,
    })
}

fn priority_name(word: &str) -> Option<Option<Priority>> {
    Some(match word {
        "highest" => Some(Priority::Highest),
        "high" => Some(Priority::High),
        "medium" => Some(Priority::Medium),
        "none" | "normal" => None,
        "low" => Some(Priority::Low),
        "lowest" => Some(Priority::Lowest),
        _ => return None,
    })
}

fn status_kind(word: &str) -> Option<StatusKind> {
    Some(match word.to_ascii_lowercase().replace('-', "_").as_str() {
        "todo" => StatusKind::Todo,
        "in_progress" => StatusKind::InProgress,
        "done" => StatusKind::Done,
        "cancelled" | "canceled" => StatusKind::Cancelled,
        "non_task" => StatusKind::NonTask,
        _ => return None,
    })
}

/// Rozebere jeden jednoduchý filtr (malými písmeny, bez okrajových mezer).
pub(super) fn parse_leaf(line: &str, today: NaiveDate) -> Option<Leaf> {
    let words: Vec<&str> = line.split_whitespace().collect();
    Some(match words.as_slice() {
        ["done"] => Leaf::Done(true),
        ["not", "done"] => Leaf::Done(false),
        ["is", "recurring"] => Leaf::Recurring(true),
        ["is", "not", "recurring"] => Leaf::Recurring(false),
        ["is", "blocked"] => Leaf::Blocked(true),
        ["is", "not", "blocked"] => Leaf::Blocked(false),
        ["is", "blocking"] => Leaf::Blocking(true),
        ["is", "not", "blocking"] => Leaf::Blocking(false),
        ["has", "id"] => Leaf::HasId(true),
        ["no", "id"] => Leaf::HasId(false),
        ["has", "tags"] | ["has", "tag"] => Leaf::HasTags(true),
        ["no", "tags"] | ["no", "tag"] => Leaf::HasTags(false),
        ["exclude", "sub-items"] => Leaf::TopLevel,
        ["status.type", "is", kind] => Leaf::StatusKind(status_kind(kind)?, true),
        ["status.type", "is", "not", kind] => Leaf::StatusKind(status_kind(kind)?, false),
        ["has", field, "date"] => Leaf::HasDate(DateField::parse(field)?, true),
        ["no", field, "date"] => Leaf::HasDate(DateField::parse(field)?, false),
        ["priority", "is", rest @ ..] => {
            let (op, name) = match rest {
                ["above", name] => (PriorityOp::Above, name),
                ["below", name] => (PriorityOp::Below, name),
                ["not", name] => (PriorityOp::IsNot, name),
                [name] => (PriorityOp::Is, name),
                _ => return None,
            };
            Leaf::Priority(op, priority_name(name)?)
        }
        [field, ..] if DateField::parse(field).is_some() => {
            let field = DateField::parse(field)?;
            let rest = &line[field_len(line)..];
            let rest = rest.trim();
            let (op, expr) = [
                ("on or before ", DateOp::OnOrBefore),
                ("in or before ", DateOp::OnOrBefore),
                ("on or after ", DateOp::OnOrAfter),
                ("in or after ", DateOp::OnOrAfter),
                ("before ", DateOp::Before),
                ("after ", DateOp::After),
                ("on ", DateOp::On),
            ]
            .iter()
            .find_map(|(prefix, op)| rest.strip_prefix(prefix).map(|expr| (*op, expr)))
            .unwrap_or_else(|| {
                // `in this week` je období, `in two weeks` je datum.
                let period = ["in this ", "in next ", "in last "]
                    .iter()
                    .any(|p| rest.starts_with(p));
                (DateOp::On, if period { &rest[3..] } else { rest })
            });
            Leaf::Date(field, op, parse_date(expr.trim(), today)?)
        }
        _ => {
            let (field, rest) = text_field(line)?;
            let (includes, needle) = [
                ("includes ", true),
                ("include ", true),
                ("does not include ", false),
                ("do not include ", false),
            ]
            .iter()
            .find_map(|(prefix, includes)| rest.strip_prefix(prefix).map(|n| (*includes, n)))?;
            let mut needle = needle.trim().to_owned();
            if field == TextField::Tag {
                needle = needle.trim_start_matches('#').to_owned();
            }
            Leaf::Text {
                field,
                includes,
                needle,
            }
        }
    })
}

fn field_len(line: &str) -> usize {
    line.split_whitespace().next().map_or(0, str::len)
}

fn text_field(line: &str) -> Option<(TextField, &str)> {
    const FIELDS: [(&str, TextField); 10] = [
        ("description ", TextField::Description),
        ("path ", TextField::Path),
        ("filename ", TextField::Filename),
        ("folder ", TextField::Folder),
        ("root ", TextField::Root),
        ("heading ", TextField::Heading),
        ("tags ", TextField::Tag),
        ("tag ", TextField::Tag),
        ("status.name ", TextField::StatusName),
        ("file ", TextField::Filename),
    ];
    FIELDS
        .iter()
        .find_map(|(prefix, field)| line.strip_prefix(prefix).map(|rest| (*field, rest.trim())))
}

/// Rozebere filtr s `AND`, `OR`, `NOT` a závorkami; jednoduchý filtr bez nich přímo.
pub(super) fn parse_filter(line: &str, today: NaiveDate) -> Result<Filter, String> {
    let tokens = tokenize(line);
    if tokens.len() == 1 && matches!(tokens[0], Token::Text(_)) {
        let Token::Text(text) = &tokens[0] else {
            unreachable!("ověřeno výše")
        };
        return parse_leaf(&text.to_lowercase(), today)
            .map(Filter::Leaf)
            .ok_or_else(|| format!("neznámý filtr „{line}“"));
    }
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        today,
        depth: 0,
    };
    let filter = parser.or()?;
    if parser.at < tokens.len() {
        return Err(format!("nečekaný konec filtru „{line}“"));
    }
    Ok(filter)
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Open,
    Close,
    And,
    Or,
    Not,
    Text(String),
}

fn tokenize(line: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut buffer = String::new();
    for c in line.chars() {
        match c {
            '(' => {
                operators(&buffer, &mut tokens);
                buffer.clear();
                tokens.push(Token::Open);
            }
            ')' => {
                let text = buffer.trim();
                if !text.is_empty() {
                    tokens.push(Token::Text(text.to_owned()));
                }
                buffer.clear();
                tokens.push(Token::Close);
            }
            _ => buffer.push(c),
        }
    }
    operators(&buffer, &mut tokens);
    tokens
}

/// Text mimo závorky: operátory `AND`, `OR`, `NOT` a mezi nimi jednoduché filtry.
fn operators(buffer: &str, tokens: &mut Vec<Token>) {
    let mut text: Vec<&str> = Vec::new();
    let flush = |text: &mut Vec<&str>, tokens: &mut Vec<Token>| {
        if !text.is_empty() {
            tokens.push(Token::Text(text.join(" ")));
            text.clear();
        }
    };
    for word in buffer.split_whitespace() {
        match word {
            "AND" => {
                flush(&mut text, tokens);
                tokens.push(Token::And);
            }
            "OR" => {
                flush(&mut text, tokens);
                tokens.push(Token::Or);
            }
            "NOT" => {
                flush(&mut text, tokens);
                tokens.push(Token::Not);
            }
            _ => text.push(word),
        }
    }
    flush(&mut text, tokens);
}

/// Nejvyšší vnoření závorek a `NOT`; hlubší filtr je chyba (ochrana zásobníku).
const MAX_DEPTH: usize = 64;

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    today: NaiveDate,
    depth: usize,
}

impl Parser<'_> {
    fn or(&mut self) -> Result<Filter, String> {
        let mut parts = vec![self.and()?];
        while self.tokens.get(self.at) == Some(&Token::Or) {
            self.at += 1;
            parts.push(self.and()?);
        }
        Ok(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Filter::Or(parts)
        })
    }

    fn and(&mut self) -> Result<Filter, String> {
        let mut parts = vec![self.not()?];
        while self.tokens.get(self.at) == Some(&Token::And) {
            self.at += 1;
            parts.push(self.not()?);
        }
        Ok(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Filter::And(parts)
        })
    }

    fn not(&mut self) -> Result<Filter, String> {
        self.depth += 1;
        let result = self.not_inner();
        self.depth -= 1;
        result
    }

    fn not_inner(&mut self) -> Result<Filter, String> {
        if self.depth > MAX_DEPTH {
            return Err("filtr je příliš vnořený".to_owned());
        }
        if self.tokens.get(self.at) == Some(&Token::Not) {
            self.at += 1;
            return Ok(Filter::Not(Box::new(self.not()?)));
        }
        match self.tokens.get(self.at) {
            Some(Token::Open) => {
                self.at += 1;
                let inner = self.or()?;
                if self.tokens.get(self.at) != Some(&Token::Close) {
                    return Err("chybí „)“".to_owned());
                }
                self.at += 1;
                Ok(inner)
            }
            Some(Token::Text(text)) => {
                self.at += 1;
                parse_leaf(&text.to_lowercase(), self.today)
                    .map(Filter::Leaf)
                    .ok_or_else(|| format!("neznámý filtr „{text}“"))
            }
            _ => Err("chybí filtr".to_owned()),
        }
    }
}

/// Název souboru bez přípony (pro seskupení).
pub(super) fn filename(path: &str) -> &str {
    stem_of(path)
}
