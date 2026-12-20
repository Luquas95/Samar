use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use samar_core::Vault;
use samar_md::Document;

use crate::error::IndexError;
use crate::{resolve, schema};

const DB_FILE: &str = "index.sqlite";

/// Průběh indexace: kolik změněných souborů je zpracováno z kolika.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// Co udělala synchronizace s diskem.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub unchanged: usize,
}

impl SyncReport {
    pub fn changed(&self) -> bool {
        self.added + self.updated + self.removed > 0
    }
}

/// SQLite index vaultu (`index.sqlite` v cache vaultu, viz `Vault::cache_dir`). Je to jen cache: při nesouladu
/// verze nebo poškození se soubor zahodí a sestaví znovu.
#[derive(Debug)]
pub struct Index {
    conn: Connection,
    root: PathBuf,
    options: IndexOptions,
}

/// Z poznámky se indexuje nejvýš tolik bajtů; zbytek obří poznámky (export, log) se nečte.
pub const MAX_NOTE_BYTES: u64 = 8 * 1024 * 1024;

/// Co index vynechává: složky `node_modules` kdekoli ve vaultu a složky z `excluded`
/// (cesty od kořene, např. složka šablon nebo `[index] exclude`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexOptions {
    pub excluded: Vec<String>,
}

impl IndexOptions {
    /// Vynechá index poznámku `path` (cesta od kořene vaultu)?
    pub fn excludes(&self, path: &str) -> bool {
        let lower = path.to_lowercase();
        let mut parts = lower.split('/').collect::<Vec<_>>();
        parts.pop();
        if parts.contains(&"node_modules") {
            return true;
        }
        self.excluded.iter().any(|folder| {
            let folder = folder.trim().trim_matches('/').to_lowercase();
            !folder.is_empty() && lower.starts_with(&format!("{folder}/"))
        })
    }
}

/// Stav souboru na disku, podle kterého se pozná změna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    mtime_ns: i64,
    size: i64,
}

struct Parsed {
    path: String,
    stamp: Stamp,
    title: String,
    text: String,
    doc: Document,
}

impl Index {
    /// Otevře index vaultu; chybějící nebo nepoužitelný založí znovu.
    pub fn open(vault: &Vault) -> Result<Self, IndexError> {
        let db = vault.cache_dir().join(DB_FILE);
        // Složka cache vzniká až tady (symbolický odkaz na jejím místě zachytí kontrola níž).
        let _ = fs::create_dir_all(vault.cache_dir());
        // Symbolický odkaz na místě databáze, jejích souborů `-wal` / `-shm` nebo celé složky
        // cache (např. z cizího vaultu) by nasměroval zápis mimo vault.
        // Cache mimo vault (ADR 0050) je složka uživatele, ne obsah vaultu: kontrola neplatí.
        let cache_outside = !vault.cache_is_external()
            && fs::canonicalize(vault.cache_dir())
                .map_or(true, |dir| !dir.starts_with(vault.root()));
        if cache_outside {
            return Err(IndexError::Sqlite(rusqlite::Error::InvalidPath(
                vault.cache_dir(),
            )));
        }
        if database_files(&db).any(|f| fs::symlink_metadata(f).is_ok_and(|m| m.is_symlink())) {
            remove_database(&db);
        }
        let conn = match open_retrying_busy(&db) {
            Ok(conn) => conn,
            // Databázi drží jiné spojení: nemazat ji pod ním, ať se zápis zopakuje později.
            Err(error) if is_busy(&error) => return Err(error.into()),
            Err(_) => {
                // Poškozený nebo starý index nemá cenu opravovat, je to cache.
                remove_database(&db);
                open_connection(&db)?
            }
        };
        Ok(Self {
            conn,
            root: vault.root().to_owned(),
            options: IndexOptions::default(),
        })
    }

    /// Otevře existující index jen pro čtení (dotazy skriptů vedle indexeru na pozadí).
    /// Chybějící nebo jinou verzi nezakládá, vrátí chybu.
    pub fn open_read_only(vault: &Vault) -> Result<Self, IndexError> {
        let db = vault.cache_dir().join(DB_FILE);
        let inside = vault.cache_is_external() && db.is_file()
            || fs::canonicalize(&db).is_ok_and(|real| {
                fs::canonicalize(vault.root()).is_ok_and(|root| real.starts_with(root))
            });
        if !inside {
            return Err(IndexError::Sqlite(rusqlite::Error::InvalidPath(db)));
        }
        let conn = Connection::open_with_flags(
            &db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        if !schema::is_current(&conn)? {
            return Err(IndexError::Sqlite(rusqlite::Error::InvalidQuery));
        }
        Ok(Self {
            conn,
            root: vault.root().to_owned(),
            options: IndexOptions::default(),
        })
    }

    /// Index jen v paměti, pro testy a nástroje.
    pub fn in_memory(root: &Path) -> Result<Self, IndexError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        schema::create(&conn)?;
        Ok(Self {
            conn,
            root: root.to_owned(),
            options: IndexOptions::default(),
        })
    }

    /// Porovná poznámky na disku s indexem (mtime + velikost) a přeparsuje jen změněné,
    /// paralelně. Smazané odstraní. `progress` se volá z pracovních vláken.
    pub fn sync(
        &mut self,
        vault: &Vault,
        progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<SyncReport, IndexError> {
        let notes: Vec<String> = vault
            .list_notes()?
            .into_iter()
            .filter(|path| !self.options.excludes(path))
            .collect();
        let on_disk: Vec<(String, Option<Stamp>)> = notes
            .into_par_iter()
            .map(|path| {
                let stamp = stamp(&self.root.join(&path));
                (path, stamp)
            })
            .collect();

        let known = self.stamps()?;
        let mut report = SyncReport::default();
        let mut changed = Vec::new();
        for (path, stamp) in &on_disk {
            let Some(stamp) = stamp else { continue };
            match known.get(path) {
                Some(old) if old == stamp => report.unchanged += 1,
                Some(_) => {
                    report.updated += 1;
                    changed.push((path.as_str(), *stamp));
                }
                None => {
                    report.added += 1;
                    changed.push((path.as_str(), *stamp));
                }
            }
        }
        let present: std::collections::HashSet<&str> =
            on_disk.iter().map(|(p, _)| p.as_str()).collect();
        let removed: Vec<&str> = known
            .keys()
            .map(String::as_str)
            .filter(|p| !present.contains(p))
            .collect();
        report.removed = removed.len();

        let total = changed.len();
        let done = AtomicUsize::new(0);
        let step = (total / 100).max(1);
        let parsed: Vec<Parsed> = changed
            .par_iter()
            .filter_map(|(path, _)| {
                let parsed = read_and_parse(&self.root, path);
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(step) || n == total {
                    progress(Progress { done: n, total });
                }
                parsed
            })
            .collect();

        if !report.changed() {
            return Ok(report);
        }
        let tx = self.write_transaction()?;
        for path in removed {
            delete_file(&tx, path)?;
        }
        for note in &parsed {
            store(&tx, note)?;
        }
        resolve::links(&tx)?;
        tx.commit()?;
        Ok(report)
    }

    /// Přeindexuje jednu poznámku (změna ze sledování vaultu). Neexistující soubor z indexu odstraní.
    pub fn update_file(&mut self, relative: &str) -> Result<(), IndexError> {
        let path = self.root.join(relative);
        // Symlinkovaná složka v cestě by vedla ven z vaultu; kořen je kanonický (`Vault::open`).
        let inside = fs::canonicalize(&path).is_ok_and(|p| p.starts_with(&self.root));
        let parsed = (inside && !self.options.excludes(relative))
            .then(|| read_and_parse(&self.root, relative))
            .flatten();
        let tx = self.write_transaction()?;
        let before = note_shape(&tx, relative)?;
        match &parsed {
            Some(note) => store(&tx, note)?,
            None => delete_file(&tx, relative)?,
        }
        // Cíle odkazů závisí jen na seznamu poznámek a jejich aliasech. Zůstaly-li stejné, stačí
        // vyřešit odkazy z této poznámky; jinak se přepočítá všechno.
        if before.is_some() && before == note_shape(&tx, relative)? {
            resolve::links_from(&tx, relative)?;
        } else {
            resolve::links(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Zapisovací transakce: zámek pro zápis bere hned (`BEGIN IMMEDIATE`). Odložená transakce,
    /// která nejdřív čte a pak zapisuje, dostane od SQLite „database is locked“ hned, bez čekání
    /// podle `busy_timeout`, když mezitím zapsalo jiné spojení (indexer na pozadí vedle
    /// příkazu nebo testu).
    fn write_transaction(&mut self) -> rusqlite::Result<Transaction<'_>> {
        self.conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
    }

    /// Odstraní poznámku z indexu.
    pub fn remove_file(&mut self, relative: &str) -> Result<(), IndexError> {
        let tx = self.write_transaction()?;
        delete_file(&tx, relative)?;
        resolve::links(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Nastaví, co se vynechává. Další [`Self::sync`] vynechané poznámky z indexu odstraní.
    pub fn set_options(&mut self, options: IndexOptions) {
        self.options = options;
    }

    /// Zahodí celý index a otevře prázdný (příkaz „Sestavit index znovu“); naplní ho až
    /// další [`Self::sync`].
    pub fn rebuild(self, vault: &Vault) -> Result<Self, IndexError> {
        let options = self.options.clone();
        drop(self);
        remove_database(&vault.cache_dir().join(DB_FILE));
        let mut index = Self::open(vault)?;
        index.options = options;
        Ok(index)
    }

    /// Má index nějakou poznámku ve složce `folder` (cesta od kořene)?
    pub fn has_folder(&self, folder: &str) -> Result<bool, IndexError> {
        let prefix = format!("{}/", folder.trim_matches('/'));
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM files WHERE substr(path, 1, length(?1)) = ?1 LIMIT 1",
                [&prefix],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn file_count(&self) -> Result<usize, IndexError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    fn stamps(&self) -> Result<HashMap<String, Stamp>, IndexError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, mtime_ns, size FROM files")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Stamp {
                    mtime_ns: row.get(1)?,
                    size: row.get(2)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }
}

/// Je chyba jen „databáze je zamčená jiným spojením“ (ne poškození)?
fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(e, _)
            if matches!(e.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

/// [`open_connection`], které při „database is locked“ chvíli zkouší znovu. SQLite v některých
/// chvílích (obnova WAL po zavření jiného spojení, změna režimu žurnálu) vrátí `SQLITE_BUSY`
/// hned, bez čekání podle `busy_timeout`.
fn open_retrying_busy(db: &Path) -> rusqlite::Result<Connection> {
    const ATTEMPTS: u32 = 50;
    let mut attempt = 1;
    loop {
        match open_connection(db) {
            Err(error) if is_busy(&error) && attempt < ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

fn open_connection(db: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db)?;
    // Víc spojení k téže databázi (indexer na pozadí, dotazy, test) si má počkat, ne spadnout na
    // „database is locked“.
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;",
    )?;
    let version =
        |conn: &Connection| conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i32>(0));
    if version(&conn)? == 0 {
        // Dvě spojení k nové databázi: schéma smí vytvořit jen jedno, druhé si počká a uvidí hotové.
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let created = if version(&conn)? == 0 {
            schema::create(&conn)
        } else {
            Ok(())
        };
        match created {
            Ok(()) => conn.execute_batch("COMMIT")?,
            Err(error) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(error);
            }
        }
    }
    if !schema::is_current(&conn)? {
        return Err(rusqlite::Error::InvalidQuery);
    }
    // Rychlá kontrola, že databáze není poškozená.
    conn.query_row("SELECT COUNT(*) FROM files", [], |row| row.get::<_, i64>(0))?;
    Ok(conn)
}

fn database_files(db: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["", "-wal", "-shm"].into_iter().map(|suffix| {
        let mut name = db.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    })
}

fn remove_database(db: &Path) {
    for file in database_files(db) {
        // Chybějící soubor nevadí, o to jde. U symbolického odkazu se smaže odkaz, ne cíl.
        let _ = fs::remove_file(file);
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    // Symbolické odkazy se přeskakují jako ve `Vault::list_notes`; neindexuje se nic mimo vault.
    let meta = fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    stamp_of(&meta)
}

fn stamp_of(meta: &fs::Metadata) -> Option<Stamp> {
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Stamp {
        mtime_ns: i64::try_from(mtime.as_nanos()).ok()?,
        size: i64::try_from(meta.len()).ok()?,
    })
}

/// Otevře běžný soubor bez následování symbolického odkazu na posledním úseku cesty.
/// Kontrola typu i čtení jdou přes stejný otevřený soubor, takže mezi nimi nejde cestu podvrhnout.
pub(crate) fn open_regular(path: &Path) -> Option<(fs::File, fs::Metadata)> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // `O_NONBLOCK`: otevření FIFO nebo zařízení pojmenovaného `x.md` nesmí zablokovat vlákno.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    let meta = file.metadata().ok().filter(fs::Metadata::is_file)?;
    Some((file, meta))
}

/// Přečte a rozparsuje poznámku. Soubor, který zmizel, se přeskočí (řeší to další synchronizace).
fn read_and_parse(root: &Path, relative: &str) -> Option<Parsed> {
    let (file, meta) = open_regular(&root.join(relative))?;
    // Otisk se bere před čtením: změní-li se soubor během něj, příští synchronizace ho přeparsuje.
    let stamp = stamp_of(&meta)?;
    let mut bytes = Vec::new();
    file.take(MAX_NOTE_BYTES).read_to_end(&mut bytes).ok()?;
    let text = samar_core::normalized(&String::from_utf8_lossy(&bytes));
    let doc = samar_md::parse(&text);
    let title = doc
        .headings
        .iter()
        .find(|h| h.level == 1)
        .map(|h| h.text.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| file_stem(relative).to_owned());
    Some(Parsed {
        path: relative.to_owned(),
        stamp,
        title,
        text,
        doc,
    })
}

pub(crate) fn file_stem(relative: &str) -> &str {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn delete_file(tx: &Transaction, path: &str) -> rusqlite::Result<()> {
    tx.prepare_cached("DELETE FROM fts WHERE rowid = (SELECT id FROM files WHERE path = ?1)")?
        .execute([path])?;
    tx.prepare_cached("DELETE FROM files WHERE path = ?1")?
        .execute([path])?;
    Ok(())
}

/// Co z poznámky ovlivňuje cíle odkazů ostatních: že existuje, a její aliasy.
fn note_shape(tx: &Transaction, path: &str) -> rusqlite::Result<Option<Vec<String>>> {
    let id: Option<i64> = tx
        .prepare_cached("SELECT id FROM files WHERE path = ?1")?
        .query_row([path], |row| row.get(0))
        .optional()?;
    let Some(id) = id else {
        return Ok(None);
    };
    let mut aliases: Vec<String> = tx
        .prepare_cached("SELECT value FROM props WHERE file = ?1 AND key IN ('aliases', 'alias')")?
        .query_map([id], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    aliases.sort();
    Ok(Some(aliases))
}

fn store(tx: &Transaction, note: &Parsed) -> rusqlite::Result<()> {
    // Známá poznámka si nechá id: odkazy jiných poznámek na ni (`links.dst`) zůstanou platné
    // a nemusí se přepočítávat (#224).
    let existing: Option<i64> = tx
        .prepare_cached("SELECT id FROM files WHERE path = ?1")?
        .query_row([&note.path], |row| row.get(0))
        .optional()?;
    let id = match existing {
        Some(id) => {
            for table in [
                "DELETE FROM links WHERE src = ?1",
                "DELETE FROM tags WHERE file = ?1",
                "DELETE FROM props WHERE file = ?1",
                "DELETE FROM tasks WHERE file = ?1",
                "DELETE FROM fts WHERE rowid = ?1",
            ] {
                tx.prepare_cached(table)?.execute([id])?;
            }
            tx.prepare_cached(
                "UPDATE files SET mtime_ns = ?2, size = ?3, title = ?4 WHERE id = ?1",
            )?
            .execute(params![
                id,
                note.stamp.mtime_ns,
                note.stamp.size,
                note.title
            ])?;
            id
        }
        None => {
            tx.prepare_cached(
                "INSERT INTO files (path, mtime_ns, size, title) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                note.path,
                note.stamp.mtime_ns,
                note.stamp.size,
                note.title
            ])?;
            tx.last_insert_rowid()
        }
    };
    tx.prepare_cached("INSERT INTO fts (rowid, title, body) VALUES (?1, ?2, ?3)")?
        .execute(params![id, note.title, note.text])?;

    let doc = &note.doc;
    let pos = |range: &std::ops::Range<usize>| i64::try_from(range.start).unwrap_or(i64::MAX);
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO links (src, kind, target, heading, block, alias, pos)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for link in &doc.links {
            stmt.execute(params![
                id,
                link.kind.as_str(),
                link.target,
                link.heading,
                link.block,
                link.alias,
                pos(&link.range)
            ])?;
        }
    }
    {
        let mut stmt =
            tx.prepare_cached("INSERT INTO tags (file, name, pos) VALUES (?1, ?2, ?3)")?;
        for tag in &doc.tags {
            stmt.execute(params![id, tag.name, tag.range.as_ref().map(pos)])?;
        }
    }
    if let Some(frontmatter) = &doc.frontmatter {
        let mut stmt =
            tx.prepare_cached("INSERT INTO props (file, key, value) VALUES (?1, ?2, ?3)")?;
        for property in &frontmatter.properties {
            for value in &property.values {
                stmt.execute(params![id, property.key, value])?;
            }
        }
    }
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO tasks (file, line, depth, parent, status, title, text, due, scheduled,
                                start, created, done, cancelled, priority, recurrence, task_id, depends_on,
                                heading)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                     ?18)",
        )?;
        for task in &doc.tasks {
            let parent = task.parent.map(|p| doc.tasks[p].line as i64);
            stmt.execute(params![
                id,
                task.line as i64,
                task.depth as i64,
                parent,
                task.status.to_string(),
                task.title,
                task.text,
                task.due,
                task.scheduled,
                task.start,
                task.created,
                task.done,
                task.cancelled,
                task.priority.map(|p| p as i64),
                task.recurrence,
                task.id,
                task.depends_on,
                task.heading
            ])?;
        }
    }
    Ok(())
}

pub(crate) fn file_id(conn: &Connection, path: &str) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT id FROM files WHERE path = ?1", [path], |row| {
        row.get(0)
    })
    .optional()
}
