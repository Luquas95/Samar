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

    /// Odebere vault ze seznamu (soubory vaultu zůstanou). Seznam drží skutečné cesty, takže se
    /// najde i cesta zapsaná přes symbolický odkaz.
    pub fn remove(&mut self, vault: &Path) {
        let real = crate::sync_connections::real_vault_path(vault);
        self.vaults
            .retain(|existing| existing != vault && *existing != real);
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

/// Stav okna, který přežije restart (zoom textu editoru, rozložení tabů vaultů). Stejně jako
/// nedávné vaulty je to jen pohodlí uživatele, ne nastavení: patří do stavové složky, ne do
/// `config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    /// Násobek velikosti písma editoru (modul `zoom`), 1.0 = velikost z tématu.
    pub zoom: f32,
    /// Taby a rozdělení editoru podle cesty vaultu (UX-01).
    pub layouts: std::collections::BTreeMap<String, VaultLayout>,
    /// Kdy naposledy odpověděl server WebDAV, podle cesty vaultu.
    pub servers: std::collections::BTreeMap<String, ServerContact>,
    /// Hesla, která se nepodařilo smazat ze systémové klíčenky, podle cesty vaultu.
    pub leftovers: std::collections::BTreeMap<String, KeyringLeftover>,
    /// Rozepsané hodnoty vlastností, které do poznámky nešlo zapsat, podle cesty vaultu.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub drafts: std::collections::BTreeMap<String, Vec<PropertyDraft>>,
    /// Velikost a poloha okna při posledním zavření (volba `window.remember`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowPlace>,
    /// Šířky bočních panelů změněné tažením (volba `panels.remember-width`).
    /// Starší zápis společný všem vaultům; jen se čte, dokud vault nemá vlastní záznam.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panels: Option<PanelWidths>,
    /// Totéž pro každý vault zvlášť, podle cesty vaultu.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub vault_panels: std::collections::BTreeMap<String, PanelWidths>,
}

/// Rozepsaná hodnota vlastnosti: čeká na opravu i přes zavření aplikace.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PropertyDraft {
    /// Cesta poznámky ve vaultu.
    pub note: String,
    pub key: String,
    pub text: String,
    /// Proč hodnotu nejde uložit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Velikost okna v logických pixelech a jeho poloha, je-li známá (Wayland ji nehlásí).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowPlace {
    pub width: f32,
    pub height: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
}

/// Šířky bočních panelů v pixelech; chybějící = podle nastavení.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelWidths {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<f32>,
}

/// Nedokončený úklid klíčenky po odpojení vaultu nebo změně jeho hesla. Hesla tu nejsou, jen
/// názvy záznamů, které se mají smazat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyringLeftover {
    pub keys: Vec<String>,
    /// Poslední pokus nevyšel, protože byla klíčenka zamčená.
    pub locked: bool,
}

/// Poslední úspěšné spojení vaultu se serverem. Platí jen pro uloženou adresu a uživatele;
/// heslo tu není. Do `sync.toml` nepatří: není to nastavení, jen stav.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerContact {
    pub url: String,
    pub user: String,
    /// Úspěšné ověření připojení (sekundy od roku 1970).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<i64>,
    /// Úspěšná synchronizace (sekundy od roku 1970).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced: Option<i64>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            layouts: std::collections::BTreeMap::new(),
            servers: std::collections::BTreeMap::new(),
            leftovers: std::collections::BTreeMap::new(),
            drafts: std::collections::BTreeMap::new(),
            window: None,
            panels: None,
            vault_panels: std::collections::BTreeMap::new(),
        }
    }
}

/// Taby a rozdělení editoru jednoho vaultu: cesty tabů relativní k vaultu (pohledy mají své
/// pseudo-cesty), index aktivního tabu a druhý panel, je-li editor rozdělený.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultLayout {
    pub tabs: Vec<String>,
    pub active: usize,
    /// Směr rozdělení (`right`, `down`); chybí = editor není rozdělený.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<String>,
    /// Taby druhého panelu (vpravo, dole).
    pub second_tabs: Vec<String>,
    pub second_active: usize,
    /// Je aktivní druhý panel?
    pub focus_second: bool,
}

impl UiState {
    /// Zapamatované šířky panelů vaultu `vault`; bez vlastního záznamu starší společné.
    pub fn panel_widths(&self, vault: &str) -> PanelWidths {
        self.vault_panels
            .get(vault)
            .copied()
            .or(self.panels)
            .unwrap_or_default()
    }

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
        let mut state = UiState {
            zoom: 1.3,
            ..UiState::default()
        };
        state.layouts.insert(
            "/home/user/Žluťoučký vault".to_owned(),
            VaultLayout {
                tabs: vec!["Základy.md".to_owned(), ":graf".to_owned()],
                active: 1,
                split: Some("right".to_owned()),
                second_tabs: vec![String::new()],
                second_active: 0,
                focus_second: true,
            },
        );
        state.servers.insert(
            "/home/user/Žluťoučký vault".to_owned(),
            ServerContact {
                url: "https://dav.example.com/poznamky".to_owned(),
                user: "user".to_owned(),
                verified: Some(1_797_000_000),
                synced: None,
            },
        );
        state.leftovers.insert(
            "/home/user/Žluťoučký vault".to_owned(),
            KeyringLeftover {
                keys: vec!["sync.password@00".to_owned()],
                locked: true,
            },
        );
        state.drafts.insert(
            "/home/user/Žluťoučký vault".to_owned(),
            vec![PropertyDraft {
                note: "Složka/a.md".to_owned(),
                key: "termín".to_owned(),
                text: "zítra".to_owned(),
                error: Some("Není datum.".to_owned()),
            }],
        );
        let own = PanelWidths {
            left: Some(320.0),
            right: None,
        };
        let shared = PanelWidths {
            left: Some(200.0),
            right: Some(210.0),
        };
        state.panels = Some(shared);
        state
            .vault_panels
            .insert("/home/user/Můj vault".to_owned(), own);
        state.save(&file).unwrap();
        let loaded = UiState::load(&file);
        assert_eq!(loaded.panel_widths("/home/user/Můj vault"), own);
        assert_eq!(loaded.panel_widths("/jiný"), shared);
        assert_eq!(loaded.drafts, state.drafts);
        assert!((loaded.zoom - 1.3).abs() < 1e-6);
        assert_eq!(loaded.layouts, state.layouts);
        assert_eq!(loaded.servers, state.servers);
        assert_eq!(loaded.leftovers, state.leftovers);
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
        // Jinak zapsaná cesta ke stejné složce.
        let sub = dir.path().join("projekty");
        fs::create_dir(&sub).unwrap();
        recent = RecentVaults::default();
        recent.add(&fs::canonicalize(dir.path()).unwrap());
        recent.remove(&sub.join(".."));
        assert!(recent.paths().is_empty());
    }
}
