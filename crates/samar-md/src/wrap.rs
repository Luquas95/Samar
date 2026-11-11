//! Přepnutí značek kolem výběru (tučné, kurzíva, přeškrtnutí, zvýraznění, kód, odkaz):
//! plovoucí lišta nad výběrem a zkratky Ctrl+B a Ctrl+I.

use std::ops::Range;

use crate::TextEdit;

/// Značka, kterou lišta přidá nebo odebere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    Bold,
    Italic,
    Strike,
    Highlight,
    Code,
    /// Wikilink `[[…]]`.
    Link,
}

impl Wrap {
    fn marks(self) -> (&'static str, &'static str) {
        match self {
            Self::Bold => ("**", "**"),
            Self::Italic => ("*", "*"),
            Self::Strike => ("~~", "~~"),
            Self::Highlight => ("==", "=="),
            Self::Code => ("`", "`"),
            Self::Link => ("[[", "]]"),
        }
    }
}

/// Počet znaků `c` těsně před `at` (`backwards`) nebo od `at` dál.
fn run(text: &str, at: usize, c: char, backwards: bool) -> usize {
    if backwards {
        text[..at].chars().rev().take_while(|x| *x == c).count()
    } else {
        text[at..].chars().take_while(|x| *x == c).count()
    }
}

/// Obklopují úsek značky `open`/`close`? U `*` se počítá s tím, že `**` je tučné, takže
/// kurzíva je lichý počet hvězdiček.
fn wrapped(text: &str, start: usize, end: usize, wrap: Wrap, inside: bool) -> bool {
    let (open, close) = wrap.marks();
    if start > end {
        return false;
    }
    if wrap == Wrap::Link {
        return if inside {
            text[start..end].starts_with(open)
                && text[start..end].ends_with(close)
                && end - start >= open.len() + close.len()
        } else {
            text[..start].ends_with(open) && text[end..].starts_with(close)
        };
    }
    let c = open.chars().next().unwrap_or('*');
    let (left, right) = if inside {
        if end - start < 2 * open.len() {
            return false;
        }
        (run(text, start, c, false), run(text, end, c, true))
    } else {
        (run(text, start, c, true), run(text, end, c, false))
    };
    let both = left.min(right);
    match wrap {
        Wrap::Italic => both % 2 == 1,
        Wrap::Bold => both >= 2,
        _ => both >= open.len(),
    }
}

/// Přidá značku kolem výběru `range` (bajty v `text`), nebo ji odebere, když už tam je (vně
/// výběru, nebo jako jeho první a poslední znaky). Výběr po úpravě zůstane na stejném textu.
/// Prázdný výběr vloží prázdný pár značek s kurzorem uprostřed.
pub fn toggle_wrap(text: &str, range: Range<usize>, wrap: Wrap) -> TextEdit {
    let (open, close) = wrap.marks();
    let Range { start, end } = range;
    if start < end && wrapped(text, start, end, wrap, false) {
        let outer = start - open.len()..end + close.len();
        return TextEdit {
            range: outer.clone(),
            text: text[start..end].to_owned(),
            selection: outer.start..outer.start + (end - start),
        };
    }
    if start < end && wrapped(text, start, end, wrap, true) {
        let inner = &text[start + open.len()..end - close.len()];
        return TextEdit {
            range: start..end,
            text: inner.to_owned(),
            selection: start..start + inner.len(),
        };
    }
    let inner = &text[start..end];
    TextEdit {
        range: start..end,
        text: format!("{open}{inner}{close}"),
        selection: start + open.len()..start + open.len() + inner.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, range: Range<usize>, wrap: Wrap) -> (String, String) {
        let edit = toggle_wrap(text, range, wrap);
        let mut out = text.to_owned();
        out.replace_range(edit.range, &edit.text);
        let selected = out[edit.selection].to_owned();
        (out, selected)
    }

    #[test]
    fn wraps_and_unwraps_the_selection() {
        assert_eq!(
            apply("a slovo b", 2..7, Wrap::Bold),
            ("a **slovo** b".into(), "slovo".into())
        );
        assert_eq!(
            apply("a **slovo** b", 4..9, Wrap::Bold),
            ("a slovo b".into(), "slovo".into())
        );
        assert_eq!(
            apply("a **slovo** b", 2..11, Wrap::Bold),
            ("a slovo b".into(), "slovo".into())
        );
        assert_eq!(apply("x", 0..1, Wrap::Link), ("[[x]]".into(), "x".into()));
        assert_eq!(apply("[[x]]", 2..3, Wrap::Link), ("x".into(), "x".into()));
        assert_eq!(apply("x", 1..1, Wrap::Code), ("x``".into(), String::new()));
    }

    #[test]
    fn italic_inside_bold_is_added_not_removed() {
        assert_eq!(
            apply("**slovo**", 2..7, Wrap::Italic),
            ("***slovo***".into(), "slovo".into())
        );
        assert_eq!(
            apply("***slovo***", 3..8, Wrap::Italic),
            ("**slovo**".into(), "slovo".into())
        );
        assert_eq!(
            apply("*slovo*", 1..6, Wrap::Italic),
            ("slovo".into(), "slovo".into())
        );
        assert_eq!(
            apply("==ž==", 2..4, Wrap::Highlight),
            ("ž".into(), "ž".into())
        );
    }
}
