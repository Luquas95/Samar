//! Bloky, které se nepočítají skriptem, ale rovnou rozebírají na uzly: `columns` (vícesloupcový
//! layout), `timeline` (osa událostí) a `statblock` (karta příšery). Zdroj je čistý text, takže
//! blok nemá přístup k vaultu ani k disku.

use serde_yaml_ng::Value;

use crate::block::{Inline, Node, TimelineEvent};

/// Jazyky bloků rozebíraných touto částí.
pub const STATIC_BLOCKS: [&str; 3] = ["columns", "timeline", "statblock"];

/// Nejvíc sloupců v bloku `columns`.
const MAX_COLUMNS: usize = 6;
/// Nejvíc událostí na ose.
const MAX_EVENTS: usize = 500;
/// Nejdelší zdroj bloku v bajtech (ochrana proti zahlcení).
const MAX_SOURCE: usize = 100_000;

/// Rozebere blok `language` se zdrojem `source` na uzly, nebo vrátí srozumitelnou chybu.
pub fn static_nodes(language: &str, source: &str) -> Result<Vec<Node>, String> {
    if source.len() > MAX_SOURCE {
        return Err("blok je příliš dlouhý".to_owned());
    }
    match language {
        "columns" => columns(source),
        "timeline" => timeline(source),
        "statblock" => statblock(source),
        other => Err(format!("neznámý blok {other}")),
    }
}

/// Text s odkazy `[[cíl]]` a `[[cíl|popisek]]` rozdělený na kusy.
pub fn inlines(text: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        let Some(len) = rest[start + 2..].find("]]") else {
            break;
        };
        let inner = &rest[start + 2..start + 2 + len];
        if start > 0 {
            out.push(Inline::Text(rest[..start].to_owned()));
        }
        let (target, label) = inner.split_once('|').unwrap_or((inner, inner));
        out.push(Inline::Link {
            target: target.trim().to_owned(),
            label: label.trim().to_owned(),
        });
        rest = &rest[start + 2 + len + 2..];
    }
    if !rest.is_empty() || out.is_empty() {
        out.push(Inline::Text(rest.to_owned()));
    }
    out
}

/// Jednoduchý markdown sloupce: nadpisy `#`, odrážky `-`/`*`, číslované `1.` a odstavce.
fn markdown(text: &str) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut list: Option<(Vec<Vec<Inline>>, bool)> = None;
    let flush = |list: &mut Option<(Vec<Vec<Inline>>, bool)>, nodes: &mut Vec<Node>| {
        if let Some((items, ordered)) = list.take() {
            nodes.push(Node::List { items, ordered });
        }
    };
    for line in text.lines() {
        let line = line.trim();
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            flush(&mut list, &mut nodes);
            nodes.push(Node::Header {
                level: hashes as u8,
                text: line[hashes..].trim().to_owned(),
            });
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            let entry = list.get_or_insert_with(|| (Vec::new(), false));
            entry.0.push(inlines(item.trim()));
        } else if let Some(item) = numbered(line) {
            let entry = list.get_or_insert_with(|| (Vec::new(), true));
            entry.0.push(inlines(item));
        } else {
            flush(&mut list, &mut nodes);
            if !line.is_empty() {
                nodes.push(Node::Text {
                    parts: inlines(line),
                });
            }
        }
    }
    flush(&mut list, &mut nodes);
    nodes
}

/// Zbytek řádku za `1. `, je-li to číslovaná položka.
fn numbered(line: &str) -> Option<&str> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    (digits > 0)
        .then(|| line[digits..].strip_prefix(". "))
        .flatten()
        .map(str::trim)
}

/// Je řádek oddělovačem sloupců (`---`, `--- end-column ---`, `|||`)?
fn is_separator(line: &str) -> bool {
    let line = line.trim();
    line == "|||" || (line.starts_with("---") && line.chars().all(|c| c != '`'))
}

fn columns(source: &str) -> Result<Vec<Node>, String> {
    let mut parts: Vec<String> = vec![String::new()];
    for line in source.lines() {
        if is_separator(line) {
            parts.push(String::new());
        } else if let Some(last) = parts.last_mut() {
            last.push_str(line);
            last.push('\n');
        }
    }
    let columns: Vec<Vec<Node>> = parts
        .iter()
        .map(|part| markdown(part))
        .filter(|nodes| !nodes.is_empty())
        .collect();
    if columns.is_empty() {
        return Err("blok columns je prázdný".to_owned());
    }
    if columns.len() > MAX_COLUMNS {
        return Err(format!("nejvíc {MAX_COLUMNS} sloupců"));
    }
    Ok(vec![Node::Columns { columns }])
}

/// Řádek osy: `- [datum] text`, `datum: text` nebo `datum | text`.
fn event_line(line: &str) -> Option<(String, String)> {
    let line = line.trim().trim_start_matches(['-', '*']).trim();
    if let Some(rest) = line.strip_prefix('[') {
        let (date, text) = rest.split_once(']')?;
        return Some((date.trim().to_owned(), text.trim().to_owned()));
    }
    let (date, text) = line.split_once(" | ").or_else(|| line.split_once(": "))?;
    Some((date.trim().to_owned(), text.trim().to_owned()))
}

fn timeline(source: &str) -> Result<Vec<Node>, String> {
    let mut events: Vec<TimelineEvent> = Vec::new();
    for (index, line) in source.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        // Řádek bez data pokračuje popis předchozí události.
        match event_line(line) {
            Some((date, text)) if !date.is_empty() => {
                events.push(TimelineEvent {
                    date,
                    text: inlines(&text),
                });
            }
            _ => {
                let Some(last) = events.last_mut() else {
                    return Err(format!("řádek {}: čekám `- [datum] událost`", index + 1));
                };
                last.text.push(Inline::Text(format!(" {}", line.trim())));
            }
        }
        if events.len() > MAX_EVENTS {
            return Err(format!("nejvíc {MAX_EVENTS} událostí"));
        }
    }
    if events.is_empty() {
        return Err("osa nemá žádné události".to_owned());
    }
    // Řazení podle data, jen když začínají všechna číslicí (ISO data i roky); jinak podle zápisu.
    if events
        .iter()
        .all(|e| e.date.chars().next().is_some_and(|c| c.is_ascii_digit()))
    {
        events.sort_by(|a, b| a.date.cmp(&b.date));
    }
    Ok(vec![Node::Timeline { events }])
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Položka seznamu vlastností: text, nebo `{ klíč: hodnota }` (`saves: - dex: 3`).
fn item_text(value: &Value) -> Option<String> {
    if let Some(text) = text_of(value) {
        return Some(text);
    }
    let map = value.as_mapping()?;
    let parts: Vec<String> = map
        .iter()
        .filter_map(|(k, v)| {
            let key = text_of(k)?;
            let value = text_of(v)?;
            Some(if let Ok(n) = value.parse::<i64>() {
                format!("{} {n:+}", capitalize(&key))
            } else {
                format!("{} {value}", capitalize(&key))
            })
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

/// Modifikátor vlastnosti: `(skóre − 10) / 2` zaokrouhlené dolů.
pub fn modifier(score: i64) -> i64 {
    (score - 10).div_euclid(2)
}

fn list_text(value: &Value) -> Option<String> {
    match value {
        Value::Sequence(items) => {
            let parts: Vec<String> = items.iter().filter_map(item_text).collect();
            (!parts.is_empty()).then(|| parts.join(", "))
        }
        other => item_text(other),
    }
}

fn line(label: &str, text: &str) -> Node {
    Node::Text {
        parts: vec![Inline::Text(format!("{label}: {text}"))],
    }
}

/// Oddíly s pojmenovanými schopnostmi (název, popis).
const SECTIONS: [(&str, &str); 5] = [
    ("traits", "Vlastnosti"),
    ("actions", "Akce"),
    ("bonus_actions", "Bonusové akce"),
    ("reactions", "Reakce"),
    ("legendary_actions", "Legendární akce"),
];

/// Řádky `Klíč: hodnota` pod hlavičkou karty.
const PROPERTIES: [(&str, &str); 11] = [
    ("saves", "Záchranné hody"),
    ("skillsaves", "Dovednosti"),
    ("damage_vulnerabilities", "Zranitelnosti"),
    ("damage_resistances", "Odolnosti"),
    ("damage_immunities", "Imunity vůči zranění"),
    ("condition_immunities", "Imunity vůči stavům"),
    ("senses", "Smysly"),
    ("languages", "Jazyky"),
    ("cr", "Výzva"),
    ("proficiency", "Zdatnost"),
    ("source", "Zdroj"),
];

fn statblock(source: &str) -> Result<Vec<Node>, String> {
    let value: Value = serde_yaml_ng::from_str(source).map_err(|e| format!("YAML: {e}"))?;
    let map = value
        .as_mapping()
        .ok_or_else(|| "statblock je YAML s položkami `name`, `ac`, `hp`, `stats`…".to_owned())?;
    let get = |key: &str| map.get(key);
    let name = get("name")
        .and_then(text_of)
        .ok_or_else(|| "chybí `name`".to_owned())?;
    let mut nodes = vec![Node::Header {
        level: 2,
        text: name,
    }];
    let kind: Vec<String> = ["size", "type"]
        .iter()
        .filter_map(|k| get(k).and_then(text_of))
        .collect();
    let alignment = get("alignment").and_then(text_of);
    let heading = match (kind.is_empty(), alignment) {
        (true, None) => String::new(),
        (true, Some(a)) => a,
        (false, None) => kind.join(" "),
        (false, Some(a)) => format!("{}, {a}", kind.join(" ")),
    };
    if !heading.is_empty() {
        nodes.push(Node::Text {
            parts: vec![Inline::Text(heading)],
        });
    }
    if let Some(ac) = get("ac").and_then(text_of) {
        nodes.push(line("Obranné číslo", &ac));
    }
    if let Some(hp) = get("hp").and_then(text_of) {
        let text = match get("hit_dice").and_then(text_of) {
            Some(dice) => format!("{hp} ({dice})"),
            None => hp,
        };
        nodes.push(line("Životy", &text));
    }
    if let Some(speed) = get("speed").and_then(list_text) {
        nodes.push(line("Rychlost", &speed));
    }
    if let Some(Value::Sequence(stats)) = get("stats") {
        let scores: Vec<i64> = stats.iter().filter_map(Value::as_i64).collect();
        if scores.len() != 6 {
            return Err("`stats` má mít 6 hodnot (SÍL OBR ODO INT MDR CHA)".to_owned());
        }
        nodes.push(Node::Table {
            headers: ["SÍL", "OBR", "ODO", "INT", "MDR", "CHA"]
                .map(str::to_owned)
                .to_vec(),
            rows: vec![
                scores
                    .iter()
                    .map(|s| vec![Inline::Text(format!("{s} ({:+})", modifier(*s)))])
                    .collect(),
            ],
        });
    }
    for (key, label) in PROPERTIES {
        if let Some(text) = get(key).and_then(list_text) {
            nodes.push(line(label, &text));
        }
    }
    for (key, title) in SECTIONS {
        let Some(Value::Sequence(items)) = get(key) else {
            continue;
        };
        nodes.push(Node::Header {
            level: 3,
            text: title.to_owned(),
        });
        for item in items {
            let (name, desc) = match item {
                Value::Mapping(m) => (
                    m.get("name").and_then(text_of).unwrap_or_default(),
                    m.get("desc").and_then(text_of).unwrap_or_default(),
                ),
                other => (String::new(), text_of(other).unwrap_or_default()),
            };
            let text = match (name.is_empty(), desc.is_empty()) {
                (false, false) => format!("{name}. {desc}"),
                (false, true) => name,
                _ => desc,
            };
            if !text.is_empty() {
                nodes.push(Node::Text {
                    parts: inlines(&text),
                });
            }
        }
    }
    Ok(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_split_on_separators_and_keep_links() {
        let nodes = static_nodes(
            "columns",
            "# Vlevo\nText [[Poznámka|ukázka]]\n---\n- a\n- b",
        )
        .unwrap();
        let [Node::Columns { columns }] = nodes.as_slice() else {
            panic!("{nodes:?}");
        };
        assert_eq!(columns.len(), 2);
        assert!(matches!(columns[0][0], Node::Header { level: 1, .. }));
        let Node::Text { parts } = &columns[0][1] else {
            panic!();
        };
        assert!(
            matches!(&parts[1], Inline::Link { target, label } if target == "Poznámka" && label == "ukázka")
        );
        assert!(matches!(&columns[1][0], Node::List { items, ordered: false } if items.len() == 2));
    }

    #[test]
    fn columns_reject_empty_and_too_many() {
        assert!(static_nodes("columns", "\n---\n").is_err());
        let many = "a\n---\n".repeat(8);
        assert!(static_nodes("columns", &many).is_err());
    }

    #[test]
    fn timeline_sorts_by_date_and_continues_lines() {
        let nodes = static_nodes(
            "timeline",
            "- [2004-02-04] Facebook\n- [1998] Google\n  vznik\n2010: Instagram",
        )
        .unwrap();
        let [Node::Timeline { events }] = nodes.as_slice() else {
            panic!();
        };
        let dates: Vec<&str> = events.iter().map(|e| e.date.as_str()).collect();
        assert_eq!(dates, ["1998", "2004-02-04", "2010"]);
        assert_eq!(events[0].text.len(), 2);
    }

    #[test]
    fn timeline_without_events_is_an_error() {
        assert!(static_nodes("timeline", "\n").is_err());
        assert!(static_nodes("timeline", "bez data").is_err());
    }

    #[test]
    fn statblock_builds_card_with_modifiers() {
        let source = "name: Goblin\nsize: Small\ntype: humanoid\nalignment: neutral evil\nac: 15\nhp: 7\nhit_dice: 2d6\nspeed: 30 ft.\nstats: [8, 14, 10, 10, 8, 8]\nsaves:\n  - dex: 4\nsenses: darkvision 60 ft.\ncr: 1/4\nactions:\n  - name: Scimitar\n    desc: +4 to hit, 5 damage.";
        let nodes = static_nodes("statblock", source).unwrap();
        assert!(matches!(&nodes[0], Node::Header { text, .. } if text == "Goblin"));
        let Node::Table { rows, .. } = nodes
            .iter()
            .find(|n| matches!(n, Node::Table { .. }))
            .unwrap()
        else {
            panic!();
        };
        assert_eq!(rows[0][0], vec![Inline::Text("8 (-1)".to_owned())]);
        assert_eq!(rows[0][1], vec![Inline::Text("14 (+2)".to_owned())]);
        let texts: Vec<String> = nodes
            .iter()
            .filter_map(|n| match n {
                Node::Text { parts } => Some(parts.iter().map(|p| p.label()).collect()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Životy: 7 (2d6)"));
        assert!(texts.iter().any(|t| t == "Záchranné hody: Dex +4"));
        assert!(texts.iter().any(|t| t == "Scimitar. +4 to hit, 5 damage."));
    }

    #[test]
    fn statblock_reports_errors() {
        assert!(static_nodes("statblock", "ac: 10").is_err());
        assert!(static_nodes("statblock", "name: X\nstats: [1, 2]").is_err());
        assert!(static_nodes("statblock", "- a").is_err());
    }

    #[test]
    fn every_block_of_the_fixture_vault_parses() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/vault/Další bloky.md"
        );
        let text = std::fs::read_to_string(path).expect("fixture");
        let mut seen = Vec::new();
        let mut current: Option<(String, String)> = None;
        for line in text.lines() {
            match (&mut current, line) {
                (None, l) if l.starts_with("```") && STATIC_BLOCKS.contains(&&l[3..]) => {
                    current = Some((l[3..].to_owned(), String::new()));
                }
                (Some((language, body)), l) if l.starts_with("```") => {
                    let nodes =
                        static_nodes(language, body).unwrap_or_else(|e| panic!("{language}: {e}"));
                    assert!(!nodes.is_empty());
                    seen.push(language.clone());
                    current = None;
                }
                (Some((_, body)), l) => {
                    body.push_str(l);
                    body.push('\n');
                }
                _ => {}
            }
        }
        assert_eq!(seen, ["columns", "timeline", "statblock"]);
    }

    #[test]
    fn modifiers_round_down() {
        assert_eq!(modifier(8), -1);
        assert_eq!(modifier(9), -1);
        assert_eq!(modifier(10), 0);
        assert_eq!(modifier(20), 5);
    }

    /// Text všech uzlů karty: řádky, nadpisy a buňky tabulky.
    fn card(source: &str) -> Vec<String> {
        let parts = |parts: &[Inline]| {
            parts
                .iter()
                .map(|p| match p {
                    Inline::Text(text) => text.clone(),
                    Inline::Link { target, .. } => format!("[[{target}]]"),
                })
                .collect::<String>()
        };
        match static_nodes("statblock", source) {
            Err(error) => vec![format!("CHYBA {error}")],
            Ok(nodes) => nodes
                .iter()
                .map(|node| match node {
                    Node::Header { text, .. } => format!("# {text}"),
                    Node::Text { parts: p } => parts(p),
                    Node::Table { rows, .. } => rows
                        .iter()
                        .flatten()
                        .map(|cell| parts(cell))
                        .collect::<Vec<_>>()
                        .join(" "),
                    other => format!("{other:?}"),
                })
                .collect(),
        }
    }

    #[test]
    fn statblock_values_keep_their_text() {
        assert_eq!(
            card(
                "name: 007\nsize: yes\ntype: 1.0\nalignment: true\nac: 0x10\nhp: 1.26e-5\nhit_dice: 1_000\nspeed: [30 ft., !x y, 0755]"
            ),
            [
                "# 007",
                "yes 1.0, true",
                "Obranné číslo: 16",
                "Životy: 0.0000126 (1_000)",
                "Rychlost: 30 ft., 0755",
            ]
        );
        assert_eq!(
            card(
                "name: A\nstats: [10, 1_0, 12, 12.5, 8, 9, 10, 11]\nsaves:\n  - {dex: 4, con: -1, 5: 07}\n  - x: [1]\nskillsaves: {stealth: 6}\ntraits:\n  - name: T\n    desc: |\n      Text\n  - 5\n  - [x]\n  - !x {name: U}\n<<: 1"
            ),
            [
                "# A",
                "10 (+0) 12 (+1) 8 (-1) 9 (-1) 10 (+0) 11 (+0)",
                "Záchranné hody: Dex +4, Con -1, 5 +7",
                "Dovednosti: Stealth +6",
                "# Vlastnosti",
                "T. Text\n",
                "5",
            ]
        );
    }

    #[test]
    fn statblock_yaml_errors_are_reported() {
        for source in [
            "name: A\nname: B",
            "name: A\n---\nname: B",
            "name: [",
            "name: A\nac: 18446744073709551616",
        ] {
            assert!(card(source)[0].starts_with("CHYBA YAML: "), "{source}");
        }
        assert!(card("- a")[0].starts_with("CHYBA statblock je YAML"));
        assert_eq!(card("name: !x A"), ["CHYBA chybí `name`"]);
        assert_eq!(card("ac: 1"), ["CHYBA chybí `name`"]);
    }
}
