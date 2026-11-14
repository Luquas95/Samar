//! Blok skriptu ` ```samar-js ` v Live Preview a ve čtení (ADR 0029).
//!
//! Jako bloky `toc` a `tasks`: úvodní ohrada si rezervuje výšku výstupu, kód a závěrečná ohrada
//! se sbalí a výstup kreslí widget. Skript ale neběží tady: editor jen sbírá zdroje bloků
//! ([`Styler::script_sources`]) a aplikace mu vrátí vykreslené výsledky (`Env::scripts`).
//! Dokud výsledek nepřijde, ukazuje blok „Počítám…“.

use std::collections::BTreeMap;

use iced::advanced::graphics::text::cosmic_text::Buffer;
use samar_md::LineBlock;

use super::super::state::Tone;
use super::{Env, Styler};

/// Jazyk bloku skriptu.
pub(crate) const SCRIPT_LANGUAGE: &str = "samar-js";

/// Řádek vykresleného výstupu skriptu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScriptRow {
    Text(String),
    /// Chyba skriptu (řádek a zpráva).
    Error(String),
    /// Tlumená poznámka (výpočet běží, prázdný výstup).
    Note(String),
}

impl ScriptRow {
    pub fn tone(&self) -> Tone {
        match self {
            Self::Text(_) => Tone::Normal,
            Self::Error(_) => Tone::Error,
            Self::Note(_) => Tone::Muted,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Error(text) | Self::Note(text) => text,
        }
    }
}

/// Vykreslený výstup bloku skriptu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScriptView {
    pub rows: Vec<ScriptRow>,
}

impl ScriptView {
    /// Výstup, na který se čeká.
    pub fn pending() -> Self {
        Self {
            rows: vec![ScriptRow::Note("Počítám…".to_owned())],
        }
    }

    /// Výška výstupu v pixelech (aspoň jeden řádek).
    pub fn height(&self, text_height: f32) -> f32 {
        self.rows.len().max(1) as f32 * text_height
    }
}

/// Výsledky skriptů podle zdroje bloku.
pub(crate) type ScriptResults = BTreeMap<String, ScriptView>;

impl Styler {
    fn is_script_open(&self, line: usize) -> bool {
        self.marks.get(line).is_some_and(|marks| {
            marks.block == Some(LineBlock::FenceOpen)
                && marks.code_language.as_deref() == Some(SCRIPT_LANGUAGE)
        })
    }

    /// Výstup bloku skriptu s úvodní ohradou na řádku `line`.
    pub(crate) fn script_block(&self, line: usize) -> Option<&ScriptView> {
        self.script_blocks.get(&line).map(|(_, view)| view)
    }

    /// Patří řádek do bloku skriptu (kód a závěrečná ohrada)?
    pub(super) fn in_script_block(&self, line: usize) -> bool {
        self.extent(line)
            .is_some_and(|extent| self.script_blocks.contains_key(extent.start()))
    }

    /// Zdroje vykreslovaných bloků skriptů s řádkem úvodní ohrady.
    pub(crate) fn script_sources(&self) -> impl Iterator<Item = (usize, &str)> {
        self.script_blocks
            .iter()
            .map(|(line, (source, _))| (*line, source.as_str()))
    }

    /// Najde bloky skriptů, převezme jejich výsledky z `env.scripts` a přestyluje změněné.
    /// Ve zdrojovém režimu a s vypnutým modulem se bloky nevykreslují.
    pub(crate) fn refresh_script_blocks(&mut self, buffer: &mut Buffer, env: &Env) -> bool {
        let opens: Vec<usize> = if self.is_rendering() && env.blocks.contains(SCRIPT_LANGUAGE) {
            (0..self.marks.len())
                .filter(|line| self.is_script_open(*line))
                .collect()
        } else {
            Vec::new()
        };
        if opens.is_empty() && self.script_blocks.is_empty() {
            return false;
        }
        let mut fresh = BTreeMap::new();
        for open in opens {
            let end = self.extent(open).map_or(open, |extent| *extent.end());
            let source: Vec<String> = (open + 1..=end)
                .filter(|line| self.marks[*line].block == Some(LineBlock::Code))
                .filter_map(|line| buffer.lines.get(line).map(|l| l.text().to_owned()))
                .collect();
            let source = source.join("\n");
            let view = env
                .scripts
                .get(&source)
                .cloned()
                .unwrap_or_else(ScriptView::pending);
            fresh.insert(open, (source, view));
        }
        if fresh == self.script_blocks {
            return false;
        }
        let mut lines: Vec<usize> = self
            .script_blocks
            .keys()
            .chain(fresh.keys())
            .flat_map(|open| {
                let end = self.extent(*open).map_or(*open, |extent| *extent.end());
                *open..=end
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        self.script_blocks = fresh;
        for line in lines {
            if line < buffer.lines.len() && line < self.marks.len() {
                self.apply(buffer, env, line);
            }
        }
        true
    }
}
