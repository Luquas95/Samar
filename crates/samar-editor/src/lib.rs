//! Model editoru: rope buffer, kurzory a více kurzorů, undo/redo, pohyby, řádkové příkazy,
//! chytré psaní Markdownu a hledání s nahrazováním.
//!
//! Crate je oddělený od UI (ADR 0005): zná jen text a výběr. Sazbu, kreslení, dekorace Live
//! Preview, IME a vstup z myši a klávesnice řeší widget v `samar-app` (`editor_view`), který
//! model synchronizuje přes [`LineEdit`].
//!
//! Všechny pozice jsou indexy znaků (Unicode scalar values) v celém dokumentu, řádky se dělí
//! jen podle `\n`.

mod buffer;
mod editor;
mod history;
mod motion;
mod search;
mod selection;

pub use buffer::{Buffer, Position};
pub use editor::{Editor, LineEdit, ListKind, looks_like_url};
pub use motion::Movement;
pub use search::{Search, SearchError, SearchOptions};
pub use selection::Selection;

#[cfg(test)]
mod tests;
