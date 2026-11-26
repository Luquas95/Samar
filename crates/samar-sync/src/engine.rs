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

/// Zapíše soubor atomicky (dočasný soubor a přejmenování).
fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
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
fn safe_local(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if !valid_relative(relative) {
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

fn scan(
    root: &Path,
    dir: &Path,
    prefix: &str,
    state: &State,
    out: &mut BTreeMap<String, (LocalFile, Entry)>,
    errors: &mut Vec<String>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let relative = format!("{prefix}{name}");
        if kind.is_dir() {
            scan(
                root,
                &entry.path(),
                &format!("{relative}/"),
                state,
                out,
                errors,
            );
        } else if kind.is_file() && valid_relative(&relative) {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > MAX_FILE {
                errors.push(format!(
                    "{relative}: soubor je větší než 100 MB, přeskočen."
                ));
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
                        errors.push(format!("{relative}: {error}"));
                        continue;
                    }
                },
            };
            out.insert(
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
    let _ = root;
}

struct Run<'a> {
    root: &'a Path,
    remote: &'a dyn Remote,
    options: &'a Options<'a>,
    state: State,
    remote_files: BTreeMap<String, RemoteMeta>,
    report: Report,
}

impl Run<'_> {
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
        let path = safe_local(self.root, relative)?;
        let plain = fs::read(&path).map_err(|e| e.to_string())?;
        let etag = self.remote.put(relative, &self.pack(relative, &plain)?)?;
        self.remember(relative, &plain, etag);
        self.report.uploaded += 1;
        Ok(())
    }

    fn download(&mut self, relative: &str) -> Result<(), String> {
        let path = safe_local(self.root, relative)?;
        let etag = self
            .remote_files
            .get(relative)
            .map(|m| m.etag.clone())
            .unwrap_or_default();
        let plain = self.unpack(relative, self.remote.get(relative)?)?;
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
        let path = safe_local(self.root, relative)?;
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
        // Střet: vzdálená verze se uloží vedle, místní se nahraje jako hlavní.
        let copy = self.conflict_copy(relative)?;
        write_atomic(&safe_local(self.root, &copy)?, &remote)?;
        let new_etag = self.remote.put(relative, &self.pack(relative, &local)?)?;
        self.remember(relative, &local, new_etag);
        self.report.conflicts.push(copy);
        Ok(())
    }

    fn delete_local(&mut self, relative: &str) -> Result<(), String> {
        let path = safe_local(self.root, relative)?;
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
        };
    }
    let mut report = Report::default();
    let mut scanned = BTreeMap::new();
    scan(root, root, "", &state, &mut scanned, &mut report.errors);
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
    let skipped = |p: &str| options.skip.iter().any(|s| s == p);
    let local_map: BTreeMap<String, LocalFile> = scanned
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

    // Pojistka: hromadné mazání je skoro vždy chyba (odpojený disk, prázdný server).
    let deletes = actions
        .iter()
        .filter(|a| matches!(a, Action::DeleteLocal(_) | Action::DeleteRemote(_)))
        .count();
    if deletes > 10 && deletes * 2 > base_map.len().max(1) {
        return Err(format!(
            "Synchronizace by smazala {deletes} ze {} souborů; zastaveno. Zkontroluj úložiště a vault.",
            base_map.len()
        ));
    }

    // Místní soubory, které se nemění, si pamatují hash a čas (rychlý běh příště).
    for (path, (_, entry)) in &scanned {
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
        report,
    };
    for action in actions {
        let path = action.path().to_owned();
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
    fn a_failing_server_or_a_mass_deletion_stops_the_run() {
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
        let error = sync(dir.path(), &remote, &options(None, &[])).expect_err("pojistka");
        assert!(error.contains("zastaveno"));
        assert_eq!(read(dir.path(), "n3.md"), "x");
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
