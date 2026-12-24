//! Převod výstupu parseru serde-saphyr na [`Yaml`].

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_saphyr::budget::BudgetBreach;
use serde_saphyr::{
    Error, Location, MergeKeyPolicy, MessageFormatter, NonFiniteFloatPolicy, Options, Spanned,
    Tagged, UserMessageFormatter,
};

use crate::{Yaml, YamlError};

/// Značky, které určují typ skaláru (`!!int` a další).
const TYPE_TAGS: [&str; 4] = [
    "tag:yaml.org,2002:null",
    "tag:yaml.org,2002:bool",
    "tag:yaml.org,2002:int",
    "tag:yaml.org,2002:float",
];

/// Nejhlubší vnoření seznamů a slovníků. Čtení je rekurzivní; tahle hloubka se s rezervou vejde
/// i do zásobníku vlákna o velikosti 1 MB.
const MAX_DEPTH: usize = 64;

/// Přečte jeden dokument YAML; prázdný text je [`Yaml::Null`].
pub fn parse(source: &str) -> Result<Yaml, YamlError> {
    let node: Node =
        serde_saphyr::from_str_with_options(source, options()).map_err(|e| describe(&e))?;
    finish(node, source)
}

/// Výchozí volby parseru se liší od pravidel popsaných v kořeni crate, proto je jich tolik.
fn options() -> Options {
    serde_saphyr::options! {
        with_snippet: false,
        // `yes`, `on`… jsou text.
        strict_booleans: true,
        // `0755`, `1_000` a `0XFF` jsou text.
        leading_zero_numbers_as_strings: true,
        allow_numeric_underscores: false,
        lowercase_radix_prefixes_only: true,
        // `<<` je obyčejný klíč.
        merge_keys: MergeKeyPolicy::AsOrdinary,
        // `.inf` a `.nan` jsou čísla, ne chyba celého dokumentu.
        non_finite_float_policy: NonFiniteFloatPolicy::PassThrough,
        // `!!binary` se nedekóduje.
        ignore_binary_tag_for_string: true,
        // Text `|` na nejvyšší úrovni musí být odsazený.
        block_scalar_indent_at_least_one: true,
        bom_inside_document_as_content: true,
        budget: serde_saphyr::budget! {
            max_depth: MAX_DEPTH,
            // Proti zahlcení odkazy `*kotva` chrání limit rozbalených událostí; poměr odkazů
            // a kotev by odmítl i běžný dokument s jednou často použitou kotvou.
            enforce_alias_anchor_ratio: false,
        },
    }
}

/// Uzel dokumentu tak, jak ho vrátil parser: se značkou a místem v textu.
struct Node {
    value: Raw,
    tag: Option<String>,
    at: Location,
}

enum Raw {
    Scalar(Yaml),
    List(Vec<Node>),
    Map(Vec<(Node, Node)>),
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let node = Spanned::<Tagged<Raw>>::deserialize(deserializer)?;
        let Tagged(value, tag) = node.value;
        Ok(Self {
            value,
            tag,
            at: node.defined,
        })
    }
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(RawVisitor)
    }
}

struct RawVisitor;

impl<'de> Visitor<'de> for RawVisitor {
    type Value = Raw;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("hodnota YAML")
    }

    fn visit_unit<E>(self) -> Result<Raw, E> {
        Ok(Raw::Scalar(Yaml::Null))
    }

    fn visit_bool<E>(self, value: bool) -> Result<Raw, E> {
        Ok(Raw::Scalar(Yaml::Bool(value)))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Raw, E> {
        Ok(Raw::Scalar(Yaml::Int(value)))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Raw, E> {
        Ok(Raw::Scalar(
            i64::try_from(value).map_or(Yaml::UInt(value), Yaml::Int),
        ))
    }

    fn visit_i128<E: serde::de::Error>(self, value: i128) -> Result<Raw, E> {
        Err(too_big(value))
    }

    fn visit_u128<E: serde::de::Error>(self, value: u128) -> Result<Raw, E> {
        Err(too_big(value))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Raw, E> {
        Ok(Raw::Scalar(Yaml::Float(value)))
    }

    fn visit_str<E>(self, value: &str) -> Result<Raw, E> {
        Ok(Raw::Scalar(Yaml::Text(value.to_owned())))
    }

    fn visit_string<E>(self, value: String) -> Result<Raw, E> {
        Ok(Raw::Scalar(Yaml::Text(value)))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Raw, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = access.next_element()? {
            items.push(item);
        }
        Ok(Raw::List(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Raw, A::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = access.next_entry()? {
            entries.push(entry);
        }
        Ok(Raw::Map(entries))
    }
}

fn too_big<E: serde::de::Error>(value: impl fmt::Display) -> E {
    E::custom(format!("celé číslo {value} se nevejde do 64 bitů"))
}

/// Dokončí hodnotu podle toho, jak je v textu zapsaná. Parser totiž převádí na číslo i `5e98621`
/// a `!!značka 1` a přijímá prázdné klíče a odsazení tabulátorem; s nimi by editor vlastností
/// klíč ve zdroji nenašel a zapsal by ho podruhé.
fn finish(node: Node, source: &str) -> Result<Yaml, YamlError> {
    let written = written(&node.at, source).unwrap_or_default();
    let value = match node.value {
        // Číslo mimo rozsah `f64` je text, nekonečno se píše `.inf`.
        Raw::Scalar(Yaml::Float(number))
            if number.is_infinite() && !written.to_ascii_lowercase().ends_with(".inf") =>
        {
            Yaml::Text(written.to_owned())
        }
        Raw::Scalar(Yaml::Text(text)) => Yaml::Text(without_added_newline(text, written)),
        Raw::Scalar(value) => value,
        Raw::List(items) => Yaml::List(
            items
                .into_iter()
                .map(|item| finish(item, source))
                .collect::<Result<_, _>>()?,
        ),
        Raw::Map(entries) => {
            let indent = line_before(&node.at, source);
            if indent.contains('\t') && indent.trim().is_empty() && written.is_empty() {
                return Err(error_at(&node.at, "odsazení tabulátorem není povolené"));
            }
            Yaml::Map(
                entries
                    .into_iter()
                    .map(|(key, value)| {
                        if is_missing_key(&key, source) {
                            return Err(error_at(&key.at, "před dvojtečkou chybí klíč"));
                        }
                        Ok((finish(key, source)?, finish(value, source)?))
                    })
                    .collect::<Result<_, _>>()?,
            )
        }
    };
    let Some(tag) = node.tag else {
        return Ok(value);
    };
    Ok(match (tag.as_str(), value) {
        // Samotný `!` bez hodnoty.
        ("!", Yaml::Text(text)) if text.is_empty() && written.is_empty() => {
            Yaml::Tagged(Box::new(Yaml::Null))
        }
        (tag, value) if tag.starts_with('!') => Yaml::Tagged(Box::new(value)),
        (_, value @ (Yaml::Text(_) | Yaml::List(_) | Yaml::Map(_))) => value,
        (tag, value) if TYPE_TAGS.contains(&tag) => value,
        // Neznámá globální značka: skalár je text, jak je zapsaný.
        _ => Yaml::Text(written.to_owned()),
    })
}

/// Parser doplní konec řádku za blokový text (`|`), i když ho dokument na svém konci nemá.
fn without_added_newline(mut text: String, written: &str) -> String {
    let last = written.rsplit('\n').next().unwrap_or_default().trim_start();
    if !last.is_empty() && text.strip_suffix('\n').is_some_and(|t| t.ends_with(last)) {
        text.pop();
    }
    text
}

/// Zápis `: hodnota` bez klíče; `? ` a `&kotva : hodnota` klíč (prázdný) mají.
fn is_missing_key(key: &Node, source: &str) -> bool {
    if !matches!(key.value, Raw::Scalar(Yaml::Null)) || key.tag.is_some() {
        return false;
    }
    let Some((before, after)) = start(&key.at).and_then(|at| source.split_at_checked(at)) else {
        return false;
    };
    let line = line_before(&key.at, source).trim_end();
    after.starts_with(':')
        && !before.trim_end().ends_with('?')
        && (line.is_empty() || line.ends_with(['-', ':', ',', '[', '{']))
}

/// Text řádku před uzlem.
fn line_before<'a>(at: &Location, source: &'a str) -> &'a str {
    let before = start(at)
        .and_then(|at| source.get(..at))
        .unwrap_or_default();
    before.rsplit(['\n', '\r']).next().unwrap_or_default()
}

fn start(at: &Location) -> Option<usize> {
    usize::try_from(at.span().byte_offset()?).ok()
}

/// Zápis uzlu ve zdrojovém textu.
fn written<'a>(at: &Location, source: &'a str) -> Option<&'a str> {
    let start = start(at)?;
    let len = usize::try_from(at.span().byte_len()?).ok()?;
    source.get(start..start.checked_add(len)?)
}

fn error_at(at: &Location, message: impl Into<String>) -> YamlError {
    YamlError {
        line: usize::try_from(at.line()).ok(),
        column: usize::try_from(at.column()).ok(),
        message: message.into(),
    }
}

/// Chyba parseru česky; u chyb syntaxe zůstává anglický popis parseru.
fn describe(error: &Error) -> YamlError {
    let message = match error.original_error() {
        Error::Message { msg, .. } => msg.clone(),
        Error::DuplicateMappingKey { key: Some(key), .. } => format!("klíč „{key}“ se opakuje"),
        Error::DuplicateMappingKey { key: None, .. } => "klíč se opakuje".to_owned(),
        Error::MultipleDocuments { .. } => {
            "víc dokumentů v jednom textu (další `---`) není podporováno".to_owned()
        }
        Error::UnknownAnchor { .. } => "odkaz `*` vede na neznámou kotvu `&`".to_owned(),
        Error::InvalidScalar { .. }
        | Error::InvalidBooleanStrict { .. }
        | Error::UnexpectedValueForUnit { .. }
        | Error::TaggedScalarCannotDeserializeIntoString { .. } => {
            "hodnota neodpovídá své značce `!!`".to_owned()
        }
        Error::Budget {
            breach: BudgetBreach::Depth { .. },
            ..
        } => "příliš hluboké vnoření".to_owned(),
        Error::Budget { .. }
        | Error::AliasReplayCounterOverflow { .. }
        | Error::AliasReplayLimitExceeded { .. }
        | Error::AliasExpansionLimitExceeded { .. }
        | Error::AliasReplayStackDepthExceeded { .. } => {
            "příliš velký nebo složitý text".to_owned()
        }
        other => UserMessageFormatter.format_message(other).into_owned(),
    };
    match error.location() {
        Some(at) => error_at(&at, message),
        None => YamlError {
            line: None,
            column: None,
            message,
        },
    }
}
