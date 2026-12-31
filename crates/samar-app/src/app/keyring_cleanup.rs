//! Nedokončený úklid klíčenky: hesla, která měla po odpojení vaultu nebo změně jeho připojení
//! zmizet, ale klíčenka byla zamčená nebo neodpověděla.
//!
//! Aplikace si takové záznamy pamatuje (`UiState::leftovers`, jen názvy, nikdy hesla), na kartě
//! vaultu nabídne „Smazat heslo“ a sama úklid dokončí, jakmile klíčenku úspěšně použije pro cokoli
//! jiného ([`Samar::sweep_leftovers`]). Sama o odemčení nežádá.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use samar_core::sync_connections::{SyncConnections, real_vault_path};
use samar_core::{KeyringLeftover, UiState};

use super::Samar;
use super::keyring::Background;
use super::sync_connections::live_keys;
use crate::secrets;

/// Hesla vaultu v klíčence mění vždy jen jedno vlákno: úklid by jinak mohl smazat heslo, které
/// zrovna začíná platit.
static GATE: Mutex<()> = Mutex::new(());

pub(super) fn keyring_gate() -> MutexGuard<'static, ()> {
    GATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Mazání zbylých hesel jednoho vaultu na pozadí.
#[derive(Debug)]
struct Cleanup {
    /// Cesta tak, jak ji ukazuje karta.
    vault: PathBuf,
    keys: Vec<String>,
    /// Spustil ho uživatel, čeká na výsledek.
    manual: bool,
    run: Background<Result<(), String>>,
}

/// Co v klíčence zbylo, podle skutečné cesty vaultu.
#[derive(Debug, Default)]
pub(super) struct Leftovers {
    loaded: bool,
    vaults: BTreeMap<String, KeyringLeftover>,
    runs: Vec<Cleanup>,
}

fn entry_key(vault: &Path) -> String {
    real_vault_path(vault).display().to_string()
}

/// Smaže záznamy `keys`, na které neodkazuje platné připojení vaultu. Čeká na klíčenku; `unlock` =
/// nechá ji nejdřív odemknout.
fn clean(file: &Path, vault: &Path, keys: &[String], unlock: bool) -> Result<(), String> {
    let _gate = keyring_gate();
    if unlock {
        secrets::unlock()?;
    }
    let live = live_keys(&SyncConnections::load(file)?, vault);
    keys.iter()
        .filter(|key| !live.contains(key))
        .try_for_each(|key| secrets::clear(key))
}

/// Co říct o zbylém hesle; `disconnected` = vault už připojení nemá.
pub(super) fn leftover_text(leftover: &KeyringLeftover, disconnected: bool) -> String {
    let start = if disconnected {
        "Připojení je odpojené, ale heslo v klíčence"
    } else {
        "Staré heslo v klíčence"
    };
    if leftover.locked {
        format!("{start} zůstalo, protože klíčenka je zamčená.")
    } else {
        format!("{start} mohlo zůstat, protože ho klíčenka nesmazala.")
    }
}

impl Samar {
    /// Načte, co zbylo z minulých běhů aplikace.
    pub(super) fn leftovers_load(&mut self) {
        if !std::mem::replace(&mut self.keyring.leftovers.loaded, true)
            && let Some(path) = &self.ui_state_path
        {
            for (vault, left) in UiState::load(path).leftovers {
                let known = self.keyring.leftovers.vaults.entry(vault);
                known.or_insert(left);
            }
        }
    }

    /// Zapíše zbylé záznamy do `ui-state.toml`. Nezdařený zápis je jen zapomene při ukončení
    /// aplikace, do té doby je drží paměť.
    fn leftovers_save(&self) {
        let Some(path) = &self.ui_state_path else {
            return;
        };
        let mut state = UiState::load(path);
        if state.leftovers != self.keyring.leftovers.vaults {
            state.leftovers.clone_from(&self.keyring.leftovers.vaults);
            let _ = state.save(path);
        }
    }

    /// Zapamatuje si záznamy vaultu, které se mají smazat. `error` = proč se to nepovedlo.
    pub(super) fn leftover_add(&mut self, vault: &Path, keys: &[String], error: Option<&str>) {
        self.leftovers_load();
        let left = self
            .keyring
            .leftovers
            .vaults
            .entry(entry_key(vault))
            .or_default();
        for key in keys {
            if !left.keys.contains(key) {
                left.keys.push(key.clone());
            }
        }
        if let Some(error) = error {
            left.locked = secrets::is_locked(error);
        }
        self.leftovers_save();
    }

    /// Záznamy vaultu, které už smazat netřeba: jsou pryč, nebo znovu platí.
    pub(super) fn leftover_forget(&mut self, vault: &Path, keys: &[String]) {
        self.leftovers_load();
        let vaults = &mut self.keyring.leftovers.vaults;
        let entry = entry_key(vault);
        if let Some(left) = vaults.get_mut(&entry) {
            left.keys.retain(|key| !keys.contains(key));
            if left.keys.is_empty() {
                vaults.remove(&entry);
            }
            self.leftovers_save();
        }
    }

    /// Zbylo v klíčence něco po vaultu?
    pub(super) fn leftover_of(&self, vault: &Path) -> Option<&KeyringLeftover> {
        let vaults = &self.keyring.leftovers.vaults;
        if vaults.is_empty() {
            return None;
        }
        vaults.get(&entry_key(vault))
    }

    /// Vaulty, po kterých v klíčence něco zbylo.
    pub(super) fn leftover_vaults(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.keyring.leftovers.vaults.keys().map(PathBuf::from)
    }

    /// Mažou se právě zbylá hesla vaultu?
    pub(super) fn leftover_cleaning(&self, vault: &Path) -> bool {
        let runs = &self.keyring.leftovers.runs;
        runs.iter()
            .any(|run| run.vault == vault || entry_key(&run.vault) == entry_key(vault))
    }

    /// Čeká se na mazání zbylých hesel?
    pub(super) fn leftovers_cleaning(&self) -> bool {
        !self.keyring.leftovers.runs.is_empty()
    }

    /// Klíčenka právě fungovala: dokončí na pozadí úklid, který dřív nevyšel.
    pub(super) fn sweep_leftovers(&mut self) {
        self.leftovers_load();
        let vaults: Vec<PathBuf> = self.leftover_vaults().collect();
        for vault in vaults {
            // Co teprve vzniká nebo se odpojuje, dořeší jeho vlastní práce.
            if !self.sync_saving_for(&vault)
                && !self.sync_disconnecting(&vault)
                && !self.caldav_saving_for(&vault)
                && !self.caldav_disconnecting(&vault)
            {
                // Nespuštěný úklid zůstane zapamatovaný.
                let _ = self.leftover_clean(&vault, false);
            }
        }
    }

    /// Smaže zbylá hesla vaultu na pozadí; `manual` = chce to uživatel, klíčenka se nejdřív nechá
    /// odemknout.
    pub(super) fn leftover_clean(&mut self, vault: &Path, manual: bool) -> Result<(), String> {
        if self.leftover_cleaning(vault) {
            return Ok(());
        }
        let Some(keys) = self.leftover_of(vault).map(|left| left.keys.clone()) else {
            return Ok(());
        };
        let file = self.sync_connections_file()?;
        let (real, cleaned) = (real_vault_path(vault), keys.clone());
        let run = Background::start("samar-keyring-cleanup", move || {
            clean(&file, &real, &cleaned, manual)
        })?;
        self.keyring.leftovers.runs.push(Cleanup {
            vault: vault.to_owned(),
            keys,
            manual,
            run,
        });
        Ok(())
    }

    /// Převezme dokončený úklid.
    pub(super) fn leftovers_poll(&mut self) {
        let mut done = Vec::new();
        let mut index = 0;
        while let Some(run) = self.keyring.leftovers.runs.get(index) {
            match run.run.take() {
                Some(result) => {
                    done.push((self.keyring.leftovers.runs.remove(index), result));
                }
                None => index += 1,
            }
        }
        for (run, result) in done {
            match &result {
                Ok(()) => self.leftover_forget(&run.vault, &run.keys),
                Err(error) => self.leftover_add(&run.vault, &[], Some(error)),
            }
            if run.manual {
                // Odemčená klíčenka může dokončit i úklid jiných vaultů.
                self.keyring.opened |= result.is_ok();
                self.vault_leftover_cleaned(&run.vault, result.err());
            }
        }
    }
}
