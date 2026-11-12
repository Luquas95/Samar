//! Měření času u úkolů (jako TaskNotes): záznamy od–do v `.samar/timelog.toml`.
//!
//! ```toml
//! [[entry]]
//! note = "Projekty/Samar.md"
//! task = "Napsat zprávu"
//! start = "2026-11-12T08:00:00"
//! end = "2026-11-12T08:25:00"
//! ```
//!
//! Úkol se pozná podle poznámky a textu (bez metadat), čísla řádků se mění. Běžící záznam nemá
//! `end`, takže měření přežije restart aplikace. Měřit jde vždy jen jeden úkol: spuštění
//! dalšího ukončí běžící. Souhrny za den a týden dělí záznamy přes půlnoc na dny.

use std::fs;
use std::path::Path;

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::error::VaultError;

/// Soubor záznamů ve složce `.samar`.
pub const TIMELOG_FILE: &str = "timelog.toml";

const FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

/// Jeden záznam měření.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeEntry {
    /// Poznámka úkolu (relativní cesta).
    pub note: String,
    /// Text úkolu bez metadat.
    pub task: String,
    pub start: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
}

impl TimeEntry {
    fn start_time(&self) -> Option<NaiveDateTime> {
        NaiveDateTime::parse_from_str(&self.start, FORMAT).ok()
    }

    /// Konec záznamu; běžící končí v `now`.
    fn end_time(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        match &self.end {
            Some(end) => NaiveDateTime::parse_from_str(end, FORMAT).ok(),
            None => Some(now),
        }
    }

    /// Sekundy záznamu v intervalu `[from, to)` (běžící záznam do `now`).
    fn seconds_within(&self, from: NaiveDateTime, to: NaiveDateTime, now: NaiveDateTime) -> i64 {
        let (Some(start), Some(end)) = (self.start_time(), self.end_time(now)) else {
            return 0;
        };
        let start = start.max(from);
        let end = end.min(to);
        (end - start).num_seconds().max(0)
    }

    pub fn is_running(&self) -> bool {
        self.end.is_none()
    }
}

/// Úkol v souhrnu: poznámka, text a čas v sekundách.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTime {
    pub note: String,
    pub task: String,
    pub seconds: i64,
}

/// Souhrn týdne: sekundy po dnech (pondělí až neděle) a po úkolech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekSummary {
    pub monday: NaiveDate,
    pub days: [i64; 7],
    pub tasks: Vec<TaskTime>,
}

/// Záznamy měření času vaultu.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeLog {
    #[serde(default, rename = "entry")]
    entries: Vec<TimeEntry>,
}

fn day_start(day: NaiveDate) -> NaiveDateTime {
    day.and_time(NaiveTime::MIN)
}

impl TimeLog {
    /// Načte záznamy; chybějící soubor je prázdný záznam, rozbitý soubor chyba (nepřepíše se).
    pub fn load(file: &Path) -> Result<Self, VaultError> {
        match fs::read_to_string(file) {
            Ok(text) => toml::from_str(&text).map_err(|e| VaultError::Invalid {
                path: file.to_owned(),
                message: e.to_string(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(VaultError::io(file, error)),
        }
    }

    pub fn save(&self, file: &Path) -> Result<(), VaultError> {
        let text = toml::to_string_pretty(self).map_err(|e| VaultError::Invalid {
            path: file.to_owned(),
            message: e.to_string(),
        })?;
        write_atomic(file, text.as_bytes()).map_err(|e| VaultError::io(file, e))
    }

    pub fn entries(&self) -> &[TimeEntry] {
        &self.entries
    }

    /// Běžící měření.
    pub fn running(&self) -> Option<&TimeEntry> {
        self.entries.iter().find(|e| e.is_running())
    }

    /// Začne měřit úkol; běžící měření jiného úkolu ukončí. Měří-li se už tento úkol, nic.
    pub fn start(&mut self, note: &str, task: &str, now: NaiveDateTime) {
        if self
            .running()
            .is_some_and(|e| e.note == note && e.task == task)
        {
            return;
        }
        self.stop(now);
        self.entries.push(TimeEntry {
            note: note.to_owned(),
            task: task.trim().to_owned(),
            start: now.format(FORMAT).to_string(),
            end: None,
        });
    }

    /// Ukončí běžící měření; vrací jeho délku v sekundách.
    pub fn stop(&mut self, now: NaiveDateTime) -> Option<i64> {
        let entry = self.entries.iter_mut().find(|e| e.is_running())?;
        entry.end = Some(now.format(FORMAT).to_string());
        Some(entry.seconds_within(NaiveDateTime::MIN, NaiveDateTime::MAX, now))
    }

    /// Sekundy běžícího měření.
    pub fn running_seconds(&self, now: NaiveDateTime) -> Option<i64> {
        self.running()
            .map(|e| e.seconds_within(NaiveDateTime::MIN, NaiveDateTime::MAX, now))
    }

    /// Celkový čas úkolu.
    pub fn total(&self, note: &str, task: &str, now: NaiveDateTime) -> i64 {
        self.entries
            .iter()
            .filter(|e| e.note == note && e.task == task)
            .map(|e| e.seconds_within(NaiveDateTime::MIN, NaiveDateTime::MAX, now))
            .sum()
    }

    /// Čas úkolů v intervalu `[from, to)`, od nejdelšího.
    fn tasks_within(
        &self,
        from: NaiveDateTime,
        to: NaiveDateTime,
        now: NaiveDateTime,
    ) -> Vec<TaskTime> {
        let mut tasks: Vec<TaskTime> = Vec::new();
        for entry in &self.entries {
            let seconds = entry.seconds_within(from, to, now);
            if seconds == 0 {
                continue;
            }
            match tasks
                .iter_mut()
                .find(|t| t.note == entry.note && t.task == entry.task)
            {
                Some(task) => task.seconds += seconds,
                None => tasks.push(TaskTime {
                    note: entry.note.clone(),
                    task: entry.task.clone(),
                    seconds,
                }),
            }
        }
        tasks.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.task.cmp(&b.task)));
        tasks
    }

    /// Úkoly změřené v daný den.
    pub fn day(&self, day: NaiveDate, now: NaiveDateTime) -> Vec<TaskTime> {
        let next = day.succ_opt().unwrap_or(day);
        self.tasks_within(day_start(day), day_start(next), now)
    }

    /// Souhrn týdne, ve kterém leží `day`.
    pub fn week(&self, day: NaiveDate, now: NaiveDateTime) -> WeekSummary {
        let monday = day.week(Weekday::Mon).first_day();
        let mut days = [0; 7];
        for (offset, total) in days.iter_mut().enumerate() {
            let Some(date) = monday.checked_add_days(Days::new(offset as u64)) else {
                continue;
            };
            *total = self.day(date, now).iter().map(|t| t.seconds).sum();
        }
        let end = monday.checked_add_days(Days::new(7)).unwrap_or(monday);
        WeekSummary {
            monday,
            days,
            tasks: self.tasks_within(day_start(monday), day_start(end), now),
        }
    }

    /// Po přejmenování nebo přesunu poznámky převede záznamy na novou cestu.
    pub fn move_note(&mut self, from: &str, to: &str) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            let new = if entry.note == from {
                Some(to.to_owned())
            } else {
                entry
                    .note
                    .strip_prefix(&format!("{from}/"))
                    .map(|rest| format!("{to}/{rest}"))
            };
            if let Some(new) = new {
                entry.note = new;
                changed = true;
            }
        }
        changed
    }
}

/// Délka jako `1:05:03` (nebo `5:03` pod hodinu).
pub fn format_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (hours, rest) = (seconds / 3600, seconds % 3600);
    let (minutes, secs) = (rest / 60, rest % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Den v týdnu jako číslo 0 (pondělí) až 6 (neděle).
pub fn weekday_index(day: NaiveDate) -> usize {
    day.weekday().num_days_from_monday() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, FORMAT).expect("čas")
    }

    #[test]
    fn start_stop_and_totals() {
        let mut log = TimeLog::default();
        log.start("a.md", "Psát", at("2026-11-12T08:00:00"));
        // Opakované spuštění téhož úkolu nic nemění.
        log.start("a.md", "Psát", at("2026-11-12T08:05:00"));
        assert_eq!(log.running_seconds(at("2026-11-12T08:10:00")), Some(600));
        // Spuštění jiného úkolu ukončí běžící.
        log.start("b.md", "Číst", at("2026-11-12T08:25:00"));
        assert_eq!(log.entries().len(), 2);
        assert_eq!(log.stop(at("2026-11-12T09:25:00")), Some(3600));
        assert_eq!(log.stop(at("2026-11-12T09:30:00")), None);
        assert_eq!(log.total("a.md", "Psát", at("2026-11-12T10:00:00")), 1500);
        let day = log.day(
            NaiveDate::from_ymd_opt(2026, 11, 12).expect("den"),
            at("2026-11-12T10:00:00"),
        );
        assert_eq!(
            day.iter()
                .map(|t| (t.task.as_str(), t.seconds))
                .collect::<Vec<_>>(),
            [("Číst", 3600), ("Psát", 1500)]
        );
    }

    #[test]
    fn entries_over_midnight_split_into_days_and_weeks() {
        let mut log = TimeLog::default();
        // Neděle 15. 11. 23:30 až pondělí 16. 11. 0:30.
        log.start("a.md", "Noc", at("2026-11-15T23:30:00"));
        log.stop(at("2026-11-16T00:30:00"));
        // Běžící záznam se počítá do `now`.
        log.start("a.md", "Teď", at("2026-11-16T10:00:00"));
        let now = at("2026-11-16T10:15:00");
        let sunday = NaiveDate::from_ymd_opt(2026, 11, 15).expect("den");
        let monday = NaiveDate::from_ymd_opt(2026, 11, 16).expect("den");
        assert_eq!(log.day(sunday, now)[0].seconds, 1800);
        let week = log.week(sunday, now);
        assert_eq!(week.monday.to_string(), "2026-11-09");
        assert_eq!(week.days[6], 1800);
        let next = log.week(monday, now);
        assert_eq!(next.days[0], 1800 + 900);
        assert_eq!(next.tasks.len(), 2);
        assert_eq!(weekday_index(sunday), 6);
    }

    #[test]
    fn saves_loads_and_moves_notes() {
        let dir = tempfile::tempdir().expect("složka");
        let file = dir.path().join(TIMELOG_FILE);
        assert_eq!(TimeLog::load(&file).expect("prázdný"), TimeLog::default());
        let mut log = TimeLog::default();
        log.start("Složka/a.md", "Úkol", at("2026-11-12T08:00:00"));
        log.save(&file).expect("uložení");
        let loaded = TimeLog::load(&file).expect("načtení");
        assert_eq!(loaded, log);
        assert!(loaded.running().is_some());
        let mut moved = loaded;
        assert!(moved.move_note("Složka", "Jinam"));
        assert_eq!(moved.entries()[0].note, "Jinam/a.md");
        fs::write(&file, "nesmysl = [").expect("zápis");
        assert!(TimeLog::load(&file).is_err());
        assert_eq!(format_duration(3725), "1:02:05");
        assert_eq!(format_duration(65), "1:05");
    }
}
