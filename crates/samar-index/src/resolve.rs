//! Rozpoznání cílů odkazů: `[[Samar]]` → soubor `Projekty/Samar.md`.

use std::collections::HashMap;

use rusqlite::Transaction;

use crate::index::file_stem;

/// Přepočítá `links.dst` pro všechny cíle. Pravidla (jako v Obsidianu):
/// přesná cesta bez `.md`, jinak jednoznačný krátký název, při shodě vyhrává nejkratší cesta;
/// nakonec alias z frontmatteru. Prázdný cíl (`[[#Nadpis]]`) míří na vlastní poznámku.
pub(crate) fn links(tx: &Transaction) -> rusqlite::Result<()> {
    let files: Vec<(i64, String)> = tx
        .prepare("SELECT id, path FROM files")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let aliases: Vec<(i64, String)> = tx
        .prepare("SELECT file, value FROM props WHERE key IN ('aliases', 'alias')")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;

    let resolver = Resolver::new(&files, &aliases);
    let targets: Vec<String> = tx
        .prepare("SELECT DISTINCT target FROM links WHERE target != ''")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut update = tx.prepare("UPDATE links SET dst = ?1 WHERE target = ?2 AND dst IS NOT ?1")?;
    for target in targets {
        update.execute(rusqlite::params![resolver.resolve(&target), target])?;
    }
    tx.execute("UPDATE links SET dst = src WHERE target = ''", [])?;
    Ok(())
}

pub(crate) struct Resolver<'a> {
    /// Cesta bez `.md` malými písmeny → soubor.
    by_path: HashMap<String, i64>,
    /// Krátký název malými písmeny → kandidáti (cesta, id).
    by_stem: HashMap<String, Vec<(&'a str, i64)>>,
    paths: Vec<(String, &'a str, i64)>,
    by_alias: HashMap<String, i64>,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(files: &'a [(i64, String)], aliases: &[(i64, String)]) -> Self {
        let mut by_path = HashMap::new();
        let mut by_stem: HashMap<String, Vec<(&str, i64)>> = HashMap::new();
        let mut paths = Vec::new();
        for (id, path) in files {
            let key = strip_md(path).to_lowercase();
            by_path.insert(key.clone(), *id);
            by_stem
                .entry(file_stem(path).to_lowercase())
                .or_default()
                .push((path, *id));
            if !path.to_lowercase().ends_with(".md") {
                // Příloha se v odkazu uvádí i s příponou: `![[obrázek.svg]]`.
                let name = path.rsplit('/').next().unwrap_or(path);
                by_stem
                    .entry(name.to_lowercase())
                    .or_default()
                    .push((path, *id));
            }
            paths.push((key, path.as_str(), *id));
        }
        for candidates in by_stem.values_mut() {
            candidates.sort_by_key(|(path, _)| (path.len(), *path));
        }
        let mut by_alias = HashMap::new();
        for (id, alias) in aliases {
            by_alias.entry(alias.to_lowercase()).or_insert(*id);
        }
        Self {
            by_path,
            by_stem,
            paths,
            by_alias,
        }
    }

    pub(crate) fn resolve(&self, target: &str) -> Option<i64> {
        let key = strip_md(target.trim().trim_start_matches('/')).to_lowercase();
        if let Some(id) = self.by_path.get(&key) {
            return Some(*id);
        }
        let found = if key.contains('/') {
            // Neúplná cesta: `Projekty/Samar` odpovídá `Práce/Projekty/Samar.md`.
            let suffix = format!("/{key}");
            self.paths
                .iter()
                .filter(|(path, _, _)| path.ends_with(&suffix))
                .min_by_key(|(_, original, _)| (original.len(), *original))
                .map(|(_, _, id)| *id)
        } else {
            self.by_stem
                .get(&key)
                .and_then(|c| c.first())
                .map(|(_, id)| *id)
        };
        found.or_else(|| self.by_alias.get(&key).copied())
    }
}

fn strip_md(path: &str) -> &str {
    let len = path.len();
    if len >= 3 && path.is_char_boundary(len - 3) && path[len - 3..].eq_ignore_ascii_case(".md") {
        &path[..len - 3]
    } else {
        path
    }
}
