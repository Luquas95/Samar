//! Kanban nad `.md` souborem ve formátu pluginu Kanban pro Obsidian:
//!
//! ```markdown
//! ---
//! kanban-plugin: basic
//! ---
//!
//! ## K udělání
//!
//! - [ ] Karta
//!   pokračování karty
//!
//! ## Hotovo
//!
//! **Complete**
//! - [x] Hotová karta
//!
//! ***
//!
//! ## Archiv
//!
//! %% kanban:settings
//! ```
//!
//! Sloupce jsou nadpisy `##`, karty položky seznamu `- [ ]` (s odsazenými řádky pokračování),
//! `**Complete**` označí sloupec hotových karet. Za `***` je archiv a nastavení pluginu, které
//! se jen zachovají. Úpravy (přesun, přidání, zaškrtnutí karty) mění jen dotčené řádky, takže
//! zbytek souboru zůstane, jak byl.

use std::ops::Range;

use crate::frontmatter_of;

/// Klíč frontmatteru, podle kterého se pozná nástěnka.
pub const KANBAN_PROPERTY: &str = "kanban-plugin";

/// Je poznámka nástěnkou pluginu Kanban (`kanban-plugin` ve frontmatteru)?
pub fn is_kanban(text: &str) -> bool {
    frontmatter_of(text).is_some_and(|fm| fm.get(KANBAN_PROPERTY).is_some())
}

/// Karta nástěnky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Text karty bez odrážky a zaškrtávátka; řádky pokračování oddělené `\n`.
    pub text: String,
    pub checked: bool,
    /// Řádky karty v souboru (od 0, bez konce).
    pub lines: Range<usize>,
}

/// Sloupec nástěnky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    pub title: String,
    /// Sloupec hotových karet (`**Complete**`).
    pub complete: bool,
    pub cards: Vec<Card>,
    /// Řádek nadpisu sloupce.
    pub heading: usize,
    /// Poslední řádek s obsahem sloupce (nadpis, značka nebo karta); za něj se přidává.
    pub last: usize,
}

/// Rozebraná nástěnka.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Board {
    pub lanes: Vec<Lane>,
}

/// Řádky textu bez koncových `\r`.
fn lines_of(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// Řádek je začátek karty (`- ` na nejvyšší úrovni) a vrací zaškrtnutí a text.
fn card_start(line: &str) -> Option<(bool, &str)> {
    let rest = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?;
    let mut chars = rest.chars();
    if chars.next() == Some('[')
        && let Some(status) = chars.next()
        && chars.next() == Some(']')
    {
        let text = chars.as_str().trim_start();
        return Some((status != ' ', text));
    }
    Some((false, rest))
}

impl Board {
    /// Rozebere nástěnku z textu poznámky.
    pub fn parse(text: &str) -> Self {
        let lines = lines_of(text);
        let mut board = Self::default();
        let mut start = 0;
        if lines.first().map(|l| l.trim_end()) == Some("---")
            && let Some(end) = lines
                .iter()
                .skip(1)
                .position(|l| matches!(l.trim_end(), "---" | "..."))
        {
            start = end + 2;
        }
        let mut current: Option<Lane> = None;
        for (number, line) in lines.iter().enumerate().skip(start) {
            let trimmed = line.trim();
            if trimmed == "***" || trimmed.starts_with("%% kanban:settings") {
                break;
            }
            if let Some(title) = line.strip_prefix("## ") {
                board.lanes.extend(current.take());
                current = Some(Lane {
                    title: title.trim().to_owned(),
                    complete: false,
                    cards: Vec::new(),
                    heading: number,
                    last: number,
                });
                continue;
            }
            let Some(lane) = current.as_mut() else {
                continue;
            };
            if trimmed == "**Complete**" {
                lane.complete = true;
                lane.last = number;
            } else if let Some((checked, text)) = card_start(line) {
                lane.cards.push(Card {
                    text: text.to_owned(),
                    checked,
                    lines: number..number + 1,
                });
                lane.last = number;
            } else if !trimmed.is_empty()
                && line.starts_with([' ', '\t'])
                && let Some(card) = lane.cards.last_mut()
                && card.lines.end == number
            {
                card.text.push('\n');
                card.text.push_str(trimmed);
                card.lines.end = number + 1;
                lane.last = number;
            }
        }
        board.lanes.extend(current);
        board
    }
}

/// Znovu složí text z řádků se zachováním konců řádků originálu (`\r\n` nebo `\n`).
fn join(lines: &[String], original: &str) -> String {
    let separator = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    lines.join(separator)
}

/// Řádky karty s nastaveným zaškrtnutím.
fn card_lines(lines: &[&str], card: &Card, checked: Option<bool>) -> Vec<String> {
    let mut out: Vec<String> = lines[card.lines.clone()]
        .iter()
        .map(|l| (*l).to_owned())
        .collect();
    if let (Some(checked), Some(first)) = (checked, out.first_mut()) {
        let mark = if checked { 'x' } else { ' ' };
        if let Some(rest) = first
            .strip_prefix("- [")
            .or_else(|| first.strip_prefix("* ["))
        {
            let mut chars = rest.chars();
            chars.next();
            *first = format!("{}[{mark}{}", &first[..2], chars.as_str());
        } else {
            let rest = &first[2..];
            *first = format!("{}[{mark}] {rest}", &first[..2]);
        }
    }
    out
}

/// Přesune kartu `card` ze sloupce `from` na pozici `index` ve sloupci `to` (index mezi kartami
/// cílového sloupce před přesunem; za poslední kartu = počet karet). Karta přesunutá do
/// sloupce `**Complete**` se zaškrtne, ze sloupce hotových do jiného se odškrtne. Vrací nový
/// text, nebo `None` při neplatném indexu.
pub fn move_card(text: &str, from: usize, card: usize, to: usize, index: usize) -> Option<String> {
    let board = Board::parse(text);
    let source_lane = board.lanes.get(from)?;
    let moved = source_lane.cards.get(card)?;
    let target = board.lanes.get(to)?;
    let lines = lines_of(text);
    let checked = if target.complete {
        Some(true)
    } else if source_lane.complete && from != to {
        Some(false)
    } else {
        None
    };
    let mut block = card_lines(&lines, moved, checked);
    // Do prázdného sloupce se karta oddělí od nadpisu prázdným řádkem.
    if target.cards.is_empty() && !target.complete {
        block.insert(0, String::new());
    }
    // Řádek, před který se karta vloží (v původním číslování).
    let insert_at = match target.cards.get(index) {
        Some(before) => before.lines.start,
        None => target.last + 1,
    };
    if insert_at >= moved.lines.start && insert_at <= moved.lines.end {
        // Karta zůstává na místě (jen případně změní zaškrtnutí).
        let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        out.splice(moved.lines.clone(), card_lines(&lines, moved, checked));
        return Some(join(&out, text));
    }
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for (number, line) in lines.iter().enumerate() {
        if number == insert_at {
            out.extend(block.iter().cloned());
        }
        if !moved.lines.contains(&number) {
            out.push((*line).to_owned());
        }
    }
    if insert_at >= lines.len() {
        out.extend(block);
    }
    Some(join(&out, text))
}

/// Přidá kartu s textem `title` na konec sloupce `lane`.
pub fn add_card(text: &str, lane: usize, title: &str) -> Option<String> {
    let board = Board::parse(text);
    let target = board.lanes.get(lane)?;
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let mark = if target.complete { 'x' } else { ' ' };
    let mut out: Vec<String> = lines_of(text).iter().map(|l| (*l).to_owned()).collect();
    let mut at = target.last + 1;
    // Mezi nadpisem a první kartou bývá prázdný řádek.
    if target.cards.is_empty() && !target.complete {
        out.insert(at, String::new());
        at += 1;
    }
    out.insert(at, format!("- [{mark}] {title}"));
    Some(join(&out, text))
}

/// Zaškrtne nebo odškrtne kartu.
pub fn toggle_card(text: &str, lane: usize, card: usize) -> Option<String> {
    let board = Board::parse(text);
    let found = board.lanes.get(lane)?.cards.get(card)?;
    let lines = lines_of(text);
    let block = card_lines(&lines, found, Some(!found.checked));
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    out.splice(found.lines.clone(), block);
    Some(join(&out, text))
}

/// Přidá sloupec s názvem `title` za poslední sloupec (před archiv a nastavení).
pub fn add_lane(text: &str, title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let board = Board::parse(text);
    let mut out: Vec<String> = lines_of(text).iter().map(|l| (*l).to_owned()).collect();
    let at = match board.lanes.last() {
        Some(lane) => lane.last + 1,
        None => {
            // Za frontmatter, jinak na konec.
            let fm_end = if out.first().map(|l| l.trim_end()) == Some("---") {
                out.iter()
                    .skip(1)
                    .position(|l| matches!(l.trim_end(), "---" | "..."))
                    .map_or(0, |end| end + 2)
            } else {
                0
            };
            fm_end.min(out.len())
        }
    };
    let block = [String::new(), format!("## {title}"), String::new()];
    for (offset, line) in block.into_iter().enumerate() {
        out.insert((at + offset).min(out.len()), line);
    }
    Some(join(&out, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = "---\nkanban-plugin: basic\n---\n\n## K udělání\n\n- [ ] A\n- [ ] B\n  pokračování\n\n## Dělám\n\n## Hotovo\n\n**Complete**\n- [x] C\n\n***\n\n## Archiv\n\n- [x] staré\n\n%% kanban:settings\n```\n{\"kanban-plugin\":\"basic\"}\n```\n%%\n";

    fn titles(text: &str) -> Vec<Vec<String>> {
        Board::parse(text)
            .lanes
            .iter()
            .map(|lane| lane.cards.iter().map(|c| c.text.clone()).collect())
            .collect()
    }

    #[test]
    fn parses_lanes_cards_and_complete_marker() {
        assert!(is_kanban(BOARD));
        assert!(!is_kanban("# Poznámka\n- [ ] úkol\n"));
        let board = Board::parse(BOARD);
        let names: Vec<_> = board.lanes.iter().map(|l| l.title.as_str()).collect();
        assert_eq!(names, ["K udělání", "Dělám", "Hotovo"]);
        assert_eq!(
            titles(BOARD),
            [vec!["A", "B\npokračování"], vec![], vec!["C"]]
        );
        assert!(board.lanes[2].complete && board.lanes[2].cards[0].checked);
        assert_eq!(board.lanes[0].cards[1].lines, 7..9);
    }

    #[test]
    fn moving_cards_between_and_within_lanes() {
        let moved = move_card(BOARD, 0, 1, 1, 0).expect("přesun");
        assert_eq!(
            titles(&moved),
            [vec!["A"], vec!["B\npokračování"], vec!["C"]]
        );
        assert!(moved.contains("## Dělám\n\n- [ ] B\n  pokračování\n"));
        // Do sloupce Complete se karta zaškrtne, ven odškrtne.
        let done = move_card(BOARD, 0, 0, 2, 1).expect("přesun");
        assert!(done.contains("- [x] C\n- [x] A\n"));
        let back = move_card(&done, 2, 1, 0, 0).expect("přesun");
        assert!(back.contains("## K udělání\n\n- [ ] A\n- [ ] B"));
        // Pořadí ve sloupci.
        let reordered = move_card(BOARD, 0, 1, 0, 0).expect("přesun");
        assert_eq!(titles(&reordered)[0], ["B\npokračování", "A"]);
        let same = move_card(BOARD, 0, 0, 0, 1).expect("přesun");
        assert_eq!(same, BOARD);
        // Archiv a nastavení zůstanou beze změny.
        assert!(moved.ends_with("***\n\n## Archiv\n\n- [x] staré\n\n%% kanban:settings\n```\n{\"kanban-plugin\":\"basic\"}\n```\n%%\n"));
        assert_eq!(move_card(BOARD, 0, 5, 1, 0), None);
    }

    #[test]
    fn adding_cards_and_lanes_and_toggling() {
        let added = add_card(BOARD, 1, "Nová").expect("karta");
        assert!(added.contains("## Dělám\n\n- [ ] Nová\n"));
        let added = add_card(BOARD, 2, "Hotová").expect("karta");
        assert!(added.contains("- [x] C\n- [x] Hotová\n"));
        assert_eq!(add_card(BOARD, 0, "  "), None);
        let toggled = toggle_card(BOARD, 0, 0).expect("karta");
        assert!(toggled.contains("- [x] A\n"));
        let lane = add_lane(BOARD, "Čeká").expect("sloupec");
        let names: Vec<_> = Board::parse(&lane)
            .lanes
            .iter()
            .map(|l| l.title.clone())
            .collect();
        assert_eq!(names, ["K udělání", "Dělám", "Hotovo", "Čeká"]);
        let crlf = BOARD.replace('\n', "\r\n");
        let moved = move_card(&crlf, 0, 0, 1, 0).expect("přesun");
        assert!(!moved.replace("\r\n", "").contains('\n'));
    }
}
