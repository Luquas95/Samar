//! Šablony: proměnné, prompty a JS v šabloně.
//!
//! Šablona je obyčejný Markdown se značkami `{{…}}`:
//!
//! - `{{title}}`: název poznámky (bez `.md`), `{{folder}}`: její složka od kořene vaultu,
//! - `{{date}}`, `{{date:FORMAT}}`, `{{time}}`, `{{time:FORMAT}}`: datum a čas ve formátu
//!   moment.js ([`format_date`]),
//! - `{{cursor}}`: kam se po vložení postaví kurzor (značka zmizí),
//! - `{{prompt:Otázka}}`: odpověď na otázku, `{{select:a|b|c}}`: výběr ze seznamu,
//! - `{{js: kód}}`: výsledek skriptu v QuickJS (výraz nebo příkazy, hodnota posledního); jen
//!   s feature `js` (výchozí), bez ní značka ohlásí chybu,
//! - `{{field:sloupec}}`: hodnota sloupce importovaného záznamu (JSON/CSV import).
//!
//! Neznámá značka zůstane v textu, jak je. Vyplnění má dvě fáze: [`questions`] zjistí, na co se
//! zeptat, a [`render`] s odpověďmi vytvoří text.
//!
//! [`periodic_path`] skládá cestu denní, týdenní a měsíční poznámky (složka + datum ve formátu
//! moment.js), společně pro desktop i Android.

mod date;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
pub use date::format_date;
use samar_core::{Period, PeriodicNotes};
#[cfg(feature = "js")]
use samar_script::{Limits, ScriptValue};

/// Výchozí formát `{{date}}`.
pub const DATE_FORMAT: &str = "YYYY-MM-DD";
/// Výchozí formát `{{time}}`.
pub const TIME_FORMAT: &str = "HH:mm";

/// Nejdelší celkový čas všech skriptů jedné šablony (jeden skript má nejvýš `samar_script::Limits`).
pub const SCRIPTS_TIME: Duration = Duration::from_secs(2);

/// Na co se šablona ptá před vyplněním.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// Volný text: `{{prompt:Otázka}}`.
    Prompt { label: String },
    /// Výběr: `{{select:a|b|c}}`; `key` je celý obsah značky.
    Select { key: String, options: Vec<String> },
}

impl Question {
    /// Klíč odpovědi v [`render`]: text otázky, u výběru obsah značky.
    pub fn key(&self) -> &str {
        match self {
            Self::Prompt { label } => label,
            Self::Select { key, .. } => key,
        }
    }
}

/// Údaje o poznámce, do které se šablona vyplňuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// Cesta poznámky od kořene vaultu (`Projekty/Plán.md`).
    pub path: String,
    /// Okamžik vyplnění (místní čas); u denní poznámky její den.
    pub now: NaiveDateTime,
}

impl Context {
    /// Název poznámky bez složky a `.md`.
    pub fn title(&self) -> &str {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        name.strip_suffix(".md")
            .or_else(|| name.strip_suffix(".MD"))
            .unwrap_or(name)
    }

    /// Složka poznámky od kořene vaultu (`""` = kořen).
    pub fn folder(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(folder, _)| folder)
    }
}

/// Vyplněná šablona.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub text: String,
    /// Pozice `{{cursor}}` v `text` (bajty), byla-li v šabloně.
    pub cursor: Option<usize>,
    /// Chyby skriptů `{{js: … }}` (na jejich místě zůstane prázdný text).
    pub errors: Vec<String>,
}

/// Cesta poznámky období `period`, do kterého patří `date`, od kořene vaultu
/// (`Denní/2026-11-12.md`). Název je začátek období ve formátu `notes.format` (moment.js, může
/// obsahovat `/` pro podsložky).
pub fn periodic_path(notes: &PeriodicNotes, period: Period, date: NaiveDate) -> String {
    let start = period.start(date).and_time(NaiveTime::MIN);
    let name = format_date(start, &notes.format);
    let name = name.trim_matches('/');
    if notes.folder.is_empty() {
        format!("{name}.md")
    } else {
        format!("{}/{name}.md", notes.folder)
    }
}

/// Značka `{{…}}` v šabloně.
enum Tag<'a> {
    Title,
    Folder,
    Date(&'a str),
    Time(&'a str),
    Cursor,
    Prompt(&'a str),
    Select(&'a str),
    Js(&'a str),
    Field(&'a str),
}

fn parse_tag(inner: &str) -> Option<Tag<'_>> {
    let trimmed = inner.trim();
    let (name, arg) = match trimmed.split_once(':') {
        Some((name, arg)) => (name.trim(), Some(arg)),
        None => (trimmed, None),
    };
    Some(match (name, arg) {
        ("title", None) => Tag::Title,
        ("folder", None) => Tag::Folder,
        ("cursor", None) => Tag::Cursor,
        ("date", None) => Tag::Date(DATE_FORMAT),
        ("date", Some(format)) => Tag::Date(format.trim()),
        ("time", None) => Tag::Time(TIME_FORMAT),
        ("time", Some(format)) => Tag::Time(format.trim()),
        ("prompt", Some(label)) if !label.trim().is_empty() => Tag::Prompt(label.trim()),
        ("select", Some(options)) if options.contains('|') => Tag::Select(options.trim()),
        ("js", Some(code)) => Tag::Js(code),
        ("field", Some(name)) if !name.trim().is_empty() => Tag::Field(name.trim()),
        _ => return None,
    })
}

/// Úsek šablony: text, nebo značka (s původním zněním pro neznámé).
enum Piece<'a> {
    Text(&'a str),
    Tag(Tag<'a>),
}

fn pieces(template: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else {
            break;
        };
        let end = start + 2 + len;
        match parse_tag(&rest[start + 2..end]) {
            Some(tag) => {
                out.push(Piece::Text(&rest[..start]));
                out.push(Piece::Tag(tag));
            }
            None => out.push(Piece::Text(&rest[..end + 2])),
        }
        rest = &rest[end + 2..];
    }
    out.push(Piece::Text(rest));
    out
}

/// Otázky šablony v pořadí prvního výskytu; stejná otázka se položí jen jednou.
pub fn questions(template: &str) -> Vec<Question> {
    let mut out: Vec<Question> = Vec::new();
    for piece in pieces(template) {
        let question = match piece {
            Piece::Tag(Tag::Prompt(label)) => Question::Prompt {
                label: label.to_owned(),
            },
            Piece::Tag(Tag::Select(key)) => Question::Select {
                key: key.to_owned(),
                options: key
                    .split('|')
                    .map(str::trim)
                    .filter(|o| !o.is_empty())
                    .map(ToOwned::to_owned)
                    .collect(),
            },
            _ => continue,
        };
        if !out.iter().any(|q| q.key() == question.key()) {
            out.push(question);
        }
    }
    out
}

/// Vyplní šablonu. `answers` jsou odpovědi podle [`Question::key`]; chybějící odpověď
/// dá prázdný text, u výběru první možnost.
pub fn render(template: &str, context: &Context, answers: &BTreeMap<String, String>) -> Rendered {
    let mut text = String::new();
    let mut cursor = None;
    let mut errors = Vec::new();
    let deadline = Instant::now() + SCRIPTS_TIME;
    for piece in pieces(template) {
        match piece {
            Piece::Text(plain) => text.push_str(plain),
            Piece::Tag(tag) => match tag {
                Tag::Title => text.push_str(context.title()),
                Tag::Folder => text.push_str(context.folder()),
                Tag::Date(format) | Tag::Time(format) => {
                    text.push_str(&format_date(context.now, format));
                }
                Tag::Cursor => {
                    cursor.get_or_insert(text.len());
                }
                Tag::Prompt(label) | Tag::Field(label) => {
                    text.push_str(answers.get(label).map_or("", String::as_str));
                }
                Tag::Select(key) => {
                    let first = key.split('|').map(str::trim).find(|o| !o.is_empty());
                    let answer = answers.get(key).map(String::as_str).or(first);
                    text.push_str(answer.unwrap_or(""));
                }
                Tag::Js(code) => match run_js(code, context, answers, deadline) {
                    Ok(value) => text.push_str(&value),
                    Err(error) => errors.push(format!("{{{{js: … }}}}: {error}")),
                },
            },
        }
    }
    Rendered {
        text,
        cursor,
        errors,
    }
}

/// Spustí skript šablony. Má k dispozici `title`, `folder`, `path`, `date` (`YYYY-MM-DD`),
/// `time` (`HH:mm`), `here` (`{ title, folder, path }`) a `answers` (odpovědi na otázky).
#[cfg(feature = "js")]
fn run_js(
    code: &str,
    context: &Context,
    answers: &BTreeMap<String, String>,
    deadline: Instant,
) -> Result<String, String> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(format!(
            "skripty šablony běžely déle než {} s",
            SCRIPTS_TIME.as_secs()
        ));
    }
    let limits = Limits {
        time: left.min(Limits::default().time),
        ..Limits::default()
    };
    let mut globals = BTreeMap::new();
    let mut here = BTreeMap::new();
    for (name, value) in [
        ("title", context.title()),
        ("folder", context.folder()),
        ("path", context.path.as_str()),
    ] {
        here.insert(name.to_owned(), ScriptValue::from(value));
        globals.insert(name.to_owned(), ScriptValue::from(value));
    }
    globals.insert("here".to_owned(), ScriptValue::Object(here));
    globals.insert(
        "date".to_owned(),
        format_date(context.now, DATE_FORMAT).into(),
    );
    globals.insert(
        "time".to_owned(),
        format_date(context.now, TIME_FORMAT).into(),
    );
    globals.insert(
        "answers".to_owned(),
        ScriptValue::Object(
            answers
                .iter()
                .map(|(k, v)| (k.clone(), ScriptValue::from(v.as_str())))
                .collect(),
        ),
    );
    samar_script::eval_to_string(code, &globals, limits)
}

/// Sestavení bez feature `js` (bez QuickJS): skript se nespustí, značka ohlásí chybu.
#[cfg(not(feature = "js"))]
fn run_js(
    _code: &str,
    _context: &Context,
    _answers: &BTreeMap<String, String>,
    _deadline: Instant,
) -> Result<String, String> {
    Err("skripty v šablonách nejsou v tomto sestavení dostupné".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(path: &str) -> Context {
        Context {
            path: path.to_owned(),
            now: NaiveDate::from_ymd_opt(2026, 11, 12)
                .and_then(|d| d.and_hms_opt(14, 5, 0))
                .unwrap(),
        }
    }

    fn fill(template: &str) -> Rendered {
        render(template, &context("Projekty/Web/Plán.md"), &BTreeMap::new())
    }

    #[test]
    fn periodic_paths_use_the_period_start_and_format() {
        let notes = |folder: &str, format: &str| PeriodicNotes {
            folder: folder.into(),
            format: format.into(),
            template: None,
        };
        let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let day = date(2026, 11, 12);
        assert_eq!(
            periodic_path(&notes("", "YYYY-MM-DD"), Period::Day, day),
            "2026-11-12.md"
        );
        assert_eq!(
            periodic_path(&notes("Deník", "YYYY/MM/D. M."), Period::Day, day),
            "Deník/2026/11/12. 11..md"
        );
        assert_eq!(
            periodic_path(&notes("Týdny", "GGGG-[W]WW"), Period::Week, day),
            "Týdny/2026-W46.md"
        );
        assert_eq!(
            periodic_path(&notes("", "YYYY-MM"), Period::Month, day),
            "2026-11.md"
        );
        // Týden přes přelom roku patří do ISO roku pondělí.
        assert_eq!(
            periodic_path(&notes("", "GGGG-[W]WW"), Period::Week, date(2027, 1, 3)),
            "2026-W53.md"
        );
    }

    #[cfg(not(feature = "js"))]
    #[test]
    fn without_quickjs_scripts_report_an_error() {
        let out = fill("a{{js: 1 + 1}}b");
        assert_eq!(out.text, "ab");
        assert_eq!(out.errors.len(), 1);
    }

    #[test]
    fn variables_are_replaced_and_unknown_tags_kept() {
        let out =
            fill("# {{title}}\n{{folder}} {{date}} {{ time }} {{date:D. MMMM}}\n{{neznámé}} {{x");
        assert_eq!(
            out.text,
            "# Plán\nProjekty/Web 2026-11-12 14:05 12. listopadu\n{{neznámé}} {{x"
        );
        assert_eq!(out.cursor, None);
        assert_eq!(fill("{{time:HH.mm}} {{folder}}").text, "14.05 Projekty/Web");
        assert_eq!(
            render(
                "{{folder}}|{{title}}",
                &context("Kořen.md"),
                &BTreeMap::new()
            )
            .text,
            "|Kořen"
        );
    }

    #[test]
    fn cursor_marks_the_first_position_and_disappears() {
        let out = fill("a{{cursor}}b{{cursor}}c");
        assert_eq!(out.text, "abc");
        assert_eq!(out.cursor, Some(1));
        let out = fill("# {{title}}\n\n{{cursor}}");
        assert_eq!(out.cursor, Some(out.text.len()));
    }

    #[test]
    fn prompts_and_selects_are_asked_once_and_filled() {
        let template = "{{prompt:Klient}} / {{select:nízká|střední|vysoká}} / {{prompt:Klient}} / {{prompt: }}";
        let asked = questions(template);
        assert_eq!(
            asked,
            vec![
                Question::Prompt {
                    label: "Klient".into()
                },
                Question::Select {
                    key: "nízká|střední|vysoká".into(),
                    options: vec!["nízká".into(), "střední".into(), "vysoká".into()],
                },
            ]
        );
        let ctx = context("a.md");
        // Bez odpovědí: prázdný text a první možnost.
        assert_eq!(
            render(template, &ctx, &BTreeMap::new()).text,
            " / nízká /  / {{prompt: }}"
        );
        let answers = BTreeMap::from([
            ("Klient".to_owned(), "ACME".to_owned()),
            ("nízká|střední|vysoká".to_owned(), "vysoká".to_owned()),
        ]);
        assert_eq!(
            render(template, &ctx, &answers).text,
            "ACME / vysoká / ACME / {{prompt: }}"
        );
    }

    #[test]
    fn fields_come_from_the_record_and_are_not_questions() {
        let template = "# {{field:název}} ({{field: cena }} Kč) {{field:chybí}}";
        assert!(questions(template).is_empty());
        let record = BTreeMap::from([
            ("název".to_owned(), "Kniha".to_owned()),
            ("cena".to_owned(), "250".to_owned()),
        ]);
        assert_eq!(
            render(template, &context("a.md"), &record).text,
            "# Kniha (250 Kč) "
        );
    }

    #[cfg(feature = "js")]
    #[test]
    fn js_sees_the_note_and_answers_and_reports_errors() {
        let answers = BTreeMap::from([("Klient".to_owned(), "acme".to_owned())]);
        let out = render(
            "{{js: title.length}} {{js: here.folder.split('/').pop()}} {{js: answers.Klient.toUpperCase()}} {{js: date.slice(0, 4)}}",
            &context("Projekty/Web/Plán.md"),
            &answers,
        );
        assert_eq!(out.text, "4 Web ACME 2026");
        assert!(out.errors.is_empty());
        // Celkový čas skriptů je omezený, i když každý zvlášť se do limitu vejde.
        let slow = "{{js: const t = Date.now(); while (Date.now() - t < 900) {} 1}}";
        let out = fill(&slow.repeat(4));
        assert!(
            out.errors.iter().any(|e| e.contains("déle")),
            "{:?}",
            out.errors
        );
        let out = fill("a{{js: throw new Error('rozbité')}}b");
        assert_eq!(out.text, "ab");
        assert!(out.errors[0].contains("rozbité"), "{:?}", out.errors);
    }
}
