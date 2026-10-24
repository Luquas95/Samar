//! Čtení `vault/.samar/config.toml`. Zatím jen volby, které potřebuje navigace; celé schéma
//! voleb a okno Nastavení přijdou podle ADR 0010 a tenhle soubor převezmou.

use std::fs;

use serde::Deserialize;

use crate::vault::Vault;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct VaultConfig {
    /// Poznámka otevřená při startu (relativní cesta, `.md` lze vynechat).
    #[serde(default)]
    pub homepage: Option<String>,
}

impl VaultConfig {
    /// Načte konfiguraci vaultu. Chybějící soubor nebo neplatná hodnota dá výchozí hodnoty,
    /// ostatní klíče se ignorují.
    pub fn load(vault: &Vault) -> Self {
        let text = fs::read_to_string(vault.config_file()).unwrap_or_default();
        let mut config: Self = toml::from_str(&text).unwrap_or_default();
        config.homepage = config
            .homepage
            .map(|page| page.trim().to_owned())
            .filter(|page| !page.is_empty());
        config
    }

    /// Cesta homepage jako poznámky vaultu (doplní `.md`), je-li nastavená a existuje.
    pub fn homepage_note(&self, vault: &Vault) -> Option<String> {
        let page = self.homepage.as_deref()?;
        let relative = if page.to_lowercase().ends_with(".md") {
            page.to_owned()
        } else {
            format!("{page}.md")
        };
        vault
            .resolve_note(&relative)
            .ok()
            .filter(|path| path.is_file())
            .map(|_| relative)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_with(config: &str) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::write(vault.config_file(), config).unwrap();
        (dir, vault)
    }

    #[test]
    fn reads_homepage_and_ignores_other_keys() {
        let (_dir, vault) =
            vault_with("theme = \"x\"\nhomepage = \" Domov \"\n[editor]\nsize = 3\n");
        assert_eq!(VaultConfig::load(&vault).homepage.as_deref(), Some("Domov"));
    }

    #[test]
    fn broken_or_missing_config_gives_defaults() {
        let (_dir, vault) = vault_with("homepage = [");
        assert_eq!(VaultConfig::load(&vault), VaultConfig::default());
        let (_dir, vault) = vault_with("homepage = 5");
        assert_eq!(VaultConfig::load(&vault), VaultConfig::default());
        let (_dir, vault) = vault_with("homepage = \"  \"");
        assert_eq!(VaultConfig::load(&vault).homepage, None);
    }

    #[test]
    fn homepage_note_needs_an_existing_file() {
        let (_dir, vault) = vault_with("homepage = \"Domov\"");
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage_note(&vault), None);
        fs::write(vault.root().join("Domov.md"), "x").unwrap();
        assert_eq!(config.homepage_note(&vault).as_deref(), Some("Domov.md"));

        let (_dir, vault) = vault_with("homepage = \"../ven.md\"");
        assert_eq!(VaultConfig::load(&vault).homepage_note(&vault), None);
    }
}
