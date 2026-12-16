use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use notify::event::{ModifyKind, RenameMode};
use notify::{EventKind as NotifyKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::error::VaultError;
use crate::vault::Vault;

/// Prodleva, po kterou se slučují série událostí (jedno uložení jich vyrobí několik).
const DEBOUNCE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Created,
    Modified,
    Removed,
    /// Přejmenování nebo přesun; `VaultEvent::path` je nová cesta.
    Renamed {
        from: String,
    },
}

/// Změna ve vaultu z jiného programu (nebo od nás samotných). Cesta je relativní k vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultEvent {
    pub kind: EventKind,
    pub path: String,
}

/// Drží sledování vaultu naživu; po zahození skončí.
#[must_use = "po zahození handlu se sledování vaultu zastaví"]
pub struct VaultWatcher {
    _watcher: RecommendedWatcher,
}

impl std::fmt::Debug for VaultWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultWatcher").finish_non_exhaustive()
    }
}

/// Sleduje vault (rekurzivně) a po každé sérii změn zavolá `on_events` s tím, co se stalo.
/// Skryté soubory a složky (`.samar`, `.git`, dočasné soubory z atomického zápisu) se ignorují.
pub fn watch(
    vault: &Vault,
    on_events: impl Fn(Vec<VaultEvent>) + Send + 'static,
) -> Result<VaultWatcher, VaultError> {
    let (tx, rx) = mpsc::channel::<notify::Event>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event {
            // Příjemce může být pryč, pak už na události nikdo nečeká.
            let _ = tx.send(event);
        }
    })?;
    watcher.watch(vault.root(), RecursiveMode::Recursive)?;

    let root = vault.root().to_owned();
    let vault = vault.clone();
    thread::Builder::new()
        .name("samar-vault-watch".into())
        .spawn(move || {
            // Vlákno skončí, jakmile se zahodí watcher (a s ním odesílatel `tx`).
            while let Ok(first) = rx.recv() {
                thread::sleep(DEBOUNCE);
                let mut raw = vec![first];
                raw.extend(rx.try_iter());
                let events = convert(&vault, raw);
                if !events.is_empty() {
                    on_events(events);
                }
            }
        })
        .map_err(|e| VaultError::io(root, e))?;

    Ok(VaultWatcher { _watcher: watcher })
}

/// Převede události `notify` na události vaultu, bez skrytých cest a bez duplicit.
fn convert(vault: &Vault, raw: Vec<notify::Event>) -> Vec<VaultEvent> {
    let relative = |path: &Path| vault.relative(path).filter(|rel| !is_hidden(rel));
    let mut events: Vec<VaultEvent> = Vec::new();
    let mut push = |kind: EventKind, path: String| {
        let event = VaultEvent { kind, path };
        if !events.contains(&event) {
            events.push(event);
        }
    };

    for event in raw {
        match event.kind {
            NotifyKind::Create(_) => {
                for path in event.paths.iter().filter_map(|p| relative(p)) {
                    push(EventKind::Created, path);
                }
            }
            NotifyKind::Remove(_) => {
                for path in event.paths.iter().filter_map(|p| relative(p)) {
                    push(EventKind::Removed, path);
                }
            }
            NotifyKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                if let [from, to] = event.paths.as_slice() {
                    match (relative(from), relative(to)) {
                        (Some(from), Some(to)) => push(EventKind::Renamed { from }, to),
                        (Some(from), None) => push(EventKind::Removed, from),
                        (None, Some(to)) => push(EventKind::Created, to),
                        (None, None) => {}
                    }
                }
            }
            // Půlka přejmenování, jejíž druhou půlku jsme nedostali: přesun z/do vaultu.
            NotifyKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                for path in event.paths.iter().filter_map(|p| relative(p)) {
                    push(EventKind::Removed, path);
                }
            }
            NotifyKind::Modify(ModifyKind::Name(RenameMode::To)) => {
                for path in event.paths.iter().filter_map(|p| relative(p)) {
                    push(EventKind::Created, path);
                }
            }
            NotifyKind::Modify(_) => {
                for path in event.paths.iter().filter_map(|p| relative(p)) {
                    push(EventKind::Modified, path);
                }
            }
            NotifyKind::Access(_) | NotifyKind::Any | NotifyKind::Other => {}
        }
    }
    events
}

/// Cesta obsahuje skrytou složku nebo soubor (název začíná tečkou).
fn is_hidden(relative: &str) -> bool {
    relative.split('/').any(|part| part.starts_with('.'))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use super::*;
    use crate::write_atomic;

    struct Rig {
        _dir: tempfile::TempDir,
        vault: Vault,
        rx: mpsc::Receiver<Vec<VaultEvent>>,
        _watcher: VaultWatcher,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let (tx, rx) = mpsc::channel();
        let watcher = watch(&vault, move |events| {
            let _ = tx.send(events);
        })
        .unwrap();
        Rig {
            _dir: dir,
            vault,
            rx,
            _watcher: watcher,
        }
    }

    /// Sbírá události, dokud neprojde `done` nebo neuplyne limit.
    fn collect_until(rig: &Rig, done: impl Fn(&[VaultEvent]) -> bool) -> Vec<VaultEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut all = Vec::new();
        while Instant::now() < deadline && !done(&all) {
            if let Ok(batch) = rig.rx.recv_timeout(Duration::from_millis(200)) {
                all.extend(batch);
            }
        }
        all
    }

    fn has(events: &[VaultEvent], kind: &EventKind, path: &str) -> bool {
        events.iter().any(|e| &e.kind == kind && e.path == path)
    }

    #[test]
    fn reports_created_modified_and_removed_notes() {
        let rig = rig();
        let path = rig.vault.resolve("Nová.md").unwrap();

        fs::write(&path, "a").unwrap();
        let events = collect_until(&rig, |e| has(e, &EventKind::Created, "Nová.md"));
        assert!(has(&events, &EventKind::Created, "Nová.md"), "{events:?}");

        fs::write(&path, "b").unwrap();
        let events = collect_until(&rig, |e| has(e, &EventKind::Modified, "Nová.md"));
        assert!(has(&events, &EventKind::Modified, "Nová.md"), "{events:?}");

        fs::remove_file(&path).unwrap();
        let events = collect_until(&rig, |e| has(e, &EventKind::Removed, "Nová.md"));
        assert!(has(&events, &EventKind::Removed, "Nová.md"), "{events:?}");
    }

    #[test]
    fn reports_rename_with_old_and_new_path() {
        let rig = rig();
        let from = rig.vault.resolve("a.md").unwrap();
        fs::write(&from, "a").unwrap();
        collect_until(&rig, |e| has(e, &EventKind::Created, "a.md"));

        fs::rename(&from, rig.vault.resolve("b.md").unwrap()).unwrap();
        let renamed = EventKind::Renamed {
            from: "a.md".into(),
        };
        let events = collect_until(&rig, |e| has(e, &renamed, "b.md"));
        assert!(has(&events, &renamed, "b.md"), "{events:?}");
    }

    #[test]
    fn atomic_write_shows_up_as_the_note_without_temp_files() {
        let rig = rig();
        let path = rig.vault.resolve("a.md").unwrap();
        fs::write(&path, "a").unwrap();
        collect_until(&rig, |e| has(e, &EventKind::Created, "a.md"));

        write_atomic(&path, b"b").unwrap();
        let events = collect_until(&rig, |e| e.iter().any(|ev| ev.path == "a.md"));
        assert!(events.iter().any(|e| e.path == "a.md"), "{events:?}");
        assert!(
            events.iter().all(|e| !e.path.contains("samar-tmp")),
            "{events:?}"
        );
    }

    #[test]
    fn ignores_hidden_files_and_samar_dir() {
        let rig = rig();
        fs::create_dir_all(rig.vault.cache_dir()).unwrap();
        fs::write(rig.vault.cache_dir().join("index.sqlite"), "x").unwrap();
        fs::write(rig.vault.root().join(".skryté.md"), "x").unwrap();
        fs::write(rig.vault.resolve("viditelná.md").unwrap(), "x").unwrap();

        let events = collect_until(&rig, |e| has(e, &EventKind::Created, "viditelná.md"));
        assert!(
            events
                .iter()
                .all(|e| !e.path.starts_with('.') && !e.path.contains(".samar")),
            "{events:?}"
        );
    }

    #[test]
    fn hidden_detection() {
        assert!(is_hidden(".samar/theme.toml"));
        assert!(is_hidden("a/.git/x"));
        assert!(!is_hidden("a/b.md"));
    }
}
