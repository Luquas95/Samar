//! Tabulky v Live Preview a ve čtení: které řádky tabulku tvoří a zarovnání sloupců.
//!
//! Řádky tabulky zůstávají v sazbě jako text (formátování, odkazy i výběr v buňkách fungují),
//! jen svislice jsou průhledné a mezery kolem obsahu buněk mají nulovou šířku. Sloupce se
//! zarovnají dvěma průchody: nejdřív se řádky vysází bez mezer a změří se šířka obsahu každé
//! buňky, pak dostane každá svislice mezeru za sebou (`letter_spacing`) tak, aby další buňka
//! začínala na hranici svého sloupce (podle zarovnání vlevo, na střed nebo vpravo). Mřížku
//! kreslí widget podle [`TableGeometry`].

use std::ops::{Range, RangeInclusive};

use iced::advanced::graphics::text::cosmic_text::{Buffer, FontSystem, LayoutLine, Wrap};
use samar_md::{Align, TableLine};

use super::{Env, Styler};

/// Vnitřní okraj buňky vlevo a vpravo (násobek velikosti písma).
const CELL_PAD: f32 = 0.6;

/// Čím je řádek v tabulce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TablePart {
    Header,
    Delimiter,
    Body,
    /// Řádek se vzorci `<!-- TBLFM: … -->` pod tabulkou.
    Formula,
}

/// Zarovnaná tabulka: svislé hranice sloupců v pixelech od levého okraje (první je 0).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TableGeometry {
    pub borders: Vec<f32>,
}

impl Styler {
    /// Řádek tabulky; s vypnutým modulem Tabulky žádný (řádek je prostý text).
    fn table_row(&self, line: usize) -> Option<&TableLine> {
        if self.tables_off {
            return None;
        }
        self.marks.get(line)?.table.as_ref()
    }

    fn is_formula(&self, line: usize) -> bool {
        if self.tables_off {
            return false;
        }
        self.marks
            .get(line)
            .is_some_and(|marks| marks.table_formula)
    }

    /// Souvislý úsek řádků se svislicemi (a vzorci pod nimi) kolem `line`; prázdný, když
    /// `line` takový řádek není.
    pub(super) fn table_run(&self, line: usize) -> Range<usize> {
        let member = |index: usize| self.table_row(index).is_some() || self.is_formula(index);
        if !member(line) {
            return line..line;
        }
        let mut start = line;
        while start > 0 && member(start - 1) {
            start -= 1;
        }
        let mut end = line;
        while member(end + 1) {
            end += 1;
        }
        start..end + 1
    }

    /// Řádky tabulky, do které `line` patří: od záhlaví po poslední řádek těla, včetně řádků
    /// se vzorci hned pod ní. Tabulku tvoří záhlaví a pod ním oddělovač se stejným počtem buněk.
    pub(crate) fn table_extent(&self, line: usize) -> Option<RangeInclusive<usize>> {
        let mut probe = line;
        while self.is_formula(probe) {
            probe = probe.checked_sub(1)?;
        }
        self.table_row(probe)?;
        let mut start = probe;
        while start > 0 && self.table_row(start - 1).is_some() {
            start -= 1;
        }
        let mut end = probe;
        while self.table_row(end + 1).is_some() {
            end += 1;
        }
        let header = (start..end).find(|index| {
            match (self.table_row(*index), self.table_row(index + 1)) {
                (Some(header), Some(delimiter)) => {
                    delimiter.is_delimiter() && delimiter.cells.len() == header.cells.len()
                }
                _ => false,
            }
        })?;
        if probe < header {
            return None;
        }
        let mut last = end;
        while self.is_formula(last + 1) {
            last += 1;
        }
        Some(header..=last)
    }

    /// Řádek záhlaví tabulky, do které `line` patří, a co je `line` v ní.
    pub(crate) fn table_part(&self, line: usize) -> Option<(usize, TablePart)> {
        let extent = self.table_extent(line)?;
        let header = *extent.start();
        let part = if line == header {
            TablePart::Header
        } else if line == header + 1 {
            TablePart::Delimiter
        } else if self.table_row(line).is_some() {
            TablePart::Body
        } else {
            TablePart::Formula
        };
        Some((header, part))
    }

    /// Zarovnání vykreslené tabulky se záhlavím na řádku `header`.
    pub(crate) fn table_geometry(&self, header: usize) -> Option<&TableGeometry> {
        self.tables.get(&header)
    }

    /// Zarovná tabulky, jejichž řádky se od posledního volání změnily. Vrací `true`, když se
    /// změnila sazba.
    pub fn align_tables(&mut self, buffer: &mut Buffer, fs: &mut FontSystem, env: &Env) -> bool {
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        if self.colors.is_none() {
            return false;
        }
        let mut changed = false;
        for header in pending {
            changed |= self.align_table(buffer, fs, env, header);
        }
        // Řádky zarovnaných tabulek se znovu nastylovaly a samy se zapsaly mezi čekající.
        self.pending.borrow_mut().clear();
        // Inline vzorce se zarovnávají po tabulkách, aby znaly konečnou sazbu řádků.
        changed |= self.align_math(buffer, fs, env);
        changed
    }

    fn align_table(
        &mut self,
        buffer: &mut Buffer,
        fs: &mut FontSystem,
        env: &Env,
        header: usize,
    ) -> bool {
        let Some(extent) = self
            .table_extent(header)
            .filter(|extent| *extent.start() == header)
        else {
            self.tables.remove(&header);
            return false;
        };
        let rows: Vec<usize> = extent
            .filter(|line| *line != header + 1 && self.table_row(*line).is_some())
            .filter(|line| *line < buffer.lines.len())
            .collect();
        if !self.rendered(header) {
            // Tabulka ukazuje zdroj; zarovnání se zahodí.
            self.tables.remove(&header);
            let mut had = false;
            for line in &rows {
                had |= self.spacing.remove(line).is_some();
                had |= self.align_math_line(buffer, fs, env, *line);
            }
            return had;
        }

        // 1. Sazba bez mezer (obrázky v buňkách už na své šířce) a změření obsahu buněk.
        for line in &rows {
            self.spacing.remove(line);
            if !self.align_math_line(buffer, fs, env, *line) {
                self.apply(buffer, env, *line);
            }
        }
        let mut widths: Vec<f32> = Vec::new();
        let mut measured: Vec<(usize, Vec<(f32, f32)>)> = Vec::new();
        let mut fits = true;
        for &line in &rows {
            let Some(row) = self.table_row(line).cloned() else {
                continue;
            };
            let Some(cells) = measure(buffer, fs, line, &row, env.scroll_blocks) else {
                fits = false;
                break;
            };
            for (column, (_, width)) in cells.iter().enumerate() {
                if widths.len() <= column {
                    widths.push(0.0);
                }
                widths[column] = widths[column].max(*width);
            }
            measured.push((line, cells));
        }
        let pad = env.size * CELL_PAD;
        let mut borders = vec![0.0];
        for width in &widths {
            let last = borders.last().copied().unwrap_or(0.0);
            borders.push(last + width + 2.0 * pad);
        }
        let total = borders.last().copied().unwrap_or(0.0);
        if !fits || (!env.scroll_blocks && total > env.view.width - 2.0) {
            // Nevejde se (a nedá se posouvat): svislice zůstanou vidět a nic se nezarovná.
            for line in &rows {
                self.spacing.insert(*line, None);
                self.apply(buffer, env, *line);
            }
            self.tables.remove(&header);
            return true;
        }

        // 2. Mezery za svislicemi podle šířek sloupců a zarovnání.
        let aligns: Vec<Align> = self
            .table_row(header + 1)
            .and_then(|delimiter| delimiter.delimiter.clone())
            .unwrap_or_default();
        for (line, cells) in measured {
            let Some(row) = self.table_row(line) else {
                continue;
            };
            let mut spacing = vec![0.0; row.pipes.len()];
            let mut shifted = 0.0;
            for (column, (left, width)) in cells.iter().enumerate() {
                let free = widths[column] - width;
                let fill = match aligns.get(column) {
                    Some(Align::Center) => free / 2.0,
                    Some(Align::Right) => free,
                    _ => 0.0,
                };
                let wanted = borders[column] + pad + fill;
                let start = row.cells[column].raw.start;
                // Buňka bez svislice před sebou (řádek bez úvodní `|`) se posunout nedá.
                if let Some(pipe) = row.pipes.iter().position(|pipe| pipe + 1 == start) {
                    let extra = wanted - (left + shifted);
                    spacing[pipe] = extra / env.size;
                    shifted += extra;
                }
            }
            self.spacing.insert(line, Some(spacing));
            self.apply(buffer, env, line);
        }
        self.tables.insert(header, TableGeometry { borders });
        true
    }
}

/// Levý okraj obsahu a jeho šířka pro každou buňku řádku `line` vysázeného bez mezer;
/// `None`, když se řádek zalomil (tabulka je širší než editor).
fn measure(
    buffer: &mut Buffer,
    fs: &mut FontSystem,
    line: usize,
    row: &TableLine,
    unwrapped: bool,
) -> Option<Vec<(f32, f32)>> {
    // Posouvaná tabulka se měří bez zalamování, jak se pak i vysází (ADR 0053).
    let layout = if unwrapped {
        unwrapped_layout(buffer, fs, line)?
    } else {
        buffer.line_layout(fs, line)?
    };
    if layout.len() != 1 {
        return None;
    }
    let glyphs = &layout[0].glyphs;
    let line_end = glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
    let pipe = |byte: usize| {
        glyphs
            .iter()
            .find(|g| g.start == byte)
            .map(|g| (g.x, g.x + g.w))
    };
    Some(
        row.cells
            .iter()
            .map(|cell| {
                let left = cell
                    .raw
                    .start
                    .checked_sub(1)
                    .filter(|before| row.pipes.contains(before))
                    .and_then(pipe)
                    .map_or(0.0, |(_, end)| end);
                let right = if row.pipes.contains(&cell.raw.end) {
                    pipe(cell.raw.end).map_or(line_end, |(x, _)| x)
                } else {
                    line_end
                };
                (left, (right - left).max(0.0))
            })
            .collect(),
    )
}

/// Rozloží řádek bez omezení šířky a bez zalamování. Rozložení zůstane v mezipaměti řádku,
/// dokud se řádek nezmění nebo se nezmění šířka sazby (ADR 0053).
pub(crate) fn unwrapped_layout<'a>(
    buffer: &'a mut Buffer,
    fs: &mut FontSystem,
    line: usize,
) -> Option<&'a [LayoutLine]> {
    let size = buffer.metrics().font_size;
    let tab = buffer.tab_width();
    let line = buffer.lines.get_mut(line)?;
    if line.layout_opt().is_some_and(|layout| layout.len() > 1) {
        line.reset_layout();
    }
    Some(line.layout(fs, size, None, Wrap::None, None, tab))
}
