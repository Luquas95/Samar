//! Widget editoru: sazba přes cosmic-text, zalamování řádků, scroll, výběr, schránka a IME.
//!
//! Model textu žije v `samar-editor`; tady je stav sazby ([`EditorState`]) a widget, který ho
//! kreslí a překládá vstup na [`Action`].

mod diagram_cache;
mod embeds;
mod gutter;
mod images;
mod links;
mod math_cache;
mod remote;
pub(crate) mod state;
mod syntax;
mod tiles;
mod touch;
mod widget;

pub(crate) use diagram_cache::Diagram;
pub use embeds::{
    CYCLE_WARNING, ChainLink, EmbedKey, EmbedQuery, Embedded, display_lines, drop_leading_title,
    is_cycle,
};
pub use gutter::line_numbers;
pub use images::ImageLoader;
pub use links::{ContextRequest, HoverLink, LinkRequest};
pub use remote::{configure as configure_remote_images, default_dir as remote_images_dir};
pub use state::{Action, EditorState, Motion, ScriptHit, TabState, TaskRequest, TaskSettings};
pub(crate) use syntax::{ScriptResults, ScriptView};
pub use syntax::{SyntaxColors, TokenColors};
pub use tiles::{configure as configure_tiles, default_dir as tiles_dir};
pub use widget::{Colors, editor, inactive_editor};
pub(crate) use widget::{KeyEdit, Shortcut, key_edit, typed};

#[cfg(test)]
mod tests;
