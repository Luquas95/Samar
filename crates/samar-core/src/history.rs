//! Lokální historie verzí poznámek (jako File recovery v Obsidianu): při uložení vznikne kopie
//! v `.samar/history/<cesta poznámky>/<čas>.md`, nejvýš jednou za `interval`, a kopie starší
//! než `keep_days` se mažou. Historie je jen pojistka, smazat ji jde kdykoli.
//!
//! Historie jde s poznámkou při přejmenování a přesunu ([`move_history`]). Historie smazaných
//! poznámek zůstává jako záchrana, dokud ji [`prune`] po `keep_days` neodstraní; celková velikost
//! má strop `max_mb`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::SignedDuration;
use jiff::civil::DateTime;

use crate::atomic::write_atomic;
use crate::vault::Vault;

/// Formát času v názvu kopie (bez dvojteček, aby šel i na jiných systémech souborů).
const STAMP: &str = "%Y-%m-%dT%H-%M-%S";

/// Nastavení historie (`[history] interval`, `keep-days`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistorySettings {
    /// Nejkratší odstup dvou kopií jedné poznámky.
    pub interval: Duration,
    /// Kolik dní se kopie drží.
    pub keep_days: u32,
    /// Strop velikosti celé historie vaultu v MiB (0 = bez stropu). Nad ním se mažou nejstarší
    /// verze; poslední verze existující poznámky zůstává.
    pub max_mb: u32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(5 * 60),
            keep_days: 7,
            max_mb: 200,
        }
    }
}

/// Jedna uložená verze poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub time: DateTime,
    pub file: PathBuf,
}

impl Snapshot {
    pub fn read(&self) -> Result<String, String> {
        fs::read_to_string(&self.file)
            .map_err(|e| format!("{}: {}", self.file.display(), crate::io_message(&e)))
    }
}

/// Složka s historií poznámky `relative`. Žádná už existující část cesty nesmí být symbolický
/// odkaz, aby zápis ani mazání nevedly mimo vault.
fn dir_of(vault: &Vault, relative: &str) -> Result<PathBuf, String> {
    inside_samar(vault, &format!(".samar/history/{relative}"))
}

/// Cesta `relative` uvnitř vaultu (pod `.samar/`), v jejíž existující části není symbolický
/// odkaz.
pub(crate) fn inside_samar(vault: &Vault, relative: &str) -> Result<PathBuf, String> {
    let dir = vault.resolve(relative).map_err(|e| e.to_string())?;
    let mut path = vault.root().to_owned();
    for part in dir.strip_prefix(vault.root()).map_err(|e| e.to_string())? {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "{}: symbolický odkaz ve složce .samar",
                    path.display()
                ));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(dir)
}

/// Verze poznámky od nejnovější.
pub fn snapshots(vault: &Vault, relative: &str) -> Vec<Snapshot> {
    let Ok(dir) = dir_of(vault, relative) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<Snapshot> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stamp = name.strip_suffix(".md")?;
            let time = DateTime::strptime(STAMP, stamp).ok()?;
            Some(Snapshot {
                time,
                file: entry.path(),
            })
        })
        .collect();
    found.sort_by_key(|s| std::cmp::Reverse(s.time));
    found
}

/// Uloží dosavadní text poznámky jako verzi těsně před tím, než ji něco přepíše bez uživatele
/// (synchronizace, která prohrála konflikt). Verze se zapíše vždy, bez ohledu na odstup kopií;
/// poznámka, kterou nejde přečíst, se přeskočí.
pub fn keep(
    vault: &Vault,
    relative: &str,
    now: DateTime,
    settings: HistorySettings,
) -> Result<(), String> {
    let Ok(text) = vault
        .resolve(relative)
        .map_err(|e| e.to_string())
        .and_then(|file| fs::read_to_string(file).map_err(|e| e.to_string()))
    else {
        return Ok(());
    };
    let settings = HistorySettings {
        interval: Duration::ZERO,
        ..settings
    };
    record(vault, relative, None, &text, now, settings).map(drop)
}

/// Uloží verzi `text` poznámky `relative` v čase `now`, pokud se liší od poslední a od ní
/// uplynul `interval`. `previous` je obsah na disku před uložením: nemá-li poznámka ještě žádnou
/// verzi, uloží se i on (o sekundu dřív), aby šlo vrátit stav před první úpravou. Smaže verze
/// starší než `keep_days`. Vrací, zda vznikla nová verze.
pub fn record(
    vault: &Vault,
    relative: &str,
    previous: Option<&str>,
    text: &str,
    now: DateTime,
    settings: HistorySettings,
) -> Result<bool, String> {
    let dir = dir_of(vault, relative)?;
    let existing = snapshots(vault, relative);
    let write = |time: DateTime, content: &str| -> Result<(), String> {
        fs::create_dir_all(&dir)
            .map_err(|e| format!("{}: {}", dir.display(), crate::io_message(&e)))?;
        let file = dir.join(format!("{}.md", time.strftime(STAMP)));
        write_atomic(&file, content.as_bytes())
            .map_err(|e| format!("{}: {}", file.display(), crate::io_message(&e)))
    };
    let mut created = false;
    match existing.first() {
        None => {
            if let Some(previous) = previous.filter(|p| *p != text) {
                write(now.saturating_sub(SignedDuration::from_secs(1)), previous)?;
            }
            write(now, text)?;
            created = true;
        }
        Some(latest) => {
            let interval = SignedDuration::try_from(settings.interval).unwrap_or_default();
            let same = latest.read().is_ok_and(|old| old == text);
            if !same && now.duration_since(latest.time) >= interval {
                write(now, text)?;
                created = true;
            }
        }
    }
    let limit = days_before(now, settings.keep_days);
    for old in snapshots(vault, relative).iter().skip(1) {
        if old.time < limit {
            let _ = fs::remove_file(&old.file);
        }
    }
    Ok(created)
}

/// Kořen historie vaultu, jen je-li to skutečná složka uvnitř vaultu (`.samar` ani `history`
/// nejsou symbolický odkaz). Jinak se historie neprochází ani neuklízí.
fn root_of(vault: &Vault) -> Option<PathBuf> {
    inside_samar(vault, ".samar/history")
        .ok()
        .filter(|root| fs::symlink_metadata(root).is_ok_and(|m| m.is_dir()))
}

/// Přesune historii poznámky nebo složky `from` na `to` (po přejmenování či přesunu). Má-li cíl
/// už historii (třeba po smazané poznámce téhož jména), verze se sloučí; při shodě času vyhraje
/// ta, která v cíli už je.
pub fn move_history(vault: &Vault, from: &str, to: &str) -> Result<(), String> {
    let source = dir_of(vault, from)?;
    let target = dir_of(vault, to)?;
    if source == target || !fs::symlink_metadata(&source).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    merge_dir(&source, &target)
}

fn merge_dir(source: &Path, target: &Path) -> Result<(), String> {
    let io =
        |path: &Path, e: std::io::Error| format!("{}: {}", path.display(), crate::io_message(&e));
    if fs::symlink_metadata(target).is_err() {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
        }
        return fs::rename(source, target).map_err(|e| io(source, e));
    }
    if !fs::symlink_metadata(target).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for entry in fs::read_dir(source).map_err(|e| io(source, e))?.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let to = target.join(entry.file_name());
        if kind.is_dir() {
            merge_dir(&entry.path(), &to)?;
        } else if kind.is_file() && fs::symlink_metadata(&to).is_err() {
            fs::rename(entry.path(), &to).map_err(|e| io(&to, e))?;
        }
    }
    let _ = fs::remove_dir(source);
    Ok(())
}

/// Historie jedné poznámky nalezená při procházení `.samar/history`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteHistory {
    /// Cesta poznámky od kořene vaultu.
    pub path: String,
    /// Verze od nejnovější.
    pub versions: Vec<Snapshot>,
}

/// Všechny historie ve vaultu (symbolické odkazy se nesledují).
fn all_histories(vault: &Vault) -> Vec<NoteHistory> {
    let Some(root) = root_of(vault) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut versions = Vec::new();
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some(time) = name
                    .strip_suffix(".md")
                    .and_then(|stamp| DateTime::strptime(STAMP, stamp).ok())
                {
                    versions.push(Snapshot {
                        time,
                        file: entry.path(),
                    });
                }
            }
        }
        if versions.is_empty() {
            continue;
        }
        let Some(path) = dir
            .strip_prefix(&root)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
        else {
            continue;
        };
        versions.sort_by_key(|s| std::cmp::Reverse(s.time));
        found.push(NoteHistory { path, versions });
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// Existuje poznámka `path` (běžný soubor, ne odkaz)?
fn note_exists(vault: &Vault, path: &str) -> bool {
    fs::symlink_metadata(vault.root().join(path)).is_ok_and(|m| m.is_file())
}

/// Historie poznámek, které už ve vaultu nejsou (smazané, přesunuté mimo Samar).
pub fn orphans(vault: &Vault) -> Vec<NoteHistory> {
    all_histories(vault)
        .into_iter()
        .filter(|history| !note_exists(vault, &history.path))
        .collect()
}

/// Co smazal [`prune`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub removed: usize,
    pub bytes: u64,
}

/// Čas `days` dní před `now` (na začátku rozsahu dat nejmenší možný).
fn days_before(now: DateTime, days: u32) -> DateTime {
    now.saturating_sub(SignedDuration::from_hours(i64::from(days) * 24))
}

/// Uklidí historii celého vaultu: verze starší než `keep_days` (u existující poznámky kromě
/// poslední, u smazané všechny) a pak nejstarší verze nad stropem `max_mb`.
pub fn prune(vault: &Vault, settings: HistorySettings, now: DateTime) -> PruneReport {
    let limit = days_before(now, settings.keep_days);
    let mut report = PruneReport::default();
    let mut remove = |file: &Path, size: u64| {
        if fs::remove_file(file).is_ok() {
            report.removed += 1;
            report.bytes += size;
        }
    };
    let size_of = |file: &Path| fs::symlink_metadata(file).map_or(0, |m| m.len());
    // (čas, velikost, soubor) verzí, které smí jít kvůli stropu.
    let mut removable = Vec::new();
    let mut total = 0u64;
    for history in all_histories(vault) {
        let exists = note_exists(vault, &history.path);
        for (index, version) in history.versions.iter().enumerate() {
            let size = size_of(&version.file);
            let keep_latest = exists && index == 0;
            if version.time < limit && !keep_latest {
                remove(&version.file, size);
                continue;
            }
            total += size;
            if !keep_latest {
                removable.push((version.time, size, version.file.clone()));
            }
        }
    }
    let cap = u64::from(settings.max_mb) * 1024 * 1024;
    if settings.max_mb > 0 && total > cap {
        removable.sort_by_key(|(time, _, _)| *time);
        for (_, size, file) in removable {
            if total <= cap {
                break;
            }
            remove(&file, size);
            total = total.saturating_sub(size);
        }
    }
    if let Some(root) = root_of(vault) {
        remove_empty_dirs(&root);
    }
    report
}

/// Smaže prázdné podsložky `dir` (zdola); `dir` samotný nechá.
fn remove_empty_dirs(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let path = entry.path();
            remove_empty_dirs(&path);
            let _ = fs::remove_dir(&path);
        }
    }
}

/// Smaže celou historii poznámky `path` (pohled „Koš“, Vysypat).
pub fn forget(vault: &Vault, path: &str) -> Result<(), String> {
    let dir = dir_of(vault, path)?;
    for snapshot in snapshots(vault, path) {
        fs::remove_file(&snapshot.file)
            .map_err(|e| format!("{}: {}", snapshot.file.display(), crate::io_message(&e)))?;
    }
    let _ = fs::remove_dir(&dir);
    if let Some(root) = root_of(vault) {
        remove_empty_dirs(&root);
    }
    Ok(())
}

/// Obnoví smazanou poznámku `path` z verze `snapshot`. Je-li místo obsazené, zvolí volný název
/// („Název 1.md“). Vrací cestu obnovené poznámky.
pub fn restore_deleted(vault: &Vault, path: &str, snapshot: &Snapshot) -> Result<String, String> {
    let text = snapshot.read()?;
    let target = crate::deleted::free_path(vault, path)?;
    let file = crate::deleted::restore_target(vault, &target)?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("{}: {}", parent.display(), crate::io_message(&e)))?;
    }
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .map_err(|e| format!("{}: {}", file.display(), crate::io_message(&e)))?;
    std::io::Write::write_all(&mut output, text.as_bytes())
        .map_err(|e| format!("{}: {}", file.display(), crate::io_message(&e)))?;
    if target != path {
        let _ = move_history(vault, path, &target);
    }
    Ok(target)
}

/// Řádek porovnání dvou verzí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    Same(String),
    Added(String),
    Removed(String),
}

/// Řádkový rozdíl `old` → `new` (nejdelší společná podposloupnost po odříznutí shodného začátku
/// a konce). U obřích změn, kde by tabulka přesáhla limit, ukáže celý úsek jako nahrazený.
pub fn diff(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (mid_a, mid_b) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);
    let mut out: Vec<DiffLine> = a[..prefix]
        .iter()
        .map(|l| DiffLine::Same((*l).to_owned()))
        .collect();
    let (n, m) = (mid_a.len(), mid_b.len());
    if n.saturating_mul(m) > 4_000_000 {
        out.extend(mid_a.iter().map(|l| DiffLine::Removed((*l).to_owned())));
        out.extend(mid_b.iter().map(|l| DiffLine::Added((*l).to_owned())));
    } else {
        // lcs[i][j] = délka společné podposloupnosti mid_a[i..] a mid_b[j..].
        let mut lcs = vec![vec![0u32; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                lcs[i][j] = if mid_a[i] == mid_b[j] {
                    lcs[i + 1][j + 1] + 1
                } else {
                    lcs[i + 1][j].max(lcs[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && mid_a[i] == mid_b[j] {
                out.push(DiffLine::Same(mid_a[i].to_owned()));
                i += 1;
                j += 1;
            } else if i < n && (j == m || lcs[i + 1][j] >= lcs[i][j + 1]) {
                out.push(DiffLine::Removed(mid_a[i].to_owned()));
                i += 1;
            } else {
                out.push(DiffLine::Added(mid_b[j].to_owned()));
                j += 1;
            }
        }
    }
    out.extend(
        a[a.len() - suffix..]
            .iter()
            .map(|l| DiffLine::Same((*l).to_owned())),
    );
    out
}

/// Řádek zobrazeného rozdílu po sbalení (UX-57): řádek z [`diff`] nebo úsek beze změn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRow {
    /// Řádek na pozici `.0` v seznamu z [`diff`].
    Line(usize),
    /// `count` nezměněných řádků od pozice `start`; po rozbalení se ukážou celé.
    Folded { start: usize, count: usize },
}

impl DiffLine {
    /// Řádek přidaný nebo odebraný (ne shodný).
    pub fn is_change(&self) -> bool {
        !matches!(self, DiffLine::Same(_))
    }
}

/// Počet přidaných a odebraných řádků rozdílu.
pub fn diff_stats(lines: &[DiffLine]) -> (usize, usize) {
    lines
        .iter()
        .fold((0, 0), |(added, removed), line| match line {
            DiffLine::Added(_) => (added + 1, removed),
            DiffLine::Removed(_) => (added, removed + 1),
            DiffLine::Same(_) => (added, removed),
        })
}

/// Sbalení rozdílu (UX-57, stejně jako `DiffFolding.kt` na Androidu): kolem změn zůstane
/// `context` nezměněných řádků, delší úseky beze změn nahradí jeden [`DiffRow::Folded`].
/// Úseky začínající na pozicích z `expanded` zůstanou rozbalené. Úsek o jediném řádku se
/// nesbaluje (zabral by stejně místa). Bez změn se vrátí celý text.
pub fn fold_diff(
    lines: &[DiffLine],
    context: usize,
    expanded: &std::collections::BTreeSet<usize>,
) -> Vec<DiffRow> {
    if !lines.iter().any(DiffLine::is_change) {
        return (0..lines.len()).map(DiffRow::Line).collect();
    }
    let mut rows = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if lines[index].is_change() {
            rows.push(DiffRow::Line(index));
            index += 1;
            continue;
        }
        let mut end = index;
        while end < lines.len() && !lines[end].is_change() {
            end += 1;
        }
        // Úsek beze změn [index, end): kontext za předchozí změnou a před další změnou.
        let keep_start = if index == 0 { 0 } else { context };
        let keep_end = if end == lines.len() { 0 } else { context };
        let hidden_from = index + keep_start;
        let hidden_to = end.saturating_sub(keep_end);
        if hidden_to > hidden_from + 1 && !expanded.contains(&hidden_from) {
            rows.extend((index..hidden_from).map(DiffRow::Line));
            rows.push(DiffRow::Folded {
                start: hidden_from,
                count: hidden_to - hidden_from,
            });
            rows.extend((hidden_to..end).map(DiffRow::Line));
        } else {
            rows.extend((index..end).map(DiffRow::Line));
        }
        index = end;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn note(dir: &Path, path: &str) {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "x").unwrap();
    }

    #[test]
    fn history_follows_renamed_notes_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let settings = HistorySettings::default();
        record(&vault, "P/a.md", None, "a1", at(10, 0), settings).unwrap();
        record(&vault, "b.md", None, "b1", at(10, 0), settings).unwrap();
        move_history(&vault, "b.md", "c.md").unwrap();
        assert!(snapshots(&vault, "b.md").is_empty());
        assert_eq!(snapshots(&vault, "c.md")[0].read().unwrap(), "b1");
        move_history(&vault, "P", "Q/R").unwrap();
        assert_eq!(snapshots(&vault, "Q/R/a.md")[0].read().unwrap(), "a1");
        // Cíl s vlastní historií: verze se sloučí.
        record(&vault, "d.md", None, "d1", at(11, 0), settings).unwrap();
        move_history(&vault, "d.md", "c.md").unwrap();
        assert_eq!(snapshots(&vault, "c.md").len(), 2);
        // Bez historie se nic nestane.
        move_history(&vault, "nic.md", "jinde.md").unwrap();
    }

    #[test]
    fn pruning_drops_old_and_orphaned_versions_and_keeps_under_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let settings = HistorySettings {
            interval: Duration::ZERO,
            keep_days: 7,
            max_mb: 0,
        };
        let day = |d: i8| date(2026, 11, d).at(10, 0, 0, 0);
        note(dir.path(), "zije.md");
        record(&vault, "zije.md", None, "v1", day(1), settings).unwrap();
        record(&vault, "zije.md", None, "v2", day(2), settings).unwrap();
        record(&vault, "smazana.md", None, "s1", day(1), settings).unwrap();
        record(&vault, "nedavno.md", None, "n1", day(20), settings).unwrap();
        assert_eq!(
            orphans(&vault)
                .iter()
                .map(|h| h.path.as_str())
                .collect::<Vec<_>>(),
            ["nedavno.md", "smazana.md"]
        );
        let report = prune(&vault, settings, day(25));
        assert_eq!(report.removed, 2);
        // Existující poznámka si nechá poslední verzi, smazaná o ni po lhůtě přijde.
        assert_eq!(snapshots(&vault, "zije.md").len(), 1);
        assert!(snapshots(&vault, "smazana.md").is_empty());
        assert!(!dir.path().join(".samar/history/smazana.md").exists());
        assert_eq!(snapshots(&vault, "nedavno.md").len(), 1);

        // Strop velikosti: nejstarší verze jdou pryč, poslední verze existující poznámky ne.
        let big = "x".repeat(700 * 1024);
        note(dir.path(), "velka.md");
        for d in 21..24 {
            record(
                &vault,
                "velka.md",
                None,
                &format!("{big}{d}"),
                day(d),
                settings,
            )
            .unwrap();
        }
        let capped = HistorySettings {
            max_mb: 1,
            ..settings
        };
        prune(&vault, capped, day(25));
        let left = snapshots(&vault, "velka.md");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].time, day(23));
    }

    #[test]
    fn deleted_notes_are_restored_from_history_under_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        record(
            &vault,
            "A/n.md",
            None,
            "obsah",
            at(10, 0),
            HistorySettings::default(),
        )
        .unwrap();
        let version = orphans(&vault)[0].versions[0].clone();
        assert_eq!(
            restore_deleted(&vault, "A/n.md", &version).unwrap(),
            "A/n.md"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("A/n.md")).unwrap(),
            "obsah"
        );
        assert_eq!(
            restore_deleted(&vault, "A/n.md", &version).unwrap(),
            "A/n 1.md"
        );
        forget(&vault, "A/n 1.md").unwrap();
        assert!(snapshots(&vault, "A/n 1.md").is_empty());
    }

    #[test]
    fn diff_marks_added_and_removed_lines() {
        let lines = diff("a\nb\nc\nd", "a\nB\nc\nd\ne");
        assert_eq!(
            lines,
            [
                DiffLine::Same("a".into()),
                DiffLine::Removed("b".into()),
                DiffLine::Added("B".into()),
                DiffLine::Same("c".into()),
                DiffLine::Same("d".into()),
                DiffLine::Added("e".into()),
            ]
        );
        assert_eq!(diff("x", "x"), [DiffLine::Same("x".into())]);
        assert_eq!(diff("", "y"), [DiffLine::Added("y".into())]);
    }

    fn at(h: i8, m: i8) -> DateTime {
        date(2026, 11, 12).at(h, m, 0, 0)
    }

    #[test]
    fn versions_are_recorded_once_per_interval_and_old_ones_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let settings = HistorySettings::default();
        // První uložení zachová i stav před úpravou.
        assert!(record(&vault, "A/n.md", Some("původní"), "v1", at(10, 0), settings).unwrap());
        let list = snapshots(&vault, "A/n.md");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].read().unwrap(), "v1");
        assert_eq!(list[1].read().unwrap(), "původní");
        // Do pěti minut nic, stejný text nic, pak nová verze.
        assert!(!record(&vault, "A/n.md", None, "v2", at(10, 3), settings).unwrap());
        assert!(!record(&vault, "A/n.md", None, "v1", at(10, 30), settings).unwrap());
        assert!(record(&vault, "A/n.md", None, "v2", at(10, 6), settings).unwrap());
        assert_eq!(snapshots(&vault, "A/n.md")[0].read().unwrap(), "v2");
        // Po týdnu zmizí staré verze, nejnovější zůstane.
        let later = at(10, 0) + SignedDuration::from_hours(8 * 24);
        assert!(record(&vault, "A/n.md", None, "v3", later, settings).unwrap());
        let list = snapshots(&vault, "A/n.md");
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0].read().unwrap(), "v3");
        assert!(snapshots(&vault, "jiná.md").is_empty());
        assert!(record(&vault, "../ven.md", None, "x", at(1, 0), settings).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_in_the_history_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::create_dir_all(dir.path().join(".samar/history")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join(".samar/history/P")).unwrap();
        let result = record(
            &vault,
            "P/a.md",
            None,
            "x",
            at(1, 0),
            HistorySettings::default(),
        );
        assert!(result.is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    /// Zápis řádků jako text: `=N` beze změn, `+`/`-` změna, `…N@S` sbalený úsek (jako na Androidu).
    fn render(lines: &[DiffLine], rows: &[DiffRow]) -> String {
        rows.iter()
            .map(|row| match row {
                DiffRow::Folded { start, count } => format!("…{count}@{start}"),
                DiffRow::Line(i) => match &lines[*i] {
                    DiffLine::Added(_) => format!("+{i}"),
                    DiffLine::Removed(_) => format!("-{i}"),
                    DiffLine::Same(_) => format!("={i}"),
                },
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn same(count: usize) -> Vec<DiffLine> {
        (0..count)
            .map(|i| DiffLine::Same(format!("r{i}")))
            .collect()
    }

    fn fold(lines: &[DiffLine], expanded: &[usize]) -> String {
        render(
            lines,
            &fold_diff(lines, 3, &expanded.iter().copied().collect()),
        )
    }

    #[test]
    fn fold_keeps_context_around_a_change_in_a_large_note() {
        let mut lines = same(139);
        lines.push(DiffLine::Removed("staré".into()));
        lines.push(DiffLine::Added("nové".into()));
        lines.extend(same(9860));
        assert_eq!(
            fold(&lines, &[]),
            "…136@0 =136 =137 =138 -139 +140 =141 =142 =143 …9857@144"
        );
        assert_eq!(diff_stats(&lines), (1, 1));
    }

    #[test]
    fn fold_between_changes_keeps_context_on_both_sides() {
        let mut lines = vec![DiffLine::Added("a".into())];
        lines.extend(same(10));
        lines.push(DiffLine::Removed("b".into()));
        assert_eq!(fold(&lines, &[]), "+0 =1 =2 =3 …4@4 =8 =9 =10 -11");
    }

    #[test]
    fn fold_does_not_hide_a_single_line() {
        let mut lines = vec![DiffLine::Added("a".into())];
        lines.extend(same(7));
        lines.push(DiffLine::Added("b".into()));
        assert_eq!(fold(&lines, &[]), "+0 =1 =2 =3 =4 =5 =6 =7 +8");
        assert_eq!(diff_stats(&lines), (2, 0));
    }

    #[test]
    fn expanded_run_stays_expanded() {
        let mut lines = same(10);
        lines.push(DiffLine::Added("a".into()));
        assert_eq!(fold(&lines, &[]), "…7@0 =7 =8 =9 +10");
        assert_eq!(fold(&lines, &[0]), "=0 =1 =2 =3 =4 =5 =6 =7 =8 =9 +10");
    }

    #[test]
    fn unchanged_text_is_not_folded() {
        assert_eq!(fold(&same(2), &[]), "=0 =1");
        assert_eq!(fold(&[], &[]), "");
    }
}
