//! Čisté funkce hranice: argumenty a výsledky v typech Rustu ([`crate::dto`]), bez JNI.
//! Exporty v [`crate::exports`] je jen obalí; testy volají tyto funkce přímo.
//!
//! Rozdělení odpovídá oddílům interního dokumentu FFI.

pub mod attachments;
pub mod caldav;
pub mod dashboard;
pub mod editor;
pub mod graph;
pub mod links;
pub mod maintenance;
pub mod modules;
pub mod notes;
pub mod reading;
pub mod render;
pub mod search;
pub mod settings;
pub mod sync;
pub mod tasks;
pub mod templates;
pub mod vault;
