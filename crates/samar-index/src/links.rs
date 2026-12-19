//! Dotazy nad odkazy: odchozí odkazy, nepropojené zmínky, rozpoznání cíle, návrhy pro
//! doplňování `[[` a úryvky poznámek pro embedy a náhled.

use std::io::Read;

use rusqlite::params;
use samar_core::rank;
use samar_md::{block_range, parse, section_range};

use crate::error::IndexError;
use crate::index::{Index, file_id, file_stem, open_regular};
use crate::resolve::Resolver;

/// Delší poznámky se pro úryvek nečtou celé; embed a náhled mají stejně omezenou velikost.
const MAX_READ: u64 = 4 * 1024 * 1024;
/// Kolik kandidátů z fulltextu se u nepropojených zmínek ověřuje.
const MENTION_CANDIDATES: usize = 200;
/// Kolik znaků kolem zmínky ukáže úryvek.
const SNIPPET_CONTEXT: usize = 50;

/// Soubory (id, cesta) a aliasy (id souboru, alias) vaultu.
type Names = (Vec<(i64, String)>, Vec<(i64, String)>);

/// Odkaz nebo embed vedoucí z poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingLink {
    /// `wiki`, `embed` nebo `markdown`.
    pub kind: String,
    pub target: String,
    pub heading: Option<String>,
    pub block: Option<String>,
    pub alias: Option<String>,
    /// Bajtová pozice odkazu v textu poznámky.
    pub pos: usize,
    /// Cesta poznámky nebo přílohy, na kterou odkaz míří; `None` u neexistujícího cíle.
    pub resolved: Option<String>,
    /// Cíl je příloha (obrázek, PDF…), ne poznámka.
    pub attachment: bool,
}

/// Místo v jiné poznámce, kde je název (nebo alias) poznámky napsaný bez odkazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    pub path: String,
    /// Bajtová pozice zmínky v textu poznámky.
    pub pos: usize,
    /// Jednořádkový úryvek kolem zmínky.
    pub snippet: String,
}

/// Návrh cíle při psaní `[[`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSuggestion {
    pub path: String,
    pub title: String,
    /// Co se vloží do `[[…]]`: nejkratší jednoznačný název (jinak cesta bez `.md`).
    pub link: String,
    /// Alias z frontmatteru, který dotaz trefil; text odkazu pak bude `[[cesta|alias]]`.
    pub alias: Option<String>,
}

/// Nadpisy a bloky s ID v poznámce, pro doplňování `[[poznámka#…` a `[[poznámka#^…`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    pub headings: Vec<String>,
    pub blocks: Vec<BlockSuggestion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSuggestion {
    pub id: String,
    /// Začátek textu bloku, ať je jasné, o který jde.
    pub preview: String,
}

/// Obsah, na který odkaz míří: celá poznámka, sekce pod nadpisem nebo jeden blok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    pub path: String,
    /// Název souboru bez složek a přípony.
    pub title: String,
    /// Zdrojový Markdown úryvku bez frontmatteru.
    pub text: String,
    /// Nadpis nebo blok z odkazu se v poznámce nenašel; `text` je pak celá poznámka.
    pub fragment_missing: bool,
    /// Řádek souboru (od nuly), kterým `text` začíná; podle něj se úkol v panelu embedu
    /// přepne ve zdrojové poznámce (#281).
    pub line: usize,
}

impl Index {
    /// Odkazy a embedy vedoucí z poznámky `path`, v pořadí v textu.
    pub fn outgoing(&self, path: &str) -> Result<Vec<OutgoingLink>, IndexError> {
        let Some(id) = file_id(self.conn(), path)? else {
            return Ok(Vec::new());
        };
        let mut stmt = self.conn().prepare(
            "SELECT l.kind, l.target, l.heading, l.block, l.alias, l.pos, d.path
             FROM links l LEFT JOIN files d ON d.id = l.dst
             WHERE l.src = ?1
             ORDER BY l.pos",
        )?;
        let rows = stmt.query_map([id], |row| {
            Ok(OutgoingLink {
                kind: row.get(0)?,
                target: row.get(1)?,
                heading: row.get(2)?,
                block: row.get(3)?,
                alias: row.get(4)?,
                pos: row.get::<_, i64>(5)?.try_into().unwrap_or(0),
                resolved: row.get(6)?,
                attachment: false,
            })
        })?;
        let mut links: Vec<OutgoingLink> = rows.collect::<Result<_, _>>()?;
        // Index zná jen poznámky; cíl s jinou příponou se hledá jako soubor ve vaultu.
        let vault = samar_core::Vault::open(self.root()).ok();
        for link in links.iter_mut().filter(|link| link.resolved.is_none()) {
            let extension = std::path::Path::new(&link.target)
                .extension()
                .and_then(|ext| ext.to_str());
            if extension.is_none_or(|ext| ext.eq_ignore_ascii_case("md")) {
                continue;
            }
            if let Some(found) = vault.as_ref().and_then(|vault| {
                let found = vault.find_file(&link.target)?;
                vault.relative(&found)
            }) {
                link.resolved = Some(found);
                link.attachment = true;
            }
        }
        Ok(links)
    }

    /// Cesta poznámky, na kterou míří `target` z `[[target]]` (stejná pravidla jako u `links.dst`).
    pub fn resolve_link(&self, target: &str) -> Result<Option<String>, IndexError> {
        self.resolve_link_from("", target)
    }

    /// Jako [`Self::resolve_link`], ale z poznámky `from`: relativní cesta (`../x.md`) se bere
    /// od její složky.
    pub fn resolve_link_from(
        &self,
        from: &str,
        target: &str,
    ) -> Result<Option<String>, IndexError> {
        let (files, aliases) = self.names()?;
        let resolver = Resolver::new(&files, &aliases);
        Ok(resolver.resolve_from(from, target).and_then(|id| {
            files
                .iter()
                .find(|(file, _)| *file == id)
                .map(|(_, path)| path.clone())
        }))
    }

    /// Zmínky názvu poznámky `path` (nebo jejích aliasů) v poznámkách, které na ni neodkazují.
    /// Hledá celá slova bez ohledu na velikost písmen; zmínky uvnitř odkazů se nepočítají.
    pub fn unlinked_mentions(&self, path: &str, limit: usize) -> Result<Vec<Mention>, IndexError> {
        let Some(id) = file_id(self.conn(), path)? else {
            return Ok(Vec::new());
        };
        let mut names = vec![file_stem(path).to_owned()];
        names.extend(self.property(path, "aliases")?);
        names.extend(self.property(path, "alias")?);
        names.retain(|n| n.chars().count() >= 2);
        names.dedup();

        let mut found = Vec::new();
        let mut checked = std::collections::HashSet::new();
        for name in &names {
            let phrase = format!("\"{}\"", name.replace('"', "\"\""));
            let mut stmt = self.conn().prepare(
                "SELECT f.id, f.path, fts.body FROM fts
                 JOIN files f ON f.id = fts.rowid
                 WHERE fts MATCH ?1 AND f.id != ?2
                   AND NOT EXISTS (SELECT 1 FROM links l WHERE l.src = f.id AND l.dst = ?2)
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![phrase, id, MENTION_CANDIDATES as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (file, file_path, body) = row?;
                if !checked.insert((file, name.clone())) {
                    continue;
                }
                if let Some(pos) = find_mention(&body, name) {
                    found.push(Mention {
                        snippet: snippet(&body, pos, name.len()),
                        path: file_path,
                        pos,
                    });
                }
            }
        }
        found.sort_by(|a, b| (&a.path, a.pos).cmp(&(&b.path, b.pos)));
        found.dedup_by(|a, b| a.path == b.path);
        found.truncate(limit);
        Ok(found)
    }

    /// Návrhy cíle pro `[[dotaz`: poznámky podle cesty a aliasy z frontmatteru, nejlepší první.
    /// Dotaz se hledá podobně jako v Quick switcheru (podposloupnost, bez diakritiky a velikosti).
    pub fn suggest_notes(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<NoteSuggestion>, IndexError> {
        let mut stmt = self.conn().prepare("SELECT path, title FROM files")?;
        let files: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let (ids, aliases) = self.names()?;
        let mut stems: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (path, _) in &files {
            *stems.entry(file_stem(path).to_lowercase()).or_default() += 1;
        }
        let link_of = |path: &str| {
            let stem = file_stem(path);
            if stems.get(&stem.to_lowercase()).copied().unwrap_or(0) > 1 {
                path.strip_suffix(".md").unwrap_or(path).to_owned()
            } else {
                stem.to_owned()
            }
        };
        let mut candidates: Vec<(String, NoteSuggestion)> = files
            .iter()
            .map(|(path, title)| {
                (
                    path.strip_suffix(".md").unwrap_or(path).to_owned(),
                    NoteSuggestion {
                        path: path.clone(),
                        title: title.clone(),
                        link: link_of(path),
                        alias: None,
                    },
                )
            })
            .collect();
        for (file, alias) in &aliases {
            let Some((_, path)) = ids.iter().find(|(id, _)| id == file) else {
                continue;
            };
            let title = files
                .iter()
                .find(|(p, _)| p == path)
                .map_or_else(String::new, |(_, t)| t.clone());
            candidates.push((
                alias.clone(),
                NoteSuggestion {
                    path: path.clone(),
                    title,
                    link: link_of(path),
                    alias: Some(alias.clone()),
                },
            ));
        }
        candidates.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
        Ok(rank(query, candidates, |(label, _)| label.as_str(), limit)
            .into_iter()
            .map(|((_, suggestion), _)| suggestion)
            .collect())
    }

    /// Nadpisy a bloky s ID poznámky `path`, přečtené z disku (index je neukládá).
    pub fn outline(&self, path: &str) -> Result<Outline, IndexError> {
        let Some(text) = self.read_note(path) else {
            return Ok(Outline::default());
        };
        let doc = parse(&text);
        let headings = doc.headings.iter().map(|h| h.text.clone()).collect();
        let blocks = doc
            .block_ids
            .iter()
            .map(|b| BlockSuggestion {
                id: b.id.clone(),
                preview: block_range(&doc, &text, &b.id)
                    .map(|r| first_line(&text[r], 60))
                    .unwrap_or_default(),
            })
            .collect();
        Ok(Outline { headings, blocks })
    }

    /// Nadpisy a bloky poznámky, na kterou míří `target` (prázdný = poznámka `from`).
    pub fn outline_of(&self, from: &str, target: &str) -> Result<Outline, IndexError> {
        let path = if target.is_empty() {
            Some(from.to_owned())
        } else {
            self.resolve_link_from(from, target)?
        };
        path.map_or_else(|| Ok(Outline::default()), |path| self.outline(&path))
    }

    /// Obsah, na který míří odkaz `[[target#heading]]` nebo `[[target#^block]]`, pro embed a náhled.
    /// Prázdný `target` je poznámka `from` (odkaz `[[#Nadpis]]`).
    pub fn excerpt(
        &self,
        from: &str,
        target: &str,
        heading: Option<&str>,
        block: Option<&str>,
    ) -> Result<Option<Excerpt>, IndexError> {
        let path = if target.is_empty() {
            from.to_owned()
        } else {
            match self.resolve_link_from(from, target)? {
                Some(path) => path,
                None => return Ok(None),
            }
        };
        let Some(text) = self.read_note(&path) else {
            return Ok(None);
        };
        let doc = parse(&text);
        let body_start = doc.frontmatter.as_ref().map_or(0, |f| f.range.end);
        let range = match (heading, block) {
            (Some(heading), _) => section_range(&doc, &text, heading),
            (None, Some(block)) => block_range(&doc, &text, block),
            (None, None) => Some(body_start..text.len()),
        };
        let fragment_missing = range.is_none();
        let range = range.unwrap_or(body_start..text.len());
        let title = file_stem(&path).to_owned();
        let excerpt = &text[range.clone()];
        let start = range.start + (excerpt.len() - excerpt.trim_start().len());
        // Řádek prvního znaku po oříznutí prázdných řádků (i odsazení) na začátku úryvku.
        let line = text[..start].matches('\n').count();
        Ok(Some(Excerpt {
            line,
            text: excerpt.trim().to_owned(),
            path,
            title,
            fragment_missing,
        }))
    }

    fn names(&self) -> Result<Names, IndexError> {
        let files = self
            .conn()
            .prepare("SELECT id, path FROM files")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let aliases = self
            .conn()
            .prepare("SELECT file, value FROM props WHERE key IN ('aliases', 'alias')")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok((files, aliases))
    }

    fn read_note(&self, relative: &str) -> Option<String> {
        let (file, meta) = open_regular(&self.root().join(relative))?;
        if meta.len() > MAX_READ {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_READ).read_to_end(&mut bytes).ok()?;
        Some(samar_core::normalized(&String::from_utf8_lossy(&bytes)))
    }
}

/// První zmínka `name` jako celého slova mimo frontmatter a mimo existující odkazy.
fn find_mention(body: &str, name: &str) -> Option<usize> {
    let doc = parse(body);
    let from = doc.frontmatter.as_ref().map_or(0, |f| f.range.end);
    let (lower, needle) = (body.to_lowercase(), name.to_lowercase());
    // `to_lowercase` může změnit délku v bajtech; pak by pozice neplatily.
    if lower.len() != body.len() {
        return None;
    }
    let mut start = from;
    while let Some(found) = lower[start..].find(&needle) {
        let pos = start + found;
        let end = pos + needle.len();
        // Pozice z malých písmen nemusí v původním textu ležet na hranici znaku.
        if !body.is_char_boundary(pos) || !body.is_char_boundary(end) {
            start = end;
            continue;
        }
        let before = body[..pos].chars().next_back();
        let after = body[end..].chars().next();
        let whole =
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric);
        let linked = doc
            .links
            .iter()
            .any(|l| l.range.start <= pos && pos < l.range.end);
        if whole && !linked {
            return Some(pos);
        }
        start = end;
    }
    None
}

fn snippet(body: &str, pos: usize, len: usize) -> String {
    let mut start = pos.saturating_sub(SNIPPET_CONTEXT);
    while !body.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (pos + len + SNIPPET_CONTEXT).min(body.len());
    while !body.is_char_boundary(end) {
        end += 1;
    }
    let flat: String = body[start..end]
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let ellipsis = |cond: bool| if cond { "…" } else { "" };
    format!(
        "{}{}{}",
        ellipsis(start > 0),
        flat.trim(),
        ellipsis(end < body.len())
    )
}

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    match line.char_indices().nth(max) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_in_text_with_case_changing_widths_never_panic() {
        // `İ` (2 B) má malé `i̇` (3 B), `ẞ` (3 B) malé `ß` (2 B): celková délka může vyjít stejná.
        let body = "İ ẞ samar ẞİ";
        let pos = find_mention(body, "samar");
        assert_eq!(pos, Some(7));
        assert_eq!(&body[7..12], "samar");
        // Malá písmena mají jinou délku: pozice by neplatily, zmínka se nehledá.
        assert_eq!(find_mention("İİİ ẞẞ", "ß"), None);
        assert_eq!(find_mention("İ", "i"), None);
        // Stejná délka, ale shoda v malých písmenech začíná uprostřed znaku `ẞ`: přeskočí se.
        assert_eq!(find_mention("ẞİ", "i"), None);
    }

    #[test]
    fn finds_whole_words_outside_links() {
        assert_eq!(find_mention("a [[samar]] b samar.", "Samar"), Some(14));
        assert_eq!(find_mention("samarkand", "samar"), None);
    }
}
