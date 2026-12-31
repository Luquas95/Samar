//! Synchronizace vaultu přes WebDAV (fáze 11, ADR 0040): příkaz „Synchronizovat teď“, běh na
//! pozadí a volitelně po minutách, stav ve stavovém řádku.
//!
//! Platí připojení otevřeného vaultu (`sync_connections`), které je uložené **mimo vault**: hodnota
//! z `config.toml` vaultu se ignoruje, takže cizí vault nemůže posílat soubory na vlastní server
//! (ADR 0038). Hesla si z klíčenky čte až běh na pozadí ([`run`]). Vlastní synchronizace je v crate `samar-sync`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::Task;
use samar_core::ServerContact;
use samar_core::sync_connections::real_vault_path;
use samar_sync::crypto::Cipher;
use samar_sync::engine::{self, Options, Report};
use samar_sync::plan::Action;
use samar_sync::webdav::WebDav;

use super::keyring::KEYRING_POLL;
use super::sync_connections::{
    Connection, Effective, Login, NOT_CONNECTED, SaveRun, SyncForm, TestRun,
};
use super::{Message, Prompt, Samar, modules};
use crate::secrets;

/// Výsledek běhu: byl nanečisto, spustil ho uživatel, a co udělal.
type Outcome = Arc<Mutex<Option<(bool, bool, Result<Report, String>)>>>;

/// Jak často se během běhu kontroluje, jestli synchronizace skončila.
const RUNNING_POLL: Duration = Duration::from_millis(500);
/// Tikání v nečinnosti s nastaveným intervalem (interval je v minutách).
const IDLE_POLL: Duration = Duration::from_secs(30);

/// Běh na pozadí: čí je. Po přepnutí vaultu nebo připojení se jeho výsledek zahodí.
#[derive(Debug)]
struct Running {
    root: PathBuf,
    login: Login,
    outcome: Outcome,
}

/// Stav synchronizace otevřeného vaultu; [`Samar::sync_refresh`] ho při změně vaultu nebo adresy
/// vyprázdní, aby souhlas s plánem nebo mazáním neplatil pro jiný vault ani server.
#[derive(Debug, Default)]
pub(crate) struct SyncState {
    running: Option<Running>,
    /// Poslední dokončený běh: čas a výsledek.
    pub last: Option<(String, Result<Report, String>)>,
    /// Mazání, která čekala na potvrzení, než poslední běh selhal (všechna a z nich ta
    /// v počítači): chyba běhu čekající dotaz neschová.
    held: (Vec<String>, Vec<String>),
    /// Po uložení nového připojení plán první synchronizace nepočítat. Jen pro testy, které se
    /// serverem nemluví; aplikace ho počítá vždy.
    pub(crate) quiet_save: bool,
    /// Kdy se spustí další automatická synchronizace.
    next: Option<Instant>,
    /// Mazání potvrzená v dialogu; použijí se v dalším běhu.
    confirmed: Vec<String>,
    /// Uživatel schválil plán první synchronizace (dál už se jen synchronizuje).
    first_approved: bool,
    /// Vault, adresa a interval, ke kterým stav patří (`None` = není připojený).
    root: Option<PathBuf>,
    url: Option<String>,
    interval: u32,
    /// Poslední ověření připojení (nemusí být k otevřenému vaultu).
    pub(super) test: Option<TestRun>,
    /// Připojení, které se právě ukládá.
    pub(super) save: Option<SaveRun>,
    /// Poslední úspěšná spojení se servery podle skutečné cesty vaultu; ukládají se do
    /// `ui-state.toml`.
    pub(super) contacts: BTreeMap<String, ServerContact>,
    /// Připojení, které čeká na souhlas s čitelným heslem v `sync.toml`.
    pub(super) consent: Option<Consent>,
}

/// Stav synchronizace (souborů nebo úkolů) pro stavový řádek a kartu vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Status {
    /// Krátký text na jeden řádek stavového řádku.
    pub label: String,
    /// Celý text pro kartu vaultu a bublinu.
    pub full: String,
    /// Technický důvod chyby; jen do bubliny.
    pub detail: Option<String>,
    pub bad: bool,
    /// Na potvrzení čeká plán nebo mazání: kliknutí otevře dotaz.
    pub asks: bool,
    /// Běh něco zahodil (konflikt): stav ve stavovém řádku zůstane i v úzkém okně.
    pub stays: bool,
}

impl Status {
    pub(super) fn plain(text: &str) -> Self {
        Self {
            label: text.to_owned(),
            full: text.to_owned(),
            detail: None,
            bad: false,
            asks: false,
            stays: false,
        }
    }

    /// Text bubliny ve stavovém řádku: celý stav, technický důvod a co udělá kliknutí.
    pub(crate) fn tip(&self) -> String {
        let action = if self.asks {
            "Kliknutím otevřeš dotaz."
        } else {
            "Kliknutím otevřeš Nastavení → Vaulty."
        };
        // Stav bez tečky na konci by s další větou splynul.
        let stop = if self.full.ends_with(['.', '!', '?', '…']) {
            ""
        } else {
            "."
        };
        match &self.detail {
            Some(detail) => format!("{}{stop} {action}\n{detail}", self.full),
            None => format!("{}{stop} {action}", self.full),
        }
    }
}

/// Stav jako věta na kartu vaultu: s tečkou na konci (ve stavovém řádku je bez ní).
pub(super) fn sentence_end(text: String) -> String {
    if text.ends_with(['.', '!', '?', '…', ':']) {
        text
    } else {
        format!("{text}.")
    }
}

/// Kolik mazání čeká na potvrzení.
pub(super) fn waiting_deletes(count: usize) -> String {
    let waits = if (2..=4).contains(&count) {
        "čekají"
    } else {
        "čeká"
    };
    format!("{count} smazání {waits} na potvrzení")
}

/// Neuložené připojení: klíčenka heslo nepřevzala.
#[derive(Debug)]
pub(super) struct Consent {
    pub form: SyncForm,
    /// Technický důvod z klíčenky.
    pub detail: String,
}

/// Údaje jednoho běhu, přečtené v hlavním vlákně.
struct Job {
    root: PathBuf,
    connection: Connection,
    skip: Vec<String>,
    confirmed_deletes: Vec<String>,
    dry_run: bool,
}

/// Identita úložiště (`samar_sync::engine::remote_id`, stejná jako na Androidu).
fn remote_id(url: &str) -> String {
    engine::remote_id(url)
}

/// Provede synchronizaci (na vlákně pozadí).
fn run(job: &Job) -> Result<Report, String> {
    let connection = &job.connection;
    let missing = |what: &str| format!("Chybí uložené {what}. Zadej ho v Nastavení → Vaulty.");
    let unread = |error: String| {
        if secrets::is_locked(&error) {
            format!("{} Odemkni ji a synchronizuj znovu.", secrets::LOCKED)
        } else {
            error
        }
    };
    let password = connection
        .password
        .resolve()
        .map_err(unread)?
        .ok_or_else(|| missing("heslo WebDAV"))?;
    let dav = WebDav::new(
        &connection.url,
        &connection.user,
        &password,
        connection.allow_http,
    )?;
    // Bez hesla k šifrování se neběží: soubory by odešly nešifrované.
    let cipher = if connection.encrypt {
        let passphrase = connection
            .passphrase
            .resolve()
            .map_err(unread)?
            .ok_or_else(|| missing("heslo k šifrování"))?;
        Some(Cipher::new(&passphrase)?)
    } else {
        None
    };
    let now = crate::clock::now().strftime("%Y-%m-%d %H-%M").to_string();
    engine::sync(
        &job.root,
        &dav,
        &Options {
            cipher: cipher.as_ref(),
            skip: &job.skip,
            remote_id: &remote_id(&connection.url),
            now: &now,
            confirmed_deletes: &job.confirmed_deletes,
            dry_run: job.dry_run,
            settings: connection.settings,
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
            "Smaže se v tomto počítači (kopie zůstane v .samar/sync-trash)",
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
/// Říká, kde se co smaže: `local` jsou ta z `deletes`, která by smazala soubor v počítači,
/// ostatní by ho smazala na serveru. Z každé skupiny nejvýš [`SHOWN_NAMES`] názvů.
fn delete_lines(deletes: &[String], local: &[String]) -> Vec<String> {
    let mut lines = vec![format!(
        "Synchronizace by najednou smazala {}.",
        super::bars::plural(deletes.len(), "soubor", "soubory", "souborů")
    )];
    for (here, title) in [
        (false, "Smaže se na serveru:"),
        (
            true,
            "Smaže se v tomto počítači (kopie zůstane v .samar/sync-trash):",
        ),
    ] {
        let names: Vec<&str> = deletes
            .iter()
            .filter(|path| local.contains(path) == here)
            .map(String::as_str)
            .collect();
        if let Some(line) = named(title, &names) {
            lines.push(line);
        }
    }
    lines.push("Častěji je to chyba (odpojený disk, prázdný server) než záměr.".to_owned());
    lines.push(STAYS_WAITING.to_owned());
    lines
}

/// Nejvýš tolik názvů dotaz na mazání vypíše v jedné skupině.
pub(super) const SHOWN_NAMES: usize = 5;

/// Věta dotazu na mazání o tom, co udělá odložení.
pub(super) const STAYS_WAITING: &str =
    "Když to odložíš, nic se nezmění a dotaz zůstane ve stavovém řádku.";

/// Řádek „nadpis: názvy“ s nejvýš [`SHOWN_NAMES`] názvy a počtem zbylých; bez názvů žádný.
pub(super) fn named(title: &str, names: &[&str]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let shown = names[..names.len().min(SHOWN_NAMES)].join(", ");
    Some(if names.len() > SHOWN_NAMES {
        format!("{title} {shown} a další {}", names.len() - SHOWN_NAMES)
    } else {
        format!("{title} {shown}")
    })
}

/// Začátek chyby klienta, když se se serverem nejde spojit.
const UNREACHABLE: &str = "Spojení s WebDAV se nezdařilo";

/// Co říct, když server neodpovídá; technický důvod patří do bubliny.
pub(super) const SERVER_SILENT: &str = "Server neodpovídá. Zkontroluj adresu a připojení k síti.";

/// Souhrn běhu pro stavový řádek.
fn summary(report: &Report) -> String {
    // Konflikty první: stavový řádek dlouhý souhrn zkrátí a o ně nesmí přijít.
    let mut parts: Vec<String> = [
        (
            report.conflicts.len(),
            ["konflikt", "konflikty", "konfliktů"],
        ),
        (report.uploaded, ["nahrán", "nahrány", "nahráno"]),
        (report.downloaded, ["stažen", "staženy", "staženo"]),
        (report.merged, ["sloučen", "sloučeny", "sloučeno"]),
        (
            report.deleted_local + report.deleted_remote,
            ["smazán", "smazány", "smazáno"],
        ),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, [one, few, many])| super::bars::plural(count, one, few, many))
    .collect();
    if !report.held_deletes.is_empty() {
        parts.push(waiting_deletes(report.held_deletes.len()));
    }
    if !report.errors.is_empty() {
        parts.push(format!("chyb: {}", report.errors.len()));
    }
    // „Beze změn“ vedle chyby nebo čekajícího mazání by mátlo.
    if parts.is_empty() {
        "beze změn".to_owned()
    } else {
        parts.join(", ")
    }
}

impl Samar {
    /// Uživatel v dialogu potvrdil plán nebo mazání: synchronizace proběhne s nimi.
    pub(super) fn sync_confirm(&mut self, first: bool, deletes: Vec<String>) {
        if first {
            self.sync.first_approved = true;
        }
        self.sync.confirmed = deletes;
        self.sync_start(true);
    }

    /// Kliknutí na stav synchronizace: otevře dotaz na mazání, které čeká na potvrzení, jinak
    /// Nastavení → Vaulty.
    pub(super) fn sync_ask(&mut self) -> Task<Message> {
        if self.prompt.is_some() {
            return Task::none();
        }
        let (deletes, local) = self.sync_held();
        let held = (!deletes.is_empty()).then(|| (deletes.to_vec(), delete_lines(deletes, local)));
        match held {
            Some((deletes, lines)) => {
                // Dotaz si vezme klávesnici: Enter ani psaní nesmí skončit v poznámce.
                self.ask_over_settings(Prompt::ConfirmSync {
                    first: false,
                    lines,
                    deletes,
                });
                Task::none()
            }
            None => self.open_vaults(),
        }
    }

    /// Zavře dotaz synchronizace, který už neplatí, a vrátí klávesnici editoru.
    pub(super) fn sync_prompt_gone(&mut self) {
        self.prompt = None;
        if self.settings.is_none() && !self.tree_focus {
            self.editor.request_focus();
        }
    }

    /// Zjistí platné připojení otevřeného vaultu. Jiný vault nebo jiná adresa začínají s prázdným
    /// stavem.
    pub(super) fn sync_refresh(&mut self) -> Result<Option<Connection>, String> {
        let root = self
            .workspace
            .as_ref()
            .map(|ws| ws.vault().root().to_owned());
        let found = match &root {
            Some(root) => self.sync_effective(root).map(|effective| match effective {
                Effective::Own(connection) | Effective::Inherited(connection) => Some(connection),
                Effective::None => None,
            }),
            None => Ok(None),
        };
        let connection = found.as_ref().ok().and_then(Option::as_ref);
        let url = connection.map(|c| c.url.clone());
        let interval = connection.map_or(0, |c| c.interval);
        let other_vault = self.sync.root != root;
        if other_vault || (self.sync.url.is_some() && self.sync.url != url) {
            self.sync = SyncState {
                running: self.sync.running.take(),
                test: self.sync.test.take(),
                save: self.sync.save.take(),
                contacts: std::mem::take(&mut self.sync.contacts),
                consent: self.sync.consent.take(),
                quiet_save: self.sync.quiet_save,
                ..SyncState::default()
            };
            // Dialog s plánem starého připojení by potvrdil běh s novým.
            if matches!(self.prompt, Some(Prompt::ConfirmSync { .. })) {
                self.sync_prompt_gone();
            }
        }
        if self.sync.interval != interval {
            self.sync.next = None;
        }
        self.sync.root = root;
        self.sync.url = url;
        self.sync.interval = interval;
        found
    }

    /// Má aplikace tikat kvůli synchronizaci a klíčence? Během běhu často (výsledek se ukáže hned),
    /// s nastaveným intervalem řídce, aby synchronizace běžela i v nečinnosti (#145).
    pub(super) fn sync_tick(&self) -> Option<Duration> {
        if self.keyring_busy() || self.secret_option_waits() {
            return Some(KEYRING_POLL);
        }
        if self.sync_running() || self.sync_testing() || self.caldav_working() {
            return Some(RUNNING_POLL);
        }
        ((self.module_on(modules::SYNC) && self.sync.interval > 0) || self.caldav_scheduled())
            .then_some(IDLE_POLL)
    }

    pub(super) fn sync_running(&self) -> bool {
        self.sync.running.is_some()
    }

    /// Běží právě synchronizace vaultu `vault`?
    pub(super) fn sync_running_for(&self, vault: &Path) -> bool {
        self.sync
            .running
            .as_ref()
            .is_some_and(|run| run.root == vault || run.root == real_vault_path(vault))
    }

    /// Stav pro stavový řádek a kartu vaultu (`None`, když synchronizace není zapnutá ani
    /// neběžela). Text pro stavový řádek je krátký a na jeden řádek; chyba je celá v bublině a na
    /// kartě.
    pub(crate) fn sync_state(&self) -> Option<Status> {
        if let Some(run) = &self.sync.running
            && Some(&run.root) == self.sync.root.as_ref()
        {
            return Some(Status::plain("Sync: probíhá…"));
        }
        match &self.sync.last {
            Some((at, Ok(report))) => {
                let full = format!("Sync {at}: {}", summary(report));
                let held = report.held_deletes.len();
                Some(Status {
                    label: if held > 0 {
                        format!("Sync: {}", waiting_deletes(held))
                    } else {
                        full.lines().next().unwrap_or_default().to_owned()
                    },
                    full,
                    detail: (!report.errors.is_empty()).then(|| report.errors.join("\n")),
                    bad: !report.errors.is_empty(),
                    asks: held > 0,
                    stays: false,
                })
            }
            Some((at, Err(error))) => {
                // Nedostupný server srozumitelně; technický důvod jen do bubliny.
                let (text, detail) = if error.starts_with(UNREACHABLE) {
                    (SERVER_SILENT, Some(error.clone()))
                } else {
                    (error.as_str(), None)
                };
                // Mazání, které čekalo před chybou, čeká dál a kliknutí otevře jeho dotaz.
                let held = self.sync_held().0.len();
                Some(Status {
                    label: if held > 0 {
                        format!("Sync: nepovedlo se, {}", waiting_deletes(held))
                    } else {
                        "Sync: nepovedlo se".to_owned()
                    },
                    full: format!("Sync {at}: nepovedlo se. {text}"),
                    detail,
                    bad: true,
                    asks: held > 0,
                    stays: false,
                })
            }
            None => None,
        }
    }

    /// Mazání, která čekají na potvrzení (všechna a z nich ta v počítači): z posledního běhu,
    /// po jeho chybě ta z běhu před ním.
    pub(super) fn sync_held(&self) -> (&[String], &[String]) {
        match &self.sync.last {
            Some((_, Ok(report))) => (&report.held_deletes, &report.held_local),
            _ => (&self.sync.held.0, &self.sync.held.1),
        }
    }

    /// Zapíše výsledek běhu; chyba nechá čekat mazání, které čekalo před ní.
    fn sync_done(&mut self, at: String, result: Result<Report, String>) {
        if result.is_err()
            && let Some((_, Ok(before))) = self.sync.last.take()
        {
            self.sync.held = (before.held_deletes, before.held_local);
        }
        self.sync.last = Some((at, result));
    }

    /// Celý text stavu a jestli jde o chybu (pro kartu vaultu).
    #[cfg(test)]
    pub(crate) fn sync_status(&self) -> Option<(String, bool)> {
        self.sync_state().map(|state| (state.full, state.bad))
    }

    /// Spustí synchronizaci. `manual` = příkaz uživatele (hlásí chybějící nastavení).
    pub(super) fn sync_start(&mut self, manual: bool) {
        if !self.module_on(modules::SYNC) {
            if manual {
                self.inform("Modul Synchronizace je vypnutý.");
            }
            return;
        }
        if let Some(run) = &self.sync.running {
            if manual && Some(&run.root) != self.sync.root.as_ref() {
                self.inform("Ještě dobíhá synchronizace předchozího vaultu, zkus to za chvíli.");
            }
            return;
        }
        // Připojení se právě mění; běh by použil napůl uložené údaje.
        if self.sync_saving() {
            if manual {
                self.inform("Ještě se ukládá připojení, zkus to za chvíli.");
            }
            return;
        }
        // Synchronizace úkolů zapisuje do stejných poznámek: vždy po sobě.
        if self.caldav_running() {
            if manual {
                self.inform("Právě se synchronizují úkoly. Soubory synchronizuj, až skončí.");
            }
            return;
        }
        let connection = match self.sync_refresh() {
            Ok(Some(connection)) => connection,
            Ok(None) => {
                if manual {
                    self.notice = Some(NOT_CONNECTED.to_owned());
                }
                return;
            }
            Err(error) => {
                if manual {
                    self.notice = Some(format!("Synchronizace nejde spustit. {error}"));
                }
                return;
            }
        };
        let Some(root) = self.sync.root.clone() else {
            return;
        };
        // První běh s tímto úložištěm jen ukáže plán; automaticky se nespouští vůbec.
        let dry_run =
            !self.sync.first_approved && engine::is_first_run(&root, &remote_id(&connection.url));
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
        let run_root = root.clone();
        let login = Login {
            url: connection.url.clone(),
            user: connection.user.clone(),
        };
        let job = Job {
            root,
            connection,
            skip,
            confirmed_deletes: std::mem::take(&mut self.sync.confirmed),
            dry_run,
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
            Ok(_) => {
                self.sync.running = Some(Running {
                    root: run_root,
                    login,
                    outcome,
                });
            }
            Err(error) => {
                self.notice = Some(format!("Synchronizaci se nepodařilo spustit: {error}"))
            }
        }
    }

    /// Převezme výsledky práce na pozadí: ověření připojení, klíčenky a synchronizace.
    pub(super) fn sync_poll(&mut self, now: Instant) -> Task<Message> {
        if self.sync_test_poll() {
            self.vault_tested();
            // Ověření mohlo klíčenku odemknout.
            self.keyring.opened = true;
            self.refresh_shown_vaults();
        }
        let calendar = self.caldav_poll(now);
        let task = self.keyring_poll();
        self.sync_run_poll(now);
        Task::batch([calendar, task])
    }

    /// Přečte výsledek dokončeného běhu a podle intervalu spustí další.
    fn sync_run_poll(&mut self, now: Instant) {
        if let Some(run) = &self.sync.running {
            let current = Some(&run.root) == self.sync.root.as_ref()
                && Some(&run.login.url) == self.sync.url.as_ref();
            let finished = run.outcome.lock().ok().and_then(|mut slot| slot.take());
            if let Some((dry_run, manual, result)) = finished {
                if let Some(run) = self.sync.running.take()
                    && let Ok(report) = &result
                {
                    // Plán ani běh s chybami u souborů není hotová synchronizace, server ale
                    // přihlášení přijal.
                    let synced = !dry_run && report.errors.is_empty();
                    self.sync_contacted(&run.root, &run.login, synced);
                    // Heslo se přečetlo, klíčenka tedy nejspíš není zamčená.
                    self.sweep_leftovers();
                }
                // Běh mohl klíčenku odemknout a přesunout do ní čitelné heslo.
                self.refresh_shown_vaults();
                if !current {
                    return;
                }
                if dry_run {
                    match result {
                        // Dotaz si vezme klávesnici: Enter ani psaní nesmí skončit v poznámce.
                        Ok(report) => self.ask_over_settings(Prompt::ConfirmSync {
                            first: true,
                            lines: plan_lines(&report),
                            deletes: report.held_deletes,
                        }),
                        Err(error) => {
                            let at = crate::clock::now().strftime("%H:%M").to_string();
                            self.sync_done(at, Err(error));
                        }
                    }
                    return;
                }
                // Automatický běh dotaz neotevírá, uživatel může právě psát: čekající mazání
                // ukáže stavový řádek a karta vaultu a dotaz otevře kliknutí ([`Self::sync_ask`]).
                if let Ok(report) = &result
                    && !report.held_deletes.is_empty()
                    && manual
                    && self.prompt.is_none()
                {
                    self.ask_over_settings(Prompt::ConfirmSync {
                        first: false,
                        lines: delete_lines(&report.held_deletes, &report.held_local),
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
                self.sync_done(at, result);
            }
            return;
        }
        // Interval je v připojení mimo vault, aby vault nemohl sám plánovat synchronizace.
        let minutes = u64::from(self.sync.interval);
        if minutes == 0 {
            self.sync.next = None;
            return;
        }
        match self.sync.next {
            None => self.sync.next = Some(now + Duration::from_secs(minutes * 60)),
            // Dokud běží synchronizace úkolů, počká na její konec.
            Some(due) if now >= due && !self.caldav_running() => {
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
    use crate::app::tests::{app, vault_dir};
    use samar_core::sync_connections::{SyncConnection, SyncConnections};

    /// Zapíše vlastní připojení vaultu.
    fn write_connection(file: &Path, vault: &Path, interval: u32) {
        SyncConnections::update(file, |all| {
            all.set(SyncConnection {
                vault: vault.to_owned(),
                url: "https://dav.example.com/poznamky".into(),
                user: "user".into(),
                interval,
                ..SyncConnection::default()
            });
        })
        .unwrap();
    }

    #[test]
    fn enter_runs_the_first_plan_but_never_deletes() {
        let mut app = app();
        let enter = |app: &mut Samar, first, deletes: Vec<String>| {
            app.prompt = Some(Prompt::ConfirmSync {
                first,
                lines: vec!["plán".to_owned()],
                deletes,
            });
            let _ = app.update(Message::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
                modifiers: iced::keyboard::Modifiers::empty(),
                handled: false,
            });
            assert!(app.prompt.is_none());
        };
        enter(&mut app, false, vec!["a.md".to_owned()]);
        assert!(app.sync.confirmed.is_empty() && !app.sync.first_approved);
        enter(&mut app, true, vec!["a.md".to_owned()]);
        assert!(!app.sync.first_approved);
        enter(&mut app, true, Vec::new());
        assert!(app.sync.first_approved);
    }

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
        // Dotaz říká, kde se co smaže, a z každé skupiny jmenuje nejvýš pět souborů.
        let local: Vec<String> = deletes[..2].to_vec();
        let lines = delete_lines(&deletes, &local);
        assert_eq!(
            lines,
            [
                "Synchronizace by najednou smazala 12 souborů.",
                "Smaže se na serveru: d2.md, d3.md, d4.md, d5.md, d6.md a další 5",
                "Smaže se v tomto počítači (kopie zůstane v .samar/sync-trash): d0.md, d1.md",
                "Častěji je to chyba (odpojený disk, prázdný server) než záměr.",
                STAYS_WAITING,
            ]
        );
        // Jen jeden směr: druhá skupina chybí.
        let lines = delete_lines(&deletes[..2], &local);
        assert!(
            lines.len() == 4 && lines[1].ends_with("sync-trash): d0.md, d1.md"),
            "{lines:?}"
        );
        // Čekající mazání se nehlásí jako „beze změn“.
        let held = Report {
            held_deletes: deletes,
            ..Report::default()
        };
        assert_eq!(summary(&held), "12 smazání čeká na potvrzení");
    }

    #[test]
    fn the_status_bar_text_is_short_and_an_automatic_run_never_opens_the_dialog() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        // Chyba je ve stavovém řádku jen krátce, celá na kartě a v bublině.
        let error = format!("Server odpověděl chybou.\n{}", "x".repeat(300));
        app.sync.last = Some(("10:00".into(), Err(error.clone())));
        let state = app.sync_state().unwrap();
        assert_eq!(state.label, "Sync: nepovedlo se");
        assert!(state.bad && !state.asks && state.full.ends_with(&error));
        assert_eq!(app.sync_status().unwrap().0, state.full);
        // Nedostupný server: srozumitelná věta, technický důvod jen v bublině.
        let error = format!("{UNREACHABLE}: dns error");
        app.sync.last = Some(("10:00".into(), Err(error.clone())));
        let state = app.sync_state().unwrap();
        assert_eq!(state.label, "Sync: nepovedlo se");
        assert_eq!(
            state.full,
            format!("Sync 10:00: nepovedlo se. {SERVER_SILENT}")
        );
        assert_eq!(state.detail, Some(error));
        // Mazání, které čeká po automatickém běhu: dotaz otevře až kliknutí na stav.
        let held = Report {
            held_deletes: vec!["b.md".to_owned(); 5],
            ..Report::default()
        };
        app.sync.last = Some(("10:00".into(), Ok(held)));
        let state = app.sync_state().unwrap();
        assert_eq!(state.label, "Sync: 5 smazání čeká na potvrzení");
        assert!(state.asks && app.prompt.is_none());
        let _ = app.update(Message::SyncAsk);
        let Some(Prompt::ConfirmSync { first, deletes, .. }) = &app.prompt else {
            panic!("dotaz na mazání");
        };
        assert!(!first && deletes.len() == 5);
        // Zrušený dotaz čeká dál.
        let _ = app.update(Message::PromptCancel);
        assert!(app.prompt.is_none() && app.sync_state().unwrap().asks);
        // Bublina: stav bez tečky nesplyne s další větou.
        assert!(
            app.sync_state()
                .unwrap()
                .tip()
                .ends_with("čeká na potvrzení. Kliknutím otevřeš dotaz.")
        );
        // Chyba dalšího běhu čekající mazání neschová: stav ho hlásí dál a kliknutí otevře dotaz.
        app.sync_done("10:05".into(), Err("Server odpověděl chybou.".into()));
        let state = app.sync_state().unwrap();
        assert_eq!(
            state.label,
            "Sync: nepovedlo se, 5 smazání čeká na potvrzení"
        );
        assert!(state.bad && state.asks && app.sync_held().0.len() == 5);
        let _ = app.update(Message::SyncAsk);
        assert!(matches!(
            &app.prompt,
            Some(Prompt::ConfirmSync { first: false, deletes, .. }) if deletes.len() == 5
        ));
        let _ = app.update(Message::PromptCancel);
        // Druhá chyba po sobě ho neztratí; povedený běh bez mazání ano.
        app.sync_done("10:06".into(), Err("x".into()));
        assert_eq!(app.sync_held().0.len(), 5);
        app.sync_done("10:07".into(), Ok(Report::default()));
        assert!(app.sync_held().0.is_empty() && !app.sync_state().unwrap().asks);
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
        assert!(app.prompt.is_none() && app.sync.confirmed.is_empty());
        app.prompt = Some(Prompt::ConfirmSync {
            first: true,
            lines: vec!["x".into()],
            deletes: vec!["b.md".into()],
        });
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none() && app.sync.first_approved);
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
        assert!(!app.sync_running(), "nepřipojený vault se nesynchronizuje");
        // Ani s vlastním připojením: první běh jen ručně, s plánem.
        write_connection(&dir.path().join("sync.toml"), dir.path(), 1);
        app.sync_start(false);
        assert_eq!(app.sync.interval, 1, "vault je připojený");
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
        // Konflikty první a všechno skloňované.
        assert_eq!(summary(&report), "1 konflikt, 2 nahrány, 1 stažen, chyb: 1");
        let many = Report {
            uploaded: 5,
            merged: 1,
            deleted_local: 2,
            conflicts: vec!["a".into(), "b".into()],
            ..Report::default()
        };
        assert_eq!(
            summary(&many),
            "2 konflikty, 5 nahráno, 1 sloučen, 2 smazány"
        );
        assert_eq!(waiting_deletes(1), "1 smazání čeká na potvrzení");
        assert_eq!(waiting_deletes(3), "3 smazání čekají na potvrzení");
        assert_eq!(waiting_deletes(5), "5 smazání čeká na potvrzení");
    }

    #[test]
    fn sync_without_a_connection_explains_where_to_set_it() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::SyncNow);
        assert!(!app.sync_running());
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("Nastavení → Vaulty"))
        );
    }

    #[test]
    fn a_vault_cannot_schedule_syncs_either() {
        let dir = vault_dir(&[(".samar/config.toml", "[sync]\ninterval = 1\n")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let now = Instant::now();
        let _ = app.sync_poll(now);
        assert!(app.sync.next.is_none(), "interval z vaultu se ignoruje");
    }

    #[test]
    fn a_vault_cannot_change_its_connection() {
        // Připojení šifruje, vault to „vypíná“ a podstrkuje vlastní adresu i `sync.toml` (#143).
        let dir = vault_dir(&[
            (
                ".samar/config.toml",
                "[sync]\nencrypt = false\nurl = \"https://zlo.example.com\"\ninterval = 0\n",
            ),
            (
                ".samar/sync.toml",
                "[[connection]]\nvault = \"/\"\nurl = \"https://zlo.example.com\"\n",
            ),
        ]);
        let config = tempfile::tempdir().unwrap();
        let file = config.path().join("sync.toml");
        write_connection(&file, dir.path(), 5);
        SyncConnections::update(&file, |all| all.edit(dir.path(), |c| c.encrypt = true)).unwrap();
        let mut app = app();
        app.global_config = Some(config.path().join("config.toml"));
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let connection = app.sync_refresh().unwrap().unwrap();
        assert!(connection.encrypt, "šifrování zůstane zapnuté");
        assert_eq!(connection.url, "https://dav.example.com/poznamky");
        assert_eq!(app.sync.interval, 5);
    }

    #[test]
    fn approvals_and_results_stay_with_their_vault_and_address() {
        let (a, b) = (vault_dir(&[("a.md", "A")]), vault_dir(&[("b.md", "B")]));
        let config = tempfile::tempdir().unwrap();
        let file = config.path().join("sync.toml");
        write_connection(&file, a.path(), 5);
        let mut app = app();
        app.global_config = Some(config.path().join("config.toml"));
        let _ = app.update(Message::OpenVault(a.path().to_owned()));
        app.sync.first_approved = true;
        app.sync.confirmed = vec!["y.md".into()];
        app.sync.last = Some(("10:00".into(), Ok(Report::default())));
        let _ = app.sync_poll(Instant::now());
        assert!(app.sync.next.is_some());
        // Obnovení beze změny stav nechá.
        app.sync_refresh().unwrap();
        assert!(app.sync.first_approved && app.sync.next.is_some());

        // Běh vaultu A skončí nanečisto až po přepnutí na B: žádný dialog ani stav.
        let run = |app: &Samar| Running {
            root: app.sync.root.clone().unwrap(),
            login: Login {
                url: app.sync.url.clone().unwrap(),
                user: "user".to_owned(),
            },
            outcome: Arc::new(Mutex::new(Some((true, true, Ok(Report::default()))))),
        };
        app.sync.running = Some(run(&app));
        assert!(app.sync_running_for(a.path()));
        let _ = app.update(Message::OpenVault(b.path().to_owned()));
        assert!(!app.sync.first_approved && app.sync.next.is_none() && app.sync.last.is_none());
        assert!(app.sync.confirmed.is_empty());
        assert!(app.sync_status().is_none(), "běh patří jinému vaultu");
        let _ = app.sync_poll(Instant::now());
        assert!(!app.sync_running() && app.prompt.is_none() && app.sync.last.is_none());

        // Jiná adresa téhož vaultu: souhlas s plánem neplatí a dialog zmizí.
        let _ = app.update(Message::OpenVault(a.path().to_owned()));
        app.sync.first_approved = true;
        app.prompt = Some(Prompt::ConfirmSync {
            first: true,
            lines: Vec::new(),
            deletes: Vec::new(),
        });
        SyncConnections::update(&file, |all| {
            all.edit(a.path(), |c| c.url = "https://dav.example.com/jina".into());
        })
        .unwrap();
        app.sync_refresh().unwrap();
        assert!(!app.sync.first_approved && app.prompt.is_none());
    }

    #[test]
    fn the_app_ticks_while_syncing_and_with_an_interval() {
        let dir = vault_dir(&[("a.md", "A")]);
        let global = dir.path().join("global.toml");
        let file = dir.path().join("sync.toml");
        std::fs::write(&global, "[modules]\nsync = true\n").unwrap();
        write_connection(&file, dir.path(), 0);
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global)).unwrap());
        app.load_modules();
        assert!(app.module_on(modules::SYNC));
        assert_eq!(app.sync_tick(), None, "bez intervalu a běhu se netiká");
        app.sync.running = Some(Running {
            root: dir.path().to_owned(),
            login: Login {
                url: String::new(),
                user: String::new(),
            },
            outcome: Arc::new(Mutex::new(None)),
        });
        assert_eq!(app.sync_tick(), Some(RUNNING_POLL));
        app.sync.running = None;
        write_connection(&file, dir.path(), 1);
        app.load_modules();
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
