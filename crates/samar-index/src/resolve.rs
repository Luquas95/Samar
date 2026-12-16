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
    let mut sources = tx.prepare(
        "SELECT DISTINCT l.src, f.path FROM links l JOIN files f ON f.id = l.src WHERE l.target = ?1",
    )?;
    let mut update_from =
        tx.prepare("UPDATE links SET dst = ?1 WHERE target = ?2 AND src = ?3 AND dst IS NOT ?1")?;
    for target in targets {
        if !target.contains('/') {
            update.execute(rusqlite::params![resolver.resolve(&target), target])?;
            continue;
        }
        // Cesta se složkou může být relativní k poznámce: cíl závisí na zdroji.
        let from: Vec<(i64, String)> = sources
            .query_map([&target], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (src, path) in from {
            let dst = resolver.resolve_from(&path, &target);
            update_from.execute(rusqlite::params![dst, target, src])?;
        }
    }
    tx.execute("UPDATE links SET dst = src WHERE target = ''", [])?;
    Ok(())
}

/// Vyřeší jen odkazy z poznámky `path` (po úpravě textu, která nezměnila seznam poznámek ani
/// aliasy). U vaultu s tisíci poznámek je to zlomek práce proti [`links`].
pub(crate) fn links_from(tx: &Transaction, path: &str) -> rusqlite::Result<()> {
    let files: Vec<(i64, String)> = tx
        .prepare_cached("SELECT id, path FROM files")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let aliases: Vec<(i64, String)> = tx
        .prepare_cached("SELECT file, value FROM props WHERE key IN ('aliases', 'alias')")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let Some(src) = files.iter().find(|(_, p)| p == path).map(|(id, _)| *id) else {
        return Ok(());
    };
    let resolver = Resolver::new(&files, &aliases);
    let targets: Vec<String> = tx
        .prepare_cached("SELECT DISTINCT target FROM links WHERE src = ?1 AND target != ''")?
        .query_map([src], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut update = tx.prepare_cached(
        "UPDATE links SET dst = ?1 WHERE src = ?2 AND target = ?3 AND dst IS NOT ?1",
    )?;
    for target in targets {
        update.execute(rusqlite::params![
            resolver.resolve_from(path, &target),
            src,
            target
        ])?;
    }
    tx.prepare_cached("UPDATE links SET dst = src WHERE src = ?1 AND target = ''")?
        .execute([src])?;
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

    /// Cíl odkazu z poznámky `source`. Cesta s `./` nebo `../` se bere relativně ke složce
    /// zdroje (tvar „relativní cesta“ z Obsidianu). Jiná cesta se složkou platí nejdřív od kořene
    /// vaultu, potom relativně ke zdroji, nakonec podle pravidel [`Self::resolve`].
    pub(crate) fn resolve_from(&self, source: &str, target: &str) -> Option<i64> {
        let target = target.trim();
        if is_relative(target) {
            return self.relative_hit(source, target);
        }
        let key = strip_md(target.trim_start_matches('/')).to_lowercase();
        if let Some(id) = self.by_path.get(&key) {
            return Some(*id);
        }
        if target.contains('/')
            && let Some(id) = self.relative_hit(source, target)
        {
            return Some(id);
        }
        self.resolve(target)
    }

    /// Je `target` z poznámky `source` zapsaný jako relativní cesta (`../x.md`, nebo cesta se
    /// složkou, která platí jen od složky zdroje)? Takový odkaz se při přesunu přepisuje zase
    /// na relativní cestu.
    pub(crate) fn is_relative_form(&self, source: &str, target: &str) -> bool {
        if is_relative(target) {
            return true;
        }
        let key = strip_md(target.trim().trim_start_matches('/')).to_lowercase();
        target.contains('/')
            && !self.by_path.contains_key(&key)
            && self.relative_hit(source, target).is_some()
    }

    /// Soubor na cestě `target` vzaté relativně ke složce poznámky `source`.
    pub(crate) fn relative_hit(&self, source: &str, target: &str) -> Option<i64> {
        let joined = join_relative(source, target)?;
        self.by_path.get(&strip_md(&joined).to_lowercase()).copied()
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

/// Začíná cíl `./` nebo `../` (cesta relativní k poznámce)?
pub(crate) fn is_relative(target: &str) -> bool {
    let target = target.trim();
    target.starts_with("./") || target.starts_with("../")
}

/// Cesta `target` relativní ke složce poznámky `source` převedená na cestu od kořene vaultu.
/// `None`, když vede nad kořen.
pub(crate) fn join_relative(source: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = source.split('/').collect();
    parts.pop();
    for part in target.trim().split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn strip_md(path: &str) -> &str {
    let len = path.len();
    if len >= 3 && path.is_char_boundary(len - 3) && path[len - 3..].eq_ignore_ascii_case(".md") {
        &path[..len - 3]
    } else {
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver(files: &[(i64, String)]) -> Resolver<'_> {
        Resolver::new(files, &[])
    }

    #[test]
    fn relative_targets_are_resolved_from_the_source_folder() {
        let files = vec![
            (1, "Projekty/Samar.md".to_owned()),
            (2, "Archiv/Samar.md".to_owned()),
            (3, "Projekty/Plán/úkoly.md".to_owned()),
        ];
        let r = resolver(&files);
        assert_eq!(
            r.resolve_from("Projekty/Plán/úkoly.md", "../Samar.md"),
            Some(1)
        );
        assert_eq!(
            r.resolve_from("Projekty/Plán/úkoly.md", "../../Archiv/Samar.md"),
            Some(2)
        );
        assert_eq!(
            r.resolve_from("Projekty/Samar.md", "./Plán/úkoly.md"),
            Some(3)
        );
        assert_eq!(r.resolve_from("Projekty/Samar.md", "Plán/úkoly"), Some(3));
        assert_eq!(r.resolve_from("Projekty/Samar.md", "Archiv/Samar"), Some(2));
        assert_eq!(r.resolve_from("a.md", "../Samar.md"), None);
        assert_eq!(r.resolve_from("Archiv/Samar.md", "../Nic.md"), None);
    }

    #[test]
    fn relative_targets_are_joined_to_the_source_folder() {
        assert_eq!(
            join_relative("P/Q/a.md", "../../b.md").as_deref(),
            Some("b.md")
        );
        assert_eq!(
            join_relative("P/a.md", "./Q/b.md").as_deref(),
            Some("P/Q/b.md")
        );
        assert_eq!(join_relative("a.md", "../b.md"), None);
    }
}
