//! Denní poznámky a šablony.
//!
//! Logika je v jádru a stejná jako na desktopu: cesta periodické poznámky
//! (`samar_core::Period::start`, `samar_template::periodic_path`), seznam a čtení šablon
//! (`samar_core::template_names`, `samar_core::read_template`) a vyplnění
//! (`samar_template::questions`, `samar_template::render`).

use std::collections::BTreeMap;

use chrono::{Days, NaiveDate, Weekday};
use samar_core::{Period, PeriodicNotes, TemplateError};
use samar_template::{Context, Question};

use crate::dto::{CalendarMonthDto, PeriodicNoteDto, RenderedTemplate, TemplateQuestionDto};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};
use crate::text::{parse_date, parse_datetime, utf16_at};

/// Období z Kotlinu: `day`, `week`, `month`.
pub fn parse_period(text: &str) -> FfiResult<Period> {
    match text {
        "day" => Ok(Period::Day),
        "week" => Ok(Period::Week),
        "month" => Ok(Period::Month),
        other => Err(FfiError::invalid(format!(
            "Neznámé období „{other}“ (day, week, month)."
        ))),
    }
}

/// Měsíc `YYYY-MM` z Kotlinu: jeho první den.
fn parse_month(text: &str) -> FfiResult<NaiveDate> {
    let invalid = || FfiError::invalid(format!("Neplatný měsíc „{text}“ (čekám RRRR-MM)."));
    let (year, month) = text.trim().split_once('-').ok_or_else(invalid)?;
    if year.len() != 4 || month.len() != 2 {
        return Err(invalid());
    }
    let year: i32 = year.parse().map_err(|_| invalid())?;
    let month: u32 = month.parse().map_err(|_| invalid())?;
    NaiveDate::from_ymd_opt(year, month, 1).ok_or_else(invalid)
}

/// Existuje poznámka `path` (cesta od kořene vaultu)? Stejně jako desktop (`Workspace::note_exists`).
fn note_exists(state: &VaultState, path: &str) -> bool {
    state
        .vault
        .resolve(path)
        .is_ok_and(|absolute| absolute.is_file())
}

/// Prvních 42 dnů mřížky měsíce (od pondělí týdne s prvním dnem), jako kalendář na desktopu.
fn grid_days(month: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let start = month.week(Weekday::Mon).first_day();
    (0..42u64).filter_map(move |offset| start.checked_add_days(Days::new(offset)))
}

fn date_text(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// `periodicNote()`: cesta poznámky období, do kterého patří `date`, zda existuje a její šablona.
pub fn periodic_note(state: &VaultState, period: &str, date: &str) -> FfiResult<PeriodicNoteDto> {
    let period = parse_period(period)?;
    let date = parse_date(date)?;
    let notes = lock(&state.config).config.periodic(period);
    let path = samar_template::periodic_path(&notes, period, date);
    Ok(PeriodicNoteDto {
        exists: note_exists(state, &path),
        path,
        template: notes.template,
    })
}

/// `periodicMonth()`: které denní, týdenní a měsíční poznámky existují v měsíci `month`
/// (`YYYY-MM`), pro kalendář. Dny a týdny jsou z celé mřížky měsíce (6 týdnů od pondělí, i dny
/// sousedních měsíců), stejně jako kalendář na desktopu.
pub fn periodic_month(state: &VaultState, month: &str) -> FfiResult<CalendarMonthDto> {
    let month = parse_month(month)?;
    let (day_notes, week_notes, month_notes) = {
        let loaded = lock(&state.config);
        (
            loaded.config.periodic(Period::Day),
            loaded.config.periodic(Period::Week),
            loaded.config.periodic(Period::Month),
        )
    };
    let exists = |notes: &PeriodicNotes, period: Period, date: NaiveDate| {
        note_exists(state, &samar_template::periodic_path(notes, period, date))
    };
    let days = grid_days(month)
        .filter(|day| exists(&day_notes, Period::Day, *day))
        .map(date_text)
        .collect();
    let weeks = grid_days(month)
        .step_by(7)
        .filter(|monday| exists(&week_notes, Period::Week, *monday))
        .map(date_text)
        .collect();
    Ok(CalendarMonthDto {
        days,
        weeks,
        month: exists(&month_notes, Period::Month, month),
    })
}

/// Chyba čtení šablony pro Kotlin.
fn template_error(error: TemplateError) -> FfiError {
    let message = error.to_string();
    match error {
        TemplateError::Missing { .. } => FfiError::new(ErrorCode::NotFound, message),
        TemplateError::Outside(_) => FfiError::new(ErrorCode::Template, message),
        TemplateError::Vault(inner) => inner.into(),
    }
}

/// Text šablony `name` ze složky šablon vaultu.
fn read(state: &VaultState, name: &str) -> FfiResult<String> {
    let folder = lock(&state.config).config.templates_folder();
    samar_core::read_template(&state.vault, &folder, name).map_err(template_error)
}

/// `listTemplates()`: názvy šablon (cesty ve složce šablon bez `.md`), seřazené.
pub fn list_templates(state: &VaultState) -> FfiResult<Vec<String>> {
    let folder = lock(&state.config).config.templates_folder();
    Ok(samar_core::template_names(&state.vault, &folder))
}

/// `templateQuestions()`: na co se šablona ptá před vyplněním (`{{prompt:…}}`, `{{select:…}}`).
/// U výběru je popisek „Vyber“ jako na desktopu (značka nemá vlastní text otázky).
pub fn template_questions(state: &VaultState, name: &str) -> FfiResult<Vec<TemplateQuestionDto>> {
    let text = read(state, name)?;
    Ok(samar_template::questions(&text)
        .into_iter()
        .map(|question| match question {
            Question::Prompt { label } => TemplateQuestionDto {
                kind: "prompt".to_owned(),
                key: label.clone(),
                label,
                options: Vec::new(),
            },
            Question::Select { key, options } => TemplateQuestionDto {
                kind: "select".to_owned(),
                key,
                label: "Vyber".to_owned(),
                options,
            },
        })
        .collect())
}

/// `renderTemplate()`: vyplní šablonu pro poznámku `note` k času `now` s odpověďmi `answers`
/// (klíč otázky → odpověď). Chybějící odpověď dá prázdný text, u výběru první možnost.
pub fn render_template(
    state: &VaultState,
    name: &str,
    note: &str,
    now: &str,
    answers: BTreeMap<String, String>,
) -> FfiResult<RenderedTemplate> {
    let now = parse_datetime(now)?;
    let text = read(state, name)?;
    let context = Context {
        path: note.to_owned(),
        now,
    };
    let rendered = samar_template::render(&text, &context, &answers);
    Ok(RenderedTemplate {
        cursor: rendered.cursor.map(|byte| utf16_at(&rendered.text, byte)),
        text: rendered.text,
        errors: rendered.errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    const CONFIG: &str = "[daily-notes]\nfolder = \"Deník\"\ntemplate = \"Den\"\n";

    #[test]
    fn periods_have_fixed_names() {
        assert_eq!(parse_period("week").ok(), Some(Period::Week));
        assert!(parse_period("year").is_err());
        assert_eq!(
            parse_month("2026-12").ok(),
            NaiveDate::from_ymd_opt(2026, 12, 1)
        );
        assert!(parse_month("2026-13").is_err());
        assert!(parse_month("2026-1").is_err());
        assert!(parse_month("prosinec").is_err());
    }

    #[test]
    fn periodic_notes_follow_the_vault_settings() {
        // `TestVault::write` složky nezakládá, proto jiná poznámka ve složce deníku.
        let vault = TestVault::new(&[(".samar/config.toml", CONFIG), ("Deník/jiný.md", "")]);
        let day = periodic_note(&vault.state, "day", "2026-12-17").expect("den");
        assert_eq!(day.path, "Deník/2026-12-17.md");
        assert!(!day.exists);
        assert_eq!(day.template.as_deref(), Some("Den"));
        vault.write("Deník/2026-12-17.md", "");
        assert!(
            periodic_note(&vault.state, "day", "2026-12-17")
                .expect("den")
                .exists
        );

        let week = periodic_note(&vault.state, "week", "2026-12-17").expect("týden");
        assert_eq!(week.path, "2026-W51.md");
        assert_eq!(week.template, None);
        let month = periodic_note(&vault.state, "month", "2026-12-17").expect("měsíc");
        assert_eq!(month.path, "2026-12.md");
        assert!(periodic_note(&vault.state, "day", "17. 12. 2026").is_err());
    }

    #[test]
    fn the_calendar_marks_existing_notes() {
        let vault = TestVault::new(&[
            (".samar/config.toml", CONFIG),
            ("Deník/2026-12-01.md", ""),
            ("Deník/2026-12-17.md", ""),
            ("2026-W51.md", ""),
            ("2026-12.md", ""),
        ]);
        let calendar = periodic_month(&vault.state, "2026-12").expect("kalendář");
        assert_eq!(calendar.days, ["2026-12-01", "2026-12-17"]);
        assert_eq!(calendar.weeks, ["2026-12-14"]);
        assert!(calendar.month);
        let empty = periodic_month(&vault.state, "2027-02").expect("prázdný");
        assert!(empty.days.is_empty() && empty.weeks.is_empty() && !empty.month);
        assert!(periodic_month(&vault.state, "2026-12-01").is_err());
    }

    #[test]
    fn templates_are_listed_asked_and_rendered() {
        let vault = TestVault::new(&[
            (".samar/templates/Den.md", "# {{date}}\nčást {{cursor}}"),
            (
                ".samar/templates/Schůzka.md",
                "{{prompt:Klient}} / {{select:nízká|vysoká}}",
            ),
        ]);
        assert_eq!(
            list_templates(&vault.state).expect("seznam"),
            ["Den", "Schůzka"]
        );

        let questions = template_questions(&vault.state, "Schůzka").expect("otázky");
        assert_eq!(questions.len(), 2);
        assert_eq!(
            (questions[0].kind.as_str(), questions[0].key.as_str()),
            ("prompt", "Klient")
        );
        assert_eq!(questions[1].kind, "select");
        assert_eq!(questions[1].key, "nízká|vysoká");
        assert_eq!(questions[1].options, ["nízká", "vysoká"]);
        assert!(
            template_questions(&vault.state, "Den")
                .expect("bez otázek")
                .is_empty()
        );

        let answers = BTreeMap::from([("Klient".to_owned(), "ACME".to_owned())]);
        let filled = render_template(
            &vault.state,
            "Schůzka",
            "a.md",
            "2026-12-17T08:30:00",
            answers,
        )
        .expect("vyplnění");
        assert_eq!(filled.text, "ACME / nízká");
        assert_eq!(filled.cursor, None);

        // Kurzor je v UTF-16: „# 2026-12-17\nčást “ má 18 jednotek (bajtů je víc).
        let day = render_template(
            &vault.state,
            "Den",
            "Deník/2026-12-17.md",
            "2026-12-17T08:30:00",
            BTreeMap::new(),
        )
        .expect("den");
        assert_eq!(day.text, "# 2026-12-17\nčást ");
        assert_eq!(day.cursor, Some(18));
        assert!(day.errors.is_empty());
    }

    #[test]
    fn template_errors_have_their_codes() {
        let vault = TestVault::new(&[(".samar/templates/Den.md", "x")]);
        let code = |result: FfiResult<RenderedTemplate>| result.map(|_| ()).map_err(|e| e.code);
        assert_eq!(
            code(render_template(
                &vault.state,
                "Chybí",
                "a.md",
                "2026-12-17T08:30:00",
                BTreeMap::new()
            )),
            Err(ErrorCode::NotFound)
        );
        assert_eq!(
            code(render_template(
                &vault.state,
                "Den",
                "a.md",
                "2026-12-17",
                BTreeMap::new()
            )),
            Err(ErrorCode::InvalidArgument)
        );
        assert_eq!(
            template_questions(&vault.state, "Chybí").map_err(|e| e.code),
            Err(ErrorCode::NotFound)
        );
    }
}
