//! Dotazy nad indexem: backlinky, fulltext, tagy, úkoly, vlastnosti.

use rusqlite::params;
use samar_core::fold_text;

use crate::error::IndexError;
use crate::index::{Index, file_id};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlink {
    /// Poznámka, ze které odkaz vede.
    pub path: String,
    /// `wiki`, `embed` nebo `markdown`.
    pub kind: String,
    /// Bajtová pozice odkazu v textu zdrojové poznámky.
    pub pos: usize,
    pub heading: Option<String>,
    pub block: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub title: String,
    /// Úryvek s nalezenými slovy v `[hranatých závorkách]`.
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagCount {
    pub name: String,
    /// Počet poznámek s tímto tagem.
    pub files: usize,
}

/// Poznámka vaultu s tagy a vlastnostmi (data pro skripty a pohledy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageInfo {
    pub path: String,
    pub title: String,
    /// Čas změny v nanosekundách od epochy Unixu.
    pub mtime_ns: i64,
    pub size: u64,
    /// Tagy bez `#`, v pořadí výskytu, bez opakování.
    pub tags: Vec<String>,
    /// Vlastnosti frontmatteru (klíč, hodnota); seznam má víc řádků se stejným klíčem.
    pub props: Vec<(String, String)>,
}

/// Poznámka s časem poslední úpravy (widget Nedávné poznámky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentNote {
    pub path: String,
    pub title: String,
    /// Čas změny souboru v nanosekundách od epochy Unixu.
    pub mtime_ns: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedTask {
    pub path: String,
    pub line: usize,
    /// Hloubka vnoření v seznamech (0 = nejvyšší úroveň).
    pub depth: usize,
    /// Řádek nadřazeného úkolu ve stejné poznámce.
    pub parent: Option<usize>,
    pub status: char,
    /// Text úkolu bez metadat.
    pub title: String,
    /// Celý text za zaškrtávátkem včetně metadat.
    pub text: String,
    pub due: Option<String>,
    pub scheduled: Option<String>,
    pub start: Option<String>,
    pub created: Option<String>,
    pub done: Option<String>,
    pub cancelled: Option<String>,
    /// Priorita jako `samar_md::Priority as u8` (0 = nejnižší, 4 = nejvyšší).
    pub priority: Option<u8>,
    pub recurrence: Option<String>,
    /// Vlastní ID úkolu (`🆔`).
    pub id: Option<String>,
    /// ID úkolů, na kterých závisí (`⛔`).
    pub depends_on: Vec<String>,
    /// Nadpis sekce, ve které úkol je.
    pub heading: Option<String>,
}

/// Slovo jako předponový výraz FTS s ošetřenými uvozovkami.
fn prefix_term(word: &str) -> String {
    format!("\"{}\"*", word.replace('"', "\"\""))
}

/// Nejvýše tolik podobných slov se doplní k jednomu hledanému.
const SIMILAR_LIMIT: usize = 8;

/// Slova ze slovníku, která se od `word` liší o překlep (u delších slov o dva). Krátká slova
/// (do tří znaků) se neopravují, shodovala by se s příliš mnoha slovy.
fn similar_terms(vocabulary: &[String], word: &str) -> Vec<String> {
    let word: Vec<char> = fold_text(word)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let max = match word.len() {
        0..=3 => return Vec::new(),
        4..=6 => 1,
        _ => 2,
    };
    let mut found: Vec<(usize, &String)> = vocabulary
        .iter()
        .filter_map(|term| {
            let chars: Vec<char> = term.chars().collect();
            distance_within(&word, &chars, max).map(|d| (d, term))
        })
        .filter(|(distance, _)| *distance > 0)
        .collect();
    found.sort_by_key(|(distance, term)| (*distance, term.len()));
    found
        .into_iter()
        .take(SIMILAR_LIMIT)
        .map(|(_, term)| term.clone())
        .collect()
}

/// Editační vzdálenost (vložení, smazání, záměna, prohození sousedních znaků), je-li nejvýše `max`.
fn distance_within(a: &[char], b: &[char], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let mut previous2: Vec<usize> = Vec::new();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut current = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(previous2[j - 2] + 1);
            }
            current[j] = best;
        }
        previous2 = previous;
        previous = current;
    }
    let distance = previous[b.len()];
    (distance <= max).then_some(distance)
}

impl Index {
    /// Odkazy a embedy na poznámku `path` z jiných poznámek.
    pub fn backlinks(&self, path: &str) -> Result<Vec<Backlink>, IndexError> {
        let Some(id) = file_id(self.conn(), path)? else {
            return Ok(Vec::new());
        };
        let mut stmt = self.conn().prepare(
            "SELECT f.path, l.kind, l.pos, l.heading, l.block
             FROM links l JOIN files f ON f.id = l.src
             WHERE l.dst = ?1 AND l.src != ?1
             ORDER BY f.path, l.pos",
        )?;
        let rows = stmt.query_map([id], |row| {
            Ok(Backlink {
                path: row.get(0)?,
                kind: row.get(1)?,
                pos: row.get::<_, i64>(2)?.try_into().unwrap_or(0),
                heading: row.get(3)?,
                block: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Fulltext přes názvy a obsah. Slova se hledají jako předpony, bez ohledu na diakritiku
    /// a velikost písmen; výsledky řadí podle relevance. Když přesných shod není dost,
    /// doplní poznámky se slovy, která se od hledaných liší o překlep nebo dva.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, IndexError> {
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let exact: Vec<String> = words.iter().map(|word| prefix_term(word)).collect();
        let mut hits = self.run_match(&exact.join(" "), limit)?;
        if hits.len() >= limit {
            return Ok(hits);
        }

        let vocabulary = self.vocabulary()?;
        let groups: Vec<String> = words
            .iter()
            .map(|word| {
                let mut alternatives = vec![prefix_term(word)];
                alternatives.extend(
                    similar_terms(&vocabulary, word)
                        .into_iter()
                        .map(|term| format!("\"{term}\"")),
                );
                format!("({})", alternatives.join(" OR "))
            })
            .collect();
        for hit in self.run_match(&groups.join(" AND "), limit)? {
            if hits.len() >= limit {
                break;
            }
            if !hits.iter().any(|known| known.path == hit.path) {
                hits.push(hit);
            }
        }
        Ok(hits)
    }

    fn run_match(&self, expression: &str, limit: usize) -> Result<Vec<SearchHit>, IndexError> {
        let mut stmt = self.conn().prepare(
            "SELECT f.path, f.title, snippet(fts, 1, '[', ']', '…', 12)
             FROM fts JOIN files f ON f.id = fts.rowid
             WHERE fts MATCH ?1
             ORDER BY bm25(fts, 5.0, 1.0)
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![expression, limit as i64], |row| {
            Ok(SearchHit {
                path: row.get(0)?,
                title: row.get(1)?,
                snippet: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Všechna slova z indexu (už bez diakritiky a malými písmeny).
    fn vocabulary(&self) -> Result<Vec<String>, IndexError> {
        let mut stmt = self.conn().prepare("SELECT term FROM fts_vocab")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Všechny tagy s počtem poznámek, abecedně.
    pub fn tags(&self) -> Result<Vec<TagCount>, IndexError> {
        let mut stmt = self
            .conn()
            .prepare("SELECT name, COUNT(DISTINCT file) FROM tags GROUP BY name ORDER BY name")?;
        let rows = stmt.query_map([], |row| {
            Ok(TagCount {
                name: row.get(0)?,
                files: row.get::<_, i64>(1)?.try_into().unwrap_or(0),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Poznámky s daným tagem (přesná shoda).
    pub fn files_with_tag(&self, tag: &str) -> Result<Vec<String>, IndexError> {
        let mut stmt = self.conn().prepare(
            "SELECT DISTINCT f.path FROM tags t JOIN files f ON f.id = t.file
             WHERE t.name = ?1 ORDER BY f.path",
        )?;
        let rows = stmt.query_map([tag], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Poznámky s tagem nebo jeho podtagem (`projekt` najde i `projekt/samar`), bez ohledu na
    /// velikost písmen.
    pub fn files_with_tag_tree(&self, tag: &str) -> Result<Vec<String>, IndexError> {
        let tag = tag.trim_start_matches('#').to_lowercase();
        let nested = format!("{tag}/");
        let mut stmt = self
            .conn()
            .prepare("SELECT DISTINCT t.name, f.path FROM tags t JOIN files f ON f.id = t.file")?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))?;
        let mut files: Vec<String> = Vec::new();
        for row in rows {
            let (name, path) = row?;
            let name = name.to_lowercase();
            if name == tag || name.starts_with(&nested) {
                files.push(path);
            }
        }
        files.sort();
        files.dedup();
        Ok(files)
    }

    /// Úkoly ze všech poznámek; `open_only` vynechá hotové (`x`) a zrušené (`-`).
    pub fn tasks(&self, open_only: bool) -> Result<Vec<IndexedTask>, IndexError> {
        let filter = if open_only {
            "WHERE t.status NOT IN ('x', 'X', '-')"
        } else {
            ""
        };
        let mut stmt = self.conn().prepare(&format!(
            "SELECT f.path, t.line, t.depth, t.parent, t.status, t.title, t.text, t.due,
                    t.scheduled, t.start, t.created, t.done, t.cancelled, t.priority,
                    t.recurrence, t.task_id, t.depends_on, t.heading
             FROM tasks t JOIN files f ON f.id = t.file {filter}
             ORDER BY f.path, t.line"
        ))?;
        let number = |value: i64| usize::try_from(value).unwrap_or(0);
        let rows = stmt.query_map([], |row| {
            Ok(IndexedTask {
                path: row.get(0)?,
                line: number(row.get(1)?),
                depth: number(row.get(2)?),
                parent: row.get::<_, Option<i64>>(3)?.map(number),
                status: row.get::<_, String>(4)?.chars().next().unwrap_or(' '),
                title: row.get(5)?,
                text: row.get(6)?,
                due: row.get(7)?,
                scheduled: row.get(8)?,
                start: row.get(9)?,
                created: row.get(10)?,
                done: row.get(11)?,
                cancelled: row.get(12)?,
                priority: row
                    .get::<_, Option<i64>>(13)?
                    .and_then(|p| p.try_into().ok()),
                recurrence: row.get(14)?,
                id: row.get(15)?,
                depends_on: samar_md::dependencies(
                    &row.get::<_, Option<String>>(16)?.unwrap_or_default(),
                ),
                heading: row.get(17)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Odkazy mezi poznámkami (zdroj, cíl) podle cest; jen ty, které ukazují na existující
    /// poznámku. Opakované odkazy se sloučí, smyčky zůstanou (filtruje je až graf).
    pub fn link_pairs(&self) -> Result<Vec<(String, String)>, IndexError> {
        let mut stmt = self.conn().prepare(
            "SELECT DISTINCT s.path, d.path
             FROM links l JOIN files s ON s.id = l.src JOIN files d ON d.id = l.dst
             ORDER BY s.path, d.path",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Nejvýš `limit` poznámek podle data poslední úpravy (nejnovější první); stejný čas řadí
    /// podle cesty, ať je pořadí stálé.
    pub fn recent_notes(&self, limit: usize) -> Result<Vec<RecentNote>, IndexError> {
        let mut stmt = self.conn().prepare(
            "SELECT path, title, mtime_ns FROM files ORDER BY mtime_ns DESC, path LIMIT ?1",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt.query_map([limit], |row| {
            Ok(RecentNote {
                path: row.get(0)?,
                title: row.get(1)?,
                mtime_ns: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Všechny poznámky s tagy a vlastnostmi, seřazené podle cesty.
    pub fn pages(&self) -> Result<Vec<PageInfo>, IndexError> {
        let mut stmt = self
            .conn()
            .prepare("SELECT id, path, title, mtime_ns, size FROM files ORDER BY path")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                PageInfo {
                    path: row.get(1)?,
                    title: row.get(2)?,
                    mtime_ns: row.get(3)?,
                    size: row.get::<_, i64>(4)?.try_into().unwrap_or(0),
                    tags: Vec::new(),
                    props: Vec::new(),
                },
            ))
        })?;
        let mut pages: Vec<(i64, PageInfo)> = rows.collect::<Result<_, _>>()?;
        let position: std::collections::HashMap<i64, usize> = pages
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, i))
            .collect();
        let mut stmt = self
            .conn()
            .prepare("SELECT file, name FROM tags ORDER BY file, pos")?;
        for row in stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })? {
            let (file, name) = row?;
            if let Some(page) = position.get(&file).and_then(|i| pages.get_mut(*i))
                && !page.1.tags.contains(&name)
            {
                page.1.tags.push(name);
            }
        }
        let mut stmt = self
            .conn()
            .prepare("SELECT file, key, value FROM props ORDER BY file, rowid")?;
        for row in stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })? {
            let (file, key, value) = row?;
            if let Some(page) = position.get(&file).and_then(|i| pages.get_mut(*i)) {
                page.1.props.push((key, value));
            }
        }
        Ok(pages.into_iter().map(|(_, page)| page).collect())
    }

    /// Hodnoty vlastnosti z frontmatteru poznámky.
    pub fn property(&self, path: &str, key: &str) -> Result<Vec<String>, IndexError> {
        let mut stmt = self.conn().prepare(
            "SELECT p.value FROM props p JOIN files f ON f.id = p.file
             WHERE f.path = ?1 AND p.key = ?2 ORDER BY p.rowid",
        )?;
        let rows = stmt.query_map([path, key], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
