//! Synchronizace úkolů s kalendářovou službou přes CalDAV: úkol s termínem je ve službě položka
//! `VTODO`. Zdrojem pravdy zůstávají poznámky; vazba úkolu na položku se drží mimo jejich text.

pub mod client;
pub mod ical;
pub mod item;
pub mod sync;

pub use ical::Todo;
pub use item::{Item, State};
