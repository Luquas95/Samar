//! Přejmenování a přesun souboru nebo složky s opravou odkazů ve všech poznámkách.

use std::collections::HashSet;
use std::fs;

use samar_core::{Vault, write_atomic};
use samar_md::{Link, rewrite_links};

use crate::error::IndexError;
use crate::resolve::Resolver;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenameReport {
    /// Poznámky (cesty už po přesunu), ve kterých se přepsaly odkazy.
    pub updated: Vec<String>,
}

/// Přejmenuje nebo přesune `from` na `to` (soubor i složku) a přepíše odkazy, které mířily
/// na přesouvané soubory. Zápis poznámek je atomický. Odkazy se řeší stejnými pravidly jako
/// v indexu a přepisují se jen ty, které by po přesunu přestaly mířit na stejný soubor.
pub fn rename_with_links(vault: &Vault, from: &str, to: &str) -> Result<RenameReport, IndexError> {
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

    vault.rename(from, to)?;
    if moved.is_empty() {
        return Ok(RenameReport::default());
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

    let mut report = RenameReport::default();
    for path in new_files
        .iter()
        .filter(|p| p.to_lowercase().ends_with(".md"))
    {
        let absolute = vault.resolve(path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        let rewritten = rewrite_links(&text, |link: &Link| {
            if link.target.is_empty() {
                return None;
            }
            let id = old.resolve(&link.target)? as usize;
            if !moved.contains(&id) {
                return None;
            }
            let id = id as i64;
            if new.resolve(&link.target) == Some(id) {
                return None;
            }
            let destination = &new_files[id as usize];
            let keep_ext = link.target.to_lowercase().ends_with(".md");
            let shorten = |p: &str| {
                if keep_ext || !p.to_lowercase().ends_with(".md") {
                    p.to_owned()
                } else {
                    p[..p.len() - 3].to_owned()
                }
            };
            let full = shorten(destination);
            let name = full.rsplit('/').next().unwrap_or(&full).to_owned();
            let candidate = if link.target.contains('/') {
                &full
            } else {
                &name
            };
            if new.resolve(candidate) == Some(id) {
                Some(candidate.clone())
            } else {
                Some(full)
            }
        });
        if let Some(text) = rewritten {
            write_atomic(&absolute, text.as_bytes()).map_err(|e| samar_core::VaultError::Io {
                path: absolute.clone(),
                source: e,
            })?;
            report.updated.push(path.clone());
        }
    }
    Ok(report)
}

/// Přesměruje odkazy, které míří na soubor `from`, na soubor `to` (sloučení poznámek). Odkaz
/// dostane nejkratší zápis cíle, který se rozpozná na `to`; `#nadpis`, `^blok` a alias zůstanou.
/// Poznámka `from` se nemění (sloučení ji pak smaže).
pub fn retarget_links(vault: &Vault, from: &str, to: &str) -> Result<RenameReport, IndexError> {
    let files = vault.list_files()?;
    let list: Vec<(i64, String)> = files
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, p)| (i as i64, p))
        .collect();
    let resolver = Resolver::new(&list, &[]);
    let id_of = |path: &str| files.iter().position(|p| p == path).map(|i| i as i64);
    let (Some(from_id), Some(to_id)) = (id_of(from), id_of(to)) else {
        return Ok(RenameReport::default());
    };
    let full = to.strip_suffix(".md").unwrap_or(to).to_owned();
    let name = full.rsplit('/').next().unwrap_or(&full).to_owned();
    let target = if resolver.resolve(&name) == Some(to_id) {
        name
    } else {
        full
    };
    let mut report = RenameReport::default();
    for path in files
        .iter()
        .filter(|p| p.to_lowercase().ends_with(".md") && p.as_str() != from)
    {
        let absolute = vault.resolve(path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        let rewritten = rewrite_links(&text, |link: &Link| {
            (!link.target.is_empty() && resolver.resolve(&link.target) == Some(from_id))
                .then(|| target.clone())
        });
        if let Some(text) = rewritten {
            write_atomic(&absolute, text.as_bytes()).map_err(|e| samar_core::VaultError::Io {
                path: absolute.clone(),
                source: e,
            })?;
            report.updated.push(path.clone());
        }
    }
    Ok(report)
}

/// Přejmenuje tag `old` (i s podtagy) na `new` ve všech poznámkách vaultu, v textu i ve
/// frontmatteru (Tag Wrangler). Když `new` už existuje, tagy se sloučí. Zápis je atomický.
pub fn rename_tag(vault: &Vault, old: &str, new: &str) -> Result<RenameReport, IndexError> {
    let mut report = RenameReport::default();
    for path in vault.list_notes()? {
        let absolute = vault.resolve(&path)?;
        let Ok(text) = fs::read_to_string(&absolute) else {
            continue;
        };
        if let Some(text) = samar_md::rename_tag(&text, old, new) {
            write_atomic(&absolute, text.as_bytes()).map_err(|e| samar_core::VaultError::Io {
                path: absolute.clone(),
                source: e,
            })?;
            report.updated.push(path);
        }
    }
    Ok(report)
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
}
