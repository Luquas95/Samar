//! Přejmenování a přesun souboru nebo složky s opravou odkazů ve všech poznámkách.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use samar_core::{Vault, write_atomic};
use samar_md::{Link, rewrite_links};

use crate::error::IndexError;
use samar_core::obsidian::relative_path;

use crate::resolve::Resolver;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenameReport {
    /// Poznámky (cesty už po přesunu), ve kterých se přepsaly odkazy.
    pub updated: Vec<String>,
}

/// Jedna připravená změna souboru v hromadné operaci: obsah před a po.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Cesta souboru po operaci (u přesunu už nová).
    pub path: String,
    pub before: String,
    pub after: String,
}

/// Připravená hromadná operace: volitelný přesun a přepsané poznámky. Nic se ještě nezapsalo,
/// takže jde ukázat jako náhled a pak provést přes [`apply_plan`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkPlan {
    /// Přesun `(odkud, kam)`, který proběhne před zápisem poznámek.
    pub rename: Option<(String, String)>,
    pub changes: Vec<FileChange>,
    /// Odkazy na jiné (nepřesouvané) poznámky stejného jména, které by po přesunu tiše začaly
    /// mířit jinam. Plán je přepíše na plnou cestu původního cíle, aby mířily dál stejně.
    pub ambiguous: Vec<String>,
    /// Nové poznámky (cesta, obsah), které operace založí (rozdělení poznámky). Před operací
    /// nesmí existovat; vrácení je smaže, pokud se mezitím nezměnily.
    pub created: Vec<(String, String)>,
}

impl BulkPlan {
    /// Cesty přepsaných poznámek.
    pub fn paths(&self) -> Vec<String> {
        self.changes.iter().map(|c| c.path.clone()).collect()
    }
}

/// Připraví přejmenování nebo přesun `from` na `to` (soubor i složku) s přepisem odkazů, které
/// mířily na přesouvané soubory. Na disku nic nemění. Odkazy se řeší stejnými pravidly jako
/// v indexu a přepisují se jen ty, které by po přesunu přestaly mířit na stejný soubor.
pub fn plan_rename(vault: &Vault, from: &str, to: &str) -> Result<BulkPlan, IndexError> {
    let old_files = vault.list_files()?;
    let from_dir = format!("{}/", from.trim_end_matches('/'));
    let to_dir = to.trim_end_matches('/');
    let new_files: Vec<String> = old_files
        .iter()
        .map(|path| {
            if path == from {
                to.to_owned()
            } else if let Some(rest) = path.strip_prefix(&from_dir) {
                format!("{to_dir}/{rest}")
            } else {
                path.clone()
            }
        })
        .collect();
    let moved: HashSet<usize> = (0..old_files.len())
        .filter(|&i| old_files[i] != new_files[i])
        .collect();
    let mut plan = BulkPlan {
        rename: Some((from.to_owned(), to.to_owned())),
        ..BulkPlan::default()
    };
    if moved.is_empty() {
        return Ok(plan);
    }

    let indexed = |files: &[String]| -> Vec<(i64, String)> {
        files
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, p)| (i as i64, p))
            .collect()
    };
    let (old_list, new_list) = (indexed(&old_files), indexed(&new_files));
    let old = Resolver::new(&old_list, &[]);
    let new = Resolver::new(&new_list, &[]);
    // Nejkratší zápis cíle `id` (podle tvaru původního odkazu), který po přesunu míří na něj.
    let shortest = |target: &str, id: usize| -> String {
        let destination = &new_files[id];
        let keep_ext = target.to_lowercase().ends_with(".md");
        let full = if keep_ext || !destination.to_lowercase().ends_with(".md") {
            destination.clone()
        } else {
            destination[..destination.len() - 3].to_owned()
        };
        let name = full.rsplit('/').next().unwrap_or(&full).to_owned();
        let candidate = if target.contains('/') { &full } else { &name };
        if new.resolve(candidate) == Some(id as i64) {
            candidate.clone()
        } else {
            full
        }
    };

    for (index, path) in old_files.iter().enumerate() {
        if !path.to_lowercase().ends_with(".md") {
            continue;
        }
        let absolute = vault.resolve(path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        let after_path = &new_files[index];
        let mut ambiguous = Vec::new();
        let rewritten = rewrite_links(&text, |link: &Link| {
            if link.target.is_empty() {
                return None;
            }
            let id = old.resolve_from(path, &link.target)?;
            let now = new.resolve_from(after_path, &link.target);
            if now == Some(id) {
                return None;
            }
            if old.is_relative_form(path, &link.target) {
                // Relativní odkaz zůstane relativní, jen k nové poloze zdroje i cíle.
                return Some(relative_form(
                    &link.target,
                    after_path,
                    &new_files[id as usize],
                ));
            }
            if !moved.contains(&(id as usize)) {
                ambiguous.push(format!("{after_path}: [[{}]]", link.target));
            }
            Some(shortest(&link.target, id as usize))
        });
        plan.ambiguous.extend(ambiguous);
        if let Some(after) = rewritten {
            plan.changes.push(FileChange {
                path: after_path.clone(),
                before: text,
                after,
            });
        }
    }
    Ok(plan)
}

/// Přejmenuje nebo přesune `from` na `to` a přepíše odkazy ([`plan_rename`] + [`apply_plan`]).
pub fn rename_with_links(vault: &Vault, from: &str, to: &str) -> Result<RenameReport, IndexError> {
    let plan = plan_rename(vault, from, to)?;
    apply_plan(vault, &plan)
}

/// Provede připravený plán: nejdřív ověří, že se žádná poznámka mezitím nezměnila, pak přesune
/// a zapíše (atomicky po souborech). Když zápis selže uprostřed, vrátí už zapsané poznámky
/// i přesun do původního stavu, takže odkazy nezůstanou přepsané napůl.
pub fn apply_plan(vault: &Vault, plan: &BulkPlan) -> Result<RenameReport, IndexError> {
    apply_plan_with(vault, plan, write_atomic)
}

fn apply_plan_with(
    vault: &Vault,
    plan: &BulkPlan,
    mut write: impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
) -> Result<RenameReport, IndexError> {
    // Obsah na disku musí odpovídat plánu (cesty ještě před přesunem).
    let before_move = |path: &str| unmove(plan.rename.as_ref(), path);
    for change in &plan.changes {
        let current = vault
            .resolve(&before_move(&change.path))
            .ok()
            .and_then(|p| fs::read_to_string(p).ok());
        if current.as_deref() != Some(change.before.as_str()) {
            return Err(IndexError::Changed(change.path.clone()));
        }
    }
    for (path, _) in &plan.created {
        if vault.resolve(path)?.exists() {
            return Err(samar_core::VaultError::AlreadyExists(path.clone()).into());
        }
    }
    if let Some((from, to)) = &plan.rename {
        vault.rename(from, to)?;
    }
    // Při chybě uprostřed vrátí zapsané poznámky, smaže založené a obrátí přesun.
    let rollback = |written: &[&FileChange], created: &[&str]| {
        for done in written.iter().rev() {
            if let Ok(path) = vault.resolve(&done.path) {
                let _ = write_atomic(&path, done.before.as_bytes());
            }
        }
        for path in created {
            if let Ok(path) = vault.resolve(path) {
                let _ = fs::remove_file(path);
            }
        }
        if let Some((from, to)) = &plan.rename {
            let _ = vault.rename(to, from);
        }
    };
    let mut created: Vec<&str> = Vec::new();
    for (path, text) in &plan.created {
        if let Err(error) = vault.create_note(path) {
            rollback(&[], &created);
            return Err(error.into());
        }
        created.push(path);
        let absolute = vault.resolve(path)?;
        if let Err(error) = write(&absolute, text.as_bytes()) {
            rollback(&[], &created);
            return Err(samar_core::VaultError::Io {
                path: absolute,
                source: error,
            }
            .into());
        }
    }
    let mut written: Vec<&FileChange> = Vec::new();
    for change in &plan.changes {
        let absolute = vault.resolve(&change.path)?;
        if let Err(error) = write(&absolute, change.after.as_bytes()) {
            rollback(&written, &created);
            return Err(samar_core::VaultError::Io {
                path: absolute,
                source: error,
            }
            .into());
        }
        written.push(change);
    }
    Ok(RenameReport {
        updated: plan.paths(),
    })
}

/// Cesta `path` (po přesunu `rename`) před přesunem.
fn unmove(rename: Option<&(String, String)>, path: &str) -> String {
    let Some((from, to)) = rename else {
        return path.to_owned();
    };
    let to = to.trim_end_matches('/');
    if path == to {
        from.clone()
    } else if let Some(rest) = path.strip_prefix(&format!("{to}/")) {
        format!("{}/{rest}", from.trim_end_matches('/'))
    } else {
        path.to_owned()
    }
}

/// Vrátí provedený plán: poznámky dostanou obsah `before`, přesun se obrátí a založené poznámky
/// se smažou. Poznámku, která se od operace změnila, nepřepíše ani nesmaže a vrátí ji v seznamu
/// přeskočených.
pub fn revert_plan(vault: &Vault, plan: &BulkPlan) -> Result<Vec<String>, IndexError> {
    let mut skipped = Vec::new();
    // Zpětný plán: přesun obráceně a poznámky pod původními cestami.
    let mut undo = BulkPlan {
        rename: plan
            .rename
            .as_ref()
            .map(|(from, to)| (to.clone(), from.clone())),
        ..BulkPlan::default()
    };
    for change in &plan.changes {
        let current = vault
            .resolve(&change.path)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok());
        if current.as_deref() == Some(change.after.as_str()) {
            undo.changes.push(FileChange {
                path: unmove(plan.rename.as_ref(), &change.path),
                before: change.after.clone(),
                after: change.before.clone(),
            });
        } else {
            skipped.push(change.path.clone());
        }
    }
    apply_plan(vault, &undo)?;
    for (path, text) in &plan.created {
        let absolute = vault.resolve(path)?;
        if fs::read_to_string(&absolute).ok().as_deref() == Some(text.as_str()) {
            fs::remove_file(&absolute).map_err(|source| samar_core::VaultError::Io {
                path: absolute.clone(),
                source,
            })?;
        } else {
            skipped.push(path.clone());
        }
    }
    Ok(skipped)
}

/// Připraví přesměrování odkazů, které míří na soubor `from`, na soubor `to` (sloučení
/// poznámek). Odkaz dostane nejkratší zápis cíle, který se rozpozná na `to`; `#nadpis`, `^blok`
/// a alias zůstanou. Poznámka `from` se nemění (sloučení ji pak smaže).
pub fn plan_retarget(vault: &Vault, from: &str, to: &str) -> Result<BulkPlan, IndexError> {
    plan_retarget_with(vault, from, to, None)
}

/// Připraví sloučení poznámky `from` do `to`: cíl dostane text `merged` (s přesměrovanými
/// odkazy) a odkazy v ostatních poznámkách se přesměrují z `from` na `to`.
pub fn plan_merge(
    vault: &Vault,
    from: &str,
    to: &str,
    merged: &str,
) -> Result<BulkPlan, IndexError> {
    plan_retarget_with(vault, from, to, Some(merged))
}

fn plan_retarget_with(
    vault: &Vault,
    from: &str,
    to: &str,
    merged: Option<&str>,
) -> Result<BulkPlan, IndexError> {
    let files = vault.list_files()?;
    let list: Vec<(i64, String)> = files
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, p)| (i as i64, p))
        .collect();
    let resolver = Resolver::new(&list, &[]);
    let id_of = |path: &str| files.iter().position(|p| p == path).map(|i| i as i64);
    let mut plan = BulkPlan::default();
    let (Some(from_id), Some(to_id)) = (id_of(from), id_of(to)) else {
        return Ok(plan);
    };
    let full = to.strip_suffix(".md").unwrap_or(to).to_owned();
    let name = full.rsplit('/').next().unwrap_or(&full).to_owned();
    let target = if resolver.resolve(&name) == Some(to_id) {
        name
    } else {
        full
    };
    for path in files
        .iter()
        .filter(|p| p.to_lowercase().ends_with(".md") && p.as_str() != from)
    {
        let absolute = vault.resolve(path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        let source = match merged {
            Some(merged) if path == to => merged,
            _ => text.as_str(),
        };
        let rewritten = rewrite_links(source, |link: &Link| {
            if link.target.is_empty() || resolver.resolve_from(path, &link.target) != Some(from_id)
            {
                return None;
            }
            Some(if resolver.is_relative_form(path, &link.target) {
                relative_form(&link.target, path, to)
            } else {
                target.clone()
            })
        })
        .or_else(|| (source != text).then(|| source.to_owned()));
        if let Some(after) = rewritten {
            plan.changes.push(FileChange {
                path: path.clone(),
                before: text,
                after,
            });
        }
    }
    Ok(plan)
}

/// Relativní zápis cíle `destination` (cesta od kořene s příponou) z poznámky `source` ve tvaru
/// původního odkazu `target`: přípona `.md` a úvodní `./` zůstanou, jen když je měl.
fn relative_form(target: &str, source: &str, destination: &str) -> String {
    let target = target.trim();
    let keep_ext = target.to_lowercase().ends_with(".md");
    let destination = match destination.strip_suffix(".md") {
        Some(stem) if !keep_ext => stem,
        _ => destination,
    };
    let relative = relative_path(source, destination);
    if target.starts_with("./") && !relative.starts_with("../") {
        format!("./{relative}")
    } else {
        relative
    }
}

/// Přesměruje odkazy z `from` na `to` ([`plan_retarget`] + [`apply_plan`]).
pub fn retarget_links(vault: &Vault, from: &str, to: &str) -> Result<RenameReport, IndexError> {
    let plan = plan_retarget(vault, from, to)?;
    apply_plan(vault, &plan)
}

/// Připraví přejmenování tagu `old` (i s podtagy) na `new` ve všech poznámkách vaultu, v textu
/// i ve frontmatteru (Tag Wrangler). Když `new` už existuje, tagy se sloučí.
pub fn plan_rename_tag(vault: &Vault, old: &str, new: &str) -> Result<BulkPlan, IndexError> {
    let mut plan = BulkPlan::default();
    for path in vault.list_notes()? {
        let absolute = vault.resolve(&path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        if let Some(after) = samar_md::rename_tag(&text, old, new) {
            plan.changes.push(FileChange {
                path,
                before: text,
                after,
            });
        }
    }
    Ok(plan)
}

/// Připraví úpravu všech poznámek vaultu funkcí `edit(cesta, text)`: `Some(nový text)` poznámku
/// přepíše, `None` ji nechá (nahrazení napříč vaultem). Nic nezapíše; poznámky, které nejdou
/// přečíst, přeskočí.
pub fn plan_edit_notes(
    vault: &Vault,
    mut edit: impl FnMut(&str, &str) -> Option<String>,
) -> Result<BulkPlan, IndexError> {
    let mut plan = BulkPlan::default();
    for path in vault.list_notes()? {
        let absolute = vault.resolve(&path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        if let Some(after) = edit(&path, &text).filter(|after| *after != text) {
            plan.changes.push(FileChange {
                path,
                before: text,
                after,
            });
        }
    }
    Ok(plan)
}

/// Přejmenuje tag ve všech poznámkách ([`plan_rename_tag`] + [`apply_plan`]).
pub fn rename_tag(vault: &Vault, old: &str, new: &str) -> Result<RenameReport, IndexError> {
    let plan = plan_rename_tag(vault, old, new)?;
    apply_plan(vault, &plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        for (path, text) in files {
            let absolute = vault.resolve(path).unwrap();
            fs::create_dir_all(absolute.parent().unwrap()).unwrap();
            fs::write(absolute, text).unwrap();
        }
        (dir, vault)
    }

    fn read(vault: &Vault, path: &str) -> String {
        fs::read_to_string(vault.resolve(path).unwrap()).unwrap()
    }

    #[test]
    fn retargeting_points_links_to_the_merged_note() {
        let (_d, v) = vault(&[
            ("Zdroj.md", "[[Cíl]]"),
            ("P/Cíl.md", "[[Zdroj#Část]]"),
            ("a.md", "[[Zdroj]] [[Zdroj|alias]] ![[Zdroj#^b1]] [[Jiné]]"),
        ]);
        let report = retarget_links(&v, "Zdroj.md", "P/Cíl.md").unwrap();
        assert_eq!(report.updated, ["a.md", "P/Cíl.md"]);
        assert_eq!(
            read(&v, "a.md"),
            "[[Cíl]] [[Cíl|alias]] ![[Cíl#^b1]] [[Jiné]]"
        );
        assert_eq!(read(&v, "P/Cíl.md"), "[[Cíl#Část]]");
        assert_eq!(read(&v, "Zdroj.md"), "[[Cíl]]");
    }

    #[test]
    fn relative_links_stay_relative_when_the_target_or_the_source_moves() {
        let (_d, v) = vault(&[
            ("Projekty/Samar.md", "cíl"),
            (
                "Projekty/Plán/a.md",
                "[s](../Samar.md) [[../Samar]] [d](<../Samar.md#Úvod>)",
            ),
            ("Deník/b.md", "[s](../Projekty/Samar.md)"),
            ("c.md", "[s](./Projekty/Samar.md)"),
        ]);
        rename_with_links(&v, "Projekty/Samar.md", "Archiv/Samar.md").unwrap();
        assert_eq!(
            read(&v, "Projekty/Plán/a.md"),
            "[s](../../Archiv/Samar.md) [[../../Archiv/Samar]] [d](<../../Archiv/Samar.md#Úvod>)"
        );
        assert_eq!(read(&v, "Deník/b.md"), "[s](../Archiv/Samar.md)");
        assert_eq!(read(&v, "c.md"), "[s](./Archiv/Samar.md)");

        // Přesune se zdroj: relativní cesta se přepočítá od jeho nové složky.
        rename_with_links(&v, "Deník/b.md", "b.md").unwrap();
        assert_eq!(read(&v, "b.md"), "[s](Archiv/Samar.md)");
    }

    #[test]
    fn merging_keeps_relative_links_relative() {
        let (_d, v) = vault(&[
            ("P/Zdroj.md", "z"),
            ("Q/Cíl.md", "c"),
            ("P/a.md", "[z](./Zdroj.md) [[Zdroj]]"),
        ]);
        retarget_links(&v, "P/Zdroj.md", "Q/Cíl.md").unwrap();
        assert_eq!(read(&v, "P/a.md"), "[z](../Q/Cíl.md) [[Cíl]]");
    }

    #[test]
    fn renaming_a_note_rewrites_links_to_it() {
        let (_d, v) = vault(&[
            ("Samar.md", "vlastní [[#Úvod]]"),
            (
                "a.md",
                "[[Samar]] [[Samar#Úvod|úvod]] ![[Samar]] [t](Samar.md) [[Jiné]]",
            ),
            ("b/c.md", "[[Samar.md]]"),
        ]);
        let report = rename_with_links(&v, "Samar.md", "Projekt.md").unwrap();
        assert_eq!(report.updated, ["a.md", "b/c.md"]);
        assert_eq!(
            read(&v, "a.md"),
            "[[Projekt]] [[Projekt#Úvod|úvod]] ![[Projekt]] [t](Projekt.md) [[Jiné]]"
        );
        assert_eq!(read(&v, "b/c.md"), "[[Projekt.md]]");
        assert_eq!(read(&v, "Projekt.md"), "vlastní [[#Úvod]]");
    }

    #[test]
    fn moving_keeps_short_links_that_still_resolve_and_fixes_path_links() {
        let (_d, v) = vault(&[
            ("Samar.md", ""),
            ("Jinde/Samar.md", ""),
            ("a.md", "[[Samar]] [[Samar.md]] [[Jinde/Samar]]"),
            ("b.md", "[[Dílčí/X]]"),
            ("Dílčí/X.md", ""),
        ]);
        let report = rename_with_links(&v, "Samar.md", "Projekty/Samar.md").unwrap();
        assert_eq!(report.updated, ["a.md"]);
        // Krátký název by teď mířil na `Jinde/Samar.md`, proto plná cesta.
        assert_eq!(
            read(&v, "a.md"),
            "[[Projekty/Samar]] [[Projekty/Samar.md]] [[Jinde/Samar]]"
        );
        let report = rename_with_links(&v, "Dílčí", "Archiv/Dílčí").unwrap();
        // Částečná cesta `Dílčí/X` odpovídá i `Archiv/Dílčí/X`, takže zůstává.
        assert!(report.updated.is_empty());
        let report = rename_with_links(&v, "Archiv/Dílčí", "Archiv/Nové").unwrap();
        assert_eq!(report.updated, ["b.md"]);
        assert_eq!(read(&v, "b.md"), "[[Archiv/Nové/X]]");
    }

    #[test]
    fn moving_a_folder_updates_links_inside_moved_notes_too() {
        let (_d, v) = vault(&[
            ("P/a.md", "[[b]] [[Mimo/c]]"),
            ("P/b.md", ""),
            ("Mimo/c.md", "[[P/a]]"),
        ]);
        rename_with_links(&v, "P", "Q").unwrap();
        assert_eq!(read(&v, "Q/a.md"), "[[b]] [[Mimo/c]]");
        assert_eq!(read(&v, "Mimo/c.md"), "[[Q/a]]");
    }

    #[test]
    fn attachments_are_followed_and_name_clashes_fall_back_to_full_path() {
        let (_d, v) = vault(&[
            ("a.md", "![[obr.png]] [[x]]"),
            ("obr.png", "png"),
            ("x.md", ""),
            ("Jinde/y.md", ""),
        ]);
        rename_with_links(&v, "obr.png", "Přílohy/foto.png").unwrap();
        assert_eq!(read(&v, "a.md"), "![[foto.png]] [[x]]");
        // `y` existuje i v cíli přesunu, krátký název by byl dvojznačný.
        fs::write(v.resolve("y.md").unwrap(), "").unwrap();
        fs::write(v.resolve("a.md").unwrap(), "[[Jinde/y]]").unwrap();
        rename_with_links(&v, "Jinde/y.md", "Jinde/z.md").unwrap();
        assert_eq!(read(&v, "a.md"), "[[Jinde/z]]");
    }

    #[test]
    fn renames_a_tag_in_every_note() {
        let (_dir, vault) = vault(&[
            ("a.md", "#staré a #staré/pod\n"),
            ("Složka/b.md", "---\ntags: [staré, jiné]\n---\ntext\n"),
            ("c.md", "#jiné\n"),
        ]);
        let report = rename_tag(&vault, "staré", "nové").unwrap();
        let mut updated = report.updated;
        updated.sort();
        assert_eq!(updated, vec!["Složka/b.md", "a.md"]);
        assert_eq!(read(&vault, "a.md"), "#nové a #nové/pod\n");
        assert!(read(&vault, "Složka/b.md").contains("  - nové\n  - jiné\n"));
        assert_eq!(read(&vault, "c.md"), "#jiné\n");
    }

    #[test]
    fn a_failed_write_in_the_middle_restores_notes_and_the_move() {
        let (_d, v) = vault(&[
            ("Samar.md", "obsah"),
            ("a.md", "[[Samar]]"),
            ("b.md", "[[Samar]] b"),
            ("c.md", "[[Samar]] c"),
        ]);
        let plan = plan_rename(&v, "Samar.md", "Projekt.md").unwrap();
        assert_eq!(plan.paths(), ["a.md", "b.md", "c.md"]);
        // Nic se zatím nezapsalo.
        assert_eq!(read(&v, "a.md"), "[[Samar]]");
        let mut calls = 0;
        let result = apply_plan_with(&v, &plan, |path, bytes| {
            calls += 1;
            if calls == 2 {
                return Err(std::io::Error::other("disk plný"));
            }
            write_atomic(path, bytes)
        });
        assert!(result.is_err());
        assert_eq!(read(&v, "a.md"), "[[Samar]]");
        assert_eq!(read(&v, "b.md"), "[[Samar]] b");
        assert_eq!(read(&v, "Samar.md"), "obsah");
        assert!(!v.resolve("Projekt.md").unwrap().exists());
    }

    #[test]
    fn a_plan_is_refused_when_a_note_changed_since_the_preview() {
        let (_d, v) = vault(&[("Samar.md", ""), ("a.md", "[[Samar]]")]);
        let plan = plan_rename(&v, "Samar.md", "Projekt.md").unwrap();
        fs::write(v.resolve("a.md").unwrap(), "[[Samar]] nové").unwrap();
        assert!(matches!(
            apply_plan(&v, &plan),
            Err(IndexError::Changed(path)) if path == "a.md"
        ));
        assert!(v.resolve("Samar.md").unwrap().exists());
        assert_eq!(read(&v, "a.md"), "[[Samar]] nové");
    }

    #[test]
    fn a_move_never_silently_retargets_a_link_to_another_note_of_the_same_name() {
        let (_d, v) = vault(&[
            ("Jinde/Samar.md", "původní cíl"),
            ("Archiv/Samar.md", "přesouvaná"),
            ("a.md", "[[Jinde/Samar]] a [[Archiv/Samar]]"),
            ("b.md", "[[Samar]]"),
        ]);
        // `[[Samar]]` teď míří na kratší cestu `Jinde/Samar.md`. Po přesunu `Archiv/Samar.md`
        // do kořene by vyhrála přesná cesta `Samar.md`, odkaz by tiše změnil cíl.
        let plan = plan_rename(&v, "Archiv/Samar.md", "Samar.md").unwrap();
        assert_eq!(plan.ambiguous, ["b.md: [[Samar]]"]);
        apply_plan(&v, &plan).unwrap();
        assert_eq!(read(&v, "b.md"), "[[Jinde/Samar]]");
        assert_eq!(read(&v, "a.md"), "[[Jinde/Samar]] a [[Samar]]");
    }

    #[test]
    fn an_unambiguous_short_link_is_kept_on_its_target_when_a_namesake_moves_in() {
        let (_d, v) = vault(&[
            ("Jinde/Samar.md", "cíl"),
            ("Archiv/Jiný.md", "přesouvaná"),
            ("b.md", "[[Samar]]"),
        ]);
        // Přejmenování `Archiv/Jiný.md` na `Samar.md` v kořeni: krátký `[[Samar]]` by pak
        // mířil na kořen.
        let plan = plan_rename(&v, "Archiv/Jiný.md", "Samar.md").unwrap();
        assert_eq!(plan.ambiguous, ["b.md: [[Samar]]"]);
        apply_plan(&v, &plan).unwrap();
        assert_eq!(read(&v, "b.md"), "[[Jinde/Samar]]");
    }

    #[test]
    fn a_bulk_operation_can_be_reverted_and_keeps_later_edits() {
        let (_d, v) = vault(&[
            ("P/Samar.md", "obsah"),
            ("a.md", "[[P/Samar]]"),
            ("b.md", "[[P/Samar]] b"),
        ]);
        let plan = plan_rename(&v, "P", "Q").unwrap();
        apply_plan(&v, &plan).unwrap();
        assert_eq!(read(&v, "a.md"), "[[Q/Samar]]");
        fs::write(v.resolve("b.md").unwrap(), "upraveno potom").unwrap();
        let skipped = revert_plan(&v, &plan).unwrap();
        assert_eq!(skipped, ["b.md"]);
        assert_eq!(read(&v, "a.md"), "[[P/Samar]]");
        assert_eq!(read(&v, "b.md"), "upraveno potom");
        assert_eq!(read(&v, "P/Samar.md"), "obsah");
        assert!(!v.resolve("Q").unwrap().exists());

        let tags = plan_rename_tag(&v, "x", "y").unwrap();
        assert!(tags.changes.is_empty() && tags.rename.is_none());
    }

    #[test]
    fn created_notes_are_written_with_the_plan_and_removed_by_the_revert() {
        let (_d, v) = vault(&[("P/a.md", "## A\nobsah\n## B\ndruhá\n")]);
        let plan = BulkPlan {
            changes: vec![FileChange {
                path: "P/a.md".into(),
                before: "## A\nobsah\n## B\ndruhá\n".into(),
                after: "[[A]]\n[[B]]\n".into(),
            }],
            created: vec![
                ("P/A.md".into(), "## A\nobsah\n".into()),
                ("P/B.md".into(), "## B\ndruhá\n".into()),
            ],
            ..BulkPlan::default()
        };
        apply_plan(&v, &plan).unwrap();
        assert_eq!(read(&v, "P/A.md"), "## A\nobsah\n");
        assert_eq!(read(&v, "P/a.md"), "[[A]]\n[[B]]\n");
        // Existující cíl plán odmítne a nic nezmění.
        let taken = BulkPlan {
            created: vec![("P/A.md".into(), "jiný".into())],
            ..BulkPlan::default()
        };
        assert!(matches!(
            apply_plan(&v, &taken),
            Err(IndexError::Vault(samar_core::VaultError::AlreadyExists(path))) if path == "P/A.md"
        ));
        assert_eq!(read(&v, "P/A.md"), "## A\nobsah\n");

        fs::write(v.resolve("P/B.md").unwrap(), "upraveno potom").unwrap();
        let skipped = revert_plan(&v, &plan).unwrap();
        assert_eq!(skipped, ["P/B.md"]);
        assert_eq!(read(&v, "P/a.md"), "## A\nobsah\n## B\ndruhá\n");
        assert!(!v.resolve("P/A.md").unwrap().exists());
        assert_eq!(read(&v, "P/B.md"), "upraveno potom");
    }

    #[test]
    fn a_failed_write_removes_the_created_notes() {
        let (_d, v) = vault(&[("a.md", "x")]);
        let plan = BulkPlan {
            changes: vec![FileChange {
                path: "a.md".into(),
                before: "x".into(),
                after: "[[Nová]]\n".into(),
            }],
            created: vec![("Nová.md".into(), "x\n".into())],
            ..BulkPlan::default()
        };
        let mut calls = 0;
        let result = apply_plan_with(&v, &plan, |path, bytes| {
            calls += 1;
            if calls == 2 {
                return Err(std::io::Error::other("disk plný"));
            }
            write_atomic(path, bytes)
        });
        assert!(result.is_err());
        assert!(!v.resolve("Nová.md").unwrap().exists());
        assert_eq!(read(&v, "a.md"), "x");
    }

    #[test]
    fn editing_all_notes_plans_only_the_changed_ones() {
        let (_d, v) = vault(&[("a.md", "kočka"), ("b.md", "pes"), ("c.txt", "kočka")]);
        let plan = plan_edit_notes(&v, |_, text| Some(text.replace("kočka", "kocour"))).unwrap();
        assert_eq!(plan.paths(), ["a.md"]);
        assert_eq!(plan.changes[0].after, "kocour");
    }
}
