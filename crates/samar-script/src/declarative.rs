//! Deklarativní bloky (ADR 0031): `query` (podmnožina Dataview DQL), `progress`, `heatmap`,
//! `button` a `base` (podmnožina Obsidian Bases) se přeloží na JS nad pomocnými funkcemi
//! z prelude (`__query`, `__base`, `__progress`, `__heatmap`, `__button`) a běží stejně jako
//! blok `samar-js`. Bloky Dataview z Obsidianu (ADR 0052) se čtou bez přepisování souboru:
//! `dataview` je tentýž dotaz jako `query` (klauzule smí být i na jednom řádku, `WITHOUT ID`)
//! a `dataviewjs` je skript nad vrstvou `dv.*` z prelude (`__dv`). Výrazy (`where`, `sort`, vzorce, filtry) jsou JS-like: `file.name`,
//! vlastnosti frontmatteru jménem nebo `note.klíč`, `and`/`or`/`not` a `=` jako porovnání.

use std::collections::BTreeMap;

use samar_yaml::Yaml;
use serde_json::{Value, json};

/// Jazyky deklarativních bloků.
pub const DECLARATIVE: [&str; 7] = [
    "query",
    "progress",
    "heatmap",
    "button",
    "base",
    "dataview",
    "dataviewjs",
];

/// Jazyk bloku mapy (vlastní modul `map`, ne `declarative`).
pub const MAP_LANGUAGE: &str = "map";

/// Chyba překladu s řádkem bloku (od 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub line: Option<usize>,
    pub message: String,
}

fn error(line: Option<usize>, message: impl Into<String>) -> CompileError {
    CompileError {
        line,
        message: message.into(),
    }
}

/// Přeloží blok jazyka `language` na zdroj pro [`crate::run_block`].
pub fn compile(language: &str, source: &str) -> Result<String, CompileError> {
    let spec = match language {
        "query" => ("__query", query(source)?),
        "dataview" => ("__query", dataview(source)?),
        // Skript Dataview běží jako `samar-js`; `__dv()` před ním připraví `dv`.
        "dataviewjs" => return Ok(format!("__dv();\n{source}\n")),
        "progress" => (
            "__progress",
            Value::Object(pairs(source)?.into_iter().collect()),
        ),
        "heatmap" => (
            "__heatmap",
            Value::Object(pairs(source)?.into_iter().collect()),
        ),
        "button" => (
            "__button",
            Value::Object(pairs(source)?.into_iter().collect()),
        ),
        "base" => ("__base", base(source)?),
        "map" => ("__map", map(source)?),
        other => return Err(error(None, format!("neznámý blok {other}"))),
    };
    Ok(format!("{}({});\n", spec.0, spec.1))
}

/// Nejvíc ručně zapsaných značek mapy.
const MAX_MARKERS: usize = 500;

/// Zapsaná značka: řádek, dvojice čísel, popisek a odkaz.
type RawMarker = (usize, (f64, f64), String, Option<String>);

/// Blok `map`: `center`, `zoom`, `height`, `image` (vlastní podklad), `folder`/`tag`/`property`
/// (značky z poznámek se souřadnicemi) a řádky `marker: šířka, délka | popisek | [[poznámka]]`.
/// S `image` jsou souřadnice pixely obrázku (`x, y`).
fn map(source: &str) -> Result<Value, CompileError> {
    let mut spec = serde_json::Map::new();
    // Souřadnice, jak jsou zapsané: dvojice, popisek, odkaz a řádek.
    let mut raw: Vec<RawMarker> = Vec::new();
    let mut center: Option<(usize, (f64, f64))> = None;
    let mut image = false;
    for (index, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = index + 1;
        let Some((key, value)) = line.split_once(':') else {
            return Err(error(
                Some(at),
                format!("čekám „klíč: hodnota“, je „{line}“"),
            ));
        };
        let (key, value) = (key.trim().to_lowercase(), value.trim());
        match key.as_str() {
            "marker" | "značka" => {
                if raw.len() >= MAX_MARKERS {
                    return Err(error(Some(at), format!("nejvíc {MAX_MARKERS} značek")));
                }
                let mut parts = value.split('|').map(str::trim);
                let point = pair(parts.next().unwrap_or_default()).ok_or_else(|| {
                    error(
                        Some(at),
                        "značka: čekám „šířka, délka | popisek | [[poznámka]]“",
                    )
                })?;
                let label = parts.next().unwrap_or_default().to_owned();
                let link = parts
                    .next()
                    .map(|l| l.trim_start_matches("[[").trim_end_matches("]]").trim())
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned);
                raw.push((at, point, label, link));
            }
            "center" | "střed" => {
                let point =
                    pair(value).ok_or_else(|| error(Some(at), "střed: čekám „šířka, délka“"))?;
                center = Some((at, point));
            }
            "zoom" => {
                let zoom: u8 = value
                    .parse()
                    .ok()
                    .filter(|z| *z <= 19)
                    .ok_or_else(|| error(Some(at), "zoom je číslo 0 až 19"))?;
                spec.insert("zoom".into(), json!(zoom));
            }
            "height" | "výška" => {
                let height: f64 = value
                    .parse()
                    .ok()
                    .filter(|h: &f64| h.is_finite())
                    .ok_or_else(|| error(Some(at), "výška je číslo v pixelech"))?;
                spec.insert("height".into(), json!(height.clamp(120.0, 900.0)));
            }
            "image" | "obrázek" => {
                image = true;
                spec.insert("image".into(), json!(value.trim_matches('"')));
            }
            "folder" | "složka" | "tag" | "property" | "vlastnost" => {
                let key = match key.as_str() {
                    "složka" => "folder",
                    "vlastnost" => "property",
                    other => other,
                };
                spec.insert(key.into(), json!(value.trim_matches('"')));
            }
            other => {
                return Err(error(Some(at), format!("neznámá volba „{other}“")));
            }
        }
    }
    // Dlaždice: zapsáno „šířka, délka“, uzel má `x` = délka, `y` = šířka. Obrázek: `x, y` pixely.
    let place = |at: usize, (a, b): (f64, f64)| -> Result<(f64, f64), CompileError> {
        if image {
            return Ok((a, b));
        }
        if a.abs() > 90.0 || b.abs() > 180.0 {
            return Err(error(
                Some(at),
                "souřadnice jsou „šířka, délka“ ve stupních (šířka ±90, délka ±180)",
            ));
        }
        Ok((b, a))
    };
    let mut markers = Vec::new();
    for (at, point, label, link) in raw {
        let (x, y) = place(at, point)?;
        markers.push(json!({ "x": x, "y": y, "label": label, "link": link }));
    }
    if let Some((at, point)) = center {
        let (x, y) = place(at, point)?;
        spec.insert("center".into(), json!([x, y]));
    }
    spec.insert("markers".into(), Value::Array(markers));
    Ok(Value::Object(spec))
}

/// Dvojice čísel `a, b` (konečných).
fn pair(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once(',')?;
    let (a, b) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    (a.is_finite() && b.is_finite()).then_some((a, b))
}

/// Řádky `klíč: hodnota` (prázdné a `#` komentáře se přeskočí).
fn pairs(source: &str) -> Result<BTreeMap<String, Value>, CompileError> {
    let mut out = BTreeMap::new();
    for (index, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(error(
                Some(index + 1),
                format!("čekám „klíč: hodnota“, je „{line}“"),
            ));
        };
        let value = value.trim().trim_matches('"');
        out.insert(key.trim().to_lowercase(), Value::String(value.to_owned()));
    }
    Ok(out)
}

/// Převod výrazu ve stylu Dataview na JS: `=` → `==`, `and`/`or`/`not` → `&&`/`||`/`!`.
/// Text v uvozovkách zůstane; neznámé znaky (`;`, `{`, `` ` ``…) se odmítnou.
pub fn expression(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != c {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            if i >= chars.len() {
                return Err("neukončený text v uvozovkách".to_owned());
            }
            out.extend(&chars[start..=i]);
            i += 1;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '.')) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push_str(match word.to_lowercase().as_str() {
                "and" => "&&",
                "or" => "||",
                "not" => "!",
                _ => &word,
            });
            continue;
        }
        if c == '=' {
            let previous = out.chars().last();
            let next = chars.get(i + 1).copied();
            if next == Some('=') {
                out.push_str("==");
                i += 2;
                if chars.get(i) == Some(&'=') {
                    i += 1;
                }
                continue;
            }
            if matches!(previous, Some('!' | '<' | '>')) {
                out.push('=');
            } else {
                out.push_str("==");
            }
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c.is_whitespace() || "()[],.+-*/%<>!&|?:".contains(c) {
            out.push(c);
            i += 1;
            continue;
        }
        return Err(format!("nečekaný znak „{c}“"));
    }
    Ok(out)
}

/// Rozdělí text podle čárek mimo uvozovky a závorky.
fn split_top(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut current = String::new();
    for c in text.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(std::mem::take(&mut current).trim().to_owned());
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_owned());
    }
    parts
}

/// Pole `výraz [as "Název"]` z TABLE/LIST/CARDS.
fn field(text: &str) -> Result<Value, String> {
    let (expr, name) = match text.rfind(" as ").or_else(|| text.rfind(" AS ")) {
        Some(at) => (
            &text[..at],
            text[at + 4..].trim().trim_matches('"').to_owned(),
        ),
        None => (text, text.trim().to_owned()),
    };
    Ok(json!({ "expr": expression(expr.trim())?, "name": name }))
}

/// Slova zdroje FROM: text v uvozovkách (i s mezerami) je jedno slovo, závorky samostatně.
fn source_tokens(text: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' || c == ')' {
            tokens.push(c.to_string());
            chars.next();
        } else {
            let mut token = String::new();
            let mut quoted = false;
            while let Some(&c) = chars.peek() {
                if c == '"' {
                    quoted = !quoted;
                } else if !quoted && (c.is_whitespace() || c == '(' || c == ')') {
                    break;
                }
                token.push(c);
                chars.next();
            }
            if quoted {
                return Err("FROM: neukončená složka v uvozovkách".to_owned());
            }
            tokens.push(token);
        }
    }
    Ok(tokens)
}

/// Zdroj FROM: `"složka"` (i s mezerami, `""` = celý vault), `#tag`, `-` neguje, spojení
/// `and`/`or`, závorky.
fn sources(text: &str) -> Result<String, String> {
    let mut out = String::new();
    for token in source_tokens(text)? {
        let lower = token.to_lowercase();
        match lower.as_str() {
            "and" => out.push_str(" && "),
            "or" => out.push_str(" || "),
            "(" | ")" => out.push_str(&token),
            _ => {
                let (negate, token) = match token.strip_prefix('-') {
                    Some(rest) => ("!", rest),
                    None => ("", token.as_str()),
                };
                if let Some(tag) = token.strip_prefix('#') {
                    out.push_str(&format!("{negate}file.hasTag({})", json!(tag)));
                } else if token.starts_with('"') {
                    let folder = token.trim_matches('"');
                    out.push_str(&format!("{negate}file.inFolder({})", json!(folder)));
                } else if token.starts_with("[[") {
                    return Err(format!(
                        "FROM: odkazy na poznámku ({token}) zatím nejsou podporované, použij \"složku\" nebo #tag"
                    ));
                } else {
                    return Err(format!("FROM: čekám \"složku\" nebo #tag, je „{token}“"));
                }
            }
        }
    }
    Ok(out)
}

/// Klíčová slova, kterými v DQL začíná klauzule.
const DQL_CLAUSES: [&str; 10] = [
    "table", "list", "task", "calendar", "from", "where", "sort", "limit", "group", "flatten",
];

/// Blok `dataview` (DQL z Obsidianu): klauzule se rozdělí na řádky (DQL je smí psát i za
/// sebou na jednom řádku) a přeloží jako `query`. `TASK` a `CALENDAR` Samar nemá: chyba to
/// řekne a blok se ukáže jako kód.
fn dataview(source: &str) -> Result<Value, CompileError> {
    // (řádek bloku od 1, text klauzule)
    let mut clauses: Vec<(usize, String)> = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let mut quote: Option<char> = None;
        let mut depth = 0i32;
        let mut start = 0;
        let mut previous_space = true;
        for (at, c) in line.char_indices() {
            match (quote, c) {
                (Some(q), _) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '(' | '[') => depth += 1,
                (None, ')' | ']') => depth -= 1,
                (None, _) if depth == 0 && previous_space && at > start => {
                    // Délka se měří na původním textu: `to_lowercase` může počet bajtů změnit.
                    let rest = &line[at..];
                    let raw = &rest[..rest
                        .find(|c: char| !c.is_alphabetic())
                        .unwrap_or(rest.len())];
                    let after = rest[raw.len()..].chars().next();
                    if DQL_CLAUSES.contains(&raw.to_lowercase().as_str())
                        && after.is_none_or(char::is_whitespace)
                    {
                        clauses.push((index + 1, line[start..at].trim().to_owned()));
                        start = at;
                    }
                }
                _ => {}
            }
            previous_space = quote.is_none() && c.is_whitespace();
        }
        clauses.push((index + 1, line[start..].trim().to_owned()));
    }
    for (at, clause) in &clauses {
        let lower = clause.to_lowercase();
        let word = lower.split_whitespace().next().unwrap_or("");
        let unsupported = match word {
            "task" => Some("TASK: úkoly ukáže blok ```tasks"),
            "calendar" => Some("CALENDAR Samar nemá"),
            _ => None,
        };
        if let Some(message) = unsupported {
            return Err(error(Some(*at), message));
        }
    }
    let text: Vec<&str> = clauses.iter().map(|(_, clause)| clause.as_str()).collect();
    query(&text.join("\n")).map_err(|mut e| {
        e.line = e
            .line
            .and_then(|line| clauses.get(line.wrapping_sub(1)).map(|(at, _)| *at));
        e
    })
}

/// `výraz [AS jméno]` z `GROUP BY` a `FLATTEN`: jméno musí být identifikátor.
fn named(text: &str) -> Result<(String, Option<String>), String> {
    let lower = text.to_lowercase();
    if let Some(at) = lower.rfind(" as ") {
        let name = text[at + 4..].trim();
        if !name.is_empty()
            && name.chars().all(|c| c.is_alphanumeric() || c == '_')
            && !name.starts_with(|c: char| c.is_ascii_digit())
        {
            return Ok((expression(text[..at].trim())?, Some(name.to_owned())));
        }
    }
    Ok((expression(text.trim())?, None))
}

/// Dotaz `query`: `TABLE|LIST|CARDS pole…`, `FROM` a kroky `WHERE`, `SORT`, `GROUP BY`,
/// `FLATTEN`, `LIMIT` (každá klauzule na vlastním řádku nebo za sebou; velikost písmen klíčových
/// slov nehraje roli). Kroky se vykonají v pořadí zápisu, jako v Dataview.
fn query(source: &str) -> Result<Value, CompileError> {
    let mut kind = None;
    let mut fields = Vec::new();
    let mut from = String::new();
    let mut steps = Vec::new();
    let mut without_id = false;
    for (index, raw) in source.lines().enumerate() {
        let line = raw.trim();
        let at = Some(index + 1);
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match word.to_lowercase().as_str() {
            "table" | "list" | "cards" if kind.is_none() => {
                kind = Some(word.to_lowercase());
                // `WITHOUT ID` z DQL: bez sloupce s odkazem na poznámku.
                let rest = match rest.get(..10) {
                    Some(head) if head.eq_ignore_ascii_case("without id") => {
                        without_id = true;
                        rest[10..].trim()
                    }
                    _ => rest,
                };
                for part in split_top(rest) {
                    fields.push(field(&part).map_err(|m| error(at, m))?);
                }
            }
            "from" => from = sources(rest).map_err(|m| error(at, m))?,
            "where" => {
                let expr = expression(rest).map_err(|m| error(at, m))?;
                steps.push(json!({ "op": "where", "expr": expr }));
            }
            "group" => {
                let by = rest
                    .get(..2)
                    .filter(|head| head.eq_ignore_ascii_case("by"))
                    .map(|_| rest[2..].trim())
                    .filter(|by| !by.is_empty())
                    .ok_or_else(|| error(at, "GROUP BY: chybí výraz, podle kterého seskupit"))?;
                let (expr, name) = named(by).map_err(|m| error(at, m))?;
                // Nadpis sloupce skupiny: jméno z AS, jinak výraz, jak ho autor napsal.
                let label = name.clone().unwrap_or_else(|| by.to_owned());
                steps.push(json!({ "op": "group", "expr": expr, "name": name, "label": label }));
            }
            "flatten" => {
                if rest.is_empty() {
                    return Err(error(at, "FLATTEN: chybí výraz"));
                }
                let (expr, name) = named(rest).map_err(|m| error(at, m))?;
                let name = name.unwrap_or_else(|| rest.trim().to_owned());
                steps.push(json!({ "op": "flatten", "expr": expr, "name": name }));
            }
            "sort" => {
                let mut keys = Vec::new();
                for part in split_top(rest) {
                    let lower = part.to_lowercase();
                    let (expr, desc) = if let Some(e) = lower.strip_suffix(" desc") {
                        (&part[..e.len()], true)
                    } else if let Some(e) = lower.strip_suffix(" asc") {
                        (&part[..e.len()], false)
                    } else {
                        (part.as_str(), false)
                    };
                    let expr = expression(expr.trim()).map_err(|m| error(at, m))?;
                    keys.push(json!({ "expr": expr, "desc": desc }));
                }
                steps.push(json!({ "op": "sort", "sort": keys }));
            }
            "limit" => {
                let n: u64 = rest
                    .parse()
                    .map_err(|_| error(at, format!("LIMIT: „{rest}“ není číslo")))?;
                steps.push(json!({ "op": "limit", "limit": n }));
            }
            other => {
                return Err(error(
                    at,
                    format!(
                        "neznámá klauzule „{other}“ (TABLE, LIST, CARDS, FROM, WHERE, SORT, GROUP BY, FLATTEN, LIMIT)"
                    ),
                ));
            }
        }
    }
    let Some(kind) = kind else {
        return Err(error(None, "dotaz musí začínat TABLE, LIST nebo CARDS"));
    };
    Ok(json!({
        "kind": kind,
        "fields": fields,
        "from": from,
        "steps": steps,
        "withoutId": without_id,
    }))
}

/// Filtr Bases: text výrazu, nebo `{ and: […] }`, `{ or: […] }`, `{ not: […] }`.
fn filter(value: &Yaml) -> Result<String, String> {
    match value {
        Yaml::Text(text) => Ok(format!("({})", expression(text)?)),
        Yaml::Bool(b) => Ok(b.to_string()),
        Yaml::Map(map) => {
            let mut parts = Vec::new();
            for (key, items) in map {
                let key = key.as_str().unwrap_or_default().to_lowercase();
                let list: Vec<String> = match items {
                    Yaml::List(items) => items.iter().map(filter).collect::<Result<_, _>>()?,
                    other => vec![filter(other)?],
                };
                parts.push(match key.as_str() {
                    "and" => format!("({})", list.join(" && ")),
                    "or" => format!("({})", list.join(" || ")),
                    "not" => format!("!({})", list.join(" || ")),
                    other => return Err(format!("filtr: neznámý klíč „{other}“ (and, or, not)")),
                });
            }
            Ok(parts.join(" && "))
        }
        Yaml::Null => Ok("true".to_owned()),
        _ => Err("filtr musí být výraz nebo and/or/not".to_owned()),
    }
}

/// Blok `base`: YAML s `filters`, `formulas` a `views` (`type: table|cards`, `name`, `order`,
/// `sort: [{ property, direction }]`, `limit`, `filters`).
fn base(source: &str) -> Result<Value, CompileError> {
    let doc = samar_yaml::parse(source).map_err(|e| error(e.line, format!("YAML: {e}")))?;
    let at = |m: String| error(None, m);
    let filters = doc.get("filters").map(filter).transpose().map_err(at)?;
    let mut formulas = serde_json::Map::new();
    if let Some(Yaml::Map(map)) = doc.get("formulas") {
        for (name, expr) in map {
            let name = name.as_str().unwrap_or_default().to_owned();
            let text = match expr {
                Yaml::Null => "null".to_owned(),
                // Nezapsané uvozovky: `[a]`, `{a}` a `!a` čte YAML jako seznam, slovník a značku.
                Yaml::List(_) | Yaml::Map(_) | Yaml::Tagged(_) => {
                    return Err(at(format!(
                        "vzorec „{name}“ musí být výraz, zapište ho v uvozovkách"
                    )));
                }
                other => other.scalar_text().unwrap_or_default(),
            };
            formulas.insert(name, Value::String(expression(&text).map_err(at)?));
        }
    }
    let mut views = Vec::new();
    let raw_views = match doc.get("views") {
        Some(Yaml::List(items)) => items.clone(),
        _ => vec![Yaml::Map(Vec::new())],
    };
    for view in &raw_views {
        let text = |key: &str| view.get(key).and_then(Yaml::as_str).map(str::to_owned);
        let order: Vec<Value> = match view.get("order") {
            Some(Yaml::List(items)) => items
                .iter()
                .filter_map(Yaml::as_str)
                .map(|p| Ok(json!({ "expr": expression(p)?, "name": p })))
                .collect::<Result<_, String>>()
                .map_err(at)?,
            _ => vec![json!({ "expr": "file.name", "name": "file.name" })],
        };
        let sort: Vec<Value> = match view.get("sort") {
            Some(Yaml::List(items)) => items
                .iter()
                .map(|item| {
                    let property = item
                        .get("property")
                        .and_then(Yaml::as_str)
                        .ok_or_else(|| "sort: chybí property".to_owned())?;
                    let desc = item
                        .get("direction")
                        .and_then(Yaml::as_str)
                        .is_some_and(|d| d.eq_ignore_ascii_case("desc"));
                    Ok(json!({ "expr": expression(property)?, "desc": desc }))
                })
                .collect::<Result<_, String>>()
                .map_err(at)?,
            _ => Vec::new(),
        };
        views.push(json!({
            "type": text("type").unwrap_or_else(|| "table".to_owned()),
            "name": text("name").unwrap_or_default(),
            "order": order,
            "sort": sort,
            "limit": view.get("limit").and_then(Yaml::as_u64),
            "filter": view.get("filters").map(filter).transpose().map_err(at)?,
            "columns": view.get("columns").and_then(Yaml::as_u64),
        }));
    }
    Ok(json!({ "filter": filters, "formulas": formulas, "views": views }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_become_javascript() {
        assert_eq!(
            expression(r#"stav = "hotovo" and not done or priority >= 2"#).unwrap(),
            r#"stav == "hotovo" && ! done || priority >= 2"#
        );
        assert_eq!(expression("a != 'x=y'").unwrap(), "a != 'x=y'");
        assert_eq!(
            expression("file.hasTag(\"a\")").unwrap(),
            "file.hasTag(\"a\")"
        );
        assert_eq!(expression("a === 1").unwrap(), "a == 1");
        assert!(expression("a; b").is_err());
        assert!(expression("`x`").is_err());
        assert!(expression("\"neukončené").is_err());
    }

    #[test]
    fn queries_compile_with_line_numbers_on_errors() {
        let js = compile(
            "query",
            "TABLE stav as \"Stav\", file.mtime\nfrom \"Projekty\" or #projekt and -#archiv\nWHERE stav = \"běží\"\nsort file.name desc, stav\nlimit 5",
        )
        .unwrap();
        assert!(js.starts_with("__query({"), "{js}");
        assert!(js.contains(r#"file.inFolder(\"Projekty\") || file.hasTag(\"projekt\") && !file.hasTag(\"archiv\")"#), "{js}");
        assert!(js.contains(r#""limit":5"#));
        assert!(js.contains(r#""name":"Stav""#));
        let error = compile("query", "table a\nfrom Projekty").unwrap_err();
        assert_eq!(error.line, Some(2));
        let error = compile("query", "table a\nlimit x").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(compile("query", "from \"a\"").is_err());
        assert!(compile("query", "table a\ngroup by b").is_ok());
        assert!(
            compile("query", "table a\ngroup b")
                .unwrap_err()
                .message
                .contains("GROUP BY")
        );
        assert!(compile("query", "table a\nflatten").is_err());
    }

    #[test]
    fn simple_blocks_and_bases_compile() {
        assert_eq!(
            compile("progress", "value: 7\nmax: 10\nlabel: \"Fáze 0\"").unwrap(),
            "__progress({\"label\":\"Fáze 0\",\"max\":\"10\",\"value\":\"7\"});\n"
        );
        assert_eq!(compile("button", "nesmysl").unwrap_err().line, Some(1));
        let js = compile(
            "base",
            "filters:\n  and:\n    - file.inFolder(\"Projekty\")\n    - 'stav != \"hotovo\"'\nformulas:\n  dvojitě: 'priority * 2'\nviews:\n  - type: cards\n    name: Karty\n    order: [file.name, formula.dvojitě]\n    sort:\n      - property: file.mtime\n        direction: DESC\n    limit: 3\n",
        )
        .unwrap();
        assert!(js.starts_with("__base({"), "{js}");
        assert!(
            js.contains(r#"(file.inFolder(\"Projekty\")) && (stav != \"hotovo\")"#),
            "{js}"
        );
        assert!(js.contains(r#""dvojitě":"priority * 2""#));
        assert!(js.contains(r#""desc":true"#));
        assert!(
            compile("base", "views: [")
                .unwrap_err()
                .message
                .contains("YAML")
        );
        assert!(compile("base", "filters:\n  xor: [a]").is_err());
        assert!(compile("neco", "").is_err());
    }

    #[test]
    fn every_map_block_of_the_fixture_vault_compiles() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vault/Mapy.md");
        let text = std::fs::read_to_string(path).expect("fixture");
        let mut body: Option<String> = None;
        let mut compiled = 0;
        for line in text.lines() {
            match (&mut body, line) {
                (None, "```map") => body = Some(String::new()),
                (Some(source), l) if l.starts_with("```") => {
                    compile("map", source).unwrap_or_else(|e| panic!("{e:?}"));
                    compiled += 1;
                    body = None;
                }
                (Some(source), l) => {
                    source.push_str(l);
                    source.push('\n');
                }
                _ => {}
            }
        }
        assert_eq!(compiled, 3);
    }

    #[test]
    fn map_blocks_compile_with_coordinate_order_and_validation() {
        let js = compile(
            "map",
            "zoom: 9\nmarker: 50.08, 14.43 | Praha | [[Města/Praha]]\nmarker: 49.19, 16.6\nfolder: Místa",
        )
        .unwrap();
        assert!(js.starts_with("__map({"), "{js}");
        // Zapsáno šířka, délka; uzel má x = délka, y = šířka.
        assert!(
            js.contains(r#""x":14.43"#) && js.contains(r#""y":50.08"#),
            "{js}"
        );
        assert!(js.contains(r#""link":"Města/Praha""#) && js.contains(r#""link":null"#));
        assert!(js.contains(r#""folder":"Místa""#) && js.contains(r#""zoom":9"#));
        // Obrázek: pixely beze změny pořadí a bez omezení na stupně.
        let js = compile("map", "image: svět.png\nmarker: 1200, 800 | Hrad").unwrap();
        assert!(
            js.contains(r#""x":1200.0"#) && js.contains(r#""y":800.0"#),
            "{js}"
        );
        // Chyby s řádkem.
        assert_eq!(compile("map", "marker: 120, 14").unwrap_err().line, Some(1));
        assert_eq!(compile("map", "zoom: 40").unwrap_err().line, Some(1));
        assert_eq!(compile("map", "\nmarker: abc").unwrap_err().line, Some(2));
        assert!(compile("map", "barva: červená").is_err());
        let many = "marker: 1, 1\n".repeat(501);
        assert!(compile("map", &many).is_err());
    }

    #[test]
    fn base_values_keep_their_types_and_text() {
        let js = compile(
            "base",
            "filters: true\nformulas:\n  a: 5\n  b: 1.0\n  c: yes\n  d: 0755\n  e: true\n  f:\n  g: 1.26e-5\n  h: .5\n  2026: x\nviews:\n  - type: table\n    name: 0755\n    limit: 0x10\n    columns: '3'\n    order: [a, 5, on]\n    sort: [{property: a, direction: Desc}]\n    filters: {not: x, or: [a, b]}\n  - limit: -1\n    name: 5\n",
        )
        .unwrap();
        let spec: Value =
            serde_json::from_str(js.trim_start_matches("__base(").trim_end_matches(");\n"))
                .unwrap();
        assert_eq!(spec["filter"], json!("true"));
        assert_eq!(
            spec["formulas"],
            json!({
                "a": "5", "b": "1.0", "c": "yes", "d": "0755", "e": "true", "f": "null",
                "g": "0.0000126", "h": "0.5", "": "x"
            })
        );
        assert_eq!(
            spec["views"],
            json!([
                {
                    "type": "table", "name": "0755", "limit": 16, "columns": null,
                    "order": [{"expr": "a", "name": "a"}, {"expr": "on", "name": "on"}],
                    "sort": [{"expr": "a", "desc": true}],
                    "filter": "!((x)) && ((a) || (b))",
                },
                {
                    "type": "table", "name": "", "limit": null, "columns": null,
                    "order": [{"expr": "file.name", "name": "file.name"}],
                    "sort": [], "filter": null,
                }
            ])
        );
        // Prázdný blok i blok bez slovníku mají jeden výchozí pohled.
        for source in ["", "# komentář", "- a"] {
            let js = compile("base", source).unwrap();
            assert!(js.contains(r#""name":"file.name""#), "{js}");
        }
    }

    #[test]
    fn base_errors_point_to_the_line() {
        for (source, line) in [
            ("views:\n  - a: b: c", 2),
            ("filters: x\nviews: @", 2),
            ("filters: x\n limit: 1", 2),
            ("filters: x\nlimit: 18446744073709551616", 2),
        ] {
            let error = compile("base", source).unwrap_err();
            assert_eq!(error.line, Some(line), "{source}: {error:?}");
            assert!(error.message.starts_with("YAML: "), "{error:?}");
        }
        for formula in ["[a]", "{a: 1}", "!hotovo", "\n  - a"] {
            let error = compile("base", &format!("formulas:\n  x: {formula}")).unwrap_err();
            assert!(error.message.contains("vzorec „x“"), "{error:?}");
        }
        for source in ["filters: 5", "filters: !x a", "views: [{filters: [a]}]"] {
            assert!(compile("base", source).is_err(), "{source}");
        }
    }
}
