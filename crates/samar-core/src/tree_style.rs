use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::error::VaultError;
use crate::vault::Vault;

const FILE: &str = "tree.toml";

/// Ikony a barvy souborů a složek ve stromu (náhrada pluginů Iconize a File Color).
/// Uloženo ve `vault/.samar/tree.toml` pod relativními cestami; při přejmenování a přesunu
/// se klíče přesouvají s položkami.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeStyle {
    #[serde(default)]
    icons: BTreeMap<String, String>,
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

impl TreeStyle {
    /// Načte styl vaultu. Chybějící nebo rozbitý soubor dá prázdný styl (jen vzhled, nic nespadne);
    /// neplatné barvy a prázdné ikony se zahodí.
    pub fn load(vault: &Vault) -> Self {
        let mut style: Self = fs::read_to_string(vault.samar_dir().join(FILE))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        style.colors.retain(|_, color| parse_hex(color).is_some());
        style.icons.retain(|_, icon| !icon.trim().is_empty());
        style
    }

    pub fn save(&self, vault: &Vault) -> Result<(), VaultError> {
        let path = vault.samar_dir().join(FILE);
        let text = toml::to_string_pretty(self).map_err(|e| VaultError::Invalid {
            path: path.clone(),
            message: e.to_string(),
        })?;
        write_atomic(&path, text.as_bytes()).map_err(|e| VaultError::io(path, e))
    }

    pub fn icon(&self, path: &str) -> Option<&str> {
        self.icons.get(path).map(String::as_str)
    }

    /// Barva jako `#rrggbb`.
    pub fn color(&self, path: &str) -> Option<&str> {
        self.colors.get(path).map(String::as_str)
    }

    /// Barva jako složky RGB.
    pub fn rgb(&self, path: &str) -> Option<(u8, u8, u8)> {
        self.color(path).and_then(parse_hex)
    }

    pub fn set_icon(&mut self, path: &str, icon: Option<&str>) {
        set(&mut self.icons, path, icon.filter(|i| !i.trim().is_empty()));
    }

    /// Nastaví barvu (`#rrggbb`); neplatná hodnota barvu odstraní.
    pub fn set_color(&mut self, path: &str, color: Option<&str>) {
        set(
            &mut self.colors,
            path,
            color.filter(|c| parse_hex(c).is_some()),
        );
    }

    /// Přesune styl z `from` na `to`, u složky i styl všeho uvnitř.
    pub fn move_path(&mut self, from: &str, to: &str) {
        for map in [&mut self.icons, &mut self.colors] {
            let prefix = format!("{from}/");
            let moved: Vec<String> = map
                .keys()
                .filter(|k| *k == from || k.starts_with(&prefix))
                .cloned()
                .collect();
            for key in moved {
                if let Some(value) = map.remove(&key) {
                    map.insert(format!("{to}{}", &key[from.len()..]), value);
                }
            }
        }
    }

    /// Zapomene styl položky a všeho uvnitř (po přesunu do koše).
    pub fn remove_path(&mut self, path: &str) {
        let prefix = format!("{path}/");
        for map in [&mut self.icons, &mut self.colors] {
            map.retain(|k, _| k != path && !k.starts_with(&prefix));
        }
    }
}

fn set(map: &mut BTreeMap<String, String>, path: &str, value: Option<&str>) {
    match value {
        Some(value) => {
            map.insert(path.to_owned(), value.trim().to_owned());
        }
        None => {
            map.remove(path);
        }
    }
}

fn parse_hex(color: &str) -> Option<(u8, u8, u8)> {
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((part(0)?, part(2)?, part(4)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads_icons_and_colors_ignoring_invalid_values() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut style = TreeStyle::default();
        style.set_icon("Projekty", Some("★"));
        style.set_color("Projekty/Samar.md", Some("#00aa00"));
        style.set_color("špatná.md", Some("zelená"));
        assert_eq!(style.color("špatná.md"), None);
        style.save(&vault).unwrap();

        let loaded = TreeStyle::load(&vault);
        assert_eq!(loaded, style);
        assert_eq!(loaded.icon("Projekty"), Some("★"));
        assert_eq!(loaded.rgb("Projekty/Samar.md"), Some((0, 170, 0)));

        fs::write(
            vault.samar_dir().join(FILE),
            "[colors]\n\"a.md\" = \"nic\"\n[icons]\n\"b.md\" = \" \"\n",
        )
        .unwrap();
        assert_eq!(TreeStyle::load(&vault), TreeStyle::default());
        fs::write(vault.samar_dir().join(FILE), "rozbité {{").unwrap();
        assert_eq!(TreeStyle::load(&vault), TreeStyle::default());
    }

    #[test]
    fn style_follows_moves_of_files_and_folders_and_is_dropped_with_trash() {
        let mut style = TreeStyle::default();
        style.set_icon("A", Some("★"));
        style.set_color("A/x.md", Some("#112233"));
        style.set_color("AB.md", Some("#445566"));
        style.move_path("A", "Q/B");
        assert_eq!(style.icon("Q/B"), Some("★"));
        assert_eq!(style.color("Q/B/x.md"), Some("#112233"));
        assert_eq!(style.color("AB.md"), Some("#445566"));
        style.remove_path("Q/B");
        assert_eq!(style.icon("Q/B"), None);
        assert_eq!(style.color("Q/B/x.md"), None);
        style.set_color("AB.md", None);
        assert_eq!(style, TreeStyle::default());
    }
}
