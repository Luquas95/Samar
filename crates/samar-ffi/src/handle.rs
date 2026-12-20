//! Otevřené vaulty za neprůhledným handle (`Long` v Kotlinu).
//!
//! Handle je kladné číslo z čítače, ne ukazatel: neplatný nebo zavřený handle je obyčejná chyba
//! [`ErrorCode::InvalidHandle`], nikdy pád. Stav vaultu je za `Arc`, takže zavření během běžícího
//! volání nevadí (dokončí se nad svou kopií `Arc`).
//!
//! Souběh: Kotlin volá z více vláken (`Dispatchers.IO`). Každá část stavu má vlastní zámek;
//! index je jedno spojení SQLite, dotazy se proto řadí za sebou (dlouhá synchronizace indexu
//! hledání pozdrží). Zámky se berou vždy v pořadí `config` → `index` → `sessions`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use samar_core::{NoteSession, Vault, VaultConfig};
use samar_index::{Index, IndexOptions};

use crate::error::{ErrorCode, FfiError, FfiResult};

/// Stav jednoho otevřeného vaultu.
#[derive(Debug)]
pub struct VaultState {
    pub vault: Vault,
    /// Globální `config.toml` aplikace (v soukromém úložišti, `filesDir/config.toml`).
    pub global_config: PathBuf,
    pub config: Mutex<LoadedConfig>,
    pub index: Mutex<Index>,
    /// Otevřené poznámky podle cesty (hlídání změn z jiných programů při uložení).
    pub sessions: Mutex<HashMap<String, NoteSession>>,
    /// Poslední plán přejmenování z `planRename()`. `renameEntry()` se stejnými cestami ho
    /// provede, místo aby celý vault četl znovu (jako desktop: náhled a provedení jsou jeden
    /// plán; `apply_plan` ověří, že se přepisované poznámky mezitím nezměnily).
    pub rename_plan: Mutex<Option<samar_index::BulkPlan>>,
}

/// Načtená konfigurace vaultu (sloučená globální a vaultová) s varováními.
#[derive(Debug)]
pub struct LoadedConfig {
    pub config: VaultConfig,
    pub layers: samar_core::settings::Layers,
    pub warnings: Vec<String>,
}

impl LoadedConfig {
    pub fn load(vault: &Vault, global: &std::path::Path) -> Self {
        let (config, layers, warnings) = VaultConfig::load_layered(Some(global), vault);
        Self {
            config,
            layers,
            warnings,
        }
    }
}

/// Zámek bez otravy: stav za zámkem je cache nebo jednoduchá data, po panice jiného vlákna
/// (zachycené na hranici) se s ním dá pracovat dál.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl VaultState {
    /// Otevře vault: složku poznámek `root`, cache indexu v `cache_base` (soukromé úložiště
    /// aplikace, ADR 0050) a globální nastavení `global_config`. Index se jen otevře, naplní ho
    /// až `syncIndex`.
    pub fn open(root: &str, cache_base: &str, global_config: &str) -> FfiResult<Self> {
        if root.trim().is_empty() {
            return Err(FfiError::invalid("Chybí cesta k vaultu."));
        }
        let vault = Vault::open(std::path::Path::new(root))?
            .with_cache_base(std::path::Path::new(cache_base))?;
        let global_config = PathBuf::from(global_config);
        let loaded = LoadedConfig::load(&vault, &global_config);
        let mut index = Index::open(&vault)?;
        index.set_options(IndexOptions {
            excluded: loaded.config.index_excluded(),
        });
        Ok(Self {
            vault,
            global_config,
            config: Mutex::new(loaded),
            index: Mutex::new(index),
            sessions: Mutex::new(HashMap::new()),
            rename_plan: Mutex::new(None),
        })
    }

    /// Znovu načte nastavení z disku a promítne ho do indexu. Vrací varování.
    pub fn reload_config(&self) -> Vec<String> {
        let loaded = LoadedConfig::load(&self.vault, &self.global_config);
        let warnings = loaded.warnings.clone();
        let excluded = loaded.config.index_excluded();
        *lock(&self.config) = loaded;
        lock(&self.index).set_options(IndexOptions { excluded });
        warnings
    }
}

fn registry() -> &'static Mutex<HashMap<i64, Arc<VaultState>>> {
    static VAULTS: OnceLock<Mutex<HashMap<i64, Arc<VaultState>>>> = OnceLock::new();
    VAULTS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT: AtomicI64 = AtomicI64::new(1);

/// Uloží stav a vrátí nový handle (vždy kladný, nikdy 0).
pub fn insert(state: VaultState) -> i64 {
    let handle = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(registry()).insert(handle, Arc::new(state));
    handle
}

/// Stav podle handle.
pub fn get(handle: i64) -> FfiResult<Arc<VaultState>> {
    lock(registry()).get(&handle).cloned().ok_or_else(|| {
        FfiError::new(
            ErrorCode::InvalidHandle,
            format!("Vault s handle {handle} není otevřený."),
        )
    })
}

/// Zavře vault. Neznámý handle nevadí (zavřít dvakrát je v pořádku).
pub fn remove(handle: i64) {
    lock(registry()).remove(&handle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_open_and_close_vaults() {
        let dir = tempfile::tempdir().expect("dočasná složka");
        let vault = dir.path().join("vault");
        std::fs::create_dir(&vault).expect("vault");
        let cache = dir.path().join("cache");
        let global = dir.path().join("config.toml");
        let state = VaultState::open(
            &vault.to_string_lossy(),
            &cache.to_string_lossy(),
            &global.to_string_lossy(),
        )
        .expect("otevření");
        let handle = insert(state);
        assert!(handle > 0);
        assert!(get(handle).is_ok());
        remove(handle);
        assert_eq!(
            get(handle).map(|_| ()).map_err(|e| e.code),
            Err(ErrorCode::InvalidHandle)
        );
        remove(handle);
    }

    #[test]
    fn an_empty_path_is_an_invalid_argument() {
        let error = VaultState::open(" ", "/tmp", "/tmp/config.toml").map(|_| ());
        assert_eq!(error.map_err(|e| e.code), Err(ErrorCode::InvalidArgument));
    }
}
