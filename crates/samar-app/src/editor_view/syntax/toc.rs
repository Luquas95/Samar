//! Blok obsahu ` ```toc ` v Live Preview a ve čtení a nadpisy poznámky pro osnovu.
//!
//! Blok se vykreslí jako seznam nadpisů poznámky: úvodní ohrada si rezervuje výšku seznamu,
//! řádky bloku a závěrečná ohrada se sbalí. Položky kreslí widget (`Decor::TocEntry`) a klik
//! na položku přesune kurzor na nadpis. Seznam se přepočítá po každé změně textu, protože
//! nadpis se může změnit kdekoli v poznámce.

use iced::advanced::graphics::text::cosmic_text::Buffer;
use samar_md::{LineBlock, TocItem, TocOptions, toc_items};

use super::{Env, Styler};

/// Vykreslený obsah: titulek a položky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Toc {
    pub title: Option<String>,
    pub items: Vec<TocItem>,
}

impl Toc {
    /// Počet řádků textu, které seznam zabírá (aspoň jeden, i bez nadpisů).
    pub fn rows(&self) -> usize {
        usize::from(self.title.is_some()) + self.items.len().max(1)
    }
}

impl Styler {
    /// Nadpisy poznámky: řádek, úroveň a text bez značek (jak ho ukáže Live Preview).
    pub fn headings(&self, buffer: &Buffer) -> Vec<(usize, u8, String)> {
        self.marks
            .iter()
            .enumerate()
            .filter_map(|(line, marks)| {
                let level = marks.heading?;
                let text = buffer.lines.get(line)?.text();
                let mut shown = String::with_capacity(text.len());
                let mut at = 0;
                for range in &marks.hidden {
                    if range.start >= at && range.end <= text.len() {
                        shown.push_str(&text[at..range.start]);
                        at = range.end;
                    }
                }
                shown.push_str(&text[at..]);
                Some((line, level, shown.trim().to_owned()))
            })
            .collect()
    }

    /// Je řádek úvodní ohradou bloku `toc`?
    fn is_toc_open(&self, line: usize) -> bool {
        self.marks.get(line).is_some_and(|marks| {
            marks.block == Some(LineBlock::FenceOpen)
                && marks.code_language.as_deref() == Some("toc")
        })
    }

    /// Obsah bloku `toc`, jehož úvodní ohrada je na řádku `line`.
    pub(crate) fn toc(&self, line: usize) -> Option<&Toc> {
        self.tocs.get(&line)
    }

    /// Patří řádek do bloku `toc` (řádky s volbami a závěrečná ohrada)?
    pub(super) fn in_toc(&self, line: usize) -> bool {
        self.extent(line)
            .is_some_and(|extent| self.tocs.contains_key(extent.start()))
    }

    /// Přepočítá obsah bloků `toc` a přestyluje ty, které se změnily.
    pub(super) fn refresh_tocs(&mut self, buffer: &mut Buffer, env: &Env) {
        // Vypnutý modul obsahu: blok `toc` je obyčejný kód.
        let opens: Vec<usize> = if env.blocks.contains("toc") {
            (0..self.marks.len())
                .filter(|line| self.is_toc_open(*line))
                .collect()
        } else {
            Vec::new()
        };
        if opens.is_empty() && self.tocs.is_empty() {
            return;
        }
        let headings = self.headings(buffer);
        let mut fresh = std::collections::BTreeMap::new();
        for open in opens {
            let end = self.extent(open).map_or(open, |extent| *extent.end());
            let options = TocOptions::parse(
                (open + 1..=end)
                    .filter(|line| self.marks[*line].block == Some(LineBlock::Code))
                    .filter_map(|line| buffer.lines.get(line).map(|l| l.text())),
            );
            let items = toc_items(&headings, &options);
            fresh.insert(
                open,
                Toc {
                    title: options.title,
                    items,
                },
            );
        }
        if fresh == self.tocs {
            return;
        }
        let mut lines: Vec<usize> = self
            .tocs
            .keys()
            .chain(fresh.keys())
            .flat_map(|open| {
                let end = self.extent(*open).map_or(*open, |extent| *extent.end());
                *open..=end
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        self.tocs = fresh;
        for line in lines {
            if line < buffer.lines.len() && line < self.marks.len() {
                self.apply(buffer, env, line);
            }
        }
    }
}
