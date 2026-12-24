//! Samar: strom YAML pro `yaml_load`, náhrada za `yaml-rust2` (závisí na neudržovaném `arraydeque`).
//!
//! Syntaxi čte `granit-parser`, tady se z jeho událostí jen skládá strom. Typy prostých skalárů,
//! značky, kotvy a chyba u opakovaného klíče se řídí stejnými pravidly jako v `yaml-rust2` 0.13.
//! Jediná odchylka: klíč s hodnotou `BadValue` se z mapy neztratí.

use granit_parser::{Event, Marker, Options, Parser, ScalarStyle, ScanError, Tag};
use std::collections::{BTreeMap, HashMap};

/// Uzel dokumentu YAML.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Yaml {
    /// Reálné číslo v původním zápisu (`f64` nemá úplné uspořádání, klíčem mapy by být nemohlo).
    Real(String),
    Integer(i64),
    String(String),
    Boolean(bool),
    Array(Vec<Yaml>),
    Hash(Hash),
    Null,
    /// Hodnota, která neodpovídá své značce (`!!int x`), nebo odkaz na dosud neuzavřený uzel.
    BadValue,
}

impl Yaml {
    /// Určí typ prostého skaláru bez značky.
    fn from_plain(value: &str) -> Yaml {
        let prefixed = if let Some(digits) = value.strip_prefix("0x") {
            i64::from_str_radix(digits, 16).ok()
        } else if let Some(digits) = value.strip_prefix("0o") {
            i64::from_str_radix(digits, 8).ok()
        } else if let Some(digits) = value.strip_prefix('+') {
            digits.parse().ok()
        } else {
            None
        };
        if let Some(integer) = prefixed {
            return Yaml::Integer(integer);
        }
        match value {
            "" | "~" | "null" => Yaml::Null,
            "true" | "True" | "TRUE" => Yaml::Boolean(true),
            "false" | "False" | "FALSE" => Yaml::Boolean(false),
            _ => {
                if let Ok(integer) = value.parse() {
                    Yaml::Integer(integer)
                } else if is_real(value) {
                    Yaml::Real(value.to_owned())
                } else {
                    Yaml::String(value.to_owned())
                }
            }
        }
    }

    /// Určí hodnotu prostého skaláru se značkou.
    fn from_tagged(value: &str, tag: &Tag) -> Yaml {
        if tag.handle() != "tag:yaml.org,2002:" {
            return Yaml::String(value.to_owned());
        }
        match tag.suffix() {
            "bool" => match value {
                "true" | "True" | "TRUE" => Yaml::Boolean(true),
                "false" | "False" | "FALSE" => Yaml::Boolean(false),
                _ => Yaml::BadValue,
            },
            "int" => value.parse().map_or(Yaml::BadValue, Yaml::Integer),
            "float" if is_real(value) => Yaml::Real(value.to_owned()),
            "float" => Yaml::BadValue,
            "null" if matches!(value, "~" | "null") => Yaml::Null,
            "null" => Yaml::BadValue,
            _ => Yaml::String(value.to_owned()),
        }
    }

    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            Yaml::String(value) => Some(value),
            _ => None,
        }
    }

    pub(super) fn as_i64(&self) -> Option<i64> {
        match self {
            Yaml::Integer(value) => Some(*value),
            _ => None,
        }
    }

    pub(super) fn as_bool(&self) -> Option<bool> {
        match self {
            Yaml::Boolean(value) => Some(*value),
            _ => None,
        }
    }

    pub(super) fn as_vec(&self) -> Option<&Vec<Yaml>> {
        match self {
            Yaml::Array(items) => Some(items),
            _ => None,
        }
    }

    pub(super) fn as_hash(&self) -> Option<&Hash> {
        match self {
            Yaml::Hash(map) => Some(map),
            _ => None,
        }
    }
}

/// Je prostý skalár reálné číslo? Číslice je nutná, jinak by `f64` přijalo i slova jako `inf`.
fn is_real(value: &str) -> bool {
    match value {
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" | "-.inf" | "-.Inf" | "-.INF"
        | ".nan" | ".NaN" | ".NAN" => true,
        _ => value.bytes().any(|b| b.is_ascii_digit()) && value.parse::<f64>().is_ok(),
    }
}

/// Mapa, která drží pořadí zápisu.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Hash {
    entries: Vec<(Yaml, Yaml)>,
    /// Pozice klíče v `entries`.
    index: BTreeMap<Yaml, usize>,
}

impl Hash {
    pub(super) fn new() -> Hash {
        Hash::default()
    }

    pub(super) fn get(&self, key: &Yaml) -> Option<&Yaml> {
        self.index.get(key).map(|&i| &self.entries[i].1)
    }

    /// Vloží dvojici a vrátí předchozí hodnotu, pokud v mapě klíč už byl.
    pub(super) fn insert(&mut self, key: Yaml, value: Yaml) -> Option<Yaml> {
        if let Some(&i) = self.index.get(&key) {
            return Some(std::mem::replace(&mut self.entries[i].1, value));
        }
        self.index.insert(key.clone(), self.entries.len());
        self.entries.push((key, value));
        None
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&Yaml, &Yaml)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }
}

/// Rozpracovaná kolekce.
enum Open {
    Array(Vec<Yaml>),
    /// Mapa a klíč, který čeká na hodnotu.
    Hash(Hash, Option<Yaml>),
}

#[derive(Default)]
struct Loader {
    docs: Vec<Yaml>,
    /// Otevřené kolekce a čísla jejich kotev (0 = bez kotvy).
    open: Vec<(Open, usize)>,
    /// Hotový kořen právě čteného dokumentu.
    root: Option<Yaml>,
    anchors: HashMap<usize, Yaml>,
}

impl Loader {
    fn event(&mut self, event: Event<'_>, mark: Marker) -> Result<(), ScanError> {
        match event {
            Event::DocumentEnd { .. } => {
                self.docs.push(self.root.take().unwrap_or(Yaml::BadValue));
            }
            Event::SequenceStart { anchor_id, .. } => {
                self.open.push((Open::Array(Vec::new()), anchor_id));
            }
            Event::MappingStart { anchor_id, .. } => {
                self.open.push((Open::Hash(Hash::new(), None), anchor_id));
            }
            Event::SequenceEnd { .. } | Event::MappingEnd { .. } => {
                if let Some((collection, anchor_id)) = self.open.pop() {
                    let node = match collection {
                        Open::Array(items) => Yaml::Array(items),
                        Open::Hash(map, _) => Yaml::Hash(map),
                    };
                    self.node(node, anchor_id, mark)?;
                }
            }
            Event::Scalar {
                value,
                style,
                anchor_id,
                tag,
                ..
            } => {
                let node = match (style, tag) {
                    (ScalarStyle::Plain { .. }, None) => Yaml::from_plain(&value),
                    (ScalarStyle::Plain { .. }, Some(tag)) => Yaml::from_tagged(&value, &tag),
                    _ => Yaml::String(value.into_owned()),
                };
                self.node(node, anchor_id, mark)?;
            }
            Event::Alias { anchor_id, .. } => {
                let node = self.anchors.get(&anchor_id).cloned();
                self.node(node.unwrap_or(Yaml::BadValue), 0, mark)?;
            }
            // Začátky a konce proudu; komentáře a názvy kotev jsou v `Options` vypnuté.
            _ => {}
        }
        Ok(())
    }

    /// Zařadí hotový uzel do nadřazené kolekce.
    fn node(&mut self, node: Yaml, anchor_id: usize, mark: Marker) -> Result<(), ScanError> {
        if anchor_id > 0 {
            self.anchors.insert(anchor_id, node.clone());
        }
        match self.open.last_mut() {
            None => self.root = Some(node),
            Some((Open::Array(items), _)) => items.push(node),
            Some((Open::Hash(map, pending), _)) => match pending.take() {
                None => *pending = Some(node),
                Some(key) => {
                    if map.get(&key).is_some() {
                        let info = format!("{key:?}: duplicated key in mapping");
                        return Err(ScanError::new(mark, info));
                    }
                    map.insert(key, node);
                }
            },
        }
        Ok(())
    }
}

/// Načte všechny dokumenty z textu. Chyba v kterémkoli z nich platí pro celý text.
pub(super) fn load_from_str(source: &str) -> Result<Vec<Yaml>, ScanError> {
    let mut options = Options::default();
    options.set_emit_comments(false);
    let mut loader = Loader::default();
    for next in Parser::new_from_str_with_options(source, options) {
        let (event, span) = next?;
        loader.event(event, span.start)?;
    }
    Ok(loader.docs)
}
