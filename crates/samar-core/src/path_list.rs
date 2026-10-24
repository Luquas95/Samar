//! Seznam cest poznámek uložený v TOML: nedávné soubory a záložky.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::error::VaultError;

/// Uspořádaný seznam relativních cest bez duplicit. Při přejmenování a přesunu se cesty
/// přesouvají s položkami, po smazání mizí.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathList {
    #[serde(default)]
    paths: Vec<String>,
}

impl PathList {
    /// Načte seznam. Chybějící nebo rozbitý soubor dá prázdný seznam: je to jen pomůcka
    /// pro navigaci, nic nespadne.
    pub fn load(file: &Path) -> Self {
        let mut list: Self = fs::read_to_string(file)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        list.dedup();
        list
    }

    pub fn save(&self, file: &Path) -> Result<(), VaultError> {
        let text = toml::to_string_pretty(self).map_err(|e| VaultError::Invalid {
            path: file.to_owned(),
            message: e.to_string(),
        })?;
        write_atomic(file, text.as_bytes()).map_err(|e| VaultError::io(file, e))
    }

    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    pub fn contains(&self, path: &str) -> bool {
        self.paths.iter().any(|p| p == path)
    }

    /// Dá `path` na začátek (nejnovější první); starší položky nad `limit` zahodí.
    pub fn touch(&mut self, path: &str, limit: usize) {
        self.paths.retain(|p| p != path);
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(limit);
    }

    /// Přidá `path` na konec, nebo ho odebere, když už v seznamu je. Vrací, zda v seznamu je.
    pub fn toggle(&mut self, path: &str) -> bool {
        if self.contains(path) {
            self.paths.retain(|p| p != path);
            false
        } else {
            self.paths.push(path.to_owned());
            true
        }
    }

    /// Přesune `from` na `to`, u složky i všechno uvnitř.
    pub fn move_path(&mut self, from: &str, to: &str) {
        let prefix = format!("{from}/");
        for path in &mut self.paths {
            if path == from {
                *path = to.to_owned();
            } else if let Some(rest) = path.strip_prefix(&prefix) {
                *path = format!("{to}/{rest}");
            }
        }
        self.dedup();
    }

    /// Odebere `path` a všechno uvnitř (po smazání).
    pub fn remove_path(&mut self, path: &str) {
        let prefix = format!("{path}/");
        self.paths.retain(|p| p != path && !p.starts_with(&prefix));
    }

    fn dedup(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.paths
            .retain(|p| !p.is_empty() && seen.insert(p.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(paths: &[&str]) -> PathList {
        PathList {
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    #[test]
    fn touch_moves_to_front_without_duplicates_and_limits() {
        let mut l = list(&["a.md", "b.md", "c.md"]);
        l.touch("c.md", 3);
        assert_eq!(l.paths(), ["c.md", "a.md", "b.md"]);
        l.touch("d.md", 3);
        assert_eq!(l.paths(), ["d.md", "c.md", "a.md"]);
    }

    #[test]
    fn toggle_adds_at_end_and_removes() {
        let mut l = list(&["a.md"]);
        assert!(l.toggle("b.md"));
        assert_eq!(l.paths(), ["a.md", "b.md"]);
        assert!(!l.toggle("a.md"));
        assert_eq!(l.paths(), ["b.md"]);
    }

    #[test]
    fn move_and_remove_follow_folders() {
        let mut l = list(&["dir/a.md", "dir/sub/b.md", "dirx/c.md", "z.md"]);
        l.move_path("dir", "moved");
        assert_eq!(
            l.paths(),
            ["moved/a.md", "moved/sub/b.md", "dirx/c.md", "z.md"]
        );
        l.move_path("z.md", "dirx/c.md");
        assert_eq!(l.paths(), ["moved/a.md", "moved/sub/b.md", "dirx/c.md"]);
        l.remove_path("moved");
        assert_eq!(l.paths(), ["dirx/c.md"]);
    }

    #[test]
    fn saves_loads_and_survives_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("list.toml");
        assert_eq!(PathList::load(&file), PathList::default());
        let l = list(&["a.md", "b/c.md"]);
        l.save(&file).unwrap();
        assert_eq!(PathList::load(&file), l);
        fs::write(&file, "paths = [[").unwrap();
        assert_eq!(PathList::load(&file), PathList::default());
        fs::write(&file, "paths = [\"a.md\", \"a.md\", \"\"]").unwrap();
        assert_eq!(PathList::load(&file).paths(), ["a.md"]);
    }
}
