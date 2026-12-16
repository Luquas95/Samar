//! Smazané soubory vaultu: koš systému (desktop, XDG Trash) a skrytá složka `.samar/trash`
//! (Android, kde koš systému není; na desktopu se ukáže, když vault přišel synchronizací
//! z telefonu). Pohled „Smazané a historie“ z nich obnovuje a vysypává.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::vault::Vault;

/// Složka koše ve vaultu (Android).
pub(crate) const LOCAL_TRASH: &str = ".samar/trash";

/// Jedna položka v koši.
#[derive(Debug, Clone)]
pub struct Trashed {
    /// Původní cesta od kořene vaultu.
    pub path: String,
    /// Kdy byla smazána, v UTC (u `.samar/trash` čas poslední změny souboru).
    pub deleted: Option<DateTime<Utc>>,
    pub is_dir: bool,
    place: Place,
}

#[derive(Debug, Clone)]
enum Place {
    /// Soubor nebo složka v `.samar/trash`.
    Local(PathBuf),
    /// Položka koše systému.
    #[cfg(not(target_os = "android"))]
    System(trash::TrashItem),
}

impl Trashed {
    /// Leží v koši systému (ne ve `.samar/trash`)?
    pub fn in_system_trash(&self) -> bool {
        !matches!(self.place, Place::Local(_))
    }
}

/// Smazané položky vaultu od nejnovější.
pub fn list(vault: &Vault) -> Vec<Trashed> {
    let mut items = list_local(vault);
    #[cfg(not(target_os = "android"))]
    items.extend(list_system(vault));
    items.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.path.cmp(&b.path)));
    items
}

/// Vrátí položku na původní místo; je-li obsazené, pod volným názvem („Název 1.md“), u koše
/// systému s chybou. Vrací cestu obnovené položky.
pub fn restore(vault: &Vault, item: &Trashed) -> Result<String, String> {
    match &item.place {
        Place::Local(file) => restore_local(vault, file, &item.path),
        #[cfg(not(target_os = "android"))]
        Place::System(entry) => {
            if fs::symlink_metadata(vault.root().join(&item.path)).is_ok() {
                return Err(format!(
                    "Na místě „{}“ už něco je; přejmenuj to a zkus obnovit znovu.",
                    item.path
                ));
            }
            trash::os_limited::restore_all([entry.clone()]).map_err(|e| e.to_string())?;
            Ok(item.path.clone())
        }
    }
}

/// Smaže položky natrvalo.
pub fn purge(vault: &Vault, items: &[Trashed]) -> Result<(), String> {
    #[cfg(not(target_os = "android"))]
    let mut system = Vec::new();
    for item in items {
        match &item.place {
            Place::Local(file) => {
                let file = checked_local(vault, file)?;
                let removed = if item.is_dir {
                    fs::remove_dir_all(&file)
                } else {
                    fs::remove_file(&file)
                };
                removed.map_err(|e| format!("{}: {e}", file.display()))?;
            }
            #[cfg(not(target_os = "android"))]
            Place::System(entry) => system.push(entry.clone()),
        }
    }
    #[cfg(not(target_os = "android"))]
    if !system.is_empty() {
        trash::os_limited::purge_all(system).map_err(|e| e.to_string())?;
    }
    remove_empty_dirs(&vault.root().join(LOCAL_TRASH));
    Ok(())
}

/// Volná cesta pro obnovení `path`: ona sama, jinak „Název 1.md“, „Název 2.md“…
pub(crate) fn free_path(vault: &Vault, path: &str) -> Result<String, String> {
    let taken = |candidate: &str| fs::symlink_metadata(vault.root().join(candidate)).is_ok();
    if !taken(path) {
        return Ok(path.to_owned());
    }
    let (parent, name) = path.rsplit_once('/').map_or(("", path), |(p, n)| (p, n));
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (1..1000)
        .map(|n| {
            let file = format!("{stem} {n}{extension}");
            if parent.is_empty() {
                file
            } else {
                format!("{parent}/{file}")
            }
        })
        .find(|candidate| !taken(candidate))
        .ok_or_else(|| format!("Pro obnovení „{path}“ není volný název."))
}

/// Položky `.samar/trash`. Položkou je každý soubor: smazanou složku od složky, ve které leží
/// smazané soubory, z adresáře rozeznat nejde, takže se obnovuje po souborech.
fn list_local(vault: &Vault) -> Vec<Trashed> {
    let root = vault.root().join(LOCAL_TRASH);
    if crate::history::inside_samar(vault, LOCAL_TRASH).is_err()
        || !fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir())
    {
        return Vec::new();
    }
    let mut items = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let Some(relative) = path
                .strip_prefix(&root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
            else {
                continue;
            };
            let deleted = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| DateTime::from_timestamp(i64::try_from(d.as_secs()).ok()?, 0));
            items.push(Trashed {
                path: original_name(&relative),
                deleted,
                is_dir: false,
                place: Place::Local(path),
            });
        }
    }
    items
}

/// `Poznámka.md.2` (druhá smazaná téhož jména) → `Poznámka.md`.
fn original_name(relative: &str) -> String {
    match relative.rsplit_once('.') {
        Some((base, n))
            if !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit())
                && base
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.contains('.')) =>
        {
            base.to_owned()
        }
        _ => relative.to_owned(),
    }
}

/// Cesta v `.samar/trash` ověřená proti symbolickým odkazům.
fn checked_local(vault: &Vault, file: &Path) -> Result<PathBuf, String> {
    let relative = file
        .strip_prefix(vault.root())
        .map_err(|_| format!("{}: mimo vault", file.display()))?
        .to_string_lossy()
        .replace('\\', "/");
    if !relative.starts_with(&format!("{LOCAL_TRASH}/")) {
        return Err(format!("{}: mimo koš vaultu", file.display()));
    }
    crate::history::inside_samar(vault, &relative)
}

fn restore_local(vault: &Vault, file: &Path, original: &str) -> Result<String, String> {
    let file = checked_local(vault, file)?;
    let target = free_path(vault, original)?;
    let to = vault.resolve(&target).map_err(|e| e.to_string())?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::rename(&file, &to).map_err(|e| format!("{}: {e}", file.display()))?;
    remove_empty_dirs(&vault.root().join(LOCAL_TRASH));
    Ok(target)
}

fn remove_empty_dirs(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let path = entry.path();
            remove_empty_dirs(&path);
            let _ = fs::remove_dir(&path);
        }
    }
}

/// Položky koše systému smazané z tohoto vaultu.
#[cfg(not(target_os = "android"))]
fn list_system(vault: &Vault) -> Vec<Trashed> {
    let Ok(entries) = trash::os_limited::list() else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|entry| {
            let original = entry.original_path();
            let relative = original
                .strip_prefix(vault.root())
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            if relative.is_empty() || relative.starts_with(".samar") {
                return None;
            }
            let deleted = DateTime::from_timestamp(entry.time_deleted, 0);
            let is_dir = trash::os_limited::metadata(&entry)
                .is_ok_and(|m| matches!(m.size, trash::TrashItemSize::Entries(_)));
            Some(Trashed {
                path: relative,
                deleted,
                is_dir,
                place: Place::System(entry),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(vault: &Vault) -> Vec<Trashed> {
        let mut items = list_local(vault);
        items.sort_by(|a, b| a.path.cmp(&b.path));
        items
    }

    #[test]
    fn the_vault_trash_lists_restores_and_purges() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let trash = dir.path().join(LOCAL_TRASH);
        fs::create_dir_all(trash.join("A")).unwrap();
        fs::write(trash.join("A/n.md"), "první").unwrap();
        fs::write(trash.join("A/n.md.1"), "druhá").unwrap();
        fs::write(trash.join("b.md"), "b").unwrap();
        let items = local(&vault);
        let paths: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(paths, ["A/n.md", "A/n.md", "b.md"]);
        assert!(items.iter().all(|i| !i.in_system_trash()));

        // Obnovení: první na původní místo, druhá vedle pod volným názvem.
        assert_eq!(restore(&vault, &items[0]).unwrap(), "A/n.md");
        assert_eq!(restore(&vault, &items[1]).unwrap(), "A/n 1.md");
        assert!(dir.path().join("A/n.md").exists() && dir.path().join("A/n 1.md").exists());
        // Vysypání smaže zbytek i prázdné složky koše.
        purge(&vault, &local(&vault)).unwrap();
        assert!(local(&vault).is_empty());
        assert!(!trash.join("A").exists());
    }

    #[test]
    fn original_names_drop_only_the_collision_number() {
        assert_eq!(original_name("a/n.md.3"), "a/n.md");
        assert_eq!(original_name("a/n.md"), "a/n.md");
        assert_eq!(original_name("v1.2"), "v1.2");
        assert_eq!(original_name("verze.2026"), "verze.2026");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_trash_is_ignored() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("cizí.md"), "x").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::create_dir_all(dir.path().join(".samar")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join(LOCAL_TRASH)).unwrap();
        assert!(list_local(&vault).is_empty());
    }
}
