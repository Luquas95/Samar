use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::error::VaultError;

/// Nejvýše tolik nedávných vaultů se pamatuje.
const MAX_RECENT: usize = 10;

/// Seznam nedávno otevřených vaultů, nejnovější první. Je to jen pohodlí uživatele
/// (stav UI), žádná nenahraditelná data, takže se ukládá mimo vaulty do stavové složky.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecentVaults {
    vaults: Vec<PathBuf>,
}

impl RecentVaults {
    /// Výchozí umístění: `$XDG_STATE_HOME/samar/recent-vaults.toml`
    /// (případně `~/.local/state/samar/recent-vaults.toml`).
    pub fn default_path() -> Option<PathBuf> {
        state_file("recent-vaults.toml")
    }

    /// Načte seznam; neexistující soubor je prázdný seznam.
    pub fn load(path: &Path) -> Result<Self, VaultError> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| VaultError::Invalid {
                path: path.to_owned(),
                message: e.to_string(),
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(VaultError::io(path, e)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), VaultError> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| VaultError::io(dir, e))?;
        }
        let text = toml::to_string(self).map_err(|e| VaultError::Invalid {
            path: path.to_owned(),
            message: e.to_string(),
        })?;
        write_atomic(path, text.as_bytes()).map_err(|e| VaultError::io(path, e))
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.vaults
    }

    /// Přidá vault na začátek (nebo ho tam přesune) a ořízne starší nad limit.
    pub fn add(&mut self, vault: &Path) {
        self.vaults.retain(|existing| existing != vault);
        self.vaults.insert(0, vault.to_owned());
        self.vaults.truncate(MAX_RECENT);
    }

    pub fn remove(&mut self, vault: &Path) {
        self.vaults.retain(|existing| existing != vault);
    }

    /// Zapomene vaulty, jejichž složka už neexistuje.
    pub fn retain_existing(&mut self) {
        self.vaults.retain(|vault| vault.is_dir());
    }
}

/// Soubor ve stavové složce aplikace: `$XDG_STATE_HOME/samar/` (případně
/// `~/.local/state/samar/`).
fn state_file(name: &str) -> Option<PathBuf> {
    let state_dir = std::env::var_os("XDG_STATE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"))
        })?;
    Some(state_dir.join("samar").join(name))
}

/// Stav okna, který přežije restart (zoom textu editoru). Stejně jako nedávné vaulty je to jen
/// pohodlí uživatele, ne nastavení: patří do stavové složky, ne do `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    /// Násobek velikosti písma editoru (modul `zoom`), 1.0 = velikost z tématu.
    pub zoom: f32,
}

impl Default for UiState {
    fn default() -> Self {
        Self { zoom: 1.0 }
    }
}

impl UiState {
    /// Výchozí umístění: `$XDG_STATE_HOME/samar/ui-state.toml`.
    pub fn default_path() -> Option<PathBuf> {
        state_file("ui-state.toml")
    }

    /// Načte stav; chybějící nebo poškozený soubor je výchozí stav (nic na něm nezávisí).
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), VaultError> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| VaultError::io(dir, e))?;
        }
        let text = toml::to_string(self).map_err(|e| VaultError::Invalid {
            path: path.to_owned(),
            message: e.to_string(),
        })?;
        write_atomic(path, text.as_bytes()).map_err(|e| VaultError::io(path, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_state_survives_a_round_trip_and_bad_files_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stav").join("ui-state.toml");
        assert_eq!(UiState::load(&file), UiState::default());
        UiState { zoom: 1.3 }.save(&file).unwrap();
        assert!((UiState::load(&file).zoom - 1.3).abs() < 1e-6);
        fs::write(&file, "zoom = \"velký\"").unwrap();
        assert_eq!(UiState::load(&file), UiState::default());
    }

    #[test]
    fn add_puts_latest_first_without_duplicates_and_caps_length() {
        let mut recent = RecentVaults::default();
        recent.add(Path::new("/a"));
        recent.add(Path::new("/b"));
        recent.add(Path::new("/a"));
        assert_eq!(recent.paths(), [Path::new("/a"), Path::new("/b")]);

        for i in 0..20 {
            recent.add(Path::new(&format!("/v{i}")));
        }
        assert_eq!(recent.paths().len(), MAX_RECENT);
        assert_eq!(recent.paths()[0], Path::new("/v19"));
    }

    #[test]
    fn saves_and_loads_czech_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stav").join("recent-vaults.toml");
        let mut recent = RecentVaults::default();
        recent.add(Path::new("/home/user/poznamky"));
        recent.add(Path::new("/mnt/Dokumenty/Žluťoučký kůň"));
        recent.save(&file).unwrap();
        assert_eq!(RecentVaults::load(&file).unwrap(), recent);
    }

    #[test]
    fn missing_file_is_empty_and_broken_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("recent.toml");
        assert_eq!(RecentVaults::load(&file).unwrap(), RecentVaults::default());
        fs::write(&file, "vaults = [1, 2").unwrap();
        assert!(matches!(
            RecentVaults::load(&file),
            Err(VaultError::Invalid { .. })
        ));
    }

    #[test]
    fn retain_existing_drops_deleted_folders() {
        let dir = tempfile::tempdir().unwrap();
        let mut recent = RecentVaults::default();
        recent.add(&dir.path().join("zmizelý"));
        recent.add(dir.path());
        recent.retain_existing();
        assert_eq!(recent.paths(), [dir.path()]);
        recent.remove(dir.path());
        assert!(recent.paths().is_empty());
    }
}
