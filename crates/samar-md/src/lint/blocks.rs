//! Pravidla po řádcích a blocích: mezery, tabulátory, prázdné řádky, nadpisy, citace, seznamy.

use super::edit::{Edits, Source};
use super::scan::{Analysis, quote_prefix_len};
use super::{LintRules, ListStyle, OrderedStyle};

/// Řádky těla poznámky, na které pravidla smí sáhnout.
fn editable<'a>(a: &'a Analysis) -> impl Iterator<Item = (usize, &'a str)> + 'a {
    a.lines
        .iter()
        .enumerate()
        .skip(a.body_line)
        .filter(|(i, _)| !a.verbatim[*i])
        .map(|(i, l)| (i, *l))
}

/// MD009: mezery na konci řádků. Zalomení řádku zůstane jako dvě mezery.
pub(super) fn md009(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in editable(a) {
        let trimmed = line.trim_end_matches([' ', '\t']);
        if trimmed.len() == line.len() {
            continue;
        }
        let fixed = if a.hard_break[index] && !trimmed.is_empty() && !trimmed.ends_with('\\') {
            format!("{trimmed}  ")
        } else {
            trimmed.to_owned()
        };
        if fixed != line {
            edits.set(index, fixed);
        }
    }
    edits
}

/// MD010: tabulátory na mezery. V odsazení na začátku řádku se doplní do násobku čtyř sloupců
/// (stejně to čte CommonMark), jinde jedna mezera; kód, matematika a komentáře zůstanou.
pub(super) fn md010(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in editable(a) {
        if !line.contains('\t') {
            continue;
        }
        let start = a.starts[index];
        let mut fixed = String::with_capacity(line.len() + 8);
        let mut column = 0;
        let mut leading = true;
        for (at, c) in line.char_indices() {
            if c == '\t' && !a.is_protected(&(start + at..start + at + 1)) {
                let width = if leading { 4 - column % 4 } else { 1 };
                fixed.extend(std::iter::repeat_n(' ', width));
                column += width;
                continue;
            }
            if !matches!(c, ' ' | '\t' | '>') {
                leading = false;
            }
            fixed.push(c);
            column += 1;
        }
        if fixed != line {
            edits.set(index, fixed);
        }
    }
    edits
}

/// MD012: nejvíc `max_blank_lines` prázdných řádků za sebou (mimo kód).
pub(super) fn md012(a: &Analysis, rules: &LintRules) -> Edits {
    let mut edits = Edits::default();
    let mut run = 0;
    for (index, line) in a.lines.iter().enumerate().skip(a.body_line) {
        if a.verbatim[index] || !line.trim().is_empty() {
            run = 0;
            continue;
        }
        run += 1;
        if run > rules.max_blank_lines {
            edits.delete(index);
        }
    }
    edits
}

/// Řádek, který vypadá jako nadpis bez mezery za `#` (`##Nadpis`), a není to nadpis ani tag:
/// vrátí (odsazení, počet `#`, zbytek). Jeden `#` je v Obsidianu tag (`#tag`), proto se
/// opravují jen dva a víc.
fn missing_space_heading<'a>(
    a: &Analysis,
    index: usize,
    line: &'a str,
) -> Option<(usize, usize, &'a str)> {
    if a.quote_depth[index] > 0 || a.in_item[index] || is_heading_line(a, index) {
        return None;
    }
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let hashes = rest.chars().take_while(|c| *c == '#').count();
    let after = rest[hashes..].chars().next()?;
    ((2..=6).contains(&hashes) && !after.is_whitespace() && after != '#')
        .then(|| (indent, hashes, &rest[hashes..]))
}

fn is_heading_line(a: &Analysis, index: usize) -> bool {
    a.headings
        .iter()
        .any(|h| h.lines.start <= index && index <= h.lines.end)
}

/// MD018: `##Nadpis` → `## Nadpis`.
pub(super) fn md018(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in editable(a) {
        if let Some((indent, hashes, rest)) = missing_space_heading(a, index, line)
            && !rest.trim_end().ends_with('#')
        {
            edits.set(
                index,
                format!("{}{} {rest}", &line[..indent], "#".repeat(hashes)),
            );
        }
    }
    edits
}

/// MD020: `##Nadpis##` → `## Nadpis ##`.
pub(super) fn md020(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in editable(a) {
        let Some((indent, hashes, rest)) = missing_space_heading(a, index, line) else {
            continue;
        };
        let body = rest.trim_end();
        let inner = body.trim_end_matches('#');
        let closing = body.len() - inner.len();
        if closing == 0 || inner.trim().is_empty() || inner.ends_with('\\') {
            continue;
        }
        edits.set(
            index,
            format!(
                "{}{} {} {}",
                &line[..indent],
                "#".repeat(hashes),
                inner.trim(),
                "#".repeat(closing)
            ),
        );
    }
    edits
}

/// Rozloží řádek nadpisu ATX: (začátek textu za `#` a mezerami, konec textu, začátek
/// uzavírajících `#`, nebo `None`).
struct AtxParts {
    hashes_end: usize,
    text_start: usize,
    text_end: usize,
    closing: Option<usize>,
}

fn atx_parts(line: &str) -> Option<AtxParts> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let hashes = line[indent..].chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let hashes_end = indent + hashes;
    let body = line.trim_end();
    let after = &body[hashes_end.min(body.len())..];
    let text_start = body.len() - after.trim_start().len();
    let no_closing = body.trim_end_matches('#');
    let closing = (no_closing.len() < body.len()
        && no_closing.len() > text_start
        && no_closing.ends_with([' ', '\t']))
    .then_some(no_closing.len());
    let text_end = closing.map_or(body.len(), |_| no_closing.trim_end().len());
    Some(AtxParts {
        hashes_end,
        text_start,
        text_end,
        closing,
    })
}

/// Řádky nadpisů ATX mimo citace.
fn atx_lines<'a>(a: &'a Analysis) -> impl Iterator<Item = (usize, &'a str)> + 'a {
    a.headings
        .iter()
        .filter(|h| h.atx && h.lines.start == h.lines.end)
        .map(|h| h.lines.start)
        .filter(|i| a.quote_depth[*i] == 0 && !a.verbatim[*i])
        .map(|i| (i, a.lines[i]))
}

/// MD019: za `#` jen jedna mezera.
pub(super) fn md019(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in atx_lines(a) {
        let Some(parts) = atx_parts(line) else {
            continue;
        };
        if parts.text_end > parts.text_start && parts.text_start - parts.hashes_end > 1 {
            edits.set(
                index,
                format!(
                    "{} {}",
                    &line[..parts.hashes_end],
                    &line[parts.text_start..]
                ),
            );
        }
    }
    edits
}

/// MD021: v uzavřeném nadpisu jen jedna mezera před uzavírajícími `#`.
pub(super) fn md021(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in atx_lines(a) {
        let Some(parts) = atx_parts(line) else {
            continue;
        };
        let Some(closing) = parts.closing else {
            continue;
        };
        if parts.text_end > parts.text_start && closing - parts.text_end > 1 {
            edits.set(
                index,
                format!("{} {}", &line[..parts.text_end], &line[closing..]),
            );
        }
    }
    edits
}

/// MD023: nadpis začíná na začátku řádku.
pub(super) fn md023(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for heading in &a.headings {
        let first = heading.lines.start;
        if a.quote_depth[first] > 0 || a.in_item[first] {
            continue;
        }
        for index in heading.lines.start..=heading.lines.end {
            let line = a.lines[index];
            let trimmed = line.trim_start_matches(' ');
            if trimmed.len() < line.len() && !a.verbatim[index] {
                edits.set(index, trimmed.to_owned());
            }
        }
    }
    edits
}

/// MD027: za `>` v citaci jen jedna mezera.
pub(super) fn md027(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for (index, line) in editable(a) {
        let depth = a.quote_depth[index];
        if depth == 0 {
            continue;
        }
        let bytes = line.as_bytes();
        let mut fixed = String::new();
        let mut at = 0;
        let mut changed = false;
        for _ in 0..depth {
            let marker = match line[at..].find('>') {
                Some(offset) if line[at..at + offset].bytes().all(|b| b == b' ') => at + offset,
                _ => break,
            };
            fixed.push_str(&line[at..=marker]);
            at = marker + 1;
            let spaces = bytes[at..].iter().take_while(|b| **b == b' ').count();
            let next = bytes.get(at + spaces);
            if spaces >= 2 && next.is_some_and(|b| *b != b'>' && *b != b'\t') {
                fixed.push(' ');
                at += spaces;
                changed = true;
            }
        }
        if changed {
            fixed.push_str(&line[at..]);
            edits.set(index, fixed);
        }
    }
    edits
}

/// Odrážka podle stylu.
fn style_char(style: ListStyle) -> Option<char> {
    match style {
        ListStyle::Dash => Some('-'),
        ListStyle::Asterisk => Some('*'),
        ListStyle::Plus => Some('+'),
        _ => None,
    }
}

/// MD004: stejná značka odrážek.
pub(super) fn md004(a: &Analysis, rules: &LintRules) -> Edits {
    let mut edits = Edits::default();
    let mut consistent: Option<char> = style_char(rules.list_marker);
    // Styl podle úrovně vnoření (`sublist`).
    let mut levels: Vec<Option<char>> = Vec::new();
    for list in a.lists.iter().filter(|l| !l.ordered) {
        for item in &list.items {
            let Some(marker) = item.marker.chars().next() else {
                continue;
            };
            let expected = if rules.list_marker == ListStyle::Sublist {
                if levels.len() <= list.nesting {
                    levels.resize(list.nesting + 1, None);
                }
                let parent = list
                    .nesting
                    .checked_sub(1)
                    .and_then(|p| levels.get(p).copied().flatten());
                *levels[list.nesting].get_or_insert(if parent == Some(marker) {
                    match marker {
                        '-' => '+',
                        '+' => '*',
                        _ => '-',
                    }
                } else {
                    marker
                })
            } else {
                *consistent.get_or_insert(marker)
            };
            if marker != expected && !a.verbatim[item.line] {
                let line = a.lines[item.line];
                let mut fixed = line.to_owned();
                fixed.replace_range(item.column..item.column + 1, &expected.to_string());
                edits.set(item.line, fixed);
            }
        }
    }
    edits
}

/// MD030: za značkou položky jedna mezera.
pub(super) fn md030(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for list in &a.lists {
        for item in &list.items {
            if a.verbatim[item.line] {
                continue;
            }
            let line = a.lines[item.line];
            let after = item.column + item.marker.len();
            let Some(rest) = line.get(after..) else {
                continue;
            };
            let spaces = rest.bytes().take_while(|b| *b == b' ').count();
            // Pět a víc mezer: položka začíná odsazeným kódem.
            if (2..=4).contains(&spaces) && rest.len() > spaces {
                edits.set(item.line, format!("{} {}", &line[..after], &rest[spaces..]));
            }
        }
    }
    edits
}

/// MD029: čísla položek číslovaného seznamu. Seznam, který nezačíná očekávaným číslem, zůstane
/// (změnilo by se zobrazené číslo).
pub(super) fn md029(a: &Analysis, rules: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for list in a.lists.iter().filter(|l| l.ordered) {
        let numbers: Vec<(u64, &str)> = list
            .items
            .iter()
            .filter_map(|item| {
                let digits = item.marker.trim_end_matches(['.', ')']);
                digits.parse().ok().map(|n| (n, digits))
            })
            .collect();
        if numbers.len() != list.items.len() || numbers.is_empty() {
            continue;
        }
        let first = numbers[0].0;
        let incrementing = numbers.len() > 1 && (numbers[1].0 != 1 || first == 0);
        let style = match rules.ordered_prefix {
            OrderedStyle::OneOrOrdered if incrementing => OrderedStyle::Ordered,
            OrderedStyle::OneOrOrdered => OrderedStyle::One,
            other => other,
        };
        let mut expected = match style {
            OrderedStyle::Zero => 0,
            OrderedStyle::Ordered if first == 0 => 0,
            _ => 1,
        };
        if first != expected {
            continue;
        }
        // Zarovnání doprava a nuly na začátku zůstanou.
        let ends: Vec<usize> = list
            .items
            .iter()
            .zip(&numbers)
            .map(|(item, (_, digits))| item.column + digits.len())
            .collect();
        let right_aligned = ends.iter().all(|e| *e == ends[0]);
        let zero_prefixed = numbers.len() > 1 && numbers[0].1.starts_with('0');
        for (item, (number, digits)) in list.items.iter().zip(&numbers) {
            if *number != expected && !a.verbatim[item.line] {
                let mut text = expected.to_string();
                if right_aligned && text.len() < digits.len() {
                    let pad = if zero_prefixed { "0" } else { " " };
                    text = format!("{}{text}", pad.repeat(digits.len() - text.len()));
                }
                let line = a.lines[item.line];
                let end = item.column + digits.len();
                let mut start = item.column;
                // Delší číslo v seznamu zarovnaném doprava ubere mezeru před sebou.
                let extra = text.len().saturating_sub(digits.len());
                if right_aligned && extra > 0 && line[..start].ends_with(&" ".repeat(extra)) {
                    start -= extra;
                }
                let mut fixed = line.to_owned();
                fixed.replace_range(start..end, &text);
                edits.set(item.line, fixed);
            }
            if style == OrderedStyle::Ordered {
                expected += 1;
            }
        }
    }
    edits
}

/// Odsazení položky na řádku (bez předpony citace).
fn item_indent(a: &Analysis, line: usize, column: usize) -> Option<usize> {
    let prefix = quote_prefix_len(a.lines[line], a.quote_depth[line])?;
    column.checked_sub(prefix)
}

/// Změní odsazení položky na `indent` mezer.
fn reindent(a: &Analysis, edits: &mut Edits, line: usize, column: usize, indent: usize) {
    let text = a.lines[line];
    let Some(prefix) = quote_prefix_len(text, a.quote_depth[line]) else {
        return;
    };
    if !text[prefix..column].bytes().all(|b| b == b' ') {
        return;
    }
    edits.set(
        line,
        format!(
            "{}{}{}",
            &text[..prefix],
            " ".repeat(indent),
            &text[column..]
        ),
    );
}

/// MD005: položky číslovaného seznamu stejně odsazené (nebo zarovnané doprava).
pub(super) fn md005(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for list in a.lists.iter().filter(|l| l.ordered) {
        let Some(first) = list.items.first() else {
            continue;
        };
        let Some(expected) = item_indent(a, first.line, first.column) else {
            continue;
        };
        let end = |item: &super::scan::Item| item.column + item.marker.len();
        let right_aligned = list.items.iter().all(|i| end(i) == end(first));
        if right_aligned {
            continue;
        }
        for item in &list.items {
            if a.verbatim[item.line] {
                continue;
            }
            if item_indent(a, item.line, item.column).is_some_and(|i| i != expected) {
                reindent(a, &mut edits, item.line, item.column, expected);
            }
        }
    }
    edits
}

/// MD007: vnořené odrážky odsazené o `ul_indent` mezer na úroveň.
pub(super) fn md007(a: &Analysis, rules: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for list in a
        .lists
        .iter()
        .filter(|l| !l.ordered && l.parents_unordered && !l.in_footnote)
    {
        let expected = list.nesting * rules.ul_indent;
        for item in &list.items {
            if a.verbatim[item.line] {
                continue;
            }
            if item_indent(a, item.line, item.column).is_some_and(|i| i != expected) {
                reindent(a, &mut edits, item.line, item.column, expected);
            }
        }
    }
    edits
}

/// Vloží prázdný řádek (v citaci `>`) před `line` a za `end`, pokud tam není.
fn surround(a: &Analysis, edits: &mut Edits, line: usize, end: usize) {
    if a.in_comment[line] || line < a.body_line {
        return;
    }
    let blank = |at: usize| a.quote_prefix(at).map(|p| p.trim_end().to_owned());
    if line > a.body_line
        && !a.is_blank(line - 1)
        && let Some(text) = blank(line)
    {
        edits.insert_before(line, text);
    }
    if end + 1 < a.lines.len()
        && !a.is_blank(end + 1)
        && let Some(text) = blank(end)
    {
        edits.insert_after(end, text);
    }
}

/// MD022: prázdný řádek před nadpisem a za ním (ne hned za frontmatterem).
pub(super) fn md022(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for heading in &a.headings {
        surround(a, &mut edits, heading.lines.start, heading.lines.end);
    }
    edits
}

/// MD031: prázdný řádek před ohrazeným blokem kódu a za ním.
pub(super) fn md031(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for fence in &a.fences {
        // Nezavřený blok sahá do konce: za ním nic není.
        let end = fence.close.unwrap_or(a.lines.len());
        surround(a, &mut edits, fence.open, end);
    }
    edits
}

/// MD032: prázdný řádek před seznamem a za ním (jen seznamy, které nejsou vnořené).
pub(super) fn md032(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for list in a.lists.iter().filter(|l| l.nesting == 0) {
        surround(a, &mut edits, list.start_line, list.end_line);
    }
    edits
}

/// MD058: prázdný řádek před tabulkou a za ní.
pub(super) fn md058(a: &Analysis, _: &LintRules) -> Edits {
    let mut edits = Edits::default();
    for table in &a.tables {
        // Vzorce `<!-- TBLFM: … -->` musí být hned pod tabulkou (Advanced Tables, Samar).
        let formulas = a
            .lines
            .get(table.end + 1)
            .is_some_and(|l| l.trim_start().starts_with("<!-- TBLFM:"));
        let end = if formulas { a.lines.len() } else { table.end };
        surround(a, &mut edits, table.start, end);
    }
    edits
}

/// MD047: soubor končí právě jedním koncem řádku; prázdné řádky na konci (mimo kód) zmizí.
pub(super) fn md047(source: &mut Source, map: &mut [usize]) {
    let text = source.text();
    let analysis = Analysis::new(&text);
    while let Some(last) = source.lines.len().checked_sub(1) {
        let blank = source.lines[last].trim().is_empty();
        if !blank || analysis.verbatim.get(last).copied().unwrap_or(false) {
            break;
        }
        source.lines.pop();
    }
    source.final_newline = true;
    let last = source.lines.len().saturating_sub(1);
    map.iter_mut().for_each(|line| *line = (*line).min(last));
}
