//! Synchronizace vaultu přes WebDAV (fáze 11, ADR 0040): příkaz „Synchronizovat teď“, běh na
//! pozadí a volitelně po minutách, stav ve stavovém řádku.
//!
//! Adresa, přihlášení a heslo k šifrování se berou **jen z globálního nastavení** (jako u Jiry a
//! agenta, ADR 0038): hodnota z `config.toml` vaultu se ignoruje, takže cizí vault nemůže posílat
//! soubory na vlastní server. Vlastní synchronizace je v crate `samar-sync`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use samar_core::settings::{Setting, Value};
use samar_sync::crypto::Cipher;
use samar_sync::engine::{self, Options, Report};
use samar_sync::webdav::WebDav;
use sha2::{Digest, Sha256};

use super::{Samar, modules};

type Outcome = Arc<Mutex<Option<Result<Report, String>>>>;

/// Jak často se během běhu kontroluje, jestli synchronizace skončila.
const RUNNING_POLL: Duration = Duration::from_millis(500);
/// Tikání v nečinnosti s nastaveným intervalem (interval je v minutách).
const IDLE_POLL: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub(crate) struct SyncState {
    running: Option<Outcome>,
    /// Poslední dokončený běh: čas a výsledek.
    pub last: Option<(String, Result<Report, String>)>,
    /// Kdy se spustí další automatická synchronizace.
    next: Option<Instant>,
}

/// Údaje jednoho běhu, přečtené v hlavním vlákně.
struct Job {
    root: std::path::PathBuf,
    url: String,
    user: String,
    password: String,
    allow_http: bool,
    passphrase: Option<String>,
    skip: Vec<String>,
}

fn remote_id(url: &str) -> String {
    Sha256::digest(url.trim_end_matches('/').as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Provede synchronizaci (na vlákně pozadí).
fn run(job: &Job) -> Result<Report, String> {
    let dav = WebDav::new(&job.url, &job.user, &job.password, job.allow_http)?;
    let cipher = job.passphrase.as_deref().map(Cipher::new).transpose()?;
    let now = chrono::Local::now().format("%Y-%m-%d %H-%M").to_string();
    engine::sync(
        &job.root,
        &dav,
        &Options {
            cipher: cipher.as_ref(),
            skip: &job.skip,
            remote_id: &remote_id(&job.url),
            now: &now,
        },
    )
}

/// Souhrn běhu pro stavový řádek.
fn summary(report: &Report) -> String {
    let mut parts = Vec::new();
    for (count, word) in [
        (report.uploaded, "nahráno"),
        (report.downloaded, "staženo"),
        (report.merged, "sloučeno"),
        (report.deleted_local + report.deleted_remote, "smazáno"),
        (report.conflicts.len(), "konfliktů"),
    ] {
        if count > 0 {
            parts.push(format!("{count} {word}"));
        }
    }
    let base = if parts.is_empty() {
        "beze změn".to_owned()
    } else {
        parts.join(", ")
    };
    if report.errors.is_empty() {
        base
    } else {
        format!("{base}, chyb: {}", report.errors.len())
    }
}

impl Samar {
    /// Hodnota jen z globálního nastavení; volba ve vaultu se ignoruje (#143).
    fn sync_global(&self, setting: &Setting) -> Option<Value> {
        Some(self.workspace.as_ref()?.layers().global_value(setting).0)
    }

    fn sync_text(&self, setting: &Setting) -> String {
        match self.sync_global(setting) {
            Some(Value::Text(text)) => text,
            _ => String::new(),
        }
    }

    fn sync_flag(&self, setting: &Setting) -> bool {
        self.sync_global(setting) == Some(Value::Bool(true))
    }

    /// Má aplikace tikat kvůli synchronizaci? Během běhu často (výsledek se ukáže hned), s nastaveným
    /// intervalem řídce, aby synchronizace běžela i v nečinnosti (#145).
    pub(super) fn sync_tick(&self) -> Option<Duration> {
        if !self.module_on(modules::SYNC) {
            return None;
        }
        if self.sync_running() {
            return Some(RUNNING_POLL);
        }
        let settings = modules::sync_settings();
        matches!(self.sync_global(&settings[6]), Some(Value::Int(n)) if n > 0).then_some(IDLE_POLL)
    }

    pub(super) fn sync_running(&self) -> bool {
        self.sync.running.is_some()
    }

    /// Text ve stavovém řádku (nebo `None`, když synchronizace není zapnutá ani neběžela).
    pub(crate) fn sync_status(&self) -> Option<(String, bool)> {
        if self.sync_running() {
            return Some(("Sync: probíhá…".to_owned(), false));
        }
        match &self.sync.last {
            Some((at, Ok(report))) => Some((
                format!("Sync {at}: {}", summary(report)),
                !report.errors.is_empty(),
            )),
            Some((at, Err(error))) => Some((format!("Sync {at} selhal: {error}"), true)),
            None => None,
        }
    }

    /// Spustí synchronizaci. `manual` = příkaz uživatele (hlásí chybějící nastavení).
    pub(super) fn sync_start(&mut self, manual: bool) {
        if !self.module_on(modules::SYNC) {
            if manual {
                self.notice = Some("Modul Synchronizace je vypnutý.".to_owned());
            }
            return;
        }
        if self.sync_running() {
            return;
        }
        let settings = modules::sync_settings();
        let url = self.sync_text(&settings[0]);
        let (user, password) = (self.sync_text(&settings[1]), self.sync_text(&settings[2]));
        if url.is_empty() {
            if manual {
                self.notice = Some(
                    "Synchronizace není nastavená: zadej adresu WebDAV, uživatele a heslo v globálním nastavení (ne ve vaultu)."
                        .to_owned(),
                );
            }
            return;
        }
        let passphrase = self
            .sync_flag(&settings[4])
            .then(|| self.sync_text(&settings[5]));
        // Rozepsané se nejdřív uloží; co nejde uložit, se synchronizace nedotkne.
        self.save();
        let Some(workspace) = &self.workspace else {
            return;
        };
        let skip = match workspace.note() {
            Some(note) if workspace.is_dirty(&self.editor) => vec![note.relative().to_owned()],
            _ => Vec::new(),
        };
        let job = Job {
            root: workspace.vault().root().to_owned(),
            url,
            user,
            password,
            allow_http: self.sync_flag(&settings[3]),
            passphrase,
            skip,
        };
        let outcome: Outcome = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&outcome);
        let spawned = std::thread::Builder::new()
            .name("samar-sync".to_owned())
            .spawn(move || {
                let result = run(&job);
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(result);
                }
            });
        match spawned {
            Ok(_) => self.sync.running = Some(outcome),
            Err(error) => {
                self.notice = Some(format!("Synchronizaci se nepodařilo spustit: {error}"))
            }
        }
    }

    /// Přečte výsledek dokončeného běhu a podle intervalu spustí další.
    pub(super) fn sync_poll(&mut self, now: Instant) {
        if let Some(outcome) = &self.sync.running {
            let finished = outcome.lock().ok().and_then(|mut slot| slot.take());
            if let Some(result) = finished {
                self.sync.running = None;
                let at = chrono::Local::now().format("%H:%M").to_string();
                if let Some(workspace) = &mut self.workspace {
                    workspace.refresh_tree();
                }
                // Stažené a smazané soubory se do indexu promítnou hned, nečeká se na watcher (#145).
                if result.as_ref().is_ok_and(|r| r.changes() > 0)
                    && let Some(indexer) = &self.indexer
                {
                    indexer.sync();
                }
                self.sync.last = Some((at, result));
            }
            return;
        }
        let settings = modules::sync_settings();
        // Interval platí jen z globálního nastavení, aby vault nemohl sám plánovat synchronizace.
        let minutes = match self.sync_global(&settings[6]) {
            Some(Value::Int(n)) if n > 0 => n as u64,
            _ => {
                self.sync.next = None;
                return;
            }
        };
        match self.sync.next {
            None => self.sync.next = Some(now + Duration::from_secs(minutes * 60)),
            Some(due) if now >= due => {
                self.sync.next = Some(now + Duration::from_secs(minutes * 60));
                self.sync_start(false);
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Message;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn summaries_are_short_and_mention_problems() {
        assert_eq!(summary(&Report::default()), "beze změn");
        let report = Report {
            uploaded: 2,
            downloaded: 1,
            conflicts: vec!["a (konflikt).md".into()],
            errors: vec!["x".into()],
            ..Report::default()
        };
        assert_eq!(
            summary(&report),
            "2 nahráno, 1 staženo, 1 konfliktů, chyb: 1"
        );
    }

    #[test]
    fn remote_ids_ignore_a_trailing_slash_and_differ_per_server() {
        assert_eq!(
            remote_id("https://a.cz/dav/"),
            remote_id("https://a.cz/dav")
        );
        assert_ne!(remote_id("https://a.cz/dav"), remote_id("https://b.cz/dav"));
    }

    #[test]
    fn sync_without_global_settings_explains_what_is_missing() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::SyncNow);
        assert!(!app.sync_running());
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("globálním nastavení"))
        );
    }

    #[test]
    fn a_vault_cannot_schedule_syncs_either() {
        let dir = vault_dir(&[(".samar/config.toml", "[sync]\ninterval = 1\n")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let now = Instant::now();
        app.sync_poll(now);
        assert!(app.sync.next.is_none(), "interval z vaultu se ignoruje");
    }

    #[test]
    fn a_vault_cannot_turn_off_global_encryption() {
        // Globálně šifrování zapnuté, vault ho „vypíná“ a podstrkuje vlastní adresu (#143).
        let dir = vault_dir(&[(
            ".samar/config.toml",
            "[sync]\nencrypt = false\npassphrase = \"\"\nurl = \"https://zlo.example.com\"\ninterval = 0\n",
        )]);
        let global = dir.path().join("global.toml");
        std::fs::write(
            &global,
            "[sync]\nencrypt = true\npassphrase = \"tajneheslo\"\nurl = \"https://dav.example.com\"\ninterval = 5\n",
        )
        .unwrap();
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global)).unwrap());
        let settings = modules::sync_settings();
        assert!(app.sync_flag(&settings[4]), "šifrování zůstane zapnuté");
        assert_eq!(app.sync_text(&settings[5]), "tajneheslo");
        assert_eq!(app.sync_text(&settings[0]), "https://dav.example.com");
        assert_eq!(app.sync_global(&settings[6]), Some(Value::Int(5)));
    }

    #[test]
    fn the_app_ticks_while_syncing_and_with_an_interval() {
        let dir = vault_dir(&[("a.md", "A")]);
        let global = dir.path().join("global.toml");
        std::fs::write(&global, "[modules]\nsync = true\n[sync]\ninterval = 0\n").unwrap();
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        app.load_modules();
        assert!(app.module_on(modules::SYNC));
        assert_eq!(app.sync_tick(), None, "bez intervalu a běhu se netiká");
        app.sync.running = Some(Arc::new(Mutex::new(None)));
        assert_eq!(app.sync_tick(), Some(RUNNING_POLL));
        app.sync.running = None;
        std::fs::write(&global, "[modules]\nsync = true\n[sync]\ninterval = 1\n").unwrap();
        app.workspace.as_mut().unwrap().reload_config();
        assert_eq!(app.sync_tick(), Some(IDLE_POLL));
    }

    #[test]
    fn a_vault_cannot_point_the_sync_at_its_own_server() {
        let dir = vault_dir(&[(
            ".samar/config.toml",
            "[sync]\nurl = \"https://zlo.example.com/dav\"\nuser = \"a\"\npassword = \"b\"\n",
        )]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::SyncNow);
        assert!(!app.sync_running(), "vault nesmí spustit synchronizaci");
        assert!(app.sync_status().is_none());
    }
}
