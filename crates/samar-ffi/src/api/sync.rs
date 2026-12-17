//! Synchronizace WebDAV (`samar-sync`). Běží na pozadí (WorkManager), blokuje vlákno.
//!
//! Nepotřebuje otevřený vault (handle): pracovník WorkManageru synchronizuje složku podle cesty.
//! Po běhu má Kotlin zavolat `syncIndex` u otevřeného vaultu a znovu načíst otevřené poznámky,
//! které se změnily (`checkExternal`).
//!
//! Tělo čeká na přesun `remote_id` ze `samar-app` do `samar-sync` (`android/PLAN.md`, R3).

use crate::dto::{SyncReportDto, SyncRequest};
use crate::error::{FfiError, FfiResult};

/// `syncRun()`.
pub fn run(_vault_root: &str, _request: SyncRequest) -> FfiResult<SyncReportDto> {
    Err(FfiError::not_implemented("syncRun"))
}
