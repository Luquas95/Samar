//! Import dat do poznámek (jako plugin JSON/CSV Importer): z CSV nebo JSON vznikne seznam
//! záznamů (sloupec → text) a z každého poznámka podle šablony.

use std::collections::BTreeMap;

/// Jeden záznam: název sloupce (klíče) → hodnota jako text.
pub type Record = BTreeMap<String, String>;

/// Formát vstupu podle přípony souboru (`.csv`, `.tsv`, `.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Csv,
    Json,
}

impl ImportFormat {
    pub fn from_path(path: &str) -> Option<Self> {
        let lower = path.to_lowercase();
        if lower.ends_with(".json") {
            Some(Self::Json)
        } else if lower.ends_with(".csv") || lower.ends_with(".tsv") || lower.ends_with(".txt") {
            Some(Self::Csv)
        } else {
            None
        }
    }
}

/// Přečte záznamy z textu.
pub fn parse_records(text: &str, format: ImportFormat) -> Result<Vec<Record>, String> {
    match format {
        ImportFormat::Csv => parse_csv(text),
        ImportFormat::Json => parse_json(text),
    }
}

/// CSV s hlavičkou. Oddělovač (`,`, `;` nebo tabulátor) se pozná z hlavičky.
fn parse_csv(text: &str) -> Result<Vec<Record>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let header = text.lines().next().unwrap_or_default();
    let delimiter = b",;\t"
        .iter()
        .copied()
        .max_by_key(|d| header.bytes().filter(|b| b == d).count())
        .unwrap_or(b',');
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| format!("CSV: {e}"))?
        .iter()
        .map(|h| h.trim().to_owned())
        .collect();
    let mut records = Vec::new();
    for row in reader.records() {
        let row = row.map_err(|e| format!("CSV: {e}"))?;
        let record: Record = headers
            .iter()
            .zip(row.iter())
            .filter(|(key, _)| !key.is_empty())
            .map(|(key, value)| (key.clone(), value.trim().to_owned()))
            .collect();
        if record.values().any(|v| !v.is_empty()) {
            records.push(record);
        }
    }
    Ok(records)
}

/// JSON: pole objektů, nebo objekt s jediným polem objektů (`{"items": [...]}`).
fn parse_json(text: &str) -> Result<Vec<Record>, String> {
    use serde_json::Value;
    let value: Value = serde_json::from_str(text).map_err(|e| format!("JSON: {e}"))?;
    let items = match value {
        Value::Array(items) => items,
        Value::Object(map) => {
            let mut arrays = map.into_iter().filter_map(|(_, v)| match v {
                Value::Array(items) => Some(items),
                _ => None,
            });
            match (arrays.next(), arrays.next()) {
                (Some(items), None) => items,
                _ => return Err("JSON: čekám pole objektů nebo objekt s jedním polem.".into()),
            }
        }
        _ => return Err("JSON: čekám pole objektů.".into()),
    };
    items
        .into_iter()
        .map(|item| match item {
            Value::Object(map) => Ok(map
                .into_iter()
                .map(|(key, value)| (key, json_text(&value)))
                .collect()),
            _ => Err("JSON: položka pole není objekt.".to_owned()),
        })
        .collect()
}

/// Hodnota JSON jako text: řetězec bez uvozovek, pole jednoduchých hodnot spojené čárkou.
fn json_text(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::Array(items)
            if items
                .iter()
                .all(|i| !matches!(i, Value::Array(_) | Value::Object(_))) =>
        {
            items.iter().map(json_text).collect::<Vec<_>>().join(", ")
        }
        _ => value.to_string(),
    }
}

/// Název souboru z textu: bez znaků, které v názvu poznámky nefungují (`/ \ : * ? " < > | # ^ [ ]`).
pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|#^[]".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = joined.trim_matches('.').trim();
    if trimmed.is_empty() {
        "Bez názvu".to_owned()
    } else {
        trimmed.chars().take(120).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_with_comma_semicolon_quotes_and_bom() {
        let records = parse_records(
            "\u{feff}název,cena\n\"Kniha, druhé vydání\",250\n\n,\nPero,12\n",
            ImportFormat::Csv,
        )
        .unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["název"], "Kniha, druhé vydání");
        assert_eq!(records[1]["cena"], "12");
        let records = parse_records("a;b\n1;2\n", ImportFormat::Csv).unwrap();
        assert_eq!(records[0]["b"], "2");
        let records = parse_records("a\tb\n1\t2\n", ImportFormat::Csv).unwrap();
        assert_eq!(records[0]["a"], "1");
    }

    #[test]
    fn json_arrays_wrapped_arrays_and_values() {
        let records = parse_records(
            r#"[{"t": "A", "n": 3, "ok": true, "tags": ["x", "y"], "o": {"k": 1}, "z": null}]"#,
            ImportFormat::Json,
        )
        .unwrap();
        let r = &records[0];
        assert_eq!(
            (r["t"].as_str(), r["n"].as_str(), r["ok"].as_str()),
            ("A", "3", "true")
        );
        assert_eq!(r["tags"], "x, y");
        assert_eq!(r["o"], r#"{"k":1}"#);
        assert_eq!(r["z"], "");
        let wrapped = parse_records(r#"{"items": [{"a": "1"}], "n": 1}"#, ImportFormat::Json);
        assert_eq!(wrapped.unwrap()[0]["a"], "1");
        assert!(parse_records("[1]", ImportFormat::Json).is_err());
        assert!(parse_records("{", ImportFormat::Json).is_err());
    }

    #[test]
    fn names_are_sanitized_and_formats_detected() {
        assert_eq!(sanitize_name(" a/b: c?  "), "a b c");
        assert_eq!(sanitize_name("[[x]]#^"), "x");
        assert_eq!(sanitize_name("..."), "Bez názvu");
        assert_eq!(
            ImportFormat::from_path("data.JSON"),
            Some(ImportFormat::Json)
        );
        assert_eq!(ImportFormat::from_path("a.csv"), Some(ImportFormat::Csv));
        assert_eq!(ImportFormat::from_path("a.xlsx"), None);
    }
}
