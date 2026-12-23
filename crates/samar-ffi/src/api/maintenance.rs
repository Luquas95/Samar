//! Koš a historie verzí (moduly jádra `samar_core::deleted` a `samar_core::history`).
//!
//! Koš na Androidu je jen `.samar/trash` (koš systému nemá). Historie se zapisuje při uložení
//! z aplikace (`recordVersion`) jen se zapnutým modulem `history` a podle `[history]` (interval,
//! stáří, strop), stejně jako na desktopu.

use samar_core::history::{self, DiffLine};
use samar_core::{deleted, module_ids};

use crate::dto::{DeletedItemsDto, DiffLineDto, NoteVersionDto, OrphanHistoryDto, TrashItemDto};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};
use crate::text::parse_datetime;

/// Formát času verze přes hranici (místní čas, bez časové zóny).
const TIME: &str = "%Y-%m-%dT%H:%M:%S";

fn not_found(message: String) -> FfiError {
    FfiError::new(ErrorCode::NotFound, message)
}

fn io(message: String) -> FfiError {
    FfiError::new(ErrorCode::Io, message)
}

/// `deletedItems()`: položky koše od nejnovější a historie poznámek, které už ve vaultu nejsou.
pub fn deleted_items(state: &VaultState) -> DeletedItemsDto {
    let trash = deleted::list(&state.vault)
        .into_iter()
        .map(|item| TrashItemDto {
            deleted: item
                .deleted
                .map(|time| time.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()),
            path: item.path,
            is_dir: item.is_dir,
        })
        .collect();
    let orphans = history::orphans(&state.vault)
        .into_iter()
        .filter_map(|note| {
            let latest = note.versions.first()?.time.strftime(TIME).to_string();
            Some(OrphanHistoryDto {
                versions: note.versions.len(),
                path: note.path,
                latest,
            })
        })
        .collect();
    DeletedItemsDto { trash, orphans }
}

/// `restoreTrashed()`: vrátí naposledy smazanou položku `path` na původní místo (obsazené =
/// volný název, nic se nepřepíše). Smazaná složka se vrátí celá i s podsložkami („Vrátit“ po
/// smazání), i když ji výpis koše ukazuje po souborech. Vrací cestu obnovené položky.
pub fn restore_trashed(state: &VaultState, path: &str) -> FfiResult<String> {
    let item = deleted::find(&state.vault, path)
        .ok_or_else(|| not_found(format!("„{path}“ v koši není.")))?;
    let restored = deleted::restore(&state.vault, &item).map_err(io)?;
    let mut index = lock(&state.index);
    if item.is_dir {
        let _ = index.sync(&state.vault, &|_| {});
    } else {
        let _ = index.update_file(&restored);
    }
    Ok(restored)
}

/// `purgeTrashed()`: smaže položku koše natrvalo; `None` = vysypat celý koš a zapomenout
/// historii všech smazaných poznámek.
pub fn purge_trashed(state: &VaultState, path: Option<&str>) -> FfiResult<()> {
    let items = deleted::list(&state.vault);
    match path {
        Some(path) => {
            let chosen: Vec<_> = items.into_iter().filter(|item| item.path == path).collect();
            if chosen.is_empty() {
                return Err(not_found(format!("„{path}“ v koši není.")));
            }
            deleted::purge(&state.vault, &chosen).map_err(io)
        }
        None => {
            deleted::purge(&state.vault, &items).map_err(io)?;
            for note in history::orphans(&state.vault) {
                history::forget(&state.vault, &note.path).map_err(io)?;
            }
            Ok(())
        }
    }
}

/// `restoreOrphan()`: obnoví smazanou poznámku z její poslední verze. Vrací cestu.
pub fn restore_orphan(state: &VaultState, path: &str) -> FfiResult<String> {
    let snapshots = history::snapshots(&state.vault, path);
    let latest = snapshots
        .first()
        .ok_or_else(|| not_found(format!("Poznámka „{path}“ nemá historii.")))?;
    let restored = history::restore_deleted(&state.vault, path, latest).map_err(io)?;
    let _ = lock(&state.index).update_file(&restored);
    Ok(restored)
}

/// `forgetHistory()`: smaže všechny verze poznámky.
pub fn forget_history(state: &VaultState, path: &str) -> FfiResult<()> {
    history::forget(&state.vault, path).map_err(io)
}

/// `noteVersions()`: verze poznámky od nejnovější.
pub fn note_versions(state: &VaultState, path: &str) -> Vec<NoteVersionDto> {
    history::snapshots(&state.vault, path)
        .into_iter()
        .map(|snapshot| NoteVersionDto {
            time: snapshot.time.strftime(TIME).to_string(),
            bytes: std::fs::metadata(&snapshot.file).map_or(0, |m| m.len()),
        })
        .collect()
}

/// `readVersion()`: text verze z času `time` (`NoteVersion.time`).
pub fn read_version(state: &VaultState, path: &str, time: &str) -> FfiResult<String> {
    let time = parse_datetime(time)?;
    history::snapshots(&state.vault, path)
        .into_iter()
        .find(|snapshot| snapshot.time == time)
        .ok_or_else(|| not_found(format!("Verze poznámky „{path}“ už neexistuje.")))?
        .read()
        .map_err(io)
}

/// `recordVersion()`: po uložení z aplikace uloží verzi do historie, je-li zapnutý modul
/// `history` (stejné pravidlo jako desktop). Vrací, zda vznikla nová verze.
pub fn record_version(
    state: &VaultState,
    path: &str,
    previous: Option<&str>,
    text: &str,
    now: &str,
) -> FfiResult<bool> {
    let now = parse_datetime(now)?;
    let settings = {
        let loaded = lock(&state.config);
        if !crate::api::modules::enabled(&loaded.config, module_ids::HISTORY) {
            return Ok(false);
        }
        loaded.config.history()
    };
    history::record(&state.vault, path, previous, text, now, settings).map_err(io)
}

/// `diffLines()`: řádkový rozdíl dvou textů.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLineDto> {
    history::diff(old, new)
        .into_iter()
        .map(|line| {
            let (kind, text) = match line {
                DiffLine::Same(text) => ("same", text),
                DiffLine::Added(text) => ("added", text),
                DiffLine::Removed(text) => ("removed", text),
            };
            DiffLineDto {
                kind: kind.to_owned(),
                text,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn trashed_notes_are_listed_restored_and_purged() {
        let vault = TestVault::new(&[("a.md", "A\n"), ("b.md", "B\n")]);
        crate::api::notes::trash(&vault.state, "a.md").expect("koš");
        crate::api::notes::trash(&vault.state, "b.md").expect("koš");
        let items = deleted_items(&vault.state);
        let mut paths: Vec<&str> = items.trash.iter().map(|i| i.path.as_str()).collect();
        paths.sort_unstable();
        assert_eq!(paths, ["a.md", "b.md"]);
        assert!(items.trash.iter().all(|i| !i.is_dir));
        assert!(
            items
                .trash
                .iter()
                .all(|i| i.deleted.as_deref().is_some_and(|d| d.ends_with('Z')))
        );

        assert_eq!(
            restore_trashed(&vault.state, "a.md").expect("obnova"),
            "a.md"
        );
        assert_eq!(vault.read("a.md"), "A\n");
        assert_eq!(
            restore_trashed(&vault.state, "a.md").map_err(|e| e.code),
            Err(ErrorCode::NotFound)
        );
        purge_trashed(&vault.state, Some("b.md")).expect("smazání");
        assert!(deleted_items(&vault.state).trash.is_empty());
    }

    #[test]
    fn versions_are_recorded_only_with_the_history_module() {
        let vault = TestVault::new(&[("a.md", "první\n")]);
        let first = record_version(
            &vault.state,
            "a.md",
            Some("první\n"),
            "druhá\n",
            "2026-12-18T10:00:00",
        )
        .expect("historie");
        assert!(first);
        let versions = note_versions(&vault.state, "a.md");
        // Bez dřívější verze se uloží i stav před úpravou (o sekundu dřív).
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].time, "2026-12-18T10:00:00");
        assert_eq!(
            read_version(&vault.state, "a.md", &versions[0].time).expect("verze"),
            "druhá\n"
        );
        assert_eq!(
            read_version(&vault.state, "a.md", &versions[1].time).expect("verze"),
            "první\n"
        );
        assert_eq!(
            read_version(&vault.state, "a.md", "2000-01-01T00:00:00").map_err(|e| e.code),
            Err(ErrorCode::NotFound)
        );

        vault.configure("[modules]\nhistory = false\n");
        let recorded = record_version(&vault.state, "a.md", None, "třetí\n", "2026-12-18T11:00:00")
            .expect("historie");
        assert!(!recorded);
        assert_eq!(note_versions(&vault.state, "a.md").len(), 2);
    }

    #[test]
    fn deleted_notes_with_history_can_be_restored_or_forgotten() {
        let vault = TestVault::new(&[("a.md", "A\n"), ("b.md", "B\n")]);
        for path in ["a.md", "b.md"] {
            record_version(&vault.state, path, None, "verze\n", "2026-12-18T10:00:00")
                .expect("historie");
            std::fs::remove_file(vault.path(path)).expect("smazání");
        }
        let orphans = deleted_items(&vault.state).orphans;
        assert_eq!(orphans.len(), 2);
        assert_eq!(orphans[0].latest, "2026-12-18T10:00:00");
        assert_eq!(
            restore_orphan(&vault.state, "a.md").expect("obnova"),
            "a.md"
        );
        assert_eq!(vault.read("a.md"), "verze\n");
        forget_history(&vault.state, "b.md").expect("zapomenutí");
        assert!(note_versions(&vault.state, "b.md").is_empty());
    }

    #[test]
    fn diff_marks_added_and_removed_lines() {
        let lines = diff_lines("a\nb\nc\n", "a\nB\nc\n");
        let kinds: Vec<&str> = lines.iter().map(|l| l.kind.as_str()).collect();
        assert_eq!(kinds, ["same", "removed", "added", "same"]);
        assert_eq!(lines[2].text, "B");
    }
}
