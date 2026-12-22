//! SQLite index vaultu: soubory, odkazy, backlinky, tagy, úkoly, frontmatter a fulltext (FTS5).
//!
//! Index je jen cache (ADR 0004): zdrojem pravdy jsou `.md` soubory, index jde kdykoli smazat
//! a sestavit znovu. Synchronizace je inkrementální (mtime + velikost) a paralelní (rayon);
//! [`Indexer`] ji spouští na pozadí, aby neblokovala UI.

mod error;
mod index;
mod indexer;
mod links;
mod query;
mod rename;
mod resolve;
mod schema;

pub use error::IndexError;
pub use index::{Index, IndexOptions, MAX_NOTE_BYTES, Progress, SyncReport};
pub use indexer::{Answer, IndexEvent, Indexer, Lookup};
pub use links::{BlockSuggestion, Excerpt, Mention, NoteSuggestion, OutgoingLink, Outline};
pub use query::{Backlink, IndexedTask, PageInfo, RecentNote, SearchHit, TagCount};
pub use rename::{
    BulkPlan, FileChange, RenameReport, apply_plan, plan_edit_notes, plan_merge, plan_rename,
    plan_rename_tag, plan_retarget, rename_tag, rename_with_links, retarget_links, revert_plan,
};
