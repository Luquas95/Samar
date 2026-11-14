//! Ukázkové rozšíření Samaru: blok ` ```slova ` vypíše nejčastější slova poznámky jako tabulku
//! a sloupcový graf. Zdroj bloku může obsahovat `poznámka: cesta.md` (jinak poznámka s blokem)
//! a `počet: 10`. Potřebuje oprávnění `read` (`[extensions.slova] read = true`).

wit_bindgen::generate!({
    path: "../../crates/samar-script/wit",
    world: "extension",
});

use exports::samar::api::blocks::Guest;
use samar::api::host;

struct Slova;

/// Text jako řetězec JSON.
fn json(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Slova bez frontmatteru, kódu a značek, malými písmeny, aspoň `min` znaků.
fn words(text: &str, min: usize) -> Vec<String> {
    let mut body = text;
    if let Some(rest) = text.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---")
    {
        body = &rest[end + 4..];
    }
    let mut out = Vec::new();
    let mut in_code = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        for word in line.split(|c: char| !c.is_alphanumeric()) {
            if word.chars().count() >= min && !word.chars().all(|c| c.is_ascii_digit()) {
                out.push(word.to_lowercase());
            }
        }
    }
    out
}

impl Guest for Slova {
    fn languages() -> Vec<String> {
        vec!["slova".to_owned()]
    }

    fn render(_language: String, source: String, note: String) -> Result<String, String> {
        let mut target = note;
        let mut limit = 10usize;
        for line in source.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            match key.trim() {
                "poznámka" | "note" => target = value.trim().to_owned(),
                "počet" | "limit" => limit = value.trim().parse().unwrap_or(limit).clamp(1, 50),
                _ => {}
            }
        }
        let text = host::read_note(&target)?;
        let mut counts: Vec<(String, usize)> = Vec::new();
        for word in words(&text, 4) {
            match counts.iter_mut().find(|(w, _)| *w == word) {
                Some((_, n)) => *n += 1,
                None => counts.push((word, 1)),
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        counts.truncate(limit);
        host::log(&format!("{target}: {} slov", counts.len()));
        let rows: Vec<String> = counts
            .iter()
            .map(|(w, n)| format!("[[{}],[{}]]", json(w), json(&n.to_string())))
            .collect();
        let labels: Vec<String> = counts.iter().map(|(w, _)| json(w)).collect();
        let values: Vec<String> = counts.iter().map(|(_, n)| n.to_string()).collect();
        Ok(format!(
            "[{{\"type\":\"header\",\"level\":3,\"text\":{}}},\
             {{\"type\":\"table\",\"headers\":[\"Slovo\",\"Počet\"],\"rows\":[{}]}},\
             {{\"type\":\"chart\",\"kind\":\"bar\",\"title\":\"\",\"labels\":[{}],\"series\":[{{\"name\":\"\",\"values\":[{}]}}]}}]",
            json(&format!("Nejčastější slova: {target}")),
            rows.join(","),
            labels.join(","),
            values.join(","),
        ))
    }
}

export!(Slova);
