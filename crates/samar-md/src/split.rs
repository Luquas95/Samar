//! Rozdělení poznámky (Note composer): části podle nadpisů zvolené úrovně, nebo dvě části od
//! zvoleného řádku. Části se přesunou do nových poznámek a v původní je nahradí odkazy.

use std::ops::Range;

use crate::{Heading, parse};

/// Kde se poznámka dělí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAt {
    /// Každá sekce s nadpisem této úrovně (1–6), až po další nadpis stejné nebo vyšší úrovně.
    Headings(u8),
    /// Na dvě části: druhá začíná řádkem s tímto číslem (od nuly) a jde do konce poznámky.
    Line(usize),
}

/// Část poznámky, která se přesune do nové poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPart {
    /// Nadpis, kterým část začíná (text bez `#`).
    pub heading: Option<String>,
    /// Bajtový rozsah v textu poznámky, bez prázdných řádků na konci.
    pub range: Range<usize>,
}

impl SplitPart {
    /// Obsah nové poznámky: text části s koncem řádku.
    pub fn content(&self, text: &str) -> String {
        let mut content = text[self.range.clone()].to_owned();
        content.push('\n');
        content
    }
}

/// Části poznámky pro rozdělení podle `at`, vzestupně a bez překryvu. Frontmatter a text před
/// první částí zůstávají v původní poznámce. Prázdný seznam = není co dělit (žádný nadpis dané
/// úrovně, jediná část by byla celá poznámka, nebo by jedna z obou polovin zůstala prázdná).
pub fn split_parts(text: &str, at: SplitAt) -> Vec<SplitPart> {
    let doc = parse(text);
    let body = crate::frontmatter::split(text).map_or(0, |(_, end)| end);
    // Jen nadpisy na začátku řádku; nadpis v citaci nebo v seznamu sekci nezačíná.
    let headings: Vec<&Heading> = doc
        .headings
        .iter()
        .filter(|h| h.range.start == 0 || text[..h.range.start].ends_with('\n'))
        .collect();
    let trimmed_end = |start: usize, end: usize| start + text[start..end].trim_end().len();
    match at {
        SplitAt::Headings(level) => {
            let parts: Vec<SplitPart> = headings
                .iter()
                .enumerate()
                .filter(|(_, heading)| heading.level == level)
                .map(|(index, heading)| {
                    let start = heading.range.start;
                    let end = headings[index + 1..]
                        .iter()
                        .find(|next| next.level <= level)
                        .map_or(text.len(), |next| next.range.start);
                    SplitPart {
                        heading: Some(heading.text.clone()),
                        range: start..trimmed_end(start, end),
                    }
                })
                .collect();
            // Jediná část, mimo kterou v těle nic není, by jen přesunula celou poznámku jinam
            // a v původní nechala odkaz: nic by se nerozdělilo (#281).
            let only_part = match parts.as_slice() {
                [part] => {
                    text[body.min(part.range.start)..part.range.start]
                        .trim()
                        .is_empty()
                        && text[part.range.end..].trim().is_empty()
                }
                _ => false,
            };
            if only_part { Vec::new() } else { parts }
        }
        SplitAt::Line(line) => {
            let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
            if start < body
                || text[body..start].trim().is_empty()
                || text[start..].trim().is_empty()
            {
                return Vec::new();
            }
            let end = trimmed_end(start, text.len());
            let heading = headings
                .iter()
                .find(|h| {
                    h.range.start >= start
                        && h.range.start < end
                        && text[start..h.range.start].trim().is_empty()
                })
                .map(|h| h.text.clone());
            vec![SplitPart {
                heading,
                range: start..end,
            }]
        }
    }
}

/// Text poznámky po rozdělení: každá část z [`split_parts`] je nahrazená odkazem `links[i]`
/// na novou poznámku (prázdné řádky za částí zůstávají).
pub fn replace_parts(text: &str, parts: &[SplitPart], links: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (part, link) in parts.iter().zip(links) {
        out.push_str(&text[at..part.range.start]);
        out.push_str(link);
        at = part.range.end;
    }
    out.push_str(&text[at..]);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\nx: 1\n---\núvod\n## Jedna\nprvní\n\n## Dva\n```\n# kód\n```\n\
                        # Konec\nzávěr\n> ## citace\n## Tři\n";

    fn contents(text: &str, parts: &[SplitPart]) -> Vec<String> {
        parts.iter().map(|p| p.content(text)).collect()
    }

    #[test]
    fn sections_of_a_level_end_at_the_next_heading_of_the_same_or_higher_level() {
        let parts = split_parts(NOTE, SplitAt::Headings(2));
        let headings: Vec<_> = parts.iter().map(|p| p.heading.as_deref()).collect();
        assert_eq!(headings, [Some("Jedna"), Some("Dva"), Some("Tři")]);
        assert_eq!(
            contents(NOTE, &parts),
            ["## Jedna\nprvní\n", "## Dva\n```\n# kód\n```\n", "## Tři\n",]
        );
        let links = ["[[Jedna]]".to_owned(), "[[Dva]]".into(), "[[Tři]]".into()];
        assert_eq!(
            replace_parts(NOTE, &parts, &links),
            "---\nx: 1\n---\núvod\n[[Jedna]]\n\n[[Dva]]\n# Konec\nzávěr\n> ## citace\n[[Tři]]\n"
        );
        // Nadpis v kódu ani v citaci sekci nezačíná.
        let first = split_parts(NOTE, SplitAt::Headings(1));
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].heading.as_deref(), Some("Konec"));
        assert!(split_parts(NOTE, SplitAt::Headings(4)).is_empty());
    }

    #[test]
    fn a_single_section_spanning_the_whole_note_is_not_a_split() {
        // Jediný nadpis 1. úrovně nese celou poznámku: rozdělit podle něj nejde (#281).
        let text = "---
x: 1
---

# Název

úvod

## A
a

## B
b

";
        assert!(split_parts(text, SplitAt::Headings(1)).is_empty());
        assert_eq!(split_parts(text, SplitAt::Headings(2)).len(), 2);
        // Jediná sekce 2. úrovně se oddělí, když vedle ní něco zůstane.
        let one = "# Název
úvod
## A
a
";
        assert!(split_parts(one, SplitAt::Headings(1)).is_empty());
        assert_eq!(split_parts(one, SplitAt::Headings(2)).len(), 1);
        assert!(
            split_parts(
                "## A
a
",
                SplitAt::Headings(2)
            )
            .is_empty()
        );
    }

    #[test]
    fn a_line_splits_the_note_in_two_unless_a_half_stays_empty() {
        let text = "---\nx: 1\n---\núvod\n\n## Druhá\ntext";
        let parts = split_parts(text, SplitAt::Line(5));
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].heading.as_deref(), Some("Druhá"));
        assert_eq!(parts[0].content(text), "## Druhá\ntext\n");
        assert_eq!(
            replace_parts(text, &parts, &["[[Druhá]]".to_owned()]),
            "---\nx: 1\n---\núvod\n\n[[Druhá]]\n"
        );
        // Prázdný řádek před nadpisem do části patří a nadpis ji dál pojmenuje.
        assert_eq!(
            split_parts(text, SplitAt::Line(4))[0].heading.as_deref(),
            Some("Druhá")
        );
        let plain = split_parts("a\nb\nc\n", SplitAt::Line(1));
        assert_eq!(plain[0].heading, None);
        assert_eq!(plain[0].content("a\nb\nc\n"), "b\nc\n");
        // Frontmatter, první řádek těla a konec poznámky nejde oddělit.
        for line in [0, 1, 3, 7] {
            assert!(split_parts(text, SplitAt::Line(line)).is_empty(), "{line}");
        }
    }
}
