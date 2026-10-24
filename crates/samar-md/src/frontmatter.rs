use std::ops::Range;

use serde_yaml_ng::Value;

use crate::Tag;

/// YAML hlavička poznámky mezi `---`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmatter {
    /// Celý frontmatter včetně oddělovačů.
    pub range: Range<usize>,
    pub properties: Vec<Property>,
    /// Chyba YAML; vlastnosti jsou pak prázdné.
    pub error: Option<String>,
}

/// Vlastnost: skalár má jednu hodnotu, seznam jich má víc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    pub values: Vec<String>,
}

impl Frontmatter {
    pub fn get(&self, key: &str) -> Option<&Property> {
        self.properties.iter().find(|p| p.key == key)
    }

    /// Tagy z vlastnosti `tags` / `tag` (seznam, nebo text oddělený čárkami či mezerami).
    pub(crate) fn tags(&self) -> Vec<Tag> {
        let mut tags = Vec::new();
        for property in self
            .properties
            .iter()
            .filter(|p| p.key == "tags" || p.key == "tag")
        {
            for value in &property.values {
                for part in value.split([',', ' ']) {
                    let name = part.trim().trim_start_matches('#').trim_matches('/');
                    if !name.is_empty() {
                        tags.push(Tag {
                            name: name.to_owned(),
                            range: None,
                        });
                    }
                }
            }
        }
        tags
    }
}

/// Najde frontmatter na začátku textu; vrátí ho a bajtový offset, kde začíná tělo.
pub(crate) fn split(text: &str) -> Option<(Frontmatter, usize)> {
    let text_bom = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bom = text.len() - text_bom.len();
    let first = text_bom.lines().next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut offset = bom + first.len() + line_break(&text[bom + first.len()..]);
    let yaml_start = offset;
    while offset < text.len() {
        let line = text[offset..].lines().next().unwrap_or("");
        let end = offset + line.len();
        let next = end + line_break(&text[end..]);
        if matches!(line.trim_end(), "---" | "...") {
            let yaml = &text[yaml_start..offset];
            let (properties, error) = match parse_yaml(yaml) {
                Ok(properties) => (properties, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            return Some((
                Frontmatter {
                    range: bom..next,
                    properties,
                    error,
                },
                next,
            ));
        }
        offset = next;
    }
    None
}

/// Délka zalomení řádku na začátku `rest` (0 na konci textu).
fn line_break(rest: &str) -> usize {
    if rest.starts_with("\r\n") {
        2
    } else {
        usize::from(rest.starts_with('\n') || rest.starts_with('\r'))
    }
}

fn parse_yaml(yaml: &str) -> Result<Vec<Property>, String> {
    let value: Value = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
    let map = match value {
        Value::Mapping(map) => map,
        Value::Null => return Ok(Vec::new()),
        _ => return Err("frontmatter není slovník klíčů a hodnot".into()),
    };
    Ok(map
        .into_iter()
        .filter_map(|(key, value)| {
            let key = scalar(&key)?;
            let values = match value {
                Value::Sequence(items) => items.iter().filter_map(scalar).collect(),
                other => scalar(&other).into_iter().collect(),
            };
            Some(Property { key, values })
        })
        .collect())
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
