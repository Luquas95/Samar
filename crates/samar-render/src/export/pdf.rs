//! Poznámka jako PDF. Tři kroky, každý ve vlastním souboru:
//!
//! 1. `tree`: události `pulldown-cmark` → strom bloků se styly a vysázenými vzorci;
//! 2. `flow` (a `table`, `text`): strom → stránky s umístěnými prvky, řádky láme `parley`;
//! 3. `draw`: stránky → PDF přes `krilla`, i se značkami pro čtečky a osnovou z nadpisů.
//!
//! Písma jsou jen přibalená (`fonts`), systémová se nehledají. Obrázky SVG a diagramy se vkládají
//! jako křivky vlastním převodem (`vector`), protože `krilla-svg` stojí na neudržovaném
//! `ttf-parser` (#327); co převod neumí, vloží se jako rastr (`picture`).

mod draw;
mod flow;
mod fonts;
mod picture;
mod table;
mod text;
mod tree;
mod vector;

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{ExportError, Images};

/// Barva RGB.
type Rgb = [u8; 3];

/// Vysází poznámku do PDF.
pub fn to_pdf(markdown: &str, title: &str, images: Images<'_>) -> Result<Vec<u8>, ExportError> {
    // Panika v knihovně nad nečekaným vstupem nesmí shodit aplikaci: je z ní obyčejná chyba.
    catch_unwind(AssertUnwindSafe(|| {
        let note = tree::build(markdown, images);
        let pages = flow::lay_out(&note)?;
        draw::pdf(&pages, &note, title)
    }))
    .unwrap_or_else(|_| Err(ExportError("sazba PDF selhala".to_owned())))
}

#[cfg(test)]
mod tests;
