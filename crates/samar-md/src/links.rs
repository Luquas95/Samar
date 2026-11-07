//! Práce s odkazy nad rozparsovanou poznámkou: odkaz pod kurzorem, kontext doplňování `[[`
//! a rozsah sekce nebo bloku, na který odkaz míří (pro embedy a náhled).

use std::ops::Range;

use crate::{BlockKind, Document, Link};

/// Odkaz nebo embed, jehož zápis zasahuje na bajtovou pozici `offset`.
pub fn link_at(doc: &Document, offset: usize) -> Option<&Link> {
    doc.links
        .iter()
        .find(|link| link.range.start <= offset && offset < link.range.end)
}

/// Co se za `[[` právě doplňuje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    /// `[[Pozn` – název nebo cesta poznámky, případně alias.
    Note,
    /// `[[Poznámka#Nad` – nadpis v poznámce (bez názvu poznámky nadpis té aktuální).
    Heading,
    /// `[[Poznámka#^id` – blok s ID v poznámce.
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub kind: CompletionKind,
    /// Poznámka před `#`; u [`CompletionKind::Note`] prázdná.
    pub note: String,
    /// Rozepsaný text, podle kterého se nabídka filtruje.
    pub query: String,
    /// Úsek textu (od začátku rozepsaného dotazu ke kurzoru), který nabídka nahradí.
    pub replace: Range<usize>,
}

/// Kontext doplňování, je-li kurzor na bajtové pozici `cursor` uvnitř rozepsaného `[[…`
/// (tedy na stejném řádku za `[[` a před případným `]]` nebo `|`).
pub fn completion_at(text: &str, cursor: usize) -> Option<Completion> {
    if cursor > text.len() || !text.is_char_boundary(cursor) {
        return None;
    }
    let line_start = text[..cursor].rfind('\n').map_or(0, |n| n + 1);
    let before = &text[line_start..cursor];
    let open = before.rfind("[[")?;
    let inner_start = line_start + open + 2;
    let inner = &text[inner_start..cursor];
    if inner.contains([']', '[', '|']) {
        return None;
    }
    let (kind, note, query) = match inner.split_once('#') {
        None => (CompletionKind::Note, "", inner),
        Some((note, fragment)) => match fragment.strip_prefix('^') {
            Some(id) => (CompletionKind::Block, note, id),
            None => (CompletionKind::Heading, note, fragment),
        },
    };
    Some(Completion {
        kind,
        note: note.trim().to_owned(),
        query: query.to_owned(),
        replace: cursor - query.len()..cursor,
    })
}

/// Rozsah sekce s nadpisem `heading` (bez ohledu na velikost písmen): od nadpisu po další nadpis
/// stejné nebo vyšší úrovně, případně do konce poznámky.
pub fn section_range(doc: &Document, text: &str, heading: &str) -> Option<Range<usize>> {
    let wanted = heading.trim().to_lowercase();
    let index = doc
        .headings
        .iter()
        .position(|h| h.text.to_lowercase() == wanted)?;
    let start = doc.headings[index].range.start;
    let level = doc.headings[index].level;
    let end = doc.headings[index + 1..]
        .iter()
        .find(|h| h.level <= level)
        .map_or(text.len(), |h| h.range.start);
    Some(start..end)
}

/// Rozsah bloku (odstavec, položka seznamu, citace…) označeného `^id`, bez samotné značky.
pub fn block_range(doc: &Document, text: &str, id: &str) -> Option<Range<usize>> {
    let marker = doc.block_ids.iter().find(|b| b.id == id)?;
    let block = doc
        .blocks
        .iter()
        .filter(|b| {
            b.range.start <= marker.range.start
                && marker.range.end <= b.range.end
                && !matches!(b.kind, BlockKind::List { .. })
        })
        .min_by_key(|b| b.range.len());
    let start = block.map_or_else(
        || text[..marker.range.start].rfind('\n').map_or(0, |n| n + 1),
        |b| b.range.start,
    );
    let end = text[start..marker.range.start].trim_end().len() + start;
    Some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn finds_the_link_under_an_offset() {
        let text = "Vidíš [[Samar|projekt]] a ![[obr.png]].";
        let doc = parse(text);
        let at = |needle: &str| text.find(needle).unwrap();
        assert_eq!(link_at(&doc, at("Samar")).unwrap().target, "Samar");
        assert_eq!(link_at(&doc, at("[[Samar")).unwrap().target, "Samar");
        assert_eq!(link_at(&doc, at("obr")).unwrap().target, "obr.png");
        assert!(link_at(&doc, at("Vidíš")).is_none());
        assert!(link_at(&doc, at(" a ")).is_none());
        // Konec zápisu už není součástí odkazu.
        assert!(link_at(&doc, text.find("projekt]]").unwrap() + "projekt]]".len()).is_none());
    }

    #[test]
    fn completion_context_for_notes_headings_and_blocks() {
        let at_end = |text: &str| completion_at(text, text.len());
        let note = at_end("Viz [[Sam").unwrap();
        assert_eq!(
            (note.kind, note.note.as_str(), note.query.as_str()),
            (CompletionKind::Note, "", "Sam")
        );
        assert_eq!(note.replace, 6..9);

        let heading = at_end("[[Plán#Cíl").unwrap();
        assert_eq!(
            (heading.kind, heading.note.as_str(), heading.query.as_str()),
            (CompletionKind::Heading, "Plán", "Cíl")
        );
        let own = at_end("[[#").unwrap();
        assert_eq!((own.kind, own.note.as_str()), (CompletionKind::Heading, ""));

        let block = at_end("![[Plán#^ab").unwrap();
        assert_eq!(
            (block.kind, block.note.as_str(), block.query.as_str()),
            (CompletionKind::Block, "Plán", "ab")
        );
        assert_eq!(at_end("[[").unwrap().query, "");
    }

    #[test]
    fn no_completion_outside_an_open_link() {
        let at_end = |text: &str| completion_at(text, text.len());
        assert!(at_end("bez odkazu").is_none());
        assert!(at_end("[[hotovo]] dál").is_none());
        assert!(at_end("[[Poznámka|ali").is_none());
        assert!(at_end("[[první\n druhý řádek").is_none());
        // Kurzor uprostřed rozepsaného odkazu nabídne jen text před sebou.
        let text = "[[Samar]]";
        let c = completion_at(text, 5).unwrap();
        assert_eq!(c.query, "Sam");
        assert!(completion_at(text, 20).is_none());
    }

    #[test]
    fn section_runs_to_the_next_heading_of_the_same_or_higher_level() {
        let text = "# A\núvod\n## B\nbé\n### C\ncé\n## D\ndé\n";
        let doc = parse(text);
        let section = |h: &str| section_range(&doc, text, h).map(|r| &text[r]);
        assert_eq!(section("b"), Some("## B\nbé\n### C\ncé\n"));
        assert_eq!(section("C"), Some("### C\ncé\n"));
        assert_eq!(section("D"), Some("## D\ndé\n"));
        assert!(section("Neexistuje").is_none());
        assert_eq!(section("A").map(str::len), Some(text.len()));
    }

    #[test]
    fn block_range_is_the_marked_paragraph_or_item_without_the_marker() {
        let text = "První odstavec ^p1\n\n- položka jedna\n- položka dvě ^i2\n\nPoslední\n";
        let doc = parse(text);
        let block = |id: &str| block_range(&doc, text, id).map(|r| &text[r]);
        assert_eq!(block("p1"), Some("První odstavec"));
        assert_eq!(block("i2"), Some("- položka dvě"));
        assert!(block("nic").is_none());
    }
}
