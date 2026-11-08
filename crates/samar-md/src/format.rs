//! Úpravy formátování výběru: barevné zvýraznění (`<mark style="background: …">`, Highlightr)
//! a barevný text (`<span style="color: …">`). Čistá funkce nad textem; editor výsledek jen
//! použije jako jednu úpravu (jedno undo).

use std::ops::Range;

use crate::highlight::{State, analyze_line};

/// Co se obaluje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decoration {
    /// Podbarvení pozadí.
    Highlight,
    /// Barva písma.
    TextColor,
}

/// Úprava textu: nahradit `range` (bajty původního textu) textem `text`; `selection` jsou bajty
/// v novém textu, které se mají po úpravě označit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
}

/// Značky jednoho obarvení na řádku.
struct Span {
    outer: Range<usize>,
    inner: Range<usize>,
}

fn spans_of(line: &str, kind: Decoration) -> Vec<Span> {
    let (marks, _) = analyze_line(line, State::Normal, false);
    let mut spans: Vec<Span> = match kind {
        Decoration::Highlight => marks
            .fills
            .into_iter()
            .map(|fill| Span {
                outer: fill.outer,
                inner: fill.range,
            })
            .collect(),
        Decoration::TextColor => marks
            .tints
            .into_iter()
            .map(|tint| Span {
                outer: tint.outer,
                inner: tint.range,
            })
            .collect(),
    };
    spans.sort_by_key(|span| span.outer.start);
    // Vnořené značky stejného druhu: bere se jen nejvnější.
    let mut outermost: Vec<Span> = Vec::new();
    for span in spans {
        if outermost
            .last()
            .is_none_or(|last| span.outer.start >= last.outer.end)
        {
            outermost.push(span);
        }
    }
    outermost
}

/// Otevírací a zavírací značka pro barvu `[r, g, b, a]`.
pub fn tags(kind: Decoration, color: [u8; 4]) -> (String, &'static str) {
    match kind {
        Decoration::Highlight => (
            format!(
                "<mark style=\"background: #{:02X}{:02X}{:02X}{:02X};\">",
                color[0], color[1], color[2], color[3]
            ),
            "</mark>",
        ),
        Decoration::TextColor => (
            format!(
                "<span style=\"color: #{:02X}{:02X}{:02X}\">",
                color[0], color[1], color[2]
            ),
            "</span>",
        ),
    }
}

/// Obalí výběr `selection` (bajty `text`) značkami barvy `color`, nebo je u `None` odstraní.
///
/// - Výběr přes víc řádků se obalí po řádcích (značky jsou jednořádkové), prázdné okraje řádků
///   se nezahrnou.
/// - Prázdný výběr (kurzor) vezme obarvený úsek pod kurzorem, jinak slovo pod kurzorem.
/// - Výběr uvnitř jednoho obarvení ho jen přebarví; výběr, který obarvení přesahuje, ho sloučí
///   s novým.
///
/// Vrací `None`, když není co dělat (prázdné slovo, odstranění bez obarvení).
pub fn decorate(
    text: &str,
    selection: Range<usize>,
    kind: Decoration,
    color: Option<[u8; 4]>,
) -> Option<TextEdit> {
    let start = floor_boundary(text, selection.start.min(text.len()));
    let end = floor_boundary(text, selection.end.min(text.len())).max(start);

    // Řádky zasažené výběrem: (začátek řádku, text řádku bez `\n`).
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let line_end = offset + line.len();
        let touches = if start == end {
            offset <= start && start <= line_end
        } else {
            offset < end && start < line_end + 1 && line_end >= start
        };
        if touches {
            lines.push((offset, line));
        }
        offset = line_end + 1;
        if offset > end && offset > start {
            break;
        }
    }
    let first = lines.first()?.0;
    let last = lines.last().map(|(at, line)| at + line.len())?;

    let mut out = String::new();
    let mut selected: Option<Range<usize>> = None;
    let mut changed = false;
    for (index, (line_start, line)) in lines.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let piece = if start == end {
            cursor_piece(line, start - line_start, kind)
        } else {
            let from = start.saturating_sub(*line_start).min(line.len());
            let to = end.saturating_sub(*line_start).min(line.len());
            trim_piece(line, from..to)
        };
        let Some(piece) = piece else {
            out.push_str(line);
            continue;
        };
        let (new_line, new_piece) = transform_line(line, piece, kind, color);
        changed |= new_line != *line;
        let base = out.len();
        out.push_str(&new_line);
        let piece = base + new_piece.start..base + new_piece.end;
        selected = Some(match selected {
            Some(old) => old.start..piece.end,
            None => piece,
        });
    }
    if !changed {
        return None;
    }
    let selected = selected.unwrap_or(0..0);
    Some(TextEdit {
        range: first..last,
        selection: selected.start + first..selected.end + first,
        text: out,
    })
}

fn floor_boundary(text: &str, mut index: usize) -> usize {
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Úsek řádku bez okolních mezer; `None`, když nic nezbude.
fn trim_piece(line: &str, range: Range<usize>) -> Option<Range<usize>> {
    let part = &line[range.clone()];
    let trimmed = part.trim_start();
    let start = range.start + (part.len() - trimmed.len());
    let end = start + trimmed.trim_end().len();
    (start < end).then_some(start..end)
}

/// Úsek pro kurzor bez výběru: obarvení pod kurzorem, jinak slovo.
fn cursor_piece(line: &str, at: usize, kind: Decoration) -> Option<Range<usize>> {
    if let Some(span) = spans_of(line, kind)
        .into_iter()
        .find(|span| span.outer.start <= at && at <= span.outer.end)
    {
        return Some(span.inner);
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let start = line[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = at
        + line[at..]
            .char_indices()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(0, |(i, c)| i + c.len_utf8());
    (start < end).then_some(start..end)
}

/// Přepracuje řádek: odstraní značky obarvení zasahující do `piece` a (je-li barva) kus obalí.
/// Vrací nový řádek a pozici obarveného textu v něm.
fn transform_line(
    line: &str,
    piece: Range<usize>,
    kind: Decoration,
    color: Option<[u8; 4]>,
) -> (String, Range<usize>) {
    let spans = spans_of(line, kind);
    let touching: Vec<&Span> = spans
        .iter()
        .filter(|span| span.outer.start < piece.end && piece.start < span.outer.end)
        .collect();

    // Výběr uvnitř jednoho obarvení: jen změna barvy celého obarvení.
    if let (Some(color), [span]) = (color, touching.as_slice())
        && span.outer.start <= piece.start
        && piece.end <= span.outer.end
    {
        let (open, close) = tags(kind, color);
        let mut new = String::new();
        new.push_str(&line[..span.outer.start]);
        new.push_str(&open);
        let inner_start = new.len();
        new.push_str(&line[span.inner.clone()]);
        let inner_end = new.len();
        new.push_str(close);
        new.push_str(&line[span.outer.end..]);
        return (new, inner_start..inner_end);
    }

    // Úsek se rozšíří o zasažená obarvení, aby se sloučila.
    let mut piece = piece;
    for span in &touching {
        piece.start = piece.start.min(span.outer.start);
        piece.end = piece.end.max(span.outer.end);
    }
    // Řádek bez značek zasažených obarvení a mapování pozic.
    let mut removed: Vec<Range<usize>> = Vec::new();
    for span in &touching {
        removed.push(span.outer.start..span.inner.start);
        removed.push(span.inner.end..span.outer.end);
    }
    let map = |position: usize| {
        position
            - removed
                .iter()
                .map(|r| r.end.min(position).saturating_sub(r.start.min(position)))
                .sum::<usize>()
    };
    let mut plain = String::new();
    let mut cursor = 0;
    for range in &removed {
        plain.push_str(&line[cursor..range.start]);
        cursor = range.end;
    }
    plain.push_str(&line[cursor..]);
    let piece = map(piece.start)..map(piece.end);

    let Some(color) = color else {
        return (plain, piece);
    };
    let (open, close) = tags(kind, color);
    let mut new = String::new();
    new.push_str(&plain[..piece.start]);
    new.push_str(&open);
    let inner_start = new.len();
    new.push_str(&plain[piece.clone()]);
    let inner_end = new.len();
    new.push_str(close);
    new.push_str(&plain[piece.end..]);
    (new, inner_start..inner_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: [u8; 4] = [0xbb, 0xfa, 0xbb, 0xa6];
    const RED: [u8; 4] = [0xff, 0x55, 0x82, 0xa6];

    fn apply(text: &str, edit: &TextEdit) -> String {
        let mut out = text.to_owned();
        out.replace_range(edit.range.clone(), &edit.text);
        out
    }

    fn highlight(text: &str, selection: Range<usize>, color: Option<[u8; 4]>) -> Option<String> {
        decorate(text, selection, Decoration::Highlight, color).map(|edit| apply(text, &edit))
    }

    #[test]
    fn selection_is_wrapped_in_a_mark_tag() {
        let text = "Běžný text zde";
        let start = text.find("text").unwrap();
        let edit = decorate(text, start..start + 4, Decoration::Highlight, Some(GREEN)).unwrap();
        let result = apply(text, &edit);
        assert_eq!(
            result,
            "Běžný <mark style=\"background: #BBFABBA6;\">text</mark> zde"
        );
        assert_eq!(&edit.text[edit.selection.clone()], "text");
    }

    #[test]
    fn selecting_inside_a_mark_recolors_the_whole_mark() {
        let text = "a <mark style=\"background: #BBFABBA6;\">dlouhý text</mark> b";
        let start = text.find("text").unwrap();
        let result = highlight(text, start..start + 4, Some(RED)).unwrap();
        assert_eq!(
            result,
            "a <mark style=\"background: #FF5582A6;\">dlouhý text</mark> b"
        );
    }

    #[test]
    fn an_empty_selection_takes_the_word_or_the_existing_mark() {
        let text = "Slovo další";
        let result = highlight(text, 2..2, Some(GREEN)).unwrap();
        assert_eq!(
            result,
            "<mark style=\"background: #BBFABBA6;\">Slovo</mark> další"
        );
        // Kurzor v obarvení ho přebarví.
        let marked = "x <mark style=\"background: #BBFABBA6;\">dva slova</mark>";
        let at = marked.find("slova").unwrap() + 2;
        let result = highlight(marked, at..at, Some(RED)).unwrap();
        assert!(result.contains("#FF5582A6"), "{result}");
        // Mezi mezerami není slovo.
        assert_eq!(highlight("a  b", 2..2, Some(GREEN)), None);
    }

    #[test]
    fn removal_strips_marks_and_equals_markers() {
        let text = "a <mark style=\"background: #BBFABBA6;\">b</mark> c ==d== e";
        let all = 0..text.len();
        assert_eq!(highlight(text, all, None).unwrap(), "a b c d e");
        let at = text.find('b').unwrap();
        let only_first = highlight(text, at..at + 1, None).unwrap();
        assert_eq!(only_first, "a b c ==d== e");
        assert_eq!(highlight("nic tu není", 0..3, None), None);
    }

    #[test]
    fn an_equals_highlight_becomes_a_colored_mark() {
        let text = "x ==ahoj== y";
        let at = text.find("ahoj").unwrap();
        assert_eq!(
            highlight(text, at..at + 2, Some(GREEN)).unwrap(),
            "x <mark style=\"background: #BBFABBA6;\">ahoj</mark> y"
        );
    }

    #[test]
    fn a_selection_overlapping_a_highlight_merges_with_it() {
        let text = "aa ==bb== cc";
        let result = highlight(text, 0..text.len() - 3, Some(GREEN)).unwrap();
        assert_eq!(
            result,
            "<mark style=\"background: #BBFABBA6;\">aa bb</mark> cc"
        );
    }

    #[test]
    fn a_multiline_selection_is_wrapped_line_by_line() {
        let text = "první řádek\n\ndruhý řádek\nnedotčený";
        let end = text.find("druhý").unwrap() + "druhý řádek".len();
        let result = highlight(text, 0..end, Some(GREEN)).unwrap();
        assert_eq!(
            result,
            "<mark style=\"background: #BBFABBA6;\">první řádek</mark>\n\n\
             <mark style=\"background: #BBFABBA6;\">druhý řádek</mark>\nnedotčený"
        );
    }

    #[test]
    fn whitespace_around_the_selection_stays_outside() {
        let text = "a  b  c";
        let result = highlight(text, 1..6, Some(GREEN)).unwrap();
        assert_eq!(
            result,
            "a  <mark style=\"background: #BBFABBA6;\">b</mark>  c"
        );
    }

    #[test]
    fn text_color_uses_a_span_and_leaves_highlights_alone() {
        let text = "a ==b== c";
        let edit = decorate(text, 0..text.len(), Decoration::TextColor, Some(GREEN)).unwrap();
        let result = apply(text, &edit);
        assert_eq!(result, "<span style=\"color: #BBFABB\">a ==b== c</span>");
        let removed = decorate(&result, 0..result.len(), Decoration::TextColor, None).unwrap();
        assert_eq!(apply(&result, &removed), text);
    }

    #[test]
    fn multibyte_text_keeps_valid_positions() {
        let text = "čeština žluťoučký";
        let result = highlight(text, 0..text.len(), Some(GREEN)).unwrap();
        assert!(result.contains(">čeština žluťoučký<"));
        // Pozice uprostřed vícebajtového znaku se zarovná.
        assert!(highlight(text, 1..3, Some(GREEN)).is_some());
    }

    #[test]
    fn the_new_selection_covers_the_colored_text() {
        let text = "x y z";
        let edit = decorate(text, 2..3, Decoration::Highlight, Some(GREEN)).unwrap();
        assert_eq!(&edit.text[edit.selection.clone()], "y");
        // Výběr je v textu po úpravě, ne v původním.
        assert!(edit.selection.start > 2);
    }
}
