//! Úpravy vlastností ve frontmatteru (editor vlastností): typy hodnot a přepis jednoho klíče.
//!
//! Upravuje se jen text klíče, který se mění: jeho řádek a odsazené pokračování (položky seznamu).
//! Ostatní klíče, komentáře a pořadí zůstávají, jak byly. Hodnoty se zapisují ve stylu Obsidianu:
//! seznam jako blok `- položka`, datum `2026-11-11`, zaškrtávátko `true`/`false`.

use std::ops::Range;

use serde_yaml_ng::Value;

use crate::TextEdit;

/// Typ vlastnosti.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropertyKind {
    Text,
    Number,
    Date,
    List,
    Checkbox,
}

impl PropertyKind {
    pub const ALL: [Self; 5] = [
        Self::Text,
        Self::Number,
        Self::Date,
        Self::List,
        Self::Checkbox,
    ];

    /// Jméno typu v `types.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Date => "date",
            Self::List => "list",
            Self::Checkbox => "checkbox",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text.trim())
    }
}

/// Hodnota vlastnosti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyValue {
    Text(String),
    /// Číslo jako text, jak je zapsané.
    Number(String),
    /// Datum `RRRR-MM-DD` (nebo prázdné).
    Date(String),
    List(Vec<String>),
    Checkbox(bool),
}

impl PropertyValue {
    pub fn kind(&self) -> PropertyKind {
        match self {
            Self::Text(_) => PropertyKind::Text,
            Self::Number(_) => PropertyKind::Number,
            Self::Date(_) => PropertyKind::Date,
            Self::List(_) => PropertyKind::List,
            Self::Checkbox(_) => PropertyKind::Checkbox,
        }
    }

    /// Hodnota jako text pro pole editoru (seznam oddělený čárkami).
    pub fn as_text(&self) -> String {
        match self {
            Self::Text(text) | Self::Number(text) | Self::Date(text) => text.clone(),
            Self::List(items) => items.join(", "),
            Self::Checkbox(checked) => checked.to_string(),
        }
    }

    /// Převod na jiný typ (změna typu vlastnosti): co jde, zůstane, jinak prázdná hodnota.
    pub fn convert(&self, kind: PropertyKind) -> Self {
        let text = self.as_text();
        match kind {
            PropertyKind::Text => Self::Text(text),
            PropertyKind::Number => Self::Number(if is_number(&text) {
                text
            } else {
                String::new()
            }),
            PropertyKind::Date => Self::Date(if is_date(&text) { text } else { String::new() }),
            PropertyKind::List => Self::List(match self {
                Self::List(items) => items.clone(),
                _ => split_list(&text),
            }),
            PropertyKind::Checkbox => Self::Checkbox(text.trim().eq_ignore_ascii_case("true")),
        }
    }

    /// Hodnota z textu pole editoru pro daný typ; `None`, když text typu neodpovídá.
    pub fn from_input(kind: PropertyKind, input: &str) -> Option<Self> {
        let input = input.trim();
        Some(match kind {
            PropertyKind::Text => Self::Text(input.to_owned()),
            PropertyKind::Number => {
                if !input.is_empty() && !is_number(input) {
                    return None;
                }
                Self::Number(input.to_owned())
            }
            PropertyKind::Date => {
                if !input.is_empty() && !is_date(input) {
                    return None;
                }
                Self::Date(input.to_owned())
            }
            PropertyKind::List => Self::List(split_list(input)),
            PropertyKind::Checkbox => Self::Checkbox(input.eq_ignore_ascii_case("true")),
        })
    }
}

/// Položky seznamu z textu odděleného čárkami.
fn split_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_number(text: &str) -> bool {
    text.parse::<f64>().is_ok_and(f64::is_finite)
}

/// `RRRR-MM-DD` s platným měsícem a dnem.
pub fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    let number = |part: &str, len: usize| {
        (part.len() == len && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    matches!(
        (number(year, 4), number(month, 2), number(day, 2)),
        (Some(_), Some(1..=12), Some(1..=31))
    )
}

/// Vlastnost frontmatteru s typem odhadnutým z hodnoty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyEntry {
    pub key: String,
    pub value: PropertyValue,
}

/// Vlastnosti frontmatteru v pořadí zápisu; `None` bez frontmatteru nebo s chybou YAML.
pub fn property_entries(text: &str) -> Option<Vec<PropertyEntry>> {
    let (yaml, _) = frontmatter_yaml(text)?;
    let value: Value = serde_yaml_ng::from_str(&text[yaml]).ok()?;
    let map = match value {
        Value::Mapping(map) => map,
        Value::Null => return Some(Vec::new()),
        _ => return None,
    };
    Some(
        map.into_iter()
            .filter_map(|(key, value)| {
                let key = scalar(&key)?;
                Some(PropertyEntry {
                    key,
                    value: typed(&value),
                })
            })
            .collect(),
    )
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Tagged(t) => scalar(&t.value),
        Value::Null | Value::Sequence(_) | Value::Mapping(_) => None,
    }
}

fn typed(value: &Value) -> PropertyValue {
    match value {
        Value::Bool(b) => PropertyValue::Checkbox(*b),
        Value::Number(n) => PropertyValue::Number(n.to_string()),
        Value::Sequence(items) => PropertyValue::List(items.iter().filter_map(scalar).collect()),
        Value::String(s) if is_date(s) => PropertyValue::Date(s.clone()),
        Value::Null => PropertyValue::Text(String::new()),
        other => PropertyValue::Text(scalar(other).unwrap_or_default()),
    }
}

/// Rozsah YAML mezi oddělovači `---` a bajt, kde začíná řádek závěrečného oddělovače.
fn frontmatter_yaml(text: &str) -> Option<(Range<usize>, usize)> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_start_matches('\u{feff}').trim_end() != "---" {
        return None;
    }
    let start = first.len();
    let mut offset = start;
    for line in lines {
        if matches!(line.trim_end(), "---" | "...") {
            return Some((start..offset, offset));
        }
        offset += line.len();
    }
    None
}

/// Je řádek začátkem klíče nejvyšší úrovně (`klíč:` bez odsazení)?
fn top_level_key(line: &str) -> Option<&str> {
    if line.starts_with([' ', '\t', '-', '#']) {
        return None;
    }
    let (key, _) = line.split_once(':')?;
    let key = key.trim().trim_matches(['"', '\'']);
    (!key.is_empty()).then_some(key)
}

/// Rozsah textu klíče `key` ve frontmatteru: jeho řádek a pokračování (odsazené řádky
/// a položky `- ` pod ním).
fn key_range(text: &str, yaml: &Range<usize>, key: &str) -> Option<Range<usize>> {
    let mut offset = yaml.start;
    let mut found: Option<usize> = None;
    for line in text[yaml.clone()].split_inclusive('\n') {
        let continuation = line.starts_with([' ', '\t', '-']) || line.trim().is_empty();
        match found {
            Some(start) if !continuation => return Some(start..offset),
            None if top_level_key(line) == Some(key) => found = Some(offset),
            _ => {}
        }
        offset += line.len();
    }
    found.map(|start| start..yaml.end)
}

/// Potřebuje text uvozovky, aby ho YAML přečetl jako stejný text?
fn needs_quotes(text: &str) -> bool {
    text.is_empty()
        || text != text.trim()
        || text.contains(": ")
        || text.contains(" #")
        || text.contains(['\n', '"'])
        || text.ends_with(':')
        || text.starts_with([
            '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '%', '@',
            '`',
        ])
        || matches!(
            text.to_ascii_lowercase().as_str(),
            "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~"
        )
        || is_number(text)
}

/// Text jako skalár YAML (v uvozovkách, je-li potřeba).
fn yaml_text(text: &str) -> String {
    if needs_quotes(text) {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        format!("\"{escaped}\"")
    } else {
        text.to_owned()
    }
}

/// Zápis klíče s hodnotou (včetně koncového konce řádku).
fn render(key: &str, value: &PropertyValue) -> String {
    let key = if needs_quotes(key) || key.contains(':') {
        yaml_text(key)
    } else {
        key.to_owned()
    };
    match value {
        PropertyValue::Text(text) if text.is_empty() => format!("{key}:\n"),
        PropertyValue::Text(text) => format!("{key}: {}\n", yaml_text(text)),
        PropertyValue::Number(text) | PropertyValue::Date(text) if text.is_empty() => {
            format!("{key}:\n")
        }
        PropertyValue::Number(text) | PropertyValue::Date(text) => format!("{key}: {text}\n"),
        PropertyValue::Checkbox(checked) => format!("{key}: {checked}\n"),
        PropertyValue::List(items) if items.is_empty() => format!("{key}: []\n"),
        PropertyValue::List(items) => {
            let mut out = format!("{key}:\n");
            for item in items {
                out.push_str(&format!("  - {}\n", yaml_text(item)));
            }
            out
        }
    }
}

/// Nastaví vlastnost `key` (přepíše ji, nebo přidá na konec frontmatteru; bez frontmatteru ho
/// založí). Kurzor po úpravě je za vlastností.
pub fn set_property(text: &str, key: &str, value: &PropertyValue) -> TextEdit {
    let rendered = render(key, value);
    let Some((yaml, close)) = frontmatter_yaml(text) else {
        let block = format!("---\n{rendered}---\n");
        return TextEdit {
            range: 0..0,
            selection: block.len()..block.len(),
            text: block,
        };
    };
    let range = key_range(text, &yaml, key).unwrap_or(close..close);
    // Poslední řádek YAML bez konce řádku (soubor bez `\n` před `---` nejde, ale pro jistotu).
    let prefix = if range.start == close && close > 0 && !text[..close].ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let new = format!("{prefix}{rendered}");
    let end = range.start + new.len();
    TextEdit {
        range,
        text: new,
        selection: end..end,
    }
}

/// Odebere vlastnost `key`; `None`, když ve frontmatteru není.
pub fn remove_property(text: &str, key: &str) -> Option<TextEdit> {
    let (yaml, _) = frontmatter_yaml(text)?;
    let range = key_range(text, &yaml, key)?;
    let at = range.start;
    Some(TextEdit {
        range,
        text: String::new(),
        selection: at..at,
    })
}

/// Přejmenuje klíč `old` na `new` (hodnota zůstane); `None`, když `old` chybí nebo `new` už je.
pub fn rename_property(text: &str, old: &str, new: &str) -> Option<TextEdit> {
    let new = new.trim();
    if new.is_empty() || new == old {
        return None;
    }
    let (yaml, _) = frontmatter_yaml(text)?;
    if key_range(text, &yaml, new).is_some() {
        return None;
    }
    let range = key_range(text, &yaml, old)?;
    let line = &text[range.clone()];
    let colon = line.find(':')?;
    let key = if needs_quotes(new) || new.contains(':') {
        yaml_text(new)
    } else {
        new.to_owned()
    };
    let replaced = format!("{key}{}", &line[colon..]);
    let end = range.start + replaced.len();
    Some(TextEdit {
        range,
        text: replaced,
        selection: end..end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, edit: TextEdit) -> String {
        let mut out = text.to_owned();
        out.replace_range(edit.range, &edit.text);
        out
    }

    const NOTE: &str = "---\n# komentář\ntitle: Ahoj\ntags:\n  - a\n  - b\ndone: false\nwhen: 2026-11-11\nn: 3.5\nempty:\n---\ntext\n";

    #[test]
    fn entries_have_kinds_from_values() {
        let entries = property_entries(NOTE).expect("frontmatter");
        let kinds: Vec<(&str, PropertyKind)> = entries
            .iter()
            .map(|e| (e.key.as_str(), e.value.kind()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("title", PropertyKind::Text),
                ("tags", PropertyKind::List),
                ("done", PropertyKind::Checkbox),
                ("when", PropertyKind::Date),
                ("n", PropertyKind::Number),
                ("empty", PropertyKind::Text),
            ]
        );
        assert_eq!(property_entries("bez frontmatteru"), None);
        assert_eq!(property_entries("---\n: [\n---\n"), None);
    }

    #[test]
    fn setting_a_property_rewrites_only_its_lines() {
        let out = apply(
            NOTE,
            set_property(NOTE, "tags", &PropertyValue::List(vec!["x: y".into()])),
        );
        assert!(out.contains("# komentář\ntitle: Ahoj\ntags:\n  - \"x: y\"\ndone: false\n"));
        let out = apply(
            NOTE,
            set_property(NOTE, "done", &PropertyValue::Checkbox(true)),
        );
        assert!(out.contains("done: true\nwhen"));
        let out = apply(
            NOTE,
            set_property(NOTE, "nové", &PropertyValue::Text("123".into())),
        );
        assert!(out.ends_with("empty:\nnové: \"123\"\n---\ntext\n"));
        let back = property_entries(&out).expect("platný YAML");
        assert_eq!(
            back.last().map(|e| e.value.clone()),
            Some(PropertyValue::Text("123".into()))
        );
    }

    #[test]
    fn a_note_without_frontmatter_gets_one() {
        let edit = set_property("text", "stav", &PropertyValue::List(Vec::new()));
        assert_eq!(apply("text", edit), "---\nstav: []\n---\ntext");
    }

    #[test]
    fn remove_and_rename_keep_the_rest() {
        let out = apply(NOTE, remove_property(NOTE, "tags").expect("klíč"));
        assert!(out.contains("title: Ahoj\ndone: false"));
        let out = apply(NOTE, rename_property(NOTE, "tags", "štítky").expect("klíč"));
        assert!(out.contains("štítky:\n  - a\n  - b\n"));
        assert_eq!(rename_property(NOTE, "tags", "title"), None);
        assert_eq!(remove_property(NOTE, "chybí"), None);
    }

    #[test]
    fn conversions_and_input_validation() {
        let list = PropertyValue::Text("a, b".into()).convert(PropertyKind::List);
        assert_eq!(list, PropertyValue::List(vec!["a".into(), "b".into()]));
        assert_eq!(
            list.convert(PropertyKind::Text),
            PropertyValue::Text("a, b".into())
        );
        assert_eq!(
            PropertyValue::Text("x".into()).convert(PropertyKind::Number),
            PropertyValue::Number(String::new())
        );
        assert_eq!(PropertyValue::from_input(PropertyKind::Number, "x"), None);
        assert_eq!(
            PropertyValue::from_input(PropertyKind::Date, "2026-13-01"),
            None
        );
        assert_eq!(
            PropertyValue::from_input(PropertyKind::Date, "2026-02-28"),
            Some(PropertyValue::Date("2026-02-28".into()))
        );
    }
}
