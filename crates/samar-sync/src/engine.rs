//! Synchronizace vaultu se vzdáleným úložištěm. Funguje nad libovolným [`Remote`] (WebDAV, v testech
//! paměť). Změny se poznají podle hashů obsahu (místně) a etagů (vzdáleně) proti stavu po minulém
//! běhu; místní hash se přepočítává jen když se změnila velikost nebo čas úpravy.
//!
//! Střet úprav na obou stranách: text se sloučí po řádcích (3-way), jinak vyhraje místní verze a
//! vzdálená se uloží vedle jako kopie „název (konflikt datum).přípona“. Nic se nepřepisuje bez stopy.
//! Vzdálené cesty jsou nedůvěryhodné: `..`, absolutní, skryté a symlinky se odmítají.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::crypto::{Cipher, is_encrypted};
use crate::merge::merge3;
use crate::plan::{self, Action, Base, LocalFile, RemoteFile};

/// Složka stavu uvnitř vaultu (nesynchronizuje se).
const STATE_DIR: &str = ".samar";
const STATE_FILE: &str = "sync-state.json";
const BASE_DIR: &str = "sync-base";
const TRASH_DIR: &str = "sync-trash";
/// Největší soubor, který se synchronizuje.
pub const MAX_FILE: u64 = 100 * 1024 * 1024;
/// Největší textový soubor, jehož základ se uchovává pro 3-way merge.
const MAX_BASE: u64 = 1024 * 1024;
/// Za kolik dní se smaže kopie v `.samar/sync-trash`.
pub const TRASH_DAYS: u64 = 30;
/// Kolik smazání projde bez potvrzení (a zároveň nejvýš čtvrtina známých souborů).
pub const UNCONFIRMED_DELETES: usize = 3;

/// Údaje o vzdáleném souboru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMeta {
    pub etag: String,
    pub size: u64,
}

/// Vzdálené úložiště: soubory podle relativních cest s `/`.
pub trait Remote {
    fn list(&self) -> Result<BTreeMap<String, RemoteMeta>, String>;
    fn get(&self, path: &str) -> Result<Vec<u8>, String>;
    /// Nahraje soubor a vrátí jeho nový etag.
    fn put(&self, path: &str, data: &[u8]) -> Result<String, String>;
    fn delete(&self, path: &str) -> Result<(), String>;
}

/// Volby jednoho běhu.
#[derive(Debug)]
pub struct Options<'a> {
    pub cipher: Option<&'a Cipher>,
    /// Cesty, kterých se běh nedotkne (např. rozepsaná poznámka).
    pub skip: &'a [String],
    /// Identita úložiště: změní-li se, stav minulých běhů se zahodí.
    pub remote_id: &'a str,
    /// Čas do názvů kopií při konfliktu (např. `2026-11-26 14-05`).
    pub now: &'a str,
    /// Mazání, která uživatel potvrdil (cesty z [`Report::held_deletes`]).
    pub confirmed_deletes: &'a [String],
    /// Jen sestavit plán ([`Report::plan`]): nic se nepřenese, nesmaže ani nezapamatuje.
    pub dry_run: bool,
    /// Přenášet i nastavení vaultu ze složky `.samar` ([`settings_path`])?
    pub settings: bool,
}

/// Co běh udělal.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub uploaded: usize,
    pub downloaded: usize,
    pub merged: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    /// Vzdálené verze uložené jako kopie vedle místních souborů.
    pub conflicts: Vec<String>,
    pub errors: Vec<String>,
    /// Plán běhu nanečisto ([`Options::dry_run`]).
    pub plan: Vec<Action>,
    /// Smazání, která čekají na potvrzení uživatele (příliš mnoho najednou); neproběhla.
    pub held_deletes: Vec<String>,
    /// Která z čekajících smazání by smazala soubor v zařízení; ostatní by ho smazala na serveru.
    pub held_local: Vec<String>,
    /// Kolik starých kopií se smazalo z `.samar/sync-trash`.
    pub trash_removed: usize,
}

impl Report {
    pub fn changes(&self) -> usize {
        self.uploaded
            + self.downloaded
            + self.merged
            + self.deleted_local
            + self.deleted_remote
            + self.conflicts.len()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Entry {
    hash: String,
    etag: String,
    size: u64,
    mtime: i128,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    remote: String,
    files: BTreeMap<String, Entry>,
    /// Mazání, která při minulém běhu čekala na potvrzení; čekají dál i pod limitem pojistky.
    #[serde(default)]
    held: Vec<String>,
}

fn sha(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn now_nanos() -> i128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i128)
}

fn mtime_of(meta: &fs::Metadata) -> i128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i128)
}

/// Je to bezpečná relativní cesta s `/`, bez `..`, skrytých a řídicích částí?
pub fn valid_relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 1024
        && !path.contains('\\')
        && !path.starts_with('/')
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.starts_with('.')
                && part.len() <= 255
                && !part.chars().any(char::is_control)
        })
}

/// Soubory nastavení vaultu přímo ve složce `.samar`, které se smějí synchronizovat.
const SETTINGS_FILES: &[&str] = &[
    "config.toml",
    "theme.toml",
    "types.toml",
    "tree.toml",
    "bookmarks.toml",
    "slovnik.txt",
];

/// Složky nastavení vaultu ve složce `.samar`, které se smějí synchronizovat (s obsahem).
const SETTINGS_DIRS: &[&str] = &["dashboards", "templates"];

/// Je `name` soubor nastavení `file`, nebo jeho kopie při konfliktu (`config (konflikt …).toml`)?
fn settings_file(name: &str, file: &str) -> bool {
    if name == file {
        return true;
    }
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    name.strip_prefix(stem)
        .and_then(|rest| rest.strip_prefix(" (konflikt "))
        .and_then(|rest| rest.strip_suffix(ext))
        .is_some_and(|rest| rest.ends_with(")."))
}

/// Je to soubor nastavení vaultu, který se smí synchronizovat? Jen vyjmenované soubory a složky
/// v `.samar` (nastavení, vzhled, typy vlastností, strom, záložky, osobní slovník, nástěnky
/// a šablony). Stav synchronizace, historie, koše, mezipaměť, záchranné kopie, skripty ani
/// rozšíření mezi ně nepatří: jsou jen pro toto zařízení, nebo by šlo o cizí spustitelný kód.
pub fn settings_path(path: &str) -> bool {
    let Some(rest) = path
        .strip_prefix(STATE_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    match rest.split_once('/') {
        None => valid_relative(rest) && SETTINGS_FILES.iter().any(|file| settings_file(rest, file)),
        Some((dir, inner)) => SETTINGS_DIRS.contains(&dir) && valid_relative(inner),
    }
}

/// Smí se cesta synchronizovat? Běžný soubor vaultu vždy, nastavení jen když je zapnuté.
fn synced_path(path: &str, settings: bool) -> bool {
    valid_relative(path) || (settings && settings_path(path))
}

/// Zapíše soubor atomicky (dočasný soubor a přejmenování).
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("Cesta nemá složku.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let temp = dir.join(format!(
        ".{}.samar-sync-tmp",
        path.file_name()
            .map_or_else(|| "x".into(), |n| n.to_string_lossy())
    ));
    let mut file = fs::File::create(&temp).map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        e.to_string()
    })
}

/// Cesta souboru ve vaultu pro zápis: žádný existující předek ani cíl není symbolický odkaz.
pub(crate) fn safe_local(root: &Path, relative: &str, settings: bool) -> Result<PathBuf, String> {
    if !synced_path(relative, settings) {
        return Err(format!("Nebezpečná cesta „{relative}“."));
    }
    let path = root.join(relative);
    for ancestor in path.ancestors() {
        if ancestor == root {
            break;
        }
        if fs::symlink_metadata(ancestor).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("„{relative}“ vede přes symbolický odkaz."));
        }
    }
    Ok(path)
}

/// Výsledek čtení vaultu: co se přečetlo a co ne.
#[derive(Default)]
struct Scan {
    files: BTreeMap<String, (LocalFile, Entry)>,
    /// Cesty, které nejde přečíst (soubor, nebo složka s `/` na konci). Běh se jich nedotkne:
    /// bez nich by plán soubory viděl jako místně smazané a smazal je na serveru (#220).
    unreadable: Vec<String>,
    errors: Vec<String>,
}

impl Scan {
    fn skip(&mut self, relative: String, error: String) {
        self.errors.push(format!(
            "{relative}: {error} Soubor se tentokrát nesynchronizuje."
        ));
        self.unreadable.push(relative);
    }

    fn excludes(&self, path: &str) -> bool {
        self.unreadable
            .iter()
            .any(|u| path == u || (u.ends_with('/') && path.starts_with(u.as_str())))
    }
}

fn scan(dir: &Path, prefix: &str, state: &State, settings: bool, out: &mut Scan) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            out.skip(
                prefix.to_owned(),
                format!("složku nejde přečíst ({error})."),
            );
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                // Nevíme, který soubor chybí: celá složka zůstane stranou.
                out.skip(prefix.to_owned(), format!("složku nejde dočíst ({error})."));
                return;
            }
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{prefix}{name}");
        // Skryté soubory a složky se nesynchronizují. Výjimkou je nastavení vaultu v `.samar`,
        // když je jeho přenos zapnutý: ze složky se berou jen vyjmenované soubory a složky.
        let settings_dir = settings
            && (relative == STATE_DIR
                || SETTINGS_DIRS
                    .iter()
                    .any(|dir| relative == format!("{STATE_DIR}/{dir}")));
        if name.starts_with('.') && !settings_dir {
            continue;
        }
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                out.skip(relative, format!("nejde zjistit druh ({error})."));
                continue;
            }
        };
        if kind.is_dir() {
            // Přímo v `.samar` se vstupuje jen do složek nastavení (ne do historie, košů…).
            if settings_dir || prefix != format!("{STATE_DIR}/") {
                scan(&entry.path(), &format!("{relative}/"), state, settings, out);
            }
        } else if kind.is_file() && synced_path(&relative, settings) {
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(error) => {
                    out.skip(relative, format!("nejde přečíst ({error})."));
                    continue;
                }
            };
            if meta.len() > MAX_FILE {
                out.skip(relative, "soubor je větší než 100 MB.".to_owned());
                continue;
            }
            let mtime = mtime_of(&meta);
            // Hash se bere z paměti jen u souborů, které se neměnily aspoň 2 s: úprava hned po
            // zápisu by jinak mohla mít stejnou velikost i čas (hrubé časy souborových systémů).
            let settled = mtime + 2_000_000_000 < now_nanos();
            let cached = state.files.get(&relative).filter(|e| {
                settled && e.size == meta.len() && e.mtime == mtime && !e.hash.is_empty()
            });
            let hash = match cached {
                Some(entry) => entry.hash.clone(),
                None => match fs::read(entry.path()) {
                    Ok(data) => sha(&data),
                    Err(error) => {
                        out.skip(relative, format!("nejde přečíst ({error})."));
                        continue;
                    }
                },
            };
            out.files.insert(
                relative,
                (
                    LocalFile { hash: hash.clone() },
                    Entry {
                        hash,
                        etag: String::new(),
                        size: meta.len(),
                        mtime,
                    },
                ),
            );
        }
    }
}

/// Smaže z koše synchronizace kopie starší než `TRASH_DAYS` dní.
fn clean_trash(root: &Path, now: std::time::SystemTime) -> usize {
    let Ok(entries) = fs::read_dir(root.join(STATE_DIR).join(TRASH_DIR)) else {
        return 0;
    };
    let max_age = std::time::Duration::from_secs(TRASH_DAYS * 24 * 60 * 60);
    let mut removed = 0;
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > max_age);
        if old && fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Identita úložiště pro [`Options::remote_id`] a [`is_first_run`]: prvních 8 bajtů SHA-256
/// adresy bez koncového `/`, šestnáctkově. Stejná adresa dá vždy stejné ID na desktopu
/// i na Androidu.
pub fn remote_id(url: &str) -> String {
    Sha256::digest(url.trim_end_matches('/').as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Je tohle první synchronizace vaultu s tímto úložištěm (žádný stav z minulých běhů)? Pak má
/// aplikace nejdřív ukázat plán ([`Options::dry_run`]).
pub fn is_first_run(root: &Path, remote_id: &str) -> bool {
    let state = load_state(root);
    state.remote != remote_id || state.files.is_empty()
}

/// Kdy naposledy skončila synchronizace vaultu s tímto úložištěm (`None` = ještě žádná).
pub fn last_run(root: &Path, remote_id: &str) -> Option<std::time::SystemTime> {
    if is_first_run(root, remote_id) {
        return None;
    }
    fs::metadata(root.join(STATE_DIR).join(STATE_FILE))
        .and_then(|meta| meta.modified())
        .ok()
}

struct Run<'a> {
    root: &'a Path,
    remote: &'a dyn Remote,
    options: &'a Options<'a>,
    state: State,
    remote_files: BTreeMap<String, RemoteMeta>,
    /// Hashe místních souborů ze začátku běhu.
    scanned: BTreeMap<String, String>,
    report: Report,
}

impl Run<'_> {
    /// Změnil se místní soubor od skenu na začátku běhu (uložení během synchronizace)?
    fn changed_since_scan(&self, relative: &str, path: &Path) -> bool {
        match (fs::read(path), self.scanned.get(relative)) {
            (Ok(data), Some(hash)) => sha(&data) != *hash,
            (Ok(_), None) => true,
            (Err(_), Some(_)) => true,
            (Err(_), None) => false,
        }
    }

    fn base_path(&self, relative: &str) -> PathBuf {
        self.root.join(STATE_DIR).join(BASE_DIR).join(relative)
    }

    fn pack(&self, relative: &str, plain: &[u8]) -> Result<Vec<u8>, String> {
        match self.options.cipher {
            Some(cipher) => cipher.encrypt(relative.as_bytes(), plain),
            None => Ok(plain.to_vec()),
        }
    }

    /// Při zapnutém šifrování se nešifrovaný obsah ze serveru odmítne (server by jinak mohl
    /// podstrčit vlastní text) a šifrovaný se ověřuje spolu s cestou souboru.
    fn unpack(&self, relative: &str, data: Vec<u8>) -> Result<Vec<u8>, String> {
        match self.options.cipher {
            Some(cipher) => {
                if !is_encrypted(&data) {
                    return Err(
                        "Soubor na serveru není zašifrovaný, odmítnuto (šifrování je zapnuté)."
                            .to_owned(),
                    );
                }
                cipher.decrypt(relative.as_bytes(), &data)
            }
            None => Ok(data),
        }
    }

    fn remember(&mut self, relative: &str, plain: &[u8], etag: String) {
        let path = self.root.join(relative);
        let (size, mtime) = fs::metadata(&path)
            .map(|m| (m.len(), mtime_of(&m)))
            .unwrap_or((plain.len() as u64, 0));
        self.state.files.insert(
            relative.to_owned(),
            Entry {
                hash: sha(plain),
                etag,
                size,
                mtime,
            },
        );
        // Základ pro 3-way merge: jen malý text.
        let base = self.base_path(relative);
        if plain.len() as u64 <= MAX_BASE && std::str::from_utf8(plain).is_ok() {
            let _ = write_atomic(&base, plain);
        } else {
            let _ = fs::remove_file(&base);
        }
    }

    fn upload(&mut self, relative: &str) -> Result<(), String> {
        let path = safe_local(self.root, relative, self.options.settings)?;
        let plain = fs::read(&path).map_err(|e| e.to_string())?;
        let etag = self.remote.put(relative, &self.pack(relative, &plain)?)?;
        self.remember(relative, &plain, etag);
        self.report.uploaded += 1;
        Ok(())
    }

    fn download(&mut self, relative: &str) -> Result<(), String> {
        let path = safe_local(self.root, relative, self.options.settings)?;
        let etag = self
            .remote_files
            .get(relative)
            .map(|m| m.etag.clone())
            .unwrap_or_default();
        let plain = self.unpack(relative, self.remote.get(relative)?)?;
        // Místní úprava uložená po skenu se nesmí přepsat: sloučí se, jinak zůstanou obě verze.
        if path.exists() && self.changed_since_scan(relative, &path) {
            return self.merge(relative, false);
        }
        write_atomic(&path, &plain)?;
        self.remember(relative, &plain, etag);
        self.report.downloaded += 1;
        Ok(())
    }

    fn conflict_copy(&self, relative: &str) -> Result<String, String> {
        let (dir, file) = relative
            .rsplit_once('/')
            .map_or(("", relative), |(d, f)| (d, f));
        let (stem, ext) = file.rsplit_once('.').map_or((file, ""), |(s, e)| (s, e));
        for n in 0..100 {
            let counter = if n == 0 {
                String::new()
            } else {
                format!(" {}", n + 1)
            };
            let name = if ext.is_empty() {
                format!("{stem} (konflikt {}{counter})", self.options.now)
            } else {
                format!("{stem} (konflikt {}{counter}).{ext}", self.options.now)
            };
            let candidate = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            if !self.root.join(&candidate).exists() {
                return Ok(candidate);
            }
        }
        Err("Nepodařilo se vymyslet název kopie při konfliktu.".to_owned())
    }

    /// Změnilo se na obou stranách (nebo nic nevíme): sloučit, jinak uchovat obě verze.
    fn merge(&mut self, relative: &str, compare_only: bool) -> Result<(), String> {
        let path = safe_local(self.root, relative, self.options.settings)?;
        let local = fs::read(&path).map_err(|e| e.to_string())?;
        let etag = self
            .remote_files
            .get(relative)
            .map(|m| m.etag.clone())
            .unwrap_or_default();
        let remote = self.unpack(relative, self.remote.get(relative)?)?;
        if sha(&local) == sha(&remote) {
            // Stejný obsah na obou stranách: jen se to zapamatuje.
            self.remember(relative, &local, etag);
            return Ok(());
        }
        if !compare_only
            && let (Ok(ours), Ok(theirs), Ok(base)) = (
                std::str::from_utf8(&local),
                std::str::from_utf8(&remote),
                fs::read_to_string(self.base_path(relative)),
            )
            && let Some(merged) = merge3(&base, ours, theirs)
        {
            write_atomic(&path, merged.as_bytes())?;
            let new_etag = self
                .remote
                .put(relative, &self.pack(relative, merged.as_bytes())?)?;
            self.remember(relative, merged.as_bytes(), new_etag);
            self.report.merged += 1;
            return Ok(());
        }
        let copy = self.conflict_copy(relative)?;
        // Střet nastavení vaultu: platí verze ze serveru a místní se uloží vedle. Nově připojené
        // zařízení tak nepřebije sdílené nastavení svým (obvykle výchozím).
        if settings_path(relative) {
            write_atomic(
                &safe_local(self.root, &copy, self.options.settings)?,
                &local,
            )?;
            write_atomic(&path, &remote)?;
            self.remember(relative, &remote, etag);
            self.report.conflicts.push(copy);
            return Ok(());
        }
        // Střet: vzdálená verze se uloží vedle, místní se nahraje jako hlavní.
        write_atomic(
            &safe_local(self.root, &copy, self.options.settings)?,
            &remote,
        )?;
        let new_etag = self.remote.put(relative, &self.pack(relative, &local)?)?;
        self.remember(relative, &local, new_etag);
        self.report.conflicts.push(copy);
        Ok(())
    }

    fn delete_local(&mut self, relative: &str) -> Result<(), String> {
        let path = safe_local(self.root, relative, self.options.settings)?;
        if self.changed_since_scan(relative, &path) {
            return Err(
                "soubor se během synchronizace změnil, nesmazán (nahraje se příště).".into(),
            );
        }
        let trash = self.root.join(STATE_DIR).join(TRASH_DIR).join(format!(
            "{} {}",
            self.options.now,
            relative.replace('/', "∕")
        ));
        write_atomic(&trash, &fs::read(&path).map_err(|e| e.to_string())?)?;
        fs::remove_file(&path).map_err(|e| e.to_string())?;
        self.state.files.remove(relative);
        let _ = fs::remove_file(self.base_path(relative));
        self.report.deleted_local += 1;
        Ok(())
    }

    fn delete_remote(&mut self, relative: &str) -> Result<(), String> {
        self.remote.delete(relative)?;
        self.state.files.remove(relative);
        let _ = fs::remove_file(self.base_path(relative));
        self.report.deleted_remote += 1;
        Ok(())
    }
}

fn load_state(root: &Path) -> State {
    fs::read_to_string(root.join(STATE_DIR).join(STATE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Synchronizuje `root` se vzdáleným úložištěm. Chyby jednotlivých souborů jdou do
/// [`Report::errors`]; celkové selhání (výpis serveru, hrozba hromadného smazání) je `Err`.
pub fn sync(root: &Path, remote: &dyn Remote, options: &Options<'_>) -> Result<Report, String> {
    let mut state = load_state(root);
    if state.remote != options.remote_id {
        // Jiné úložiště: o minulé synchronizaci nic neplatí (jinak by se vše „smazalo“).
        state = State {
            remote: options.remote_id.to_owned(),
            files: BTreeMap::new(),
            held: Vec::new(),
        };
    }
    let mut report = Report::default();
    let mut scanned = Scan::default();
    scan(root, "", &state, options.settings, &mut scanned);
    if scanned.unreadable.iter().any(String::is_empty) {
        return Err(format!(
            "Vault nejde přečíst; synchronizace zastavena. {}",
            scanned.errors.join(" ")
        ));
    }
    report.errors.append(&mut scanned.errors);
    let remote_files = remote.list()?;

    let mut remote_valid = BTreeMap::new();
    for (path, meta) in &remote_files {
        let parts: Vec<&str> = path.split('/').collect();
        let hostile = path.starts_with('/')
            || path.contains(['\\', '\0'])
            || parts.iter().any(|p| {
                p.is_empty() || *p == ".." || *p == "." || p.chars().any(char::is_control)
            });
        if hostile {
            report
                .errors
                .push(format!("Nebezpečná cesta na serveru odmítnuta: {path}"));
        } else if options.settings && settings_path(path) {
            remote_valid.insert(path.clone(), meta.clone());
        } else if parts.iter().any(|p| p.starts_with('.')) {
            // Skryté soubory (.trashbin…) se nesynchronizují.
        } else if valid_relative(path) {
            remote_valid.insert(path.clone(), meta.clone());
        } else {
            report
                .errors
                .push(format!("Nebezpečná cesta na serveru odmítnuta: {path}"));
        }
    }
    let skipped = |p: &str| options.skip.iter().any(|s| s == p) || scanned.excludes(p);
    let local_map: BTreeMap<String, LocalFile> = scanned
        .files
        .iter()
        .filter(|(p, _)| !skipped(p))
        .map(|(p, (l, _))| (p.clone(), l.clone()))
        .collect();
    let remote_map: BTreeMap<String, RemoteFile> = remote_valid
        .iter()
        .filter(|(p, _)| !skipped(p))
        .map(|(p, m)| {
            (
                p.clone(),
                RemoteFile {
                    etag: m.etag.clone(),
                },
            )
        })
        .collect();
    let base_map: BTreeMap<String, Base> = state
        .files
        .iter()
        .filter(|(p, _)| !skipped(p))
        .map(|(p, e)| {
            (
                p.clone(),
                Base {
                    hash: e.hash.clone(),
                    etag: e.etag.clone(),
                },
            )
        })
        .collect();
    let actions = plan::plan(&local_map, &remote_map, &base_map);

    // Pojistka: hromadné mazání je skoro vždy chyba (odpojený disk, prázdný server). Nad
    // limitem se maže jen to, co uživatel potvrdil; ostatní čeká a stav souborů zůstane.
    let deletes: Vec<&str> = actions
        .iter()
        .filter(|a| matches!(a, Action::DeleteLocal(_) | Action::DeleteRemote(_)))
        .map(Action::path)
        .collect();
    let many = deletes.len() > UNCONFIRMED_DELETES || deletes.len() * 4 > base_map.len();
    // Co jednou čekalo, čeká dál, i když počet klesne pod limit (uživatel část souborů
    // zachránil nebo potvrdil): limit platí jen pro nově zjištěná mazání. Čekat přestane, až
    // ho uživatel potvrdí nebo až pomine důvod (soubor se vrátí).
    let held: Vec<String> = deletes
        .iter()
        .filter(|path| !options.confirmed_deletes.iter().any(|c| c == *path))
        .filter(|path| many || state.held.iter().any(|h| h == *path))
        .map(|path| (*path).to_owned())
        .collect();
    report.held_local = actions
        .iter()
        .filter(|a| matches!(a, Action::DeleteLocal(_)))
        .map(Action::path)
        .filter(|path| held.iter().any(|h| h == path))
        .map(str::to_owned)
        .collect();
    if options.dry_run {
        report.plan = actions;
        report.held_deletes = held;
        return Ok(report);
    }
    report.trash_removed = clean_trash(root, std::time::SystemTime::now());

    // Místní soubory, které se nemění, si pamatují hash a čas (rychlý běh příště).
    for (path, (_, entry)) in &scanned.files {
        if let Some(known) = state.files.get_mut(path)
            && known.hash == entry.hash
        {
            known.size = entry.size;
            known.mtime = entry.mtime;
        }
    }

    let mut run = Run {
        root,
        remote,
        options,
        state,
        remote_files: remote_valid,
        scanned: scanned
            .files
            .iter()
            .map(|(path, (local, _))| (path.clone(), local.hash.clone()))
            .collect(),
        report,
    };
    run.state.held.clone_from(&held);
    run.report.held_deletes = held;
    for action in actions {
        let path = action.path().to_owned();
        if run.report.held_deletes.contains(&path) {
            continue;
        }
        let result = match &action {
            Action::Upload(_) => run.upload(&path),
            Action::Download(_) => run.download(&path),
            Action::Merge(_) => run.merge(&path, false),
            Action::Compare(_) => run.merge(&path, true),
            Action::DeleteLocal(_) => run.delete_local(&path),
            Action::DeleteRemote(_) => run.delete_remote(&path),
            Action::Forget(_) => {
                run.state.files.remove(&path);
                Ok(())
            }
        };
        if let Err(error) = result {
            run.report.errors.push(format!("{path}: {error}"));
        }
    }
    let Run { state, report, .. } = run;
    let text = serde_json::to_string(&state).map_err(|e| e.to_string())?;
    write_atomic(&root.join(STATE_DIR).join(STATE_FILE), text.as_bytes())?;
    Ok(report)
}

/// Cesta bez složek vaultu: pomocná kontrola pro volající (např. rozepsané poznámky).
pub fn is_inside(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root)
        .is_ok_and(|rest| rest.components().all(|c| matches!(c, Component::Normal(_))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Vzdálené úložiště v paměti; etag = číslo verze.
    #[derive(Default)]
    struct Fake {
        files: Mutex<BTreeMap<String, (Vec<u8>, u64)>>,
        counter: Mutex<u64>,
        fail_list: Mutex<bool>,
        /// Zavolá se při stahování (např. uživatel uloží poznámku během běhu).
        on_get: Mutex<Option<Box<dyn Fn() + Send>>>,
    }

    impl Fake {
        fn set(&self, path: &str, data: &[u8]) {
            let mut counter = self.counter.lock().expect("zámek");
            *counter += 1;
            self.files
                .lock()
                .expect("zámek")
                .insert(path.to_owned(), (data.to_vec(), *counter));
        }
        fn text(&self, path: &str) -> Option<String> {
            self.files
                .lock()
                .expect("zámek")
                .get(path)
                .map(|(d, _)| String::from_utf8_lossy(d).into_owned())
        }
        fn raw(&self, path: &str) -> Option<Vec<u8>> {
            self.files
                .lock()
                .expect("zámek")
                .get(path)
                .map(|(d, _)| d.clone())
        }
    }

    impl Remote for Fake {
        fn list(&self) -> Result<BTreeMap<String, RemoteMeta>, String> {
            if *self.fail_list.lock().expect("zámek") {
                return Err("server nedostupný".into());
            }
            Ok(self
                .files
                .lock()
                .expect("zámek")
                .iter()
                .map(|(p, (d, v))| {
                    (
                        p.clone(),
                        RemoteMeta {
                            etag: format!("v{v}"),
                            size: d.len() as u64,
                        },
                    )
                })
                .collect())
        }
        fn get(&self, path: &str) -> Result<Vec<u8>, String> {
            if let Some(hook) = self.on_get.lock().expect("zámek").as_ref() {
                hook();
            }
            self.raw(path).ok_or_else(|| "není".into())
        }
        fn put(&self, path: &str, data: &[u8]) -> Result<String, String> {
            self.set(path, data);
            let v = self.files.lock().expect("zámek")[path].1;
            Ok(format!("v{v}"))
        }
        fn delete(&self, path: &str) -> Result<(), String> {
            self.files.lock().expect("zámek").remove(path);
            Ok(())
        }
    }

    fn options<'a>(cipher: Option<&'a Cipher>, skip: &'a [String]) -> Options<'a> {
        Options {
            cipher,
            skip,
            remote_id: "server-A",
            now: "2026-11-26 14-05",
            confirmed_deletes: &[],
            dry_run: false,
            settings: false,
        }
    }

    fn write(dir: &Path, name: &str, text: &str) {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().expect("složka")).expect("složka");
        fs::write(path, text).expect("zápis");
    }

    fn read(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).expect("čtení")
    }

    fn run(dir: &Path, remote: &Fake) -> Report {
        sync(dir, remote, &options(None, &[])).expect("synchronizace")
    }

    fn with_settings() -> Options<'static> {
        Options {
            settings: true,
            ..options(None, &[])
        }
    }

    #[test]
    fn only_listed_files_of_the_vault_settings_are_synced() {
        for path in [
            ".samar/config.toml",
            ".samar/theme.toml",
            ".samar/types.toml",
            ".samar/tree.toml",
            ".samar/bookmarks.toml",
            ".samar/slovnik.txt",
            ".samar/config (konflikt 2026-11-26 14-05).toml",
            ".samar/dashboards/home.toml",
            ".samar/templates/Den.md",
            ".samar/templates/Práce/Porada.md",
        ] {
            assert!(settings_path(path), "{path}");
        }
        for path in [
            "config.toml",
            ".samar",
            ".samar/",
            ".samar/sync-state.json",
            ".samar/timelog.toml",
            ".samar/config.toml.bak",
            ".samar/configx.toml",
            ".samar/history/a.md",
            ".samar/trash/a.md",
            ".samar/sync-trash/a.md",
            ".samar/sync-base/a.md",
            ".samar/rescue/a.md",
            ".samar/cache/index.db",
            ".samar/scripts/a.js",
            ".samar/extensions/a.wasm",
            ".samar/templates/.skryty.md",
            ".samar/templates/../config.toml",
            ".samar/dashboards",
            ".samarx/config.toml",
            "a/.samar/config.toml",
        ] {
            assert!(!settings_path(path), "{path}");
        }
    }

    #[test]
    fn vault_settings_travel_both_ways_when_turned_on() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        write(dir.path(), ".samar/config.toml", "[editor]\nindent = 2\n");
        write(dir.path(), ".samar/templates/Den.md", "šablona");
        write(dir.path(), ".samar/history/a.md/1.md", "stará verze");
        write(dir.path(), ".samar/scripts/a.js", "kód");
        write(dir.path(), ".samar/trash/b.md", "smazaná");
        let remote = Fake::default();
        // Na serveru čeká nastavení z jiného zařízení a soubory, které se přenášet nesmějí.
        remote.set(".samar/bookmarks.toml", b"paths = [\"a.md\"]\n");
        remote.set(".samar/dashboards/home.toml", b"x = 1\n");
        remote.set(".samar/scripts/cizi.js", b"cizi kod");
        remote.set(".samar/sync-state.json", b"{}");
        let report = sync(dir.path(), &remote, &with_settings()).expect("synchronizace");
        assert_eq!((report.uploaded, report.downloaded), (3, 2), "{report:?}");
        assert_eq!(
            remote.text(".samar/config.toml").as_deref(),
            Some("[editor]\nindent = 2\n")
        );
        assert_eq!(
            remote.text(".samar/templates/Den.md").as_deref(),
            Some("šablona")
        );
        assert!(remote.text(".samar/history/a.md/1.md").is_none());
        assert!(remote.text(".samar/scripts/a.js").is_none());
        assert!(remote.text(".samar/trash/b.md").is_none());
        assert_eq!(
            read(dir.path(), ".samar/bookmarks.toml"),
            "paths = [\"a.md\"]\n"
        );
        assert_eq!(read(dir.path(), ".samar/dashboards/home.toml"), "x = 1\n");
        assert!(!dir.path().join(".samar/scripts/cizi.js").exists());
        assert_eq!(
            remote.text(".samar/sync-state.json").as_deref(),
            Some("{}"),
            "stav synchronizace se na server nenahrává ani se z něj nebere"
        );

        // Změna nastavení na jiném zařízení se stáhne, druhý běh už nemá co dělat.
        remote.set(".samar/config.toml", b"[editor]\nindent = 4\n");
        let report = sync(dir.path(), &remote, &with_settings()).expect("synchronizace");
        assert_eq!((report.uploaded, report.downloaded), (0, 1), "{report:?}");
        assert_eq!(
            read(dir.path(), ".samar/config.toml"),
            "[editor]\nindent = 4\n"
        );
        let report = sync(dir.path(), &remote, &with_settings()).expect("synchronizace");
        assert_eq!(report.changes(), 0, "{report:?}");
    }

    #[test]
    fn a_settings_conflict_keeps_the_shared_version_and_saves_the_local_one_aside() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), ".samar/config.toml", "x = \"místní\"\n");
        write(dir.path(), "a.md", "místní");
        let remote = Fake::default();
        remote.set(".samar/config.toml", b"x = \"sdilene\"\n");
        remote.set("a.md", b"vzdalena");
        let report = sync(dir.path(), &remote, &with_settings()).expect("synchronizace");
        assert_eq!(report.conflicts.len(), 2, "{report:?}");
        // Nastavení: platí verze ze serveru, místní je v kopii a server se nepřepsal.
        assert_eq!(read(dir.path(), ".samar/config.toml"), "x = \"sdilene\"\n");
        assert_eq!(
            read(dir.path(), ".samar/config (konflikt 2026-11-26 14-05).toml"),
            "x = \"místní\"\n"
        );
        assert_eq!(
            remote.text(".samar/config.toml").as_deref(),
            Some("x = \"sdilene\"\n")
        );
        // Poznámka se chová jako dřív: místní zůstává hlavní, vzdálená je v kopii.
        assert_eq!(read(dir.path(), "a.md"), "místní");
        assert_eq!(
            read(dir.path(), "a (konflikt 2026-11-26 14-05).md"),
            "vzdalena"
        );
    }

    #[test]
    fn turning_settings_sync_off_leaves_the_settings_alone() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        write(dir.path(), ".samar/config.toml", "x = 1\n");
        let remote = Fake::default();
        sync(dir.path(), &remote, &with_settings()).expect("synchronizace");
        assert!(remote.text(".samar/config.toml").is_some());
        // Vypnuto: místní ani vzdálená kopie se nesmaže a změny se nepřenášejí.
        write(dir.path(), ".samar/config.toml", "x = 2\n");
        let report = run(dir.path(), &remote);
        assert_eq!(report.changes(), 0, "{report:?}");
        assert_eq!(
            remote.text(".samar/config.toml").as_deref(),
            Some("x = 1\n")
        );
        assert_eq!(read(dir.path(), ".samar/config.toml"), "x = 2\n");
    }

    #[test]
    fn remote_ids_ignore_a_trailing_slash_and_differ_per_server() {
        assert_eq!(
            remote_id("https://a.cz/dav/"),
            remote_id("https://a.cz/dav")
        );
        assert_ne!(remote_id("https://a.cz/dav"), remote_id("https://b.cz/dav"));
        assert_eq!(remote_id("https://a.cz/dav").len(), 16);
    }

    #[test]
    fn the_first_run_uploads_and_the_second_has_nothing_to_do() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        write(dir.path(), "Projekty/b.md", "B");
        write(dir.path(), ".skryty", "x");
        write(dir.path(), ".samar/config.toml", "x");
        let remote = Fake::default();
        let first = run(dir.path(), &remote);
        assert_eq!((first.uploaded, first.errors.len()), (2, 0), "{first:?}");
        assert_eq!(remote.text("Projekty/b.md").as_deref(), Some("B"));
        assert!(remote.text(".skryty").is_none() && remote.text(".samar/config.toml").is_none());
        assert_eq!(run(dir.path(), &remote).changes(), 0);
    }

    #[test]
    fn changes_flow_in_both_directions() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A1");
        let remote = Fake::default();
        run(dir.path(), &remote);
        // Úprava na serveru se stáhne.
        remote.set("a.md", b"A2");
        remote.set("nova.md", b"N");
        let report = run(dir.path(), &remote);
        assert_eq!(
            (
                report.downloaded,
                read(dir.path(), "a.md").as_str(),
                read(dir.path(), "nova.md").as_str()
            ),
            (2, "A2", "N")
        );
        // Úprava místně se nahraje.
        write(dir.path(), "a.md", "A3");
        assert_eq!(run(dir.path(), &remote).uploaded, 1);
        assert_eq!(remote.text("a.md").as_deref(), Some("A3"));
    }

    #[test]
    fn edits_on_both_sides_are_merged_line_by_line() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "jedna\ndva\ntři\nčtyři\n");
        let remote = Fake::default();
        run(dir.path(), &remote);
        write(dir.path(), "a.md", "JEDNA\ndva\ntři\nčtyři\n");
        remote.set("a.md", b"jedna\ndva\ntri\nctyri\n");
        let report = run(dir.path(), &remote);
        assert_eq!(
            (report.merged, report.conflicts.len()),
            (1, 0),
            "{report:?}"
        );
        assert_eq!(read(dir.path(), "a.md"), "JEDNA\ndva\ntri\nctyri\n");
        assert_eq!(
            remote.text("a.md").as_deref(),
            Some("JEDNA\ndva\ntri\nctyri\n")
        );
        assert_eq!(run(dir.path(), &remote).changes(), 0);
    }

    #[test]
    fn a_real_conflict_keeps_both_versions() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "Projekty/a.md", "původní\n");
        let remote = Fake::default();
        run(dir.path(), &remote);
        write(dir.path(), "Projekty/a.md", "místní\n");
        remote.set("Projekty/a.md", b"vzdalena\n");
        let report = run(dir.path(), &remote);
        assert_eq!(
            report.conflicts,
            ["Projekty/a (konflikt 2026-11-26 14-05).md"]
        );
        assert_eq!(read(dir.path(), "Projekty/a.md"), "místní\n");
        assert_eq!(
            read(dir.path(), "Projekty/a (konflikt 2026-11-26 14-05).md"),
            "vzdalena\n"
        );
        assert_eq!(remote.text("Projekty/a.md").as_deref(), Some("místní\n"));
        // Kopie se při dalším běhu nahraje jako obyčejný soubor.
        run(dir.path(), &remote);
        assert_eq!(
            remote
                .text("Projekty/a (konflikt 2026-11-26 14-05).md")
                .as_deref(),
            Some("vzdalena\n")
        );
    }

    #[test]
    fn binary_conflicts_and_unknown_files_with_different_content_become_copies() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "x.md", "lokální");
        let remote = Fake::default();
        remote.set("x.md", b"vzdalene");
        // Soubor existuje na obou stranách a o synchronizaci nic nevíme.
        let report = run(dir.path(), &remote);
        assert_eq!(report.conflicts.len(), 1, "{report:?}");
        // Stejný obsah na obou stranách se jen zapamatuje.
        let dir2 = tempfile::tempdir().expect("složka");
        write(dir2.path(), "x.md", "stejný");
        let remote2 = Fake::default();
        remote2.set("x.md", "stejný".as_bytes());
        assert_eq!(run(dir2.path(), &remote2).changes(), 0);
    }

    #[test]
    fn deletions_propagate_and_local_deletions_go_to_the_sync_trash() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        write(dir.path(), "b.md", "B");
        for i in 0..6 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        let remote = Fake::default();
        run(dir.path(), &remote);
        fs::remove_file(dir.path().join("a.md")).expect("smazáno");
        remote.files.lock().expect("zámek").remove("b.md");
        let report = run(dir.path(), &remote);
        assert_eq!((report.deleted_remote, report.deleted_local), (1, 1));
        assert!(remote.text("a.md").is_none() && !dir.path().join("b.md").exists());
        let trash: Vec<_> = fs::read_dir(dir.path().join(".samar/sync-trash"))
            .expect("koš")
            .collect();
        assert_eq!(trash.len(), 1);
    }

    #[test]
    fn an_edit_beats_a_deletion_on_the_other_side() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        let remote = Fake::default();
        run(dir.path(), &remote);
        write(dir.path(), "a.md", "A upravené");
        remote.files.lock().expect("zámek").remove("a.md");
        assert_eq!(run(dir.path(), &remote).uploaded, 1);
        assert_eq!(remote.text("a.md").as_deref(), Some("A upravené"));
    }

    #[test]
    fn encrypted_content_is_unreadable_on_the_server_and_round_trips() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "tajne.md", "Velmi tajný text");
        let remote = Fake::default();
        let cipher = Cipher::new("silne-heslo-123").expect("platné");
        sync(dir.path(), &remote, &options(Some(&cipher), &[])).expect("synchronizace");
        let stored = remote.raw("tajne.md").expect("nahráno");
        assert!(is_encrypted(&stored) && !String::from_utf8_lossy(&stored).contains("tajný"));
        // Druhé zařízení se stejným heslem soubor stáhne dešifrovaný.
        let other = tempfile::tempdir().expect("složka");
        let cipher2 = Cipher::new("silne-heslo-123").expect("platné");
        sync(other.path(), &remote, &options(Some(&cipher2), &[])).expect("synchronizace");
        assert_eq!(read(other.path(), "tajne.md"), "Velmi tajný text");
        // Nešifrovaný soubor na serveru při zapnutém šifrování: odmítnut, ne přijat.
        remote.set("podstrceny.md", b"obycejny text od serveru");
        let fourth = tempfile::tempdir().expect("složka");
        let cipher4 = Cipher::new("silne-heslo-123").expect("platné");
        let report4 =
            sync(fourth.path(), &remote, &options(Some(&cipher4), &[])).expect("synchronizace");
        assert!(!fourth.path().join("podstrceny.md").exists());
        assert!(
            report4
                .errors
                .iter()
                .any(|e| e.contains("podstrceny.md") && e.contains("není zašifrovaný"))
        );
        // Šifrový text přesunutý pod jiný název se neověří.
        let moved = remote.raw("tajne.md").expect("soubor");
        remote.set("jiny.md", &moved);
        let fifth = tempfile::tempdir().expect("složka");
        let cipher5 = Cipher::new("silne-heslo-123").expect("platné");
        let report5 =
            sync(fifth.path(), &remote, &options(Some(&cipher5), &[])).expect("synchronizace");
        assert!(!fifth.path().join("jiny.md").exists());
        assert!(report5.errors.iter().any(|e| e.contains("jiny.md")));
        remote.files.lock().expect("zámek").remove("jiny.md");
        remote.files.lock().expect("zámek").remove("podstrceny.md");
        // Špatné heslo: chyba souboru, nic se nepřepíše.
        let third = tempfile::tempdir().expect("složka");
        let wrong = Cipher::new("jine-heslo-123").expect("platné");
        let report =
            sync(third.path(), &remote, &options(Some(&wrong), &[])).expect("synchronizace");
        assert_eq!(report.errors.len(), 1);
        assert!(!third.path().join("tajne.md").exists());
    }

    #[test]
    fn dangerous_remote_paths_are_rejected() {
        let dir = tempfile::tempdir().expect("složka");
        let remote = Fake::default();
        for bad in [
            "../ven.md",
            "a/../../b.md",
            "/abs.md",
            ".skryty/x.md",
            "a\\b.md",
            "a//b.md",
        ] {
            remote.set(bad, b"x");
        }
        remote.set("ok.md", b"ok");
        let report = run(dir.path(), &remote);
        assert_eq!(report.downloaded, 1, "{report:?}");
        assert!(
            report
                .errors
                .iter()
                .filter(|e| e.contains("Nebezpečná"))
                .count()
                >= 4
        );
        assert!(!dir.path().parent().expect("rodič").join("ven.md").exists());
        assert!(
            valid_relative("Složka/čeština.md") && !valid_relative("") && !valid_relative("a/./b")
        );
    }

    #[cfg(unix)]
    #[test]
    fn downloads_never_follow_symlinks() {
        let dir = tempfile::tempdir().expect("složka");
        let outside = tempfile::tempdir().expect("složka");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("Odkaz")).expect("odkaz");
        let remote = Fake::default();
        remote.set("Odkaz/x.md", b"prepsano");
        let report = run(dir.path(), &remote);
        assert_eq!(report.errors.len(), 1, "{report:?}");
        assert!(
            fs::read_dir(outside.path())
                .expect("čtení")
                .next()
                .is_none()
        );
    }

    #[test]
    fn a_failing_server_stops_and_a_mass_deletion_waits_for_confirmation() {
        let dir = tempfile::tempdir().expect("složka");
        for i in 0..20 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        let remote = Fake::default();
        run(dir.path(), &remote);
        *remote.fail_list.lock().expect("zámek") = true;
        assert!(sync(dir.path(), &remote, &options(None, &[])).is_err());
        // Prázdný server po předchozí synchronizaci by smazal vše místní: pojistka to zastaví.
        *remote.fail_list.lock().expect("zámek") = false;
        remote.files.lock().expect("zámek").clear();
        let report = run(dir.path(), &remote);
        assert_eq!((report.held_deletes.len(), report.deleted_local), (20, 0));
        // Zpráva říká i směr: tahle smazání by proběhla v zařízení.
        assert_eq!(report.held_local, report.held_deletes);
        assert_eq!(read(dir.path(), "n3.md"), "x");
        // Nic se nezapomnělo: další běh se ptá znovu.
        assert_eq!(run(dir.path(), &remote).held_deletes.len(), 20);
        // Uživatel potvrdí jen dvě smazání; ostatní dál čekají.
        let confirmed = vec!["n1.md".to_owned(), "n2.md".to_owned()];
        let report = sync(
            dir.path(),
            &remote,
            &Options {
                confirmed_deletes: &confirmed,
                ..options(None, &[])
            },
        )
        .expect("synchronizace");
        assert_eq!((report.deleted_local, report.held_deletes.len()), (2, 18));
        assert!(!dir.path().join("n1.md").exists() && dir.path().join("n3.md").exists());
    }

    #[test]
    fn a_few_deletions_in_a_bigger_vault_need_no_confirmation() {
        let dir = tempfile::tempdir().expect("složka");
        for i in 0..12 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        let remote = Fake::default();
        run(dir.path(), &remote);
        for i in 0..3 {
            fs::remove_file(dir.path().join(format!("n{i}.md"))).expect("smazáno");
        }
        let report = run(dir.path(), &remote);
        assert_eq!((report.deleted_remote, report.held_deletes.len()), (3, 0));
        // Čtvrté smazání najednou už čeká na potvrzení.
        for i in 3..7 {
            fs::remove_file(dir.path().join(format!("n{i}.md"))).expect("smazáno");
        }
        let report = run(dir.path(), &remote);
        assert_eq!((report.deleted_remote, report.held_deletes.len()), (0, 4));
        // Soubory zmizely v zařízení: smazaly by se na serveru, ne tady.
        assert!(report.held_local.is_empty());
        assert!(remote.text("n4.md").is_some());
    }

    #[test]
    fn the_rest_of_held_deletions_waits_even_below_the_threshold() {
        let dir = tempfile::tempdir().expect("složka");
        for i in 0..20 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        let remote = Fake::default();
        run(dir.path(), &remote);
        for i in 0..5 {
            fs::remove_file(dir.path().join(format!("n{i}.md"))).expect("smazáno");
        }
        assert_eq!(run(dir.path(), &remote).held_deletes.len(), 5);
        // Uživatel dotaz odloží a tři soubory vrátí: zbylá dvě smazání jsou pod limitem, ale
        // souhlas nedostala, takže čekají dál.
        for i in 0..3 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        let report = run(dir.path(), &remote);
        assert_eq!(
            (report.deleted_remote, report.held_deletes),
            (0, vec!["n3.md".to_owned(), "n4.md".to_owned()])
        );
        assert!(remote.text("n3.md").is_some() && remote.text("n4.md").is_some());
        // Potvrzení jednoho z nich nepustí druhé.
        let confirmed = vec!["n3.md".to_owned()];
        let report = sync(
            dir.path(),
            &remote,
            &Options {
                confirmed_deletes: &confirmed,
                ..options(None, &[])
            },
        )
        .expect("synchronizace");
        assert_eq!(
            (report.deleted_remote, report.held_deletes),
            (1, vec!["n4.md".to_owned()])
        );
        assert_eq!(run(dir.path(), &remote).held_deletes.len(), 1);
        // Nové jednotlivé smazání pod limitem proběhne bez ptaní, čekající čeká dál.
        fs::remove_file(dir.path().join("n10.md")).expect("smazáno");
        let report = run(dir.path(), &remote);
        assert_eq!(
            (report.deleted_remote, report.held_deletes),
            (1, vec!["n4.md".to_owned()])
        );
        // Důvod pominul (soubor je zpátky): nic nečeká a nic se nesmaže.
        write(dir.path(), "n4.md", "x");
        let report = run(dir.path(), &remote);
        assert!(report.held_deletes.is_empty() && report.deleted_remote == 0);
        assert!(remote.text("n4.md").is_some());
    }

    /// Root čte i soubory a složky bez práv, takže test nečitelných míst pod ním nic neověří.
    /// Takový test se viditelně přeskočí (hláška na stderr, `cargo test -- --nocapture`), aby
    /// nevypadal jako ověřený.
    #[cfg(unix)]
    fn skip_as_root(test: &str) {
        eprintln!(
            "PŘESKOČENO {test}: práva se neuplatňují (běh pod rootem), nečitelnost nejde ověřit."
        );
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_files_and_folders_are_never_deleted_on_the_server() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("složka");
        for i in 0..12 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        write(dir.path(), "tajne.md", "T");
        write(dir.path(), "Archiv/a.md", "A");
        write(dir.path(), "Archiv/b.md", "B");
        let remote = Fake::default();
        run(dir.path(), &remote);
        let file = dir.path().join("tajne.md");
        let folder = dir.path().join("Archiv");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).expect("práva");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).expect("práva");
        if fs::read(&file).is_ok() {
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("práva");
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("práva");
            skip_as_root("unreadable_files_and_folders_are_never_deleted_on_the_server");
            return;
        }
        // Server se mezitím změnil: ani stažení se do nečitelných míst nezapíše.
        remote.set("Archiv/b.md", b"B2");
        let report = run(dir.path(), &remote);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("práva");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("práva");
        assert_eq!(
            (report.deleted_remote, report.downloaded, report.uploaded),
            (0, 0, 0),
            "{report:?}"
        );
        assert!(remote.text("tajne.md").is_some() && remote.text("Archiv/a.md").is_some());
        assert_eq!(report.errors.len(), 2, "{report:?}");
        assert!(report.errors.iter().all(|e| e.contains("nesynchronizuje")));
        // Po opravě práv se vše srovná bez ztráty.
        let report = run(dir.path(), &remote);
        assert_eq!(
            (report.downloaded, report.deleted_remote),
            (1, 0),
            "{report:?}"
        );
        assert_eq!(read(dir.path(), "Archiv/b.md"), "B2");
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_vault_stops_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("složka");
        let vault = dir.path().join("vault");
        write(&vault, "a.md", "A");
        let remote = Fake::default();
        run(&vault, &remote);
        fs::set_permissions(&vault, fs::Permissions::from_mode(0o000)).expect("práva");
        // Zjistit před obnovou práv: jinak by šla složka přečíst vždy a selhání synchronizace
        // bez chyby by se schovalo za „root“.
        let enforced = fs::read_dir(&vault).is_err();
        let result = sync(&vault, &remote, &options(None, &[]));
        fs::set_permissions(&vault, fs::Permissions::from_mode(0o755)).expect("práva");
        if !enforced {
            skip_as_root("an_unreadable_vault_stops_the_run");
            return;
        }
        assert!(result.is_err_and(|e| e.contains("zastavena")));
        assert!(remote.text("a.md").is_some());
    }

    #[test]
    fn a_local_edit_saved_during_the_run_is_not_overwritten() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "jedna\ndva\ntři\n");
        let remote = Fake::default();
        run(dir.path(), &remote);
        remote.set("a.md", "jedna\ndva\nTŘI\n".as_bytes());
        // Uživatel uloží poznámku mezi skenem a stažením.
        let path = dir.path().join("a.md");
        *remote.on_get.lock().expect("zámek") = Some(Box::new(move || {
            let _ = fs::write(&path, "JEDNA\ndva\ntři\n");
        }));
        let report = run(dir.path(), &remote);
        *remote.on_get.lock().expect("zámek") = None;
        assert_eq!(report.downloaded, 0, "{report:?}");
        assert_eq!(read(dir.path(), "a.md"), "JEDNA\ndva\nTŘI\n", "{report:?}");
        assert_eq!(remote.text("a.md").as_deref(), Some("JEDNA\ndva\nTŘI\n"));
    }

    #[test]
    fn a_file_edited_during_the_run_is_not_deleted() {
        let dir = tempfile::tempdir().expect("složka");
        for i in 0..12 {
            write(dir.path(), &format!("n{i}.md"), "x");
        }
        let remote = Fake::default();
        run(dir.path(), &remote);
        remote.files.lock().expect("zámek").remove("n0.md");
        // Před smazáním (akce jdou podle cesty) se stáhne jiný soubor; při tom uživatel upraví n0.md.
        remote.set("a-nova.md", b"novy");
        let path = dir.path().join("n0.md");
        *remote.on_get.lock().expect("zámek") = Some(Box::new(move || {
            let _ = fs::write(&path, "upraveno");
        }));
        let report = run(dir.path(), &remote);
        *remote.on_get.lock().expect("zámek") = None;
        assert_eq!(report.deleted_local, 0, "{report:?}");
        assert_eq!(read(dir.path(), "n0.md"), "upraveno");
        assert_eq!(
            run(dir.path(), &remote).uploaded,
            1,
            "úprava se nahraje příště"
        );
    }

    #[test]
    fn a_dry_run_shows_the_plan_and_changes_nothing() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        let remote = Fake::default();
        remote.set("b.md", b"B");
        assert!(is_first_run(dir.path(), "server-A"));
        assert!(last_run(dir.path(), "server-A").is_none());
        let report = sync(
            dir.path(),
            &remote,
            &Options {
                dry_run: true,
                ..options(None, &[])
            },
        )
        .expect("plán");
        assert_eq!(
            report.plan,
            vec![
                Action::Upload("a.md".into()),
                Action::Download("b.md".into())
            ]
        );
        assert_eq!(report.changes(), 0);
        assert!(remote.text("a.md").is_none() && !dir.path().join("b.md").exists());
        assert!(
            is_first_run(dir.path(), "server-A"),
            "nanečisto se stav nezapíše"
        );
        run(dir.path(), &remote);
        assert!(!is_first_run(dir.path(), "server-A"));
        assert!(is_first_run(dir.path(), "server-B"));
    }

    #[test]
    fn old_copies_in_the_sync_trash_are_removed() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), ".samar/sync-trash/stara.md", "S");
        write(dir.path(), ".samar/sync-trash/nova.md", "N");
        let old = std::time::SystemTime::now()
            - std::time::Duration::from_secs((TRASH_DAYS + 1) * 24 * 60 * 60);
        fs::File::options()
            .write(true)
            .open(dir.path().join(".samar/sync-trash/stara.md"))
            .and_then(|file| file.set_modified(old))
            .expect("čas");
        let report = run(dir.path(), &Fake::default());
        assert_eq!(report.trash_removed, 1);
        assert!(!dir.path().join(".samar/sync-trash/stara.md").exists());
        assert!(dir.path().join(".samar/sync-trash/nova.md").exists());
    }

    #[test]
    fn another_remote_starts_from_scratch_and_skipped_paths_are_left_alone() {
        let dir = tempfile::tempdir().expect("složka");
        write(dir.path(), "a.md", "A");
        write(dir.path(), "rozepsane.md", "R");
        let remote = Fake::default();
        let skip = vec!["rozepsane.md".to_owned()];
        sync(dir.path(), &remote, &options(None, &skip)).expect("synchronizace");
        assert!(remote.text("rozepsane.md").is_none() && remote.text("a.md").is_some());
        // Jiné úložiště: stav se zahodí, nic se nesmaže.
        let other = Fake::default();
        let changed = Options {
            remote_id: "server-B",
            ..options(None, &[])
        };
        let report = sync(dir.path(), &other, &changed).expect("synchronizace");
        assert_eq!((report.uploaded, report.deleted_local), (2, 0));
        assert_eq!(read(dir.path(), "a.md"), "A");
    }

    #[test]
    fn is_inside_checks_paths() {
        let root = Path::new("/v");
        assert!(is_inside(root, Path::new("/v/a/b.md")));
        assert!(!is_inside(root, Path::new("/jinde/a.md")));
        assert!(!is_inside(root, Path::new("/v/../x")));
    }
}
