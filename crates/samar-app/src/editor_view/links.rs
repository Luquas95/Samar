//! Odkazy v textu poznámky pro klikání a najetí myší. Parsuje se líně a výsledek se drží,
//! dokud se text nezmění.

use std::collections::HashMap;
use std::ops::Range;

use iced::Point;
use samar_md::{Link, parse};

/// Odkaz s rozsahem v indexech znaků modelu (ne v bajtech).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpan {
    pub chars: Range<usize>,
    pub link: Link,
}

/// Žádost editoru, aby aplikace sledovala odkaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRequest {
    pub link: Link,
    /// Ctrl+klik: otevřít v novém tabu.
    pub new_tab: bool,
}

/// Žádost editoru o kontextové menu: kde ho ukázat (v okně) a odkaz pod kurzorem, je-li.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextRequest {
    pub window: Point,
    pub link: Option<Link>,
}

/// Odkaz, nad kterým myš chvíli stojí (pro náhled). `anchor` je bod v editoru.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverLink {
    pub link: Link,
    pub anchor: Point,
}

#[derive(Debug)]
pub(super) struct LinkIndex {
    revision: u64,
    spans: Vec<LinkSpan>,
}

impl LinkIndex {
    pub(super) fn build(text: &str, revision: u64) -> Self {
        let doc = parse(text);
        // Odkazy mimo vault (`https://`, `mailto:`) se otevřou v systému (#215).
        let urls = doc.urls.into_iter().map(|url| Link {
            kind: samar_md::LinkKind::Markdown,
            target: url.url,
            heading: None,
            block: None,
            alias: None,
            range: url.range,
        });
        let mut links = doc.links;
        links.extend(urls);
        links.sort_by_key(|link| link.range.start);
        let mut marks: Vec<usize> = links
            .iter()
            .flat_map(|link| [link.range.start, link.range.end])
            .collect();
        marks.sort_unstable();
        marks.dedup();
        // Bajtové pozice -> indexy znaků jedním průchodem textem.
        let mut chars = HashMap::with_capacity(marks.len());
        let mut pending = marks.into_iter().peekable();
        let boundaries = text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(text.len()));
        for (count, byte) in boundaries.enumerate() {
            while pending.next_if(|mark| *mark == byte).is_some() {
                chars.insert(byte, count);
            }
        }
        let spans = links
            .into_iter()
            .filter_map(|link| {
                Some(LinkSpan {
                    chars: *chars.get(&link.range.start)?..*chars.get(&link.range.end)?,
                    link,
                })
            })
            .collect();
        Self { revision, spans }
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    /// Odkaz, jehož zápis zasahuje na znak `index`.
    pub(super) fn at(&self, index: usize) -> Option<&LinkSpan> {
        self.spans
            .iter()
            .find(|span| span.chars.start <= index && index < span.chars.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_use_character_indices_even_after_multibyte_text() {
        let text = "Příliš žluťoučký [[Kůň|alias]] a ![[obr.png]]";
        let index = LinkIndex::build(text, 7);
        assert_eq!(index.revision(), 7);
        let first = text.chars().position(|c| c == '[').unwrap();
        assert_eq!(index.at(first).unwrap().link.target, "Kůň");
        assert_eq!(
            index.at(first + 4).unwrap().link.alias.as_deref(),
            Some("alias")
        );
        assert!(index.at(first - 1).is_none());
        let embed = text.chars().position(|c| c == '!').unwrap();
        assert_eq!(index.at(embed + 3).unwrap().link.target, "obr.png");
        assert!(index.at(text.chars().count()).is_none());
    }
}
