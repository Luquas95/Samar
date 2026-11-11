//! Tabulky GFM: rozbor řádků pro editor, formátování a úpravy ve stylu pluginu Advanced Tables,
//! vzorce (`<!-- TBLFM: … -->`) a převod tabulky ze schránky (Excel, Sheets, LibreOffice).
//!
//! Tabulka je záhlaví, oddělovací řádek (`| --- | :-: |`) a řádky těla, každý řádek je řádek
//! textu. Rozbor jednoho řádku ([`table_line`]) nezná sousedy; zda řádky tvoří tabulku, určí
//! editor podle sousedních řádků (záhlaví a oddělovač musí mít stejný počet buněk).
//! Úpravy ([`edit_table`]) jsou čisté funkce nad textem řádků tabulky: vrátí nové řádky
//! (zarovnané pro neproporcionální písmo) a místo kurzoru.

mod formula;
#[cfg(test)]
mod tests;

use std::ops::Range;

use unicode_width::UnicodeWidthStr;

pub use formula::{FormulaError, evaluate_formulas, formula_line};

/// Zarovnání sloupce podle dvojteček v oddělovacím řádku.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// `---`
    #[default]
    None,
    /// `:--`
    Left,
    /// `:-:`
    Center,
    /// `--:`
    Right,
}

/// Buňka řádku: celý úsek mezi svislicemi a obsah bez okolních mezer (bajty v řádku).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub raw: Range<usize>,
    pub content: Range<usize>,
}

/// Řádek, který může patřit do tabulky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableLine {
    /// Bajtové pozice oddělovačů `|` (bez escapovaných `\|`).
    pub pipes: Vec<usize>,
    pub cells: Vec<Cell>,
    /// Bajtové pozice zpětných lomítek, která escapují svislici (`\|`); ve vykreslené tabulce
    /// se skryjí.
    pub escapes: Vec<usize>,
    /// Zarovnání sloupců, je-li to oddělovací řádek.
    pub delimiter: Option<Vec<Align>>,
}

impl TableLine {
    pub fn is_delimiter(&self) -> bool {
        self.delimiter.is_some()
    }
}

/// Bajtové pozice svislic, které oddělují buňky. Escapovaná `\|` buňku neodděluje a stejně tak
/// svislice aliasu ve wikilinku `[[cíl|alias]]` (GFM by ji brala jako oddělovač, ale v tabulce
/// je zápis bez escapování jen omyl). Vrací i pozice lomítek před escapovanou svislicí.
fn separators(line: &str) -> (Vec<usize>, Vec<usize>) {
    let bytes = line.as_bytes();
    let mut pipes = Vec::new();
    let mut escapes = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                if bytes.get(i + 1) == Some(&b'|') {
                    escapes.push(i);
                }
                i += 2;
            }
            b'[' if bytes.get(i + 1) == Some(&b'[') => {
                i = line[i..].find("]]").map_or(i + 2, |end| i + end + 2);
            }
            b'|' => {
                pipes.push(i);
                i += 1;
            }
            _ => i += 1,
        }
    }
    (pipes, escapes)
}

/// Obsah úseku bez okolních mezer; u prázdného úseku místo za první mezerou.
fn trimmed(line: &str, raw: Range<usize>) -> Range<usize> {
    let text = &line[raw.clone()];
    let start = raw.start + (text.len() - text.trim_start().len());
    let end = raw.start + text.trim_end().len();
    if start >= end {
        let at = (raw.start + 1).min(raw.end);
        return at..at;
    }
    start..end
}

/// Zarovnání buňky oddělovacího řádku (`:?-+:?`), jinak `None`.
fn delimiter_cell(text: &str) -> Option<Align> {
    let left = text.starts_with(':');
    let right = text.len() > 1 && text.ends_with(':');
    let dashes = text
        .get(usize::from(left)..text.len() - usize::from(right))
        .unwrap_or("");
    if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
        return None;
    }
    Some(match (left, right) {
        (true, true) => Align::Center,
        (true, false) => Align::Left,
        (false, true) => Align::Right,
        (false, false) => Align::None,
    })
}

/// Rozbor řádku, který může být řádkem tabulky: má aspoň jednu neescapovanou svislici a není
/// odsazený jako kód, citace ani nadpis.
pub fn table_line(line: &str) -> Option<TableLine> {
    let trimmed_start = line.trim_start();
    let indent = line.len() - trimmed_start.len();
    if indent >= 4 || trimmed_start.is_empty() || trimmed_start.starts_with('>') {
        return None;
    }
    let (pipes, escapes) = separators(line);
    let first = *pipes.first()?;
    let end = line.trim_end().len();
    let leading = first == indent;
    let trailing = pipes.last().is_some_and(|last| last + 1 == end);
    let mut raws = Vec::new();
    let mut start = if leading { first + 1 } else { 0 };
    for &pipe in pipes.iter().skip(usize::from(leading)) {
        raws.push(start..pipe);
        start = pipe + 1;
    }
    if !trailing {
        raws.push(start..line.len());
    } else if pipes.len() == 1 && leading {
        return None;
    }
    let cells: Vec<Cell> = raws
        .into_iter()
        .map(|raw| Cell {
            content: trimmed(line, raw.clone()),
            raw,
        })
        .collect();
    if cells.is_empty() {
        return None;
    }
    let delimiter = cells
        .iter()
        .map(|cell| delimiter_cell(&line[cell.content.clone()]))
        .collect::<Option<Vec<Align>>>();
    Some(TableLine {
        pipes,
        cells,
        escapes,
        delimiter,
    })
}

/// Tabulka jako buňky: první řádek je záhlaví.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Odsazení řádků (nejvýš tři mezery).
    pub indent: String,
    pub aligns: Vec<Align>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// Tabulka z řádků `[záhlaví, oddělovač, tělo…]`; `None`, když to tabulka není.
    pub fn parse(lines: &[&str]) -> Option<Self> {
        let header = table_line(lines.first()?)?;
        let delimiter = table_line(lines.get(1)?)?;
        let aligns = delimiter.delimiter?;
        if aligns.len() != header.cells.len() {
            return None;
        }
        let first = lines[0];
        let indent = first[..first.len() - first.trim_start().len()].to_owned();
        let cells = |line: &str, parsed: TableLine| -> Vec<String> {
            parsed
                .cells
                .into_iter()
                .map(|cell| line[cell.content].to_owned())
                .collect()
        };
        let mut rows = vec![cells(first, header)];
        for line in &lines[2..] {
            let parsed = table_line(line)?;
            rows.push(cells(line, parsed));
        }
        let mut table = Self {
            indent,
            aligns,
            rows,
        };
        table.normalize();
        Some(table)
    }

    /// Počet sloupců.
    pub fn columns(&self) -> usize {
        self.aligns.len()
    }

    /// Doplní řádky a zarovnání na stejný počet sloupců (nejdelší řádek; nic se neztratí).
    fn normalize(&mut self) {
        let columns = self
            .rows
            .iter()
            .map(Vec::len)
            .chain([self.aligns.len(), 1])
            .max()
            .unwrap_or(1);
        self.aligns.resize(columns, Align::None);
        for row in &mut self.rows {
            row.resize(columns, String::new());
        }
    }

    /// Šířky sloupců ve znacích neproporcionálního písma (nejméně 3 kvůli `---`).
    fn widths(&self) -> Vec<usize> {
        (0..self.columns())
            .map(|column| {
                self.rows
                    .iter()
                    .map(|row| row[column].width())
                    .chain([3])
                    .max()
                    .unwrap_or(3)
            })
            .collect()
    }

    /// Zarovnané řádky tabulky: `| a   | b |`, oddělovač podle zarovnání sloupců.
    pub fn to_lines(&self) -> Vec<String> {
        let widths = self.widths();
        let row_line = |row: &[String]| {
            let cells: Vec<String> = row
                .iter()
                .zip(&widths)
                .zip(&self.aligns)
                .map(|((text, width), align)| pad(text, *width, *align))
                .collect();
            format!("{}| {} |", self.indent, cells.join(" | "))
        };
        let delimiter: Vec<String> = widths
            .iter()
            .zip(&self.aligns)
            .map(|(width, align)| {
                let dashes = |count: usize| "-".repeat(count);
                match align {
                    Align::None => dashes(*width),
                    Align::Left => format!(":{}", dashes(width - 1)),
                    Align::Right => format!("{}:", dashes(width - 1)),
                    Align::Center => format!(":{}:", dashes(width - 2)),
                }
            })
            .collect();
        let mut lines = Vec::with_capacity(self.rows.len() + 1);
        lines.push(row_line(&self.rows[0]));
        lines.push(format!("{}| {} |", self.indent, delimiter.join(" | ")));
        lines.extend(self.rows[1..].iter().map(|row| row_line(row)));
        lines
    }

    /// Řádek textu tabulky, na kterém je řádek buněk `row` (oddělovač je řádek 1).
    fn line_of(row: usize) -> usize {
        if row == 0 { 0 } else { row + 1 }
    }
}

/// Doplní text mezerami na šířku `width` podle zarovnání.
fn pad(text: &str, width: usize, align: Align) -> String {
    let free = width.saturating_sub(text.width());
    let (left, right) = match align {
        Align::None | Align::Left => (0, free),
        Align::Right => (free, 0),
        Align::Center => (free / 2, free - free / 2),
    };
    format!("{}{text}{}", " ".repeat(left), " ".repeat(right))
}

/// Úprava tabulky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableOp {
    /// Jen zarovnat.
    Format,
    /// Tab: další buňka (na konci tabulky přibude řádek).
    NextCell,
    /// Shift+Tab: předchozí buňka.
    PreviousCell,
    /// Enter: stejný sloupec v dalším řádku (na konci tabulky přibude řádek).
    NextRow,
    InsertRowAbove,
    InsertRowBelow,
    DeleteRow,
    InsertColumnLeft,
    InsertColumnRight,
    DeleteColumn,
    MoveRowUp,
    MoveRowDown,
    MoveColumnLeft,
    MoveColumnRight,
    /// Zarovnání sloupce s kurzorem.
    Align(Align),
}

/// Výsledek úpravy: nové řádky tabulky a výběr po úpravě (řádek tabulky a bajty v něm;
/// prázdný rozsah je kurzor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableEdit {
    pub lines: Vec<String>,
    pub line: usize,
    pub selection: Range<usize>,
}

/// Kde v buňkách je kurzor: řádek buněk (0 je záhlaví), sloupec a znak v obsahu buňky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    row: usize,
    column: usize,
    offset: usize,
}

/// Buňka pod kurzorem na řádku tabulky `line` (bajt `byte`).
fn spot(lines: &[&str], line: usize, byte: usize) -> Option<Spot> {
    let text = lines.get(line)?;
    let parsed = table_line(text)?;
    let column = parsed
        .cells
        .iter()
        .position(|cell| byte <= cell.raw.end)
        .unwrap_or(parsed.cells.len().saturating_sub(1));
    let content = parsed.cells.get(column)?.content.clone();
    let offset = if line == 1 || byte <= content.start {
        0
    } else {
        text[content.start..byte.min(content.end)].chars().count()
    };
    Some(Spot {
        row: line.saturating_sub(1),
        column,
        offset,
    })
}

/// Výběr v nových řádcích: obsah buňky celý (`select`), nebo kurzor na znaku `offset`.
fn place(
    lines: &[String],
    row: usize,
    column: usize,
    offset: Option<usize>,
) -> (usize, Range<usize>) {
    let line = Table::line_of(row);
    let Some(cell) = lines
        .get(line)
        .and_then(|text| table_line(text))
        .and_then(|parsed| parsed.cells.get(column).cloned())
    else {
        return (line, 0..0);
    };
    let text = &lines[line];
    match offset {
        None => (line, cell.content),
        Some(offset) => {
            let byte = text[cell.content.clone()]
                .char_indices()
                .nth(offset)
                .map_or(cell.content.end, |(index, _)| cell.content.start + index);
            (line, byte..byte)
        }
    }
}

/// Provede úpravu tabulky `lines` (`[záhlaví, oddělovač, tělo…]`) s kurzorem na řádku `line`
/// a bajtu `byte`. `None`, když to tabulka není nebo úprava nedává smysl (smazat záhlaví,
/// jediný sloupec…).
pub fn edit_table(lines: &[&str], line: usize, byte: usize, op: TableOp) -> Option<TableEdit> {
    let mut table = Table::parse(lines)?;
    let here = spot(lines, line, byte)?;
    let columns = table.columns();
    let column = here.column.min(columns - 1);
    let last_row = table.rows.len() - 1;
    let empty_row = |columns: usize| vec![String::new(); columns];
    // Cíl kurzoru: řádek, sloupec a znak (`None` = vybrat obsah buňky).
    let (row, column, offset) = match op {
        TableOp::Format => (here.row, column, Some(here.offset)),
        TableOp::NextCell => {
            if column + 1 < columns {
                (here.row, column + 1, None)
            } else {
                if here.row == last_row {
                    table.rows.push(empty_row(columns));
                }
                (here.row + 1, 0, None)
            }
        }
        TableOp::PreviousCell => match (here.row, column) {
            (0, 0) => (0, 0, None),
            (row, 0) => (row - 1, columns - 1, None),
            (row, column) => (row, column - 1, None),
        },
        TableOp::NextRow => {
            if here.row == last_row {
                table.rows.push(empty_row(columns));
            }
            (here.row + 1, column, Some(usize::MAX))
        }
        TableOp::InsertRowAbove | TableOp::InsertRowBelow => {
            // Nad záhlaví řádek přidat nejde; přibude jako první řádek těla.
            let at = if op == TableOp::InsertRowAbove && here.row > 0 {
                here.row
            } else {
                here.row + 1
            };
            table.rows.insert(at, empty_row(columns));
            (at, column, Some(0))
        }
        TableOp::DeleteRow => {
            if here.row == 0 {
                return None;
            }
            table.rows.remove(here.row);
            (here.row.min(table.rows.len() - 1), column, Some(0))
        }
        TableOp::InsertColumnLeft | TableOp::InsertColumnRight => {
            let at = column + usize::from(op == TableOp::InsertColumnRight);
            table.aligns.insert(at, Align::None);
            for cells in &mut table.rows {
                cells.insert(at, String::new());
            }
            (here.row, at, Some(0))
        }
        TableOp::DeleteColumn => {
            if columns == 1 {
                return None;
            }
            table.aligns.remove(column);
            for cells in &mut table.rows {
                cells.remove(column);
            }
            (here.row, column.min(columns - 2), Some(0))
        }
        TableOp::MoveRowUp => {
            if here.row < 2 {
                return None;
            }
            table.rows.swap(here.row, here.row - 1);
            (here.row - 1, column, Some(here.offset))
        }
        TableOp::MoveRowDown => {
            if here.row == 0 || here.row == last_row {
                return None;
            }
            table.rows.swap(here.row, here.row + 1);
            (here.row + 1, column, Some(here.offset))
        }
        TableOp::MoveColumnLeft | TableOp::MoveColumnRight => {
            let other = if op == TableOp::MoveColumnLeft {
                column.checked_sub(1)?
            } else {
                Some(column + 1).filter(|c| *c < columns)?
            };
            table.aligns.swap(column, other);
            for cells in &mut table.rows {
                cells.swap(column, other);
            }
            (here.row, other, Some(here.offset))
        }
        TableOp::Align(align) => {
            table.aligns[column] = align;
            (here.row, column, Some(here.offset))
        }
    };
    let new_lines = table.to_lines();
    let (line, selection) = place(&new_lines, row, column, offset);
    Some(TableEdit {
        lines: new_lines,
        line,
        selection,
    })
}

/// Prázdná tabulka `columns` × `rows` (bez záhlaví) jako text bez koncového konce řádku.
pub fn new_table(columns: usize, rows: usize) -> String {
    let columns = columns.max(1);
    let table = Table {
        indent: String::new(),
        aligns: vec![Align::None; columns],
        rows: vec![vec![String::new(); columns]; rows + 1],
    };
    table.to_lines().join("\n")
}

/// Text ze schránky jako Markdown tabulka, když je to tabulka z tabulkového procesoru:
/// nejméně dva řádky oddělené tabulátory a všechny se stejným počtem buněk (aspoň dvě).
/// Buňky v uvozovkách smějí obsahovat tabulátor, konec řádku (`<br>`) a `""`.
/// První řádek je záhlaví.
pub fn table_from_clipboard(text: &str) -> Option<String> {
    let rows = split_tsv(text)?;
    if rows.len() < 2 {
        return None;
    }
    let columns = rows[0].len();
    if columns < 2 || rows.iter().any(|row| row.len() != columns) {
        return None;
    }
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| {
                    cell.trim()
                        .replace('|', "\\|")
                        .replace("\r\n", "<br>")
                        .replace('\n', "<br>")
                })
                .collect()
        })
        .collect();
    let table = Table {
        indent: String::new(),
        aligns: vec![Align::None; columns],
        rows,
    };
    Some(table.to_lines().join("\n"))
}

/// Rozdělí text na řádky a buňky jako TSV z tabulkového procesoru. Koncový prázdný řádek se
/// zahodí. `None`, když text není ukončený (neuzavřená uvozovka).
fn split_tsv(text: &str) -> Option<Vec<Vec<String>>> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut at_cell_start = true;
    while let Some(c) = chars.next() {
        match c {
            '"' if at_cell_start => {
                // Buňka v uvozovkách: do další osamocené uvozovky.
                loop {
                    match chars.next()? {
                        '"' if chars.peek() == Some(&'"') => {
                            chars.next();
                            cell.push('"');
                        }
                        '"' => break,
                        other => cell.push(other),
                    }
                }
                at_cell_start = false;
            }
            '\t' => {
                row.push(std::mem::take(&mut cell));
                at_cell_start = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                at_cell_start = true;
            }
            other => {
                cell.push(other);
                at_cell_start = false;
            }
        }
    }
    row.push(cell);
    rows.push(row);
    Some(rows)
}
