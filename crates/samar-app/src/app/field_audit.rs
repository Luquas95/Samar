//! Každé textové pole aplikace má společný vzhled ze `style.rs`. Pole bez stylu by vzalo barvy
//! Icedu, ve kterých je označený text v tmavých motivech nečitelný. Kontroluje se zdroj: za
//! každým `text_input(…)` a `text_editor(…)` musí v řetězu volání být `.style(…)` s některou
//! ze společných funkcí.

use std::fs;
use std::path::{Path, PathBuf};

const STYLES: [&str; 4] = [
    "style::input(",
    "style::field(",
    "style::invalid_field(",
    "style::text_area(",
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// Konec závorky, která začíná na `open` (za její uzavírací částí). Závorky v řetězcích se
/// nepočítají.
fn closing(text: &str, open: usize) -> usize {
    let (mut depth, mut quoted, mut escaped) = (0, false, false);
    for (offset, c) in text[open..].char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return open + offset + 1;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// Volání `name(` i s metodami za ním.
fn chains<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(&format!("{name}(")) {
        let before = &text[..at];
        // Definice, metoda ani delší jméno to není; `widget::text_input(` ano.
        if before.ends_with("fn ")
            || before.ends_with(['.', '_', '"', '`'])
            || before.ends_with(char::is_alphanumeric)
        {
            continue;
        }
        let mut end = closing(text, at + name.len());
        while let Some(method) = text[end..].trim_start().strip_prefix('.') {
            let word = method
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(method.len());
            if !method[word..].starts_with('(') {
                break;
            }
            end = closing(text, text.len() - method.len() + word);
        }
        found.push(&text[at..end]);
    }
    found
}

#[test]
fn every_text_field_has_the_shared_style() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut count = 0;
    let mut bare = Vec::new();
    for file in files.iter().filter(|f| !f.ends_with("field_audit.rs")) {
        let text = fs::read_to_string(file).unwrap();
        for name in ["text_input", "text_editor"] {
            for chain in chains(&text, name) {
                count += 1;
                let styled = chain
                    .split_once(".style(")
                    .is_some_and(|(_, style)| STYLES.iter().any(|known| style.contains(known)));
                if !styled {
                    let start = chain.lines().next().unwrap_or_default();
                    bare.push(format!("{}: {start}", file.display()));
                }
            }
        }
    }
    assert!(count > 25, "kontrola našla jen {count} polí");
    assert!(
        bare.is_empty(),
        "pole bez společného stylu:\n{}",
        bare.join("\n")
    );
}

#[test]
fn the_audit_sees_a_field_without_a_style() {
    let text = "let a = text_input(\"(\", &x).id(1).style(style::input(&t));\n\
                let b = text_input(\"b\", &y).id(2);";
    let found = chains(text, "text_input");
    assert_eq!(found.len(), 2);
    assert!(found[0].contains("style::input(") && !found[1].contains(".style("));
}
