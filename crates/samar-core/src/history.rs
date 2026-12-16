//! Lokální historie verzí poznámek (jako File recovery v Obsidianu): při uložení vznikne kopie
//! v `.samar/history/<cesta poznámky>/<čas>.md`, nejvýš jednou za `interval`, a kopie starší
//! než `keep_days` se mažou. Historie je jen pojistka, smazat ji jde kdykoli.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{NaiveDateTime, TimeDelta};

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
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(5 * 60),
            keep_days: 7,
        }
    }
}

/// Jedna uložená verze poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub time: NaiveDateTime,
    pub file: PathBuf,
}

impl Snapshot {
    pub fn read(&self) -> Result<String, String> {
        fs::read_to_string(&self.file).map_err(|e| format!("{}: {e}", self.file.display()))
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
                return Err(format!("{}: symbolický odkaz v historii", path.display()));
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
            let time = NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;
            Some(Snapshot {
                time,
                file: entry.path(),
            })
        })
        .collect();
    found.sort_by_key(|s| std::cmp::Reverse(s.time));
    found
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
    now: NaiveDateTime,
    settings: HistorySettings,
) -> Result<bool, String> {
    let dir = dir_of(vault, relative)?;
    let existing = snapshots(vault, relative);
    let write = |time: NaiveDateTime, content: &str| -> Result<(), String> {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = dir.join(format!("{}.md", time.format(STAMP)));
        write_atomic(&file, content.as_bytes()).map_err(|e| format!("{}: {e}", file.display()))
    };
    let mut created = false;
    match existing.first() {
        None => {
            if let Some(previous) = previous.filter(|p| *p != text) {
                write(now - TimeDelta::seconds(1), previous)?;
            }
            write(now, text)?;
            created = true;
        }
        Some(latest) => {
            let interval = TimeDelta::from_std(settings.interval).unwrap_or(TimeDelta::zero());
            let same = latest.read().is_ok_and(|old| old == text);
            if !same && now - latest.time >= interval {
                write(now, text)?;
                created = true;
            }
        }
    }
    let limit = now - TimeDelta::days(i64::from(settings.keep_days));
    for old in snapshots(vault, relative).iter().skip(1) {
        if old.time < limit {
            let _ = fs::remove_file(&old.file);
        }
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 12)
            .and_then(|d| d.and_hms_opt(h, m, 0))
            .unwrap()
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
        let later = at(10, 0) + TimeDelta::days(8);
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
}
