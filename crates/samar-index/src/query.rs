//! Dotazy nad indexem: backlinky, fulltext, tagy, úkoly, vlastnosti.

use rusqlite::params;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedTask {
    pub path: String,
    pub line: usize,
    pub status: char,
    pub title: String,
    pub due: Option<String>,
    pub priority: Option<u8>,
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
    /// a velikost písmen; výsledky řadí podle relevance.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, IndexError> {
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
            .collect();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn().prepare(
            "SELECT f.path, f.title, snippet(fts, 1, '[', ']', '…', 12)
             FROM fts JOIN files f ON f.id = fts.rowid
             WHERE fts MATCH ?1
             ORDER BY bm25(fts, 5.0, 1.0)
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![terms.join(" "), limit as i64], |row| {
            Ok(SearchHit {
                path: row.get(0)?,
                title: row.get(1)?,
                snippet: row.get(2)?,
            })
        })?;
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

    /// Úkoly ze všech poznámek; `open_only` vynechá hotové (`x`) a zrušené (`-`).
    pub fn tasks(&self, open_only: bool) -> Result<Vec<IndexedTask>, IndexError> {
        let filter = if open_only {
            "WHERE t.status NOT IN ('x', 'X', '-')"
        } else {
            ""
        };
        let mut stmt = self.conn().prepare(&format!(
            "SELECT f.path, t.line, t.status, t.title, t.due, t.priority
             FROM tasks t JOIN files f ON f.id = t.file {filter}
             ORDER BY f.path, t.line"
        ))?;
        let rows = stmt.query_map([], |row| {
            Ok(IndexedTask {
                path: row.get(0)?,
                line: row.get::<_, i64>(1)?.try_into().unwrap_or(0),
                status: row.get::<_, String>(2)?.chars().next().unwrap_or(' '),
                title: row.get(3)?,
                due: row.get(4)?,
                priority: row
                    .get::<_, Option<i64>>(5)?
                    .and_then(|p| p.try_into().ok()),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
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
