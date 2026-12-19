//! Šablony z `fixtures/vault/Šablony` se vyplní celé: bez zbylých značek, bez chyb skriptů
//! a s daty ve formátu, který šablona žádá.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "testy")]

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use samar_template::{Context, Question, questions, render};

fn template(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vault/Šablony")
        .join(name);
    std::fs::read_to_string(path).expect("šablona ve fixturách")
}

fn context(path: &str) -> Context {
    Context {
        path: path.to_owned(),
        now: NaiveDate::from_ymd_opt(2026, 12, 17)
            .unwrap()
            .and_hms_opt(9, 5, 0)
            .unwrap(),
    }
}

fn answers(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn every_fixture_template_fills_without_leftover_tags_or_script_errors() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault/Šablony");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut given = BTreeMap::new();
        for question in questions(&text) {
            given.insert(question.key().to_owned(), "x".to_owned());
        }
        // Pole `{{field:…}}` vyplňuje dialog vlastností; rok musí být číslo kvůli skriptu.
        for field in ["autor", "rok", "název", "žánr"] {
            given.insert(
                field.to_owned(),
                if field == "rok" { "2000" } else { "x" }.into(),
            );
        }
        let rendered = render(&text, &context("Projekty/Plán.md"), &given);
        assert!(
            rendered.errors.is_empty(),
            "{path:?}: {:?}",
            rendered.errors
        );
        assert!(!rendered.text.contains("{{"), "{path:?}: {}", rendered.text);
        assert_eq!(
            rendered.cursor.is_some(),
            text.contains("{{cursor}}"),
            "{path:?}"
        );
        count += 1;
    }
    assert!(count >= 4, "{count}");
}

#[test]
fn daily_template_uses_czech_dates_and_iso_week() {
    let rendered = render(
        &template("denní.md"),
        &context("Denní/2026-12-17.md"),
        &BTreeMap::new(),
    );
    assert!(
        rendered.text.contains("# čtvrtek 17. prosince 2026"),
        "{}",
        rendered.text
    );
    // Týdenní a měsíční poznámka podle názvu: odkaz platí, ať jsou ve složce z nastavení
    // (`Denní/Týdny`), nebo ve výchozím kořeni vaultu.
    assert!(
        rendered.text.contains("[[2026-W51|51]]"),
        "{}",
        rendered.text
    );
    assert!(
        rendered.text.contains("[[2026-12|prosinec]]"),
        "{}",
        rendered.text
    );
    let cursor = rendered.cursor.unwrap();
    assert!(rendered.text[..cursor].ends_with("## Poznámky\n\n- "));
}

#[test]
fn project_template_asks_and_fills_title_folder_answers_and_script() {
    let text = template("projekt.md");
    let asked = questions(&text);
    assert_eq!(
        asked,
        [
            Question::Prompt {
                label: "Klient".into()
            },
            Question::Select {
                key: "nízká|střední|vysoká".into(),
                options: vec!["nízká".into(), "střední".into(), "vysoká".into()],
            },
        ]
    );
    let rendered = render(
        &text,
        &context("Projekty/Web.md"),
        &answers(&[("Klient", "Firma"), ("nízká|střední|vysoká", "vysoká")]),
    );
    let out = &rendered.text;
    assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    for expected in [
        "klient: \"Firma\"",
        "priorita: \"vysoká\"",
        "# Web",
        "Složka: Projekty",
        "(týden 51)",
    ] {
        assert!(out.contains(expected), "{expected:?} v {out}");
    }
    // Skript doplní termín za týden (datum ve formátu YYYY-MM-DD).
    let due = out.split("📅 ").nth(1).unwrap().trim();
    assert!(
        NaiveDate::parse_from_str(due, "%Y-%m-%d").is_ok(),
        "{due:?}"
    );
}

#[test]
fn book_template_script_reads_answers() {
    let rendered = render(
        &template("kniha.md"),
        &context("Knihy/Duna.md"),
        &answers(&[
            ("autor", "Herbert"),
            ("rok", "1965"),
            ("název", "Duna"),
            ("žánr", "sci-fi"),
        ]),
    );
    assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    assert!(
        rendered.text.contains("autor: \"Herbert\"\nrok: 1965"),
        "{}",
        rendered.text
    );
    let years: i64 = rendered
        .text
        .split("před ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
        .expect("počet let ze skriptu");
    assert!(years >= 61, "{years}");
}
