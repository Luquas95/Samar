use rusqlite::Connection;

/// Verze schématu. Při změně se starý index zahodí a sestaví znovu (je to jen cache).
/// Zvyšuje se i tehdy, když se změní rozbor poznámek tak, že by starý index měl jiná data
/// (3: escapovaná svislice aliasu `[[cíl\|alias]]` v tabulkách; 5: index podle času změny pro
/// widget Nedávné poznámky, ADR 0058).
pub(crate) const VERSION: i32 = 5;

const SCHEMA: &str = "
CREATE TABLE files (
    id       INTEGER PRIMARY KEY,
    path     TEXT NOT NULL UNIQUE,
    mtime_ns INTEGER NOT NULL,
    size     INTEGER NOT NULL,
    title    TEXT NOT NULL
);
-- Nedávné poznámky (widget plochy) podle času poslední úpravy.
CREATE INDEX files_mtime ON files(mtime_ns);

CREATE TABLE links (
    src     INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    kind    TEXT NOT NULL,
    target  TEXT NOT NULL,
    heading TEXT,
    block   TEXT,
    alias   TEXT,
    pos     INTEGER NOT NULL,
    dst     INTEGER REFERENCES files(id) ON DELETE SET NULL
);
CREATE INDEX links_src ON links(src);
CREATE INDEX links_dst ON links(dst);
CREATE INDEX links_target ON links(target);

CREATE TABLE tags (
    file INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    pos  INTEGER
);
CREATE INDEX tags_file ON tags(file);
CREATE INDEX tags_name ON tags(name);

CREATE TABLE props (
    file  INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    key   TEXT NOT NULL,
    value TEXT NOT NULL
);
CREATE INDEX props_file ON props(file);
CREATE INDEX props_key ON props(key, value);

CREATE TABLE tasks (
    file       INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    line       INTEGER NOT NULL,
    depth      INTEGER NOT NULL,
    parent     INTEGER,
    status     TEXT NOT NULL,
    title      TEXT NOT NULL,
    text       TEXT NOT NULL,
    due        TEXT,
    scheduled  TEXT,
    start      TEXT,
    created    TEXT,
    done       TEXT,
    cancelled  TEXT,
    priority   INTEGER,
    recurrence TEXT,
    task_id    TEXT,
    depends_on TEXT,
    heading    TEXT
);
CREATE INDEX tasks_file ON tasks(file);
CREATE INDEX tasks_due ON tasks(due);

CREATE VIRTUAL TABLE fts USING fts5(
    title, body,
    tokenize = 'unicode61 remove_diacritics 2'
);

-- Slovník pro opravu překlepů při hledání.
CREATE VIRTUAL TABLE fts_vocab USING fts5vocab(fts, 'row');
";

/// Otevře schéma; vrátí `false`, pokud databáze má jinou verzi a je třeba ji založit znovu.
pub(crate) fn is_current(conn: &Connection) -> rusqlite::Result<bool> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(version == VERSION)
}

pub(crate) fn create(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)?;
    conn.pragma_update(None, "user_version", VERSION)
}
