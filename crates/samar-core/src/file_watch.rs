//! Sledování jednotlivých souborů (nastavení): při vytvoření, změně nebo smazání zavolá
//! `on_change`. Sleduje se nadřazená složka, protože editory ukládají přes dočasný soubor
//! a přejmenování. Série událostí z jednoho uložení se sloučí.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Prodleva, po kterou se slučují události z jednoho uložení.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// Drží sledování naživu; po zahození skončí.
#[must_use = "po zahození handlu se sledování souborů zastaví"]
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
}

impl std::fmt::Debug for FileWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileWatcher").finish_non_exhaustive()
    }
}

/// Sleduje soubory `paths` (jejich složky se založí, chybí-li).
pub fn watch_files(
    paths: &[PathBuf],
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<FileWatcher> {
    let watched: Vec<(PathBuf, OsString)> = paths
        .iter()
        .filter_map(|path| {
            let dir = path.parent().filter(|d| !d.as_os_str().is_empty())?;
            Some((dir.to_owned(), path.file_name()?.to_owned()))
        })
        .collect();
    let (tx, rx) = mpsc::channel::<()>();
    let names: Vec<(PathBuf, OsString)> = watched.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let relevant = event.kind.is_create() || event.kind.is_modify() || event.kind.is_remove();
        let ours = event.paths.iter().any(|p| {
            names.iter().any(|(dir, name)| {
                p.file_name() == Some(name.as_os_str()) && p.parent() == Some(dir.as_path())
            })
        });
        if relevant && ours {
            let _ = tx.send(());
        }
    })?;
    let mut dirs: Vec<&Path> = watched.iter().map(|(dir, _)| dir.as_path()).collect();
    dirs.sort();
    dirs.dedup();
    for dir in dirs {
        let _ = std::fs::create_dir_all(dir);
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
    }
    thread::Builder::new()
        .name("samar-config-watch".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                thread::sleep(DEBOUNCE);
                while rx.try_recv().is_ok() {}
                on_change();
            }
        })
        .map_err(|e| notify::Error::generic(&e.to_string()))?;
    Ok(FileWatcher { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_changes_of_watched_files_only() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".samar").join("config.toml");
        let (tx, rx) = mpsc::channel();
        let _watcher = watch_files(std::slice::from_ref(&config), move || {
            let _ = tx.send(());
        })
        .unwrap();
        std::fs::write(dir.path().join(".samar").join("jiný.toml"), "x").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(600)).is_err());
        let tmp = config.with_extension("tmp");
        std::fs::write(&tmp, "[modules]\n").unwrap();
        std::fs::rename(&tmp, &config).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
