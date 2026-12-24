//! Čtení YAML do dynamické hodnoty [`Yaml`]: frontmatter poznámek a bloky `base` a `statblock`.
//!
//! Jen tahle crate závisí na parseru YAML, zbytek Samaru zná [`parse`] a [`Yaml`]. Pravidla
//! čtení jsou YAML 1.2 tak, jak je poznámky používají odjakživa: `yes`, `on` nebo `0755` jsou
//! text, `<<` je obyčejný klíč, opakovaný klíč a víc dokumentů jsou chyba.

mod parse;

use std::fmt;

pub use parse::parse;

/// Hodnota YAML.
#[derive(Debug, Clone, PartialEq)]
pub enum Yaml {
    Null,
    Bool(bool),
    /// Celé číslo, které se vejde do `i64`.
    Int(i64),
    /// Celé číslo větší než `i64::MAX`.
    UInt(u64),
    Float(f64),
    Text(String),
    List(Vec<Yaml>),
    /// Slovník v pořadí zápisu; klíče se neopakují.
    Map(Vec<(Yaml, Yaml)>),
    /// Hodnota s vlastní značkou (`!značka hodnota`); jméno značky se nečte.
    Tagged(Box<Yaml>),
}

impl Yaml {
    /// Hodnota bez značek.
    pub fn untagged(&self) -> &Self {
        let mut value = self;
        while let Self::Tagged(inner) = value {
            value = inner;
        }
        value
    }

    /// Hodnota textového klíče `key`; `None`, když chybí nebo hodnota není slovník.
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_map()?
            .iter()
            .find_map(|(k, value)| matches!(k, Self::Text(k) if k == key).then_some(value))
    }

    pub fn as_map(&self) -> Option<&[(Self, Self)]> {
        match self.untagged() {
            Self::Map(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self.untagged() {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self.untagged() {
            Self::Int(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self.untagged() {
            Self::Int(number) => u64::try_from(*number).ok(),
            Self::UInt(number) => Some(*number),
            _ => None,
        }
    }

    /// Text, číslo nebo pravdivostní hodnota jako text; `None` pro prázdnou hodnotu, seznam
    /// a slovník.
    pub fn scalar_text(&self) -> Option<String> {
        match self.untagged() {
            Self::Bool(value) => Some(value.to_string()),
            Self::Int(number) => Some(number.to_string()),
            Self::UInt(number) => Some(number.to_string()),
            Self::Float(number) => Some(float_text(*number)),
            Self::Text(text) => Some(text.clone()),
            Self::Null | Self::List(_) | Self::Map(_) | Self::Tagged(_) => None,
        }
    }
}

/// Desetinné číslo jako text: nejkratší zápis, který se přečte zpátky stejně, vždy s desetinnou
/// tečkou nebo exponentem (`1.0`, `0.0000126`, `1e16`), a `.inf`, `-.inf`, `.nan`.
///
/// `{:?}` ze standardní knihovny píše `1.26e-5` a u půlek zaokrouhluje jinak než `ryu`, jehož
/// zápis uživatelé ve vlastnostech vidí odjakživa.
fn float_text(number: f64) -> String {
    if number.is_nan() {
        ".nan".to_owned()
    } else if number == f64::INFINITY {
        ".inf".to_owned()
    } else if number == f64::NEG_INFINITY {
        "-.inf".to_owned()
    } else {
        ryu::Buffer::new().format_finite(number).to_owned()
    }
}

/// Chyba čtení YAML; řádek a sloupec se počítají od 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YamlError {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        match (self.line, self.column) {
            (Some(line), Some(column)) => write!(f, " (řádek {line}, sloupec {column})"),
            (Some(line), None) => write!(f, " (řádek {line})"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for YamlError {}
