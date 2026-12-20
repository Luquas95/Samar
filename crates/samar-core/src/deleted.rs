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
    sort_newest_first(&mut items);
    items
}

/// Jako [`list`], ale na výpis koše systému čeká nejvýš `limit` (okno aplikace nesmí zamrznout).
/// Výpis prochází koše na všech připojených discích a nedostupný síťový disk (SMB, NFS) ho
/// zdrží na sekundy až minuty. Druhá hodnota říká, že koš systému včas neodpověděl a seznam
/// je jen z koše ve vaultu.
pub fn list_bounded(vault: &Vault, limit: std::time::Duration) -> (Vec<Trashed>, bool) {
    let mut items = list_local(vault);
    #[cfg(not(target_os = "android"))]
    let unavailable = match system_entries(limit) {
        Some(entries) => {
            items.extend(system_items(vault, entries));
            false
        }
        None => true,
    };
    #[cfg(target_os = "android")]
    let unavailable = {
        let _ = limit;
        false
    };
    sort_newest_first(&mut items);
    (items, unavailable)
}

fn sort_newest_first(items: &mut [Trashed]) {
    items.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.path.cmp(&b.path)));
}

/// Naposledy smazaná položka s původní cestou `path` („Zpět“ po smazání). Koš ve vaultu se
/// prohledá první, koš systému (pomalejší výpis) jen když tam není.
pub fn find(vault: &Vault, path: &str) -> Option<Trashed> {
    let newest = |items: Vec<Trashed>| {
        items
            .into_iter()
            .filter(|item| item.path == path)
            .max_by(|a, b| a.deleted.cmp(&b.deleted))
    };
    let local = newest(list_local(vault)).or_else(|| local_folder(vault, path));
    #[cfg(not(target_os = "android"))]
    let local = local.or_else(|| newest(list_system(vault)));
    local
}

/// Naposledy smazaná složka `path` v `.samar/trash` (`Složka`, při kolizi `Složka.1`…), celá
/// i s podsložkami. Výpis koše ukazuje jen soubory (viz [`list_local`]), „Zpět“ po smazání
/// složky ale ví, že smazal složku, a vrátí ji najednou. Nejnovější je ta, jejíž soubory mají
/// nejpozdější čas (přesun do koše ho nastaví na čas smazání).
fn local_folder(vault: &Vault, path: &str) -> Option<Trashed> {
    let relative = path.trim_end_matches('/');
    if relative.is_empty() {
        return None;
    }
    let trash = crate::history::inside_samar(vault, LOCAL_TRASH).ok()?;
    if !fs::symlink_metadata(&trash).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let base = crate::history::inside_samar(vault, &format!("{LOCAL_TRASH}/{relative}")).ok()?;
    let name = base.file_name()?.to_string_lossy().into_owned();
    let parent = base.parent()?;
    let candidates = std::iter::once(base.clone()).chain(
        fs::read_dir(parent)
            .ok()?
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .strip_prefix(&format!("{name}."))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(|entry| entry.path()),
    );
    candidates
        .filter(|dir| fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()))
        .map(|dir| (newest_inside(&dir), dir))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(deleted, dir)| Trashed {
            path: relative.to_owned(),
            deleted,
            is_dir: true,
            place: Place::Local(dir),
        })
}

/// Nejpozdější čas změny souboru ve složce (i v podsložkách).
fn newest_inside(dir: &Path) -> Option<DateTime<Utc>> {
    let mut newest = None;
    let mut stack = vec![dir.to_owned()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if let Some(time) = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| DateTime::from_timestamp(i64::try_from(d.as_secs()).ok()?, 0))
            {
                newest = newest.max(Some(time));
            }
        }
    }
    newest
}

/// Vrátí položku na původní místo; je-li obsazené, pod volným názvem („Název 1.md“), u koše
/// systému s chybou. Vrací cestu obnovené položky.
pub fn restore(vault: &Vault, item: &Trashed) -> Result<String, String> {
    match &item.place {
        Place::Local(file) => restore_local(vault, file, &item.path),
        #[cfg(not(target_os = "android"))]
        Place::System(entry) => {
            restore_target(vault, &item.path)?;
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
                removed.map_err(|e| format!("{}: {}", file.display(), crate::io_message(&e)))?;
            }
            #[cfg(not(target_os = "android"))]
            Place::System(entry) => system.push(entry.clone()),
        }
    }
    #[cfg(not(target_os = "android"))]
    if !system.is_empty() {
        trash::os_limited::purge_all(system).map_err(|e| e.to_string())?;
    }
    remove_trash_dirs(vault);
    Ok(())
}

/// Smaže prázdné složky `.samar/trash`, je-li to skutečná složka ve vaultu.
fn remove_trash_dirs(vault: &Vault) {
    if let Ok(root) = crate::history::inside_samar(vault, LOCAL_TRASH)
        && fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir())
    {
        remove_empty_dirs(&root);
    }
}

/// Cíl obnovení uvnitř vaultu: žádná část cesty není skrytá (`.samar`, `.git`…) a žádná už
/// existující část není symbolický odkaz, takže zápis ani vytvoření složek nevedou mimo vault.
pub(crate) fn restore_target(vault: &Vault, relative: &str) -> Result<PathBuf, String> {
    let refused = || format!("„{relative}“: obnovit jde jen do běžné složky vaultu.");
    let path = vault.resolve(relative).map_err(|e| e.to_string())?;
    let inner = path.strip_prefix(vault.root()).map_err(|_| refused())?;
    if inner
        .components()
        .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
    {
        return Err(refused());
    }
    let mut current = vault.root().to_owned();
    for part in inner.components() {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(refused()),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(path)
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
    let to = restore_target(vault, &target)?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("{}: {}", parent.display(), crate::io_message(&e)))?;
    }
    fs::rename(&file, &to).map_err(|e| format!("{}: {}", file.display(), crate::io_message(&e)))?;
    remove_trash_dirs(vault);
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

/// Výpis koše systému přetáhl limit a pořád visí (nedostupný disk): další omezený výpis se
/// nespouští, dokud nedoběhne. Souběžné výpisy, které stihnou limit, se navzájem neblokují.
#[cfg(not(target_os = "android"))]
static SYSTEM_HUNG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Položky koše systému, nebo `None`, když výpis nedoběhne do `limit`. Výpis běží ve vlastním
/// vlákně; visící vlákno se nechá doběhnout.
#[cfg(not(target_os = "android"))]
fn system_entries(limit: std::time::Duration) -> Option<Vec<trash::TrashItem>> {
    use std::sync::atomic::Ordering;
    if SYSTEM_HUNG.load(Ordering::Acquire) {
        return None;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let finished = std::sync::Arc::clone(&done);
    std::thread::Builder::new()
        .name("samar-trash-list".into())
        .spawn(move || {
            let entries = trash::os_limited::list();
            finished.store(true, Ordering::Release);
            // Výpis, který přetáhl limit, po doběhnutí uvolní další výpisy.
            SYSTEM_HUNG.store(false, Ordering::Release);
            let _ = sender.send(entries);
        })
        .ok()?;
    let entries = receiver.recv_timeout(limit).ok();
    if entries.is_none() {
        // Nejdřív příznak, pak kontrola: když vlákno mezitím doběhlo, příznak se hned zruší,
        // jinak ho zruší vlákno samo.
        SYSTEM_HUNG.store(true, Ordering::Release);
        if done.load(Ordering::Acquire) {
            SYSTEM_HUNG.store(false, Ordering::Release);
        }
    }
    // Chyba výpisu (koš neexistuje) je prázdný koš, ne nedostupný.
    Some(entries?.unwrap_or_default())
}

/// Položky koše systému smazané z tohoto vaultu.
#[cfg(not(target_os = "android"))]
fn list_system(vault: &Vault) -> Vec<Trashed> {
    trash::os_limited::list()
        .map(|entries| system_items(vault, entries))
        .unwrap_or_default()
}

/// Z položek koše systému ty, které pocházejí z tohoto vaultu.
#[cfg(not(target_os = "android"))]
fn system_items(vault: &Vault, entries: Vec<trash::TrashItem>) -> Vec<Trashed> {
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
    fn undo_restores_a_trashed_folder_whole_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let trash = dir.path().join(LOCAL_TRASH);
        // Smazaná složka s podsložkou a dvěma soubory (tak ji do koše přesune Android).
        fs::create_dir_all(trash.join("H/Pod/Hlubší")).unwrap();
        fs::write(trash.join("H/Pod/a.md"), "a").unwrap();
        fs::write(trash.join("H/Pod/Hlubší/b.md"), "b").unwrap();
        fs::create_dir_all(dir.path().join("H")).unwrap();

        let item = find(&vault, "H/Pod").expect("složka v koši");
        assert!(item.is_dir);
        assert_eq!(restore(&vault, &item).unwrap(), "H/Pod");
        assert_eq!(
            fs::read_to_string(dir.path().join("H/Pod/a.md")).unwrap(),
            "a"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("H/Pod/Hlubší/b.md")).unwrap(),
            "b"
        );
        assert!(!trash.join("H").exists());
        assert!(find(&vault, "H/Pod").is_none());

        // Na místě mezitím vznikla jiná složka: nic se nepřepíše, obnoví se vedle.
        fs::create_dir_all(trash.join("H/Pod.1")).unwrap();
        fs::write(trash.join("H/Pod.1/c.md"), "smazaná").unwrap();
        fs::write(dir.path().join("H/Pod/c.md"), "nová").unwrap();
        let item = find(&vault, "H/Pod").expect("druhá smazaná složka");
        assert_eq!(restore(&vault, &item).unwrap(), "H/Pod 1");
        assert_eq!(
            fs::read_to_string(dir.path().join("H/Pod/c.md")).unwrap(),
            "nová"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("H/Pod 1/c.md")).unwrap(),
            "smazaná"
        );
    }

    #[test]
    fn undo_picks_the_folder_deleted_last() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let trash = dir.path().join(LOCAL_TRASH);
        fs::create_dir_all(trash.join("Pod")).unwrap();
        fs::create_dir_all(trash.join("Pod.1")).unwrap();
        fs::write(trash.join("Pod/starší.md"), "1").unwrap();
        fs::write(trash.join("Pod.1/novější.md"), "2").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::File::options()
            .write(true)
            .open(trash.join("Pod/starší.md"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let item = find(&vault, "Pod").unwrap();
        assert_eq!(restore(&vault, &item).unwrap(), "Pod");
        assert!(dir.path().join("Pod/novější.md").exists());
        // Starší smazaná složka zůstala v koši a její soubory jdou dál obnovit po jednom.
        assert!(find(&vault, "Pod/starší.md").is_some());
    }

    #[test]
    fn a_bounded_listing_keeps_the_vault_trash_even_without_the_system_trash() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let trash = dir.path().join(LOCAL_TRASH);
        fs::create_dir_all(&trash).unwrap();
        fs::write(trash.join("b.md"), "b").unwrap();
        // Nulový limit: koš systému nestihne odpovědět, koš vaultu se ukáže stejně.
        let (items, _) = list_bounded(&vault, std::time::Duration::ZERO);
        assert!(
            items
                .iter()
                .any(|i| i.path == "b.md" && !i.in_system_trash())
        );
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
    fn restore_targets_stay_in_ordinary_vault_folders() {
        let outside = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("Ven")).unwrap();
        assert!(restore_target(&vault, "Ven/Nová/x.md").is_err());
        assert!(restore_target(&vault, ".samar/config.toml").is_err());
        assert!(restore_target(&vault, "A/.git/x.md").is_err());
        assert!(restore_target(&vault, "A/B/x.md").is_ok());
        // Smazaná poznámka s historií za symlinkem se neobnoví ven.
        let history = dir.path().join(".samar/history/Ven/x.md");
        fs::create_dir_all(&history).unwrap();
        fs::write(history.join("2026-12-16T08-00-00.md"), "x").unwrap();
        let orphan = crate::history::orphans(&vault);
        let version = &orphan[0].versions[0];
        assert!(crate::history::restore_deleted(&vault, &orphan[0].path, version).is_err());
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_history_folder_is_neither_listed_nor_pruned() {
        let outside = tempfile::tempdir().unwrap();
        let note = outside.path().join("a.md");
        fs::create_dir_all(&note).unwrap();
        fs::write(note.join("2000-01-01T00-00-00.md"), "starý").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::create_dir_all(dir.path().join(".samar")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join(".samar/history")).unwrap();
        assert!(crate::history::orphans(&vault).is_empty());
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 16)
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .unwrap();
        crate::history::prune(&vault, crate::history::HistorySettings::default(), now);
        assert!(note.join("2000-01-01T00-00-00.md").exists());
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
