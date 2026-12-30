//! Vault, souborové operace, watcher, frontmatter a konfigurace.
//!
//! Zdrojem pravdy jsou `.md` soubory na disku (ADR 0004). Tento crate nezná žádné UI: stará se
//! o otevření vaultu, bezpečné čtení a zápis poznámek, sledování změn z jiných programů,
//! detekci konfliktů a seznam nedávných vaultů.

mod atomic;
pub mod attachments;
mod autosave;
pub mod collate;
pub mod dashboard;
pub mod date;
pub mod deleted;
mod document;
mod emoji;
mod error;
mod file_watch;
mod fileops;
mod fuzzy;
mod glob;
pub mod history;
pub mod import;
mod keymap;
mod module;
pub mod obsidian;
pub mod onboarding;
mod path_list;
mod plural;
mod property_types;
mod recent;
pub mod rescue;
mod session;
pub mod settings;
pub mod sync_connections;
mod templates;
mod text_format;
mod timelog;
pub mod tips;
mod tree;
mod tree_style;
mod vault;
mod vault_config;
mod watch;

pub use atomic::write_atomic;
pub use autosave::Autosave;
pub use collate::{compare_names, compare_paths};
pub use document::DocumentKind;
pub use emoji::{EmojiHit, search_emoji};
pub use error::{VaultError, io_message, io_text};
pub use file_watch::{FileWatcher, watch_files};
pub use fileops::DeleteMode;
pub use fuzzy::{Match, fold_text, fuzzy_match, rank};
pub use keymap::{Keymap, Shortcut};
pub use module::{
    BUILTIN as BUILTIN_MODULES, Builtin, CommandSpec, Manifest, Module, ModuleCtx, ModuleEvent,
    ModuleGroup, Registry, Toggle, builtin_manifest, ids as module_ids, manifest_registry,
};
pub use path_list::PathList;
pub use plural::{plural, plural_form};
pub use property_types::PropertyTypes;
pub use recent::{
    KeyringLeftover, PanelWidths, PropertyDraft, RecentVaults, ServerContact, UiState, VaultLayout,
    WindowPlace,
};
pub use session::{Conflict, ContentHash, External, NoteSession, SaveError};
pub use templates::{TemplateError, read_template, template_names};
pub use text_format::{TextFormat, normalized};
pub use timelog::{
    TIMELOG_FILE, TaskTime, TimeEntry, TimeLog, WeekSummary, format_duration, weekday_index,
};
pub use tree::{SortMode, TreeEntry};
pub use tree_style::TreeStyle;
pub use vault::Vault;
pub use vault_config::{
    EditorMode, ExtensionSettings, FolderNotes, LinterSettings, LinterValue, MODE_PROPERTY,
    NewNoteLocation, Period, PeriodicNotes, PomodoroSettings, TEMPLATES_FOLDER, TaskOptions,
    TaskStatusDef, ToolbarCommand, ToolbarItem, VaultConfig, module_flags, write_module,
};
pub use watch::{EventKind, VaultEvent, VaultWatcher, watch};
