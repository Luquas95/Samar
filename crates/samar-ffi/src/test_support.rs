//! Testovací vault v dočasné složce (jen pro testy).

use std::path::PathBuf;

use crate::handle::VaultState;

/// Vault s danými soubory, cache a globálním nastavením v dočasné složce.
pub struct TestVault {
    _dir: tempfile::TempDir,
    root: PathBuf,
    pub state: VaultState,
}

impl TestVault {
    pub fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().expect("dočasná složka");
        let root = dir.path().join("vault");
        std::fs::create_dir(&root).expect("vault");
        for (path, text) in files {
            let file = root.join(path);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).expect("složka");
            }
            std::fs::write(&file, text).expect("soubor");
        }
        let state = VaultState::open(
            &root.to_string_lossy(),
            &dir.path().join("cache").to_string_lossy(),
            &dir.path().join("config.toml").to_string_lossy(),
        )
        .expect("otevření vaultu");
        Self {
            _dir: dir,
            root,
            state,
        }
    }

    pub fn write(&self, path: &str, text: &str) {
        std::fs::write(self.root.join(path), text).expect("zápis");
    }

    /// Absolutní cesta souboru ve vaultu.
    pub fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// Zapíše nastavení vaultu (`.samar/config.toml`) a znovu ho načte.
    pub fn configure(&self, toml: &str) {
        let file = self.state.vault.config_file();
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("složka nastavení");
        }
        std::fs::write(&file, toml).expect("nastavení");
        self.state.reload_config();
    }

    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).expect("čtení")
    }
}

impl std::fmt::Debug for TestVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestVault")
            .field("root", &self.root)
            .finish()
    }
}
