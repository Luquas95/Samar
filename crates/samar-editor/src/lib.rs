//! Model editoru: rope buffer, kurzory, undo/redo, IME a dekorace pro Live Preview.
//!
//! Crate je oddělený od UI (ADR 0005): zná jen text a výběr. Sazbu, kreslení a vstup z myši
//! a klávesnice řeší widget v `samar-app`, který model synchronizuje přes [`LineEdit`].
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
