//! Úpravy po řádcích, mapa řádků pro kurzor a kontrola, že úprava nezměnila význam textu.

use std::collections::BTreeMap;

use pulldown_cmark::{Event, LinkType, Parser, Tag, TagEnd};

use crate::{frontmatter, options};

/// Text po řádcích.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Source {
    pub lines: Vec<String>,
    /// Text končí zalomením řádku.
    pub final_newline: bool,
}

impl Source {
    pub fn new(text: &str) -> Self {
        Self {
            lines: text.lines().map(str::to_owned).collect(),
            final_newline: text.ends_with('\n'),
        }
    }

    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        if self.final_newline && !self.lines.is_empty() {
            text.push('\n');
        }
        text
    }
}

/// Úprava jednoho řádku: nový obsah, smazání a vložené řádky před ním a za ním.
#[derive(Debug, Clone, Default)]
pub(super) struct Unit {
    pub replace: Option<String>,
    pub delete: bool,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// Úpravy jednoho pravidla, po řádcích.
#[derive(Debug, Default)]
pub(super) struct Edits {
    pub units: BTreeMap<usize, Unit>,
}

impl Edits {
    pub fn set(&mut self, line: usize, text: String) {
        self.units.entry(line).or_default().replace = Some(text);
    }

    pub fn delete(&mut self, line: usize) {
        self.units.entry(line).or_default().delete = true;
    }

    /// Vloží řádek před `line` (nejvýš jeden stejný).
    pub fn insert_before(&mut self, line: usize, text: String) {
        let unit = self.units.entry(line).or_default();
        if unit.before.is_empty() {
            unit.before.push(text);
        }
    }

    /// Vloží řádek za `line` (nejvýš jeden).
    pub fn insert_after(&mut self, line: usize, text: String) {
        let unit = self.units.entry(line).or_default();
        if unit.after.is_empty() {
            unit.after.push(text);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
}

/// Provede úpravy; vrátí nový text a pro každý řádek vstupu řádek výsledku (smazaný řádek
/// připadne na následující, vložené řádky kurzor nedostanou).
pub(super) fn apply(source: &Source, units: &BTreeMap<usize, Unit>) -> (Source, Vec<usize>) {
    let mut lines = Vec::with_capacity(source.lines.len());
    // Pro každý řádek vstupu pozice ve výsledku (`None` = smazaný).
    let mut kept: Vec<Option<usize>> = Vec::with_capacity(source.lines.len());
    for (index, line) in source.lines.iter().enumerate() {
        let unit = units.get(&index);
        if let Some(unit) = unit {
            lines.extend(unit.before.iter().cloned());
        }
        if unit.is_some_and(|u| u.delete) {
            kept.push(None);
        } else {
            kept.push(Some(lines.len()));
            let text = unit
                .and_then(|u| u.replace.clone())
                .unwrap_or_else(|| line.clone());
            lines.push(text);
        }
        if let Some(unit) = unit {
            lines.extend(unit.after.iter().cloned());
        }
    }
    let last = lines.len().saturating_sub(1);
    let mut map = vec![last; kept.len()];
    let mut next = last;
    for (index, at) in kept.iter().enumerate().rev() {
        if let Some(at) = at {
            next = *at;
        }
        map[index] = next;
    }
    (
        Source {
            lines,
            final_newline: source.final_newline,
        },
        map,
    )
}

/// Co kontrola významu přehlíží, protože to pravidlo mění záměrně.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    /// Význam se nesmí změnit vůbec.
    Strict,
    /// Mezery na kraji kódu v řádku (MD038).
    TrimCode,
    /// Sousední nečíslované seznamy se mohou sloučit (MD004).
    MergeLists,
    /// Holá adresa se stane odkazem `<…>` (MD034).
    Autolinks,
    /// Hvězdičky a podtržítka se stanou zvýrazněním (MD037).
    EmphasisMarkers,
    /// Bez kontroly.
    None,
}

/// Otisk významu textu: události parseru bez pozic; text mimo kód se srovná na jednotlivé
/// mezery (mezery v odstavci nic neznamenají) a odstavce se nerozlišují (těsný a volný seznam).
pub(super) fn signature(text: &str, check: Check) -> Vec<String> {
    let body = frontmatter::split(text).map_or(0, |(_, end)| end);
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut in_code = false;
    // MD037 ubírá mezery u značek: tam se porovná text bez mezer.
    let separator = if check == Check::EmphasisMarkers {
        ""
    } else {
        " "
    };
    let flush = |buffer: &mut String, out: &mut Vec<String>| {
        let words: Vec<&str> = buffer.split_whitespace().collect();
        if !words.is_empty() {
            out.push(format!("t:{}", words.join(separator)));
        }
        buffer.clear();
    };
    for event in Parser::new_ext(&text[body..], options()) {
        match event {
            Event::Text(t) if in_code => {
                flush(&mut buffer, &mut out);
                out.push(format!("code:{t}"));
            }
            Event::Text(t) => {
                if check == Check::EmphasisMarkers {
                    buffer.extend(t.chars().filter(|c| !matches!(c, '*' | '_')));
                } else {
                    buffer.push_str(&t);
                }
            }
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {
                flush(&mut buffer, &mut out);
            }
            Event::Start(Tag::List(None)) | Event::End(TagEnd::List(false))
                if check == Check::MergeLists => {}
            Event::Start(Tag::Link {
                link_type: LinkType::Autolink | LinkType::Email,
                ..
            })
            | Event::End(TagEnd::Link)
                if check == Check::Autolinks => {}
            Event::Start(Tag::Emphasis | Tag::Strong)
            | Event::End(TagEnd::Emphasis | TagEnd::Strong)
                if check == Check::EmphasisMarkers => {}
            Event::Code(code) if check == Check::TrimCode => {
                flush(&mut buffer, &mut out);
                out.push(format!("inline-code:{}", code.trim()));
            }
            other => {
                flush(&mut buffer, &mut out);
                match &other {
                    Event::Start(Tag::CodeBlock(_)) => in_code = true,
                    Event::End(TagEnd::CodeBlock) => in_code = false,
                    _ => {}
                }
                out.push(format!("{other:?}"));
            }
        }
    }
    flush(&mut buffer, &mut out);
    out
}

/// Provede úpravy pravidla tak, aby se nezměnil význam: když celek význam změní, zkusí je po
/// částech a nechá jen ty, které ho nemění. Vrací `None`, když nezbyla žádná úprava.
pub(super) fn apply_checked(
    source: &Source,
    edits: Edits,
    check: Check,
) -> Option<(Source, Vec<usize>)> {
    if edits.is_empty() {
        return None;
    }
    if check == Check::None {
        return Some(apply(source, &edits.units));
    }
    let before = signature(&source.text(), check);
    let units: Vec<(usize, Unit)> = edits.units.into_iter().collect();
    let accepted = accept(source, &before, check, BTreeMap::new(), &units);
    if accepted.is_empty() {
        return None;
    }
    Some(apply(source, &accepted))
}

/// Přidá k `base` co nejvíc úprav z `units`, které nemění otisk (půlením).
fn accept(
    source: &Source,
    before: &[String],
    check: Check,
    base: BTreeMap<usize, Unit>,
    units: &[(usize, Unit)],
) -> BTreeMap<usize, Unit> {
    if units.is_empty() {
        return base;
    }
    let mut all = base.clone();
    all.extend(units.iter().cloned());
    let (text, _) = apply(source, &all);
    if signature(&text.text(), check) == before {
        return all;
    }
    if units.len() == 1 {
        return base;
    }
    let (left, right) = units.split_at(units.len() / 2);
    let base = accept(source, before, check, base, left);
    accept(source, before, check, base, right)
}
