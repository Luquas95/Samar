//! Vault: otevření, informace, index, strom a složky.

use std::collections::{HashMap, HashSet};

use samar_core::{DocumentKind, SortMode};
use samar_index::Index;

use crate::dto::{IndexReport, SortDto, TreeEntryDto, VaultInfo, VersionInfo};
use crate::error::{FfiError, FfiResult};
use crate::handle::{VaultState, lock};

/// `version()`.
pub fn version() -> VersionInfo {
    VersionInfo {
        contract: crate::CONTRACT_VERSION,
        core: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

/// `openVault()`: vrátí nový handle.
pub fn open(root: &str, cache_dir: &str, global_config: &str) -> FfiResult<i64> {
    let state = VaultState::open(root, cache_dir, global_config)?;
    Ok(crate::handle::insert(state))
}

/// `vaultInfo()`.
pub fn info(state: &VaultState) -> FfiResult<VaultInfo> {
    let loaded = lock(&state.config);
    let (options, task_warnings) = loaded.config.task_options();
    let mut warnings = loaded.warnings.clone();
    warnings.extend(task_warnings);
    let statuses = crate::api::tasks::statuses_of(&options, &mut warnings);
    Ok(VaultInfo {
        name: state.vault.name(),
        root: state.vault.root().to_string_lossy().into_owned(),
        warnings,
        task_statuses: statuses
            .all()
            .iter()
            .map(crate::api::tasks::status_dto)
            .collect(),
    })
}

/// `syncIndex()`: porovná index s diskem; `rebuild` = index zahodit a sestavit znovu.
pub fn sync_index(state: &VaultState, rebuild: bool) -> FfiResult<IndexReport> {
    // Aplikace volá tohle po synchronizaci, která mohla stáhnout nové nastavení vaultu.
    let _ = state.reload_config();
    let mut index = lock(&state.index);
    if rebuild {
        // `Index::rebuild` index spotřebuje; mezitím drží místo prázdný index v paměti.
        let placeholder = Index::in_memory(state.vault.root())?;
        let old = std::mem::replace(&mut *index, placeholder);
        *index = old.rebuild(&state.vault)?;
    }
    let report = index.sync(&state.vault, &|_| {})?;
    Ok(IndexReport {
        added: report.added,
        updated: report.updated,
        removed: report.removed,
        unchanged: report.unchanged,
    })
}

/// `tree()`.
pub fn tree(state: &VaultState, expanded: Vec<String>, sort: &str) -> FfiResult<Vec<TreeEntryDto>> {
    let sort = match SortDto::parse(sort) {
        Some(SortDto::NameAsc) => SortMode::NameAsc,
        Some(SortDto::NameDesc) => SortMode::NameDesc,
        Some(SortDto::Modified) => SortMode::ModifiedNewest,
        None => return Err(FfiError::invalid(format!("Neznámé řazení „{sort}“."))),
    };
    let expanded: HashSet<String> = expanded.into_iter().collect();
    let rows = state.vault.tree(&expanded, sort)?;
    // Počty poznámek ve složkách jen tehdy, když strom nějakou složku ukazuje.
    let notes = if rows.iter().any(|row| row.is_dir) {
        state.vault.list_notes()?
    } else {
        Vec::new()
    };
    let counts = note_counts(&notes);
    Ok(rows
        .into_iter()
        .map(|row| {
            let count = row
                .is_dir
                .then(|| counts.get(row.path.as_str()).copied().unwrap_or(0));
            let kind = if row.is_dir {
                "folder"
            } else if row.path.to_lowercase().ends_with(".md") {
                "note"
            } else if DocumentKind::of(&row.path).is_some() {
                "document"
            } else {
                "attachment"
            };
            TreeEntryDto {
                path: row.path,
                name: row.name,
                depth: row.depth,
                kind: kind.to_owned(),
                count,
            }
        })
        .collect())
}

/// Počet poznámek v každé složce včetně podsložek (cesty relativní k vaultu, oddělovač `/`).
fn note_counts(notes: &[String]) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for note in notes {
        let mut rest = note.as_str();
        while let Some(slash) = rest.rfind('/') {
            rest = &rest[..slash];
            *counts.entry(rest).or_insert(0) += 1;
        }
    }
    counts
}

/// `listFolders()`: všechny složky (bez kořene), řazené podle názvu.
pub fn list_folders(state: &VaultState) -> FfiResult<Vec<String>> {
    Ok(state.vault.list_folders()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn the_tree_marks_folders_notes_and_attachments() {
        let vault = TestVault::new(&[("Projekty/a.md", "# A"), ("b.md", "B"), ("obr.png", "")]);
        let rows = tree(&vault.state, vec!["Projekty".into()], "name-asc").expect("strom");
        let kinds: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.path.as_str(), r.kind.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("Projekty", "folder"),
                ("Projekty/a.md", "note"),
                ("b.md", "note"),
                ("obr.png", "attachment"),
            ]
        );
        assert_eq!(rows[0].count, Some(1));
        assert_eq!(rows[1].count, None);
        assert!(tree(&vault.state, Vec::new(), "nahodne").is_err());
    }

    #[test]
    fn folder_counts_include_subfolders() {
        let notes = ["a/b/c.md", "a/d.md", "e.md"].map(String::from);
        let counts = note_counts(&notes);
        assert_eq!(counts.get("a"), Some(&2));
        assert_eq!(counts.get("a/b"), Some(&1));
        assert_eq!(counts.get("e.md"), None);
    }

    #[test]
    fn vault_info_lists_task_statuses_like_the_desktop() {
        let vault = TestVault::new(&[(
            ".samar/config.toml",
            "[[tasks.status]]\nsymbol = \"~\"\nname = \"Čeká\"\nkind = \"in-progress\"\n\n\
             [[tasks.status]]\nsymbol = \"!\"\nkind = \"nesmysl\"\n",
        )]);
        let info = info(&vault.state).expect("informace");
        let custom = info
            .task_statuses
            .iter()
            .find(|status| status.symbol == "~")
            .expect("vlastní stav");
        assert_eq!(
            (
                custom.name.as_str(),
                custom.kind.as_str(),
                custom.next.as_str()
            ),
            ("Čeká", "in-progress", "x")
        );
        assert!(
            info.task_statuses
                .iter()
                .any(|s| s.symbol == "x" && s.kind == "done")
        );
        assert!(
            info.warnings.iter().any(|w| w.contains("nesmysl")),
            "{:?}",
            info.warnings
        );
    }

    #[test]
    fn the_index_syncs_with_the_disk() {
        let vault = TestVault::new(&[("a.md", "# A #tag"), ("b.md", "[[a]]")]);
        let report = sync_index(&vault.state, false).expect("index");
        assert_eq!(report.added, 2);
        let report = sync_index(&vault.state, true).expect("nový index");
        assert_eq!(report.added, 2);
    }
}
