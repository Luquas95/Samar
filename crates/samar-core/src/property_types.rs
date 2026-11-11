//! Typy vlastností frontmatteru pro celý vault (`vault/.samar/types.toml`), jako `types.json`
//! v Obsidianu. Typ určuje, jak editor vlastností hodnotu ukáže a zapíše; bez záznamu se typ
//! odhadne z hodnoty.

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::error::VaultError;
use crate::vault::Vault;

const FILE: &str = "types.toml";

/// Typ podle klíče vlastnosti (`text`, `number`, `date`, `list`, `checkbox`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertyTypes {
    #[serde(default)]
    types: BTreeMap<String, String>,
}

impl PropertyTypes {
    /// Načte typy vaultu; chybějící nebo rozbitý soubor dá prázdné typy.
    pub fn load(vault: &Vault) -> Self {
        fs::read_to_string(vault.samar_dir().join(FILE))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, vault: &Vault) -> Result<(), VaultError> {
        let path = vault.samar_dir().join(FILE);
        let text = toml::to_string_pretty(self).map_err(|e| VaultError::Invalid {
            path: path.clone(),
            message: e.to_string(),
        })?;
        fs::create_dir_all(vault.samar_dir()).map_err(|e| VaultError::io(vault.samar_dir(), e))?;
        write_atomic(&path, text.as_bytes()).map_err(|e| VaultError::io(path, e))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.types.get(key).map(String::as_str)
    }

    /// Nastaví typ klíče (`None` záznam odebere).
    pub fn set(&mut self, key: &str, kind: Option<&str>) {
        match kind {
            Some(kind) => {
                self.types.insert(key.to_owned(), kind.to_owned());
            }
            None => {
                self.types.remove(key);
            }
        }
    }

    /// Přejmenování klíče přenese i jeho typ.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(kind) = self.types.remove(old) {
            self.types.insert(new.to_owned(), kind);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(PropertyTypes::load(&vault).get("x"), None);
        let mut types = PropertyTypes::default();
        types.set("termín", Some("date"));
        types.set("x", Some("number"));
        types.set("x", None);
        types.rename("termín", "do");
        types.save(&vault).unwrap();
        let loaded = PropertyTypes::load(&vault);
        assert_eq!(loaded.get("do"), Some("date"));
        assert_eq!(loaded.get("termín"), None);
        assert_eq!(loaded.get("x"), None);
    }
}
