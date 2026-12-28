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
use samar_sync::plan::Action;
use samar_sync::webdav::WebDav;

use super::{Prompt, Samar, modules};

/// Výsledek běhu: byl nanečisto, spustil ho uživatel, a co udělal.
type Outcome = Arc<Mutex<Option<(bool, bool, Result<Report, String>)>>>;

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
    /// Mazání potvrzená v dialogu; použijí se v dalším běhu.
    confirmed: Vec<String>,
    /// Uživatel schválil plán první synchronizace (dál už se jen synchronizuje).
    first_approved: bool,
    /// Mazání, která uživatel odmítl: automatický běh se na ně znovu neptá.
    declined: Vec<String>,
}

/// Heslo: z globálního `config.toml` (starší nastavení), jinak z klíčenky.
#[derive(Debug)]
enum Secret {
    Plain(String),
    Keyring(&'static str),
}

/// Údaje jednoho běhu, přečtené v hlavním vlákně.
struct Job {
    root: std::path::PathBuf,
    url: String,
    user: String,
    password: Secret,
    allow_http: bool,
    passphrase: Option<Secret>,
    skip: Vec<String>,
    /// Globální `config.toml`: heslo z něj se přesune do klíčenky.
    global: Option<std::path::PathBuf>,
    confirmed_deletes: Vec<String>,
    dry_run: bool,
    /// Přenášet i nastavení vaultu (`sync.settings`).
    settings: bool,
}

/// Heslo pro běh. Heslo v `config.toml` se přesune do klíčenky (a ze souboru zmizí), pokud
/// klíčenka je; bez klíčenky se použije jako dřív.
fn resolve(secret: &Secret, key: &'static str, global: Option<&std::path::Path>) -> String {
    match secret {
        Secret::Plain(text) => {
            if let Some(file) = global
                && !text.is_empty()
                && crate::secrets::store(key, key, text).is_ok()
            {
                let _ = samar_core::settings::write_value(file, key, None);
            }
            text.clone()
        }
        Secret::Keyring(key) => crate::secrets::lookup(key)
            .ok()
            .flatten()
            .unwrap_or_default(),
    }
}

/// Identita úložiště (`samar_sync::engine::remote_id`, stejná jako na Androidu).
fn remote_id(url: &str) -> String {
    engine::remote_id(url)
}

/// Provede synchronizaci (na vlákně pozadí).
fn run(job: &Job) -> Result<Report, String> {
    let global = job.global.as_deref();
    let password = resolve(&job.password, "sync.password", global);
    let dav = WebDav::new(&job.url, &job.user, &password, job.allow_http)?;
    let passphrase = job
        .passphrase
        .as_ref()
        .map(|secret| resolve(secret, "sync.passphrase", global));
    let cipher = passphrase.as_deref().map(Cipher::new).transpose()?;
    let now = crate::clock::now().strftime("%Y-%m-%d %H-%M").to_string();
    engine::sync(
        &job.root,
        &dav,
        &Options {
            cipher: cipher.as_ref(),
            skip: &job.skip,
            remote_id: &remote_id(&job.url),
            now: &now,
            confirmed_deletes: &job.confirmed_deletes,
            dry_run: job.dry_run,
            settings: job.settings,
        },
    )
}

/// Řádky plánu pro dialog: po skupinách, z každé nejvýš pár cest.
fn plan_lines(report: &Report) -> Vec<String> {
    const SHOWN: usize = 6;
    type Belongs = fn(&Action) -> bool;
    let groups: [(&str, Belongs); 5] = [
        ("Nahraje se na server", |a| matches!(a, Action::Upload(_))),
        ("Stáhne se", |a| matches!(a, Action::Download(_))),
        ("Porovná nebo sloučí se", |a| {
            matches!(a, Action::Merge(_) | Action::Compare(_))
        }),
        ("Smaže se na serveru", |a| {
            matches!(a, Action::DeleteRemote(_))
        }),
        (
            "Smaže se v zařízení (kopie do .samar/sync-trash)",
            |a| matches!(a, Action::DeleteLocal(_)),
        ),
    ];
    let mut lines = Vec::new();
    for (title, belongs) in groups {
        let paths: Vec<&str> = report
            .plan
            .iter()
            .filter(|a| belongs(a))
            .map(Action::path)
            .collect();
        if paths.is_empty() {
            continue;
        }
        let mut line = format!(
            "{title} ({}): {}",
            paths.len(),
            paths[..paths.len().min(SHOWN)].join(", ")
        );
        if paths.len() > SHOWN {
            line.push_str(&format!(" a dalších {}", paths.len() - SHOWN));
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push("Vault i server jsou stejné, nic se nepřenese.".to_owned());
    }
    lines
}

/// Řádky pro dialog s mazáním, které čeká na potvrzení.
fn delete_lines(deletes: &[String]) -> Vec<String> {
    const SHOWN: usize = 10;
    let mut lines = vec![format!(
        "Synchronizace by smazala {} souborů najednou (na serveru nebo v zařízení). \
         Častěji je to chyba (odpojený disk, prázdný server) než záměr.",
        deletes.len()
    )];
    lines.push(deletes[..deletes.len().min(SHOWN)].join(", "));
    if deletes.len() > SHOWN {
        lines.push(format!("a dalších {}", deletes.len() - SHOWN));
    }
    lines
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
    let base = if report.held_deletes.is_empty() {
        base
    } else {
        format!(
            "{base}, {} smazání čeká na potvrzení",
            report.held_deletes.len()
        )
    };
    if report.errors.is_empty() {
        base
    } else {
        format!("{base}, chyb: {}", report.errors.len())
    }
}

impl Samar {
    /// Uživatel v dialogu potvrdil plán nebo mazání: synchronizace proběhne s nimi.
    pub(super) fn sync_confirm(&mut self, first: bool, deletes: Vec<String>) {
        if first {
            self.sync.first_approved = true;
        }
        self.sync.declined.clear();
        self.sync.confirmed = deletes;
        self.sync_start(true);
    }

    /// Uživatel dialog zavřel: odmítnutá mazání se automaticky znovu nenabízejí.
    pub(super) fn sync_decline(&mut self, deletes: Vec<String>) {
        self.sync.declined = deletes;
    }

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
                self.inform("Modul Synchronizace je vypnutý.");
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
        let secret = |text: String, key| {
            if text.is_empty() {
                Secret::Keyring(key)
            } else {
                Secret::Plain(text)
            }
        };
        let password = secret(password, "sync.password");
        let passphrase = self
            .sync_flag(&settings[4])
            .then(|| secret(self.sync_text(&settings[5]), "sync.passphrase"));
        let Some(root) = self
            .workspace
            .as_ref()
            .map(|ws| ws.vault().root().to_owned())
        else {
            return;
        };
        // První běh s tímto úložištěm jen ukáže plán; automaticky se nespouští vůbec.
        let dry_run = !self.sync.first_approved && engine::is_first_run(&root, &remote_id(&url));
        if dry_run && !manual {
            return;
        }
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
            root,
            url,
            user,
            password,
            allow_http: self.sync_flag(&settings[3]),
            passphrase,
            skip,
            global: workspace.config_files().0.map(ToOwned::to_owned),
            confirmed_deletes: std::mem::take(&mut self.sync.confirmed),
            dry_run,
            // Výchozí je zapnuto; vypíná jen výslovné „ne“ v globálním nastavení.
            settings: self.sync_global(&settings[7]) != Some(Value::Bool(false)),
        };
        let outcome: Outcome = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&outcome);
        let spawned = std::thread::Builder::new()
            .name("samar-sync".to_owned())
            .spawn(move || {
                let result = run(&job);
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some((job.dry_run, manual, result));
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
            if let Some((dry_run, manual, result)) = finished {
                self.sync.running = None;
                if dry_run {
                    match result {
                        Ok(report) => {
                            self.notice = None;
                            self.prompt = Some(Prompt::ConfirmSync {
                                first: true,
                                lines: plan_lines(&report),
                                deletes: report.held_deletes,
                            });
                        }
                        Err(error) => {
                            let at = crate::clock::now().strftime("%H:%M").to_string();
                            self.sync.last = Some((at, Err(error)));
                        }
                    }
                    return;
                }
                if let Ok(report) = &result
                    && !report.held_deletes.is_empty()
                    && (manual || report.held_deletes != self.sync.declined)
                    && self.prompt.is_none()
                {
                    self.notice = None;
                    self.prompt = Some(Prompt::ConfirmSync {
                        first: false,
                        lines: delete_lines(&report.held_deletes),
                        deletes: report.held_deletes.clone(),
                    });
                }
                let at = crate::clock::now().strftime("%H:%M").to_string();
                if let Some(workspace) = &mut self.workspace {
                    workspace.refresh_tree();
                }
                // Stažené nastavení vaultu (config.toml, záložky, vzhled stromu…) platí hned.
                if result.as_ref().is_ok_and(|r| r.changes() > 0) {
                    if let Some(workspace) = &mut self.workspace {
                        workspace.reload_synced_settings();
                    }
                    self.reload_config();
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
    fn plans_and_held_deletions_are_described_for_the_dialog() {
        let report = Report {
            plan: (0..8)
                .map(|i| Action::Upload(format!("n{i}.md")))
                .chain([
                    Action::Download("z.md".into()),
                    Action::DeleteRemote("x.md".into()),
                ])
                .collect(),
            ..Report::default()
        };
        let lines = plan_lines(&report);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(
            lines[0].starts_with("Nahraje se na server (8): n0.md")
                && lines[0].ends_with("a dalších 2")
        );
        assert_eq!(lines[1], "Stáhne se (1): z.md");
        assert_eq!(lines[2], "Smaže se na serveru (1): x.md");
        assert_eq!(plan_lines(&Report::default()).len(), 1);
        let deletes: Vec<String> = (0..12).map(|i| format!("d{i}.md")).collect();
        let lines = delete_lines(&deletes);
        assert!(
            lines[0].contains("12 souborů") && lines[2] == "a dalších 2",
            "{lines:?}"
        );
        let held = Report {
            held_deletes: deletes,
            ..Report::default()
        };
        assert_eq!(summary(&held), "beze změn, 12 smazání čeká na potvrzení");
    }

    #[test]
    fn the_dialog_confirms_or_declines_deletions() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.prompt = Some(Prompt::ConfirmSync {
            first: false,
            lines: vec!["x".into()],
            deletes: vec!["b.md".into()],
        });
        let _ = app.update(Message::PromptCancel);
        assert_eq!(app.sync.declined, vec!["b.md".to_owned()]);
        app.prompt = Some(Prompt::ConfirmSync {
            first: true,
            lines: vec!["x".into()],
            deletes: vec!["b.md".into()],
        });
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none() && app.sync.first_approved);
        assert!(app.sync.declined.is_empty());
        // Bez nastavení se nespustí; potvrzení počká na další běh.
        assert_eq!(app.sync.confirmed, vec!["b.md".to_owned()]);
    }

    #[test]
    fn an_automatic_run_never_starts_the_first_sync() {
        let dir = vault_dir(&[("a.md", "A")]);
        let global = dir.path().join("global.toml");
        std::fs::write(
            &global,
            "[modules]\nsync = true\n[sync]\nurl = \"https://dav.example.com/v\"\ninterval = 1\n",
        )
        .unwrap();
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global)).unwrap());
        app.load_modules();
        app.sync_start(false);
        assert!(!app.sync_running(), "první běh jen ručně, s plánem");
    }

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
