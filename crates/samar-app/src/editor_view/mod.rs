//! Widget editoru: sazba přes cosmic-text, zalamování řádků, scroll, výběr, schránka a IME.
//!
//! Model textu žije v `samar-editor`; tady je stav sazby ([`EditorState`]) a widget, který ho
//! kreslí a překládá vstup na [`Action`].

mod images;
mod links;
pub(crate) mod state;
mod syntax;
mod widget;

pub use images::ImageLoader;
pub use links::LinkRequest;
pub use state::{Action, EditorState};
pub use syntax::SyntaxColors;
pub use widget::{Colors, editor};

#[cfg(test)]
mod tests;
