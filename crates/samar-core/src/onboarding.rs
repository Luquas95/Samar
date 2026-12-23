//! První spuštění (issue #105): založení nového vaultu, ukázkový vault a vaulty z Obsidianu.
//! Čistá logika nad souborovým systémem; uvítací obrazovku kreslí `samar-app`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::atomic::write_atomic;
use crate::error::VaultError;

include!(concat!(env!("OUT_DIR"), "/sample_vault.rs"));

/// Název složky nového vaultu v domovské složce.
pub const DEFAULT_VAULT_DIR: &str = "samar";

/// Poznámka, kterou dostane každý nově založený (prázdný) vault.
pub const WELCOME_NOTE: &str = "Vítej.md";

const WELCOME_TEXT: &str = "# Vítej v Samaru

Tohle je tvůj nový vault. Vault je obyčejná složka, poznámky jsou soubory `.md`
a můžeš je upravovat i jiným editorem. Samar si do podsložky `.samar/` ukládá jen
cache a nastavení vaultu; smazat ji jde kdykoli.

## Jak začít

- Novou poznámku založíš v levém panelu (pravé tlačítko na složce) nebo odkazem:
  napiš `[[Nová poznámka]]` a klikni na něj.
- Mezi poznámkami přepínáš rychlým přepínačem **Ctrl+O**.
- Všechny příkazy najdeš v paletě **Ctrl+P**, hledání ve vaultu je **Ctrl+Shift+F**.
- Režim úprav a náhledu přepneš **Ctrl+E**, režim čtení **Ctrl+Shift+E**.
- Nastavení (vzhled, zkratky, moduly) otevřeš **Ctrl+,**.

## Co Samar umí

- #tagy, vlastnosti ve frontmatteru a odkazy `[[mezi poznámkami]]`
- úkoly `- [ ] úkol 📅 2026-12-31` a jejich přehled
- tabulky, bloky kódu, vzorce, diagramy Mermaid, callouty

Ukázky všech podporovaných syntaxí najdeš v ukázkovém vaultu
(uvítací obrazovka → „Prohlédnout ukázkový vault“).
";

/// Výchozí umístění nového vaultu: `~/samar`.
pub fn default_vault_path() -> Option<PathBuf> {
    home_dir().map(|home| home.join(DEFAULT_VAULT_DIR))
}

/// Založí vault ve složce `path` (vytvoří ji i s rodiči). Do prázdné složky přidá
/// poznámku [`WELCOME_NOTE`]; existující obsah nikdy nepřepisuje. Vrací cestu k uvítací
/// poznámce, pokud ji založil.
pub fn create_vault(path: &Path) -> Result<Option<String>, VaultError> {
    if path.exists() && !path.is_dir() {
        return Err(VaultError::NotADirectory(path.to_owned()));
    }
    fs::create_dir_all(path).map_err(|e| VaultError::io(path, e))?;
    let empty = fs::read_dir(path)
        .map_err(|e| VaultError::io(path, e))?
        .next()
        .is_none();
    if !empty {
        return Ok(None);
    }
    let note = path.join(WELCOME_NOTE);
    write_atomic(&note, WELCOME_TEXT.as_bytes()).map_err(|e| VaultError::io(&note, e))?;
    Ok(Some(WELCOME_NOTE.to_owned()))
}

/// Umístění ukázkového vaultu: `$XDG_DATA_HOME/samar/ukazka`
/// (případně `~/.local/share/samar/ukazka`).
pub fn sample_vault_path() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".local/share")))?;
    Some(data.join("samar").join("ukazka"))
}

/// Konfigurace ukázkového vaultu: otevře se na přehledu poznámek, ne na prázdném domovském tabu.
const SAMPLE_CONFIG: (&str, &[u8]) = (".samar/config.toml", b"homepage = \"README\"\n");

/// Rozbalí ukázkový vault vložený v binárce do `target`. Soubory, které už existují
/// (uživatel je mohl upravit), nechá být. Vrací počet nově zapsaných souborů.
pub fn install_sample_vault(target: &Path) -> Result<usize, VaultError> {
    Ok(install_files(target, SAMPLE_VAULT)? + install_files(target, &[SAMPLE_CONFIG])?)
}

fn install_files(target: &Path, files: &[(&str, &[u8])]) -> Result<usize, VaultError> {
    if target.exists() && !target.is_dir() {
        return Err(VaultError::NotADirectory(target.to_owned()));
    }
    fs::create_dir_all(target).map_err(|e| VaultError::io(target, e))?;
    let mut written = 0;
    for (relative, bytes) in files {
        let path = target.join(relative);
        if path.exists() {
            continue;
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| VaultError::io(dir, e))?;
        }
        write_atomic(&path, bytes).map_err(|e| VaultError::io(&path, e))?;
        written += 1;
    }
    Ok(written)
}

/// Vaulty, které zná nainstalovaný Obsidian (balíček i Flatpak), jen ty, jejichž složka
/// existuje. Chybějící nebo poškozený `obsidian.json` znamená prázdný seznam.
pub fn obsidian_vaults() -> Vec<PathBuf> {
    let mut configs = Vec::new();
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".config")));
    if let Some(config) = config_home {
        configs.push(config.join("obsidian/obsidian.json"));
    }
    if let Some(home) = home_dir() {
        configs.push(home.join(".var/app/md.obsidian.Obsidian/config/obsidian/obsidian.json"));
    }
    let mut vaults = Vec::new();
    for config in configs {
        let Ok(text) = fs::read_to_string(&config) else {
            continue;
        };
        for vault in parse_obsidian_vaults(&text) {
            if vault.is_dir() && !vaults.contains(&vault) {
                vaults.push(vault);
            }
        }
    }
    vaults
}

/// Cesty vaultů z obsahu `obsidian.json` (`{"vaults": {"id": {"path": "…"}}}`),
/// seřazené podle názvu. Neplatný JSON = prázdný seznam.
pub fn parse_obsidian_vaults(text: &str) -> Vec<PathBuf> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(vaults) = json.get("vaults").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = vaults
        .values()
        .filter_map(|vault| vault.get("path")?.as_str())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    paths.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    });
    paths.dedup();
    paths
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_new_vault_with_welcome_note() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("a/samar");
        assert_eq!(create_vault(&vault).unwrap(), Some(WELCOME_NOTE.to_owned()));
        let text = fs::read_to_string(vault.join(WELCOME_NOTE)).unwrap();
        assert!(text.starts_with("# Vítej v Samaru"));
    }

    #[test]
    fn existing_vault_is_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("moje.md"), "obsah").unwrap();
        assert_eq!(create_vault(dir.path()).unwrap(), None);
        assert!(!dir.path().join(WELCOME_NOTE).exists());
        assert_eq!(
            fs::read_to_string(dir.path().join("moje.md")).unwrap(),
            "obsah"
        );
    }

    #[test]
    fn file_instead_of_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("samar");
        fs::write(&file, "").unwrap();
        assert!(matches!(
            create_vault(&file),
            Err(VaultError::NotADirectory(_))
        ));
    }

    #[test]
    fn sample_vault_is_embedded() {
        assert!(SAMPLE_VAULT.iter().any(|(path, _)| *path == "Základy.md"));
        assert!(
            SAMPLE_VAULT
                .iter()
                .any(|(path, _)| *path == "Šablony/denní.md")
        );
        assert!(SAMPLE_VAULT.iter().all(|(path, _)| !path.starts_with('.')));
    }

    #[test]
    fn installs_sample_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("ukazka");
        let files: &[(&str, &[u8])] = &[("a.md", b"A"), ("slozka/b.md", b"B")];
        assert_eq!(install_files(&target, files).unwrap(), 2);
        fs::write(target.join("a.md"), "upraveno").unwrap();
        assert_eq!(install_files(&target, files).unwrap(), 0);
        assert_eq!(fs::read_to_string(target.join("a.md")).unwrap(), "upraveno");
        assert_eq!(fs::read_to_string(target.join("slozka/b.md")).unwrap(), "B");
    }

    #[test]
    fn installs_whole_embedded_sample() {
        let dir = tempfile::tempdir().unwrap();
        let written = install_sample_vault(dir.path()).unwrap();
        assert_eq!(written, SAMPLE_VAULT.len() + 1);
        assert!(dir.path().join("Základy.md").is_file());
        let vault = crate::Vault::open(dir.path()).unwrap();
        let config = crate::VaultConfig::load(&vault);
        assert_eq!(config.homepage_note(&vault).as_deref(), Some("README.md"));
    }

    #[test]
    fn parses_obsidian_config() {
        let json = r#"{"vaults":{
            "b1":{"path":"/home/user/Zápisky","ts":1,"open":true},
            "a2":{"path":"/home/user/archiv","ts":2},
            "c3":{"ts":3}
        }}"#;
        assert_eq!(
            parse_obsidian_vaults(json),
            vec![
                PathBuf::from("/home/user/archiv"),
                PathBuf::from("/home/user/Zápisky")
            ]
        );
    }

    #[test]
    fn broken_obsidian_config_is_empty() {
        assert!(parse_obsidian_vaults("nesmysl").is_empty());
        assert!(parse_obsidian_vaults("{}").is_empty());
        assert!(parse_obsidian_vaults(r#"{"vaults":[]}"#).is_empty());
    }
}
