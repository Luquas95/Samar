//! Úkoly v kalendáři (modul `caldav`): synchronizace úkolů s termínem s kolekcí CalDAV.
//!
//! Připojení vaultu je v `sync.toml` vedle globálního `config.toml` (tabulka `[[caldav]]`), heslo
//! v klíčence pod klíčem vaultu, nikdy ve vaultu samotném. Běh je na pozadí a nikdy souběžně se
//! synchronizací souborů: oba zapisují do stejných poznámek. Vlastní synchronizace je v crate
//! `samar-sync`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::Task;
use jiff::civil::{Date, DateTime};
use samar_core::history::HistorySettings;
use samar_core::settings::Value;
use samar_core::sync_connections::{
    CalDavConnection, MAX_SYNC_INTERVAL, SyncConnections, real_vault_path, same_server,
};
use samar_core::{Period, PeriodicNotes, Vault, plural};
use samar_md::{TaskStatuses, ToggleOptions};
use samar_sync::caldav::Item;
use samar_sync::caldav::client::{CalDav, Calendar, Check, Collection};
use samar_sync::caldav::sync::{self as engine, Options, Report};

use super::keyring::{Background, SecretState};
use super::keyring_cleanup::keyring_gate;
use super::sync_connections::{FormError, FormField, SaveError};
use super::{Message, Prompt, Samar, modules};
use crate::secrets;

/// Základ klíče hesla v klíčence (`caldav.password@<otisk cesty vaultu>`).
pub(crate) const PASSWORD: &str = "caldav.password";

/// Stav synchronizace úkolů ve vaultu.
const STATE_FILE: &str = ".samar/caldav-state.json";

/// Poznámka pro nové úkoly, když volba `caldav.inbox` nejde použít.
const DEFAULT_INBOX: &str = "Přijaté úkoly";

/// Hláška, když vault nemá připojený kalendář.
const NOT_CONNECTED: &str =
    "Tento vault nemá připojený kalendář pro úkoly. Připojíš ho v Nastavení → Vaulty.";

const ASK_PASSWORD: &str = "Zadej heslo.";

const HTTP_REFUSED: &str = "Adresa začíná http://, heslo i úkoly by šly bez šifrování. Použij https://, nebo nešifrované spojení povol.";

/// Formulář připojení kalendáře. Prázdné (`None`) heslo znamená „nech uložené“.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct CalendarForm {
    pub url: String,
    pub user: String,
    pub password: Option<String>,
    pub allow_http: bool,
    /// Minuty; 0 = jen ručně.
    pub interval: u32,
}

/// Heslo se nevypisuje ani v ladicím výstupu (formulář může být součástí zprávy).
impl std::fmt::Debug for CalendarForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalendarForm")
            .field("url", &self.url)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Co se o připojeném kalendáři ukazuje; heslo tu není, jen jestli je uložené.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CalendarInfo {
    pub url: String,
    pub user: String,
    pub allow_http: bool,
    pub interval: u32,
    pub password: SecretState,
}

impl From<&CalendarInfo> for CalendarForm {
    fn from(info: &CalendarInfo) -> Self {
        Self {
            url: info.url.clone(),
            user: info.user.clone(),
            password: None,
            allow_http: info.allow_http,
            interval: info.interval,
        }
    }
}

/// Co se na serveru zkouší.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeKind {
    /// Ověření adresy a přihlášení.
    Test,
    /// Hledání kalendářů pro úkoly.
    Find,
}

/// Výsledek zkoušky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProbeResult {
    Tested(&'static str),
    Found(Vec<Collection>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProbeState {
    Running(ProbeKind),
    Done(Result<ProbeResult, FormError>),
}

/// Poslední ověření připojení nebo hledání kalendářů.
#[derive(Debug)]
pub(super) struct ProbeRun {
    vault: PathBuf,
    state: ProbeState,
    run: Option<Background<Result<ProbeResult, FormError>>>,
}

/// Ukládání připojení na pozadí: klíčenka může čekat na odemčení.
#[derive(Debug)]
pub(super) struct SaveRun {
    vault: PathBuf,
    form: CalendarForm,
    run: Background<Result<Stored, SaveError>>,
}

/// Uložené připojení.
#[derive(Debug)]
struct Stored {
    vault: PathBuf,
    /// Soubor, ve kterém zůstalo čitelné heslo.
    plain: Option<PathBuf>,
    /// Klíč, pod který se zapsalo nové heslo.
    written: Option<String>,
    /// Klíč starého hesla, který klíčenka nesmazala, a proč.
    left: Option<(String, String)>,
}

/// Dokončené ukládání: `Ok` nese potvrzení pro uživatele.
#[derive(Debug)]
pub(super) struct SaveDone {
    pub vault: PathBuf,
    pub form: CalendarForm,
    pub result: Result<String, SaveError>,
}

/// Neuložené připojení: klíčenka heslo nepřevzala a čeká se na souhlas s čitelným heslem.
#[derive(Debug)]
pub(super) struct Consent {
    pub form: CalendarForm,
    /// Technický důvod z klíčenky.
    pub detail: String,
}

/// Odpojení kalendáře: z klíčenky se na pozadí maže heslo.
#[derive(Debug)]
struct Disconnect {
    /// Cesta tak, jak ji ukazuje karta.
    vault: PathBuf,
    /// Klíče obou míst vaultu v klíčence.
    keys: Vec<String>,
    /// Heslo v klíčence opravdu mělo být; jinak o neúspěchu není co říct.
    expected: bool,
    run: Background<Result<(), String>>,
}

/// Výsledek běhu: byl nanečisto, spustil ho uživatel, a co udělal.
type Outcome = (bool, bool, Result<Report, String>);

/// Běh na pozadí: čí je. Po přepnutí vaultu nebo kalendáře se jeho výsledek zahodí.
#[derive(Debug)]
struct Running {
    root: PathBuf,
    url: String,
    run: Background<Outcome>,
}

/// Stav synchronizace úkolů otevřeného vaultu; [`Samar::caldav_refresh`] ho při změně vaultu
/// nebo adresy vyprázdní, aby souhlas s plánem nebo mazáním neplatil pro jiný vault ani kalendář.
#[derive(Debug, Default)]
pub(crate) struct CalDavState {
    running: Option<Running>,
    /// Poslední dokončený běh: čas a výsledek.
    last: Option<(String, Result<Report, String>)>,
    /// Kdy se spustí další automatická synchronizace.
    next: Option<Instant>,
    /// Mazání potvrzená v dialogu; použijí se v dalším běhu.
    confirmed: Vec<String>,
    /// Uživatel schválil plán první synchronizace (dál už se jen synchronizuje).
    first_approved: bool,
    /// Plán první synchronizace je spočítaný a čeká na potvrzení.
    plan_waiting: bool,
    /// Mazání, která uživatel odmítl: automatický běh se na ně znovu neptá.
    declined: Vec<String>,
    /// Vault, adresa a interval, ke kterým stav patří (`None` = není připojený).
    root: Option<PathBuf>,
    url: Option<String>,
    interval: u32,
    probe: Option<ProbeRun>,
    save: Option<SaveRun>,
    pub(super) consent: Option<Consent>,
    disconnects: Vec<Disconnect>,
}

/// Dotaz, který má běh uživateli položit.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Question {
    /// Plán první synchronizace (jinak mazání, které čeká na potvrzení).
    first: bool,
    lines: Vec<String>,
    deletes: Vec<String>,
}

/// Kam jdou úkoly, které vznikly ve službě.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Places {
    /// Denní poznámky, když se do nich úkoly ukládají (volba i modul jsou zapnuté).
    daily: Option<PeriodicNotes>,
    /// Text šablony nové denní poznámky (`None` = prázdná poznámka).
    template: Option<String>,
    /// Název poznámky pro ostatní úkoly (bez přípony).
    inbox: String,
}

/// Název poznámky z volby `caldav.inbox`: jen název v kořeni vaultu, nikdy cesta.
fn inbox_name(text: &str) -> String {
    let name = text.trim();
    let name = name.strip_suffix(".md").unwrap_or(name).trim();
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) {
        DEFAULT_INBOX.to_owned()
    } else {
        name.to_owned()
    }
}

impl Places {
    /// Poznámka, do které úkol patří, a den, jehož denní poznámka to je.
    fn target(&self, item: &Item) -> (String, Option<Date>) {
        let day = item.due.as_deref().and_then(|due| due.parse::<Date>().ok());
        match (&self.daily, day) {
            (Some(notes), Some(day)) => (
                samar_template::periodic_path(notes, Period::Day, day),
                Some(day),
            ),
            _ => (format!("{}.md", inbox_name(&self.inbox)), None),
        }
    }

    /// Cesta poznámky pro úkol; chybějící poznámku založí (denní ze šablony, sběrnou s nadpisem).
    fn place(&self, vault: &Vault, item: &Item, now: DateTime) -> Result<String, String> {
        let (path, day) = self.target(item);
        let file = vault.resolve(&path).map_err(|e| e.to_string())?;
        if file.is_file() {
            return Ok(path);
        }
        vault.create_note(&path).map_err(|e| e.to_string())?;
        let text = match (day, &self.template) {
            (Some(day), Some(template)) => {
                let context = samar_template::Context {
                    path: path.clone(),
                    now: day.to_datetime(now.time()),
                };
                samar_template::render(template, &context, &std::collections::BTreeMap::new()).text
            }
            (Some(_), None) => String::new(),
            (None, _) => format!("# {}\n", inbox_name(&self.inbox)),
        };
        if !text.is_empty() {
            std::fs::write(&file, text)
                .map_err(|e| format!("{path}: {}", samar_core::io_message(&e)))?;
        }
        Ok(path)
    }
}

/// Uloží dosavadní verzi poznámky do historie (před přepsáním řádku, který prohrál konflikt).
fn keep_version(vault: &Vault, relative: &str, settings: HistorySettings) {
    let Ok(text) = vault
        .resolve(relative)
        .map_err(|e| e.to_string())
        .and_then(|file| std::fs::read_to_string(file).map_err(|e| e.to_string()))
    else {
        return;
    };
    // Verze, kterou běh přepíše, jde do historie vždy, bez ohledu na odstup kopií.
    let settings = HistorySettings {
        interval: Duration::ZERO,
        ..settings
    };
    let recorded =
        samar_core::history::record(vault, relative, None, &text, crate::clock::now(), settings);
    if let Err(error) = recorded {
        eprintln!("Historie verzí: {error}");
    }
}

/// Stálé označení kolekce, jak ho vidí synchronizace (`None` = adresa není platná).
fn remote_id(record: &CalDavConnection) -> Option<String> {
    // Na heslu označení nezávisí.
    CalDav::new(&record.url, &record.user, "-", record.allow_http)
        .ok()
        .map(|calendar| calendar.id())
}

/// Ještě se vault s touto kolekcí nesynchronizoval? Stav chybí, nejde přečíst, nebo patří jiné
/// kolekci.
fn is_first_run(root: &Path, remote: &str) -> bool {
    let known = std::fs::read(root.join(STATE_FILE))
        .ok()
        .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
        .and_then(|state| state.get("remote")?.as_str().map(str::to_owned));
    known.as_deref() != Some(remote)
}

/// Změnil běh něco v poznámkách?
fn changed_notes(report: &Report) -> bool {
    report.added_local + report.changed_local + report.cancelled_local > 0
}

/// Počet úkolů slovy.
fn tasks(count: usize) -> String {
    plural(count, "úkol", "úkoly", "úkolů")
}

/// Řádky plánu první synchronizace pro dialog.
fn plan_lines(report: &Report) -> Vec<String> {
    let mut lines: Vec<String> = [
        (report.uploaded, "Nahraje se do kalendáře"),
        (report.added_local, "Přibude v poznámkách"),
        (report.changed_local, "Změní se v poznámkách"),
        (report.changed_remote, "Změní se v kalendáři"),
        (
            report.cancelled_local,
            "Označí se v poznámkách jako zrušené",
        ),
        (report.deleted_remote, "Smaže se v kalendáři"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, what)| format!("{what}: {}", tasks(count)))
    .collect();
    if report.conflicts > 0 {
        lines.push(format!(
            "Na obou stranách se liší: {}. Platí novější změna.",
            plural(report.conflicts, "údaj", "údaje", "údajů")
        ));
    }
    if !report.held_deletes.is_empty() {
        lines.push(format!(
            "Na potvrzení čeká smazání: {}",
            tasks(report.held_deletes.len())
        ));
    }
    if lines.is_empty() {
        lines.push("Poznámky i kalendář jsou stejné, nic se nezmění.".to_owned());
    }
    lines.extend(report.errors.iter().cloned());
    lines
}

/// Řádky pro dialog s mazáním, které čeká na potvrzení.
fn delete_lines(count: usize) -> Vec<String> {
    vec![
        format!(
            "Synchronizace by najednou smazala nebo zrušila {} (v kalendáři, nebo označením jako \
             zrušené v poznámkách).",
            tasks(count)
        ),
        "Častěji je to chyba (přesunutá složka, vyprázdněný kalendář) než záměr. Potvrď to jen \
         tehdy, když ty úkoly opravdu mají zmizet."
            .to_owned(),
    ]
}

/// Na co se má běh zeptat. Automatický běh se na mazání, které uživatel už odmítl, znovu neptá.
fn question(dry_run: bool, manual: bool, report: &Report, declined: &[String]) -> Option<Question> {
    if dry_run {
        return Some(Question {
            first: true,
            lines: plan_lines(report),
            deletes: report.held_deletes.clone(),
        });
    }
    let held = &report.held_deletes;
    if held.is_empty() || (!manual && held.as_slice() == declined) {
        return None;
    }
    Some(Question {
        first: false,
        lines: delete_lines(held.len()),
        deletes: held.clone(),
    })
}

/// Souhrn běhu pro stavový řádek a kartu vaultu.
fn summary(report: &Report) -> String {
    let mut parts: Vec<String> = [
        (report.uploaded, ["nahrán", "nahrány", "nahráno"]),
        (
            report.changed_remote,
            [
                "změněn v kalendáři",
                "změněny v kalendáři",
                "změněno v kalendáři",
            ],
        ),
        (
            report.deleted_remote,
            [
                "smazán v kalendáři",
                "smazány v kalendáři",
                "smazáno v kalendáři",
            ],
        ),
        (report.added_local, ["přidán", "přidány", "přidáno"]),
        (report.changed_local, ["změněn", "změněny", "změněno"]),
        (report.cancelled_local, ["zrušen", "zrušeny", "zrušeno"]),
        (report.conflicts, ["konflikt", "konflikty", "konfliktů"]),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, [one, few, many])| plural(count, one, few, many))
    .collect();
    if parts.is_empty() {
        parts.push("beze změn".to_owned());
    }
    if !report.held_deletes.is_empty() {
        parts.push(format!(
            "{} smazání čeká na potvrzení",
            report.held_deletes.len()
        ));
    }
    if !report.errors.is_empty() {
        parts.push(format!("nepovedlo se: {}", report.errors.len()));
    }
    parts.join(", ")
}

/// Chyba spojení se serverem srozumitelně, technický důvod stranou.
fn connection_error(error: String) -> FormError {
    if error.starts_with("Spojení s kalendářem se nezdařilo") {
        FormError {
            field: None,
            text: "Server neodpovídá. Zkontroluj adresu a připojení k síti.".to_owned(),
            detail: Some(error),
        }
    } else {
        FormError::from(error)
    }
}

/// Výsledek ověření: dobrá zpráva, nebo chyba k zobrazení.
fn verdict(check: Check) -> Result<&'static str, FormError> {
    match check {
        Check::Ok => Ok("Připojení funguje."),
        Check::BadLogin => Err(FormError::at(
            FormField::Password,
            "Server odmítl uživatele nebo heslo.",
        )),
        Check::NotTasks => Err(FormError::at(
            FormField::Url,
            "Na téhle adrese není kalendář pro úkoly. Zkus Najít kalendáře.",
        )),
        Check::Missing => Err(FormError::at(
            FormField::Url,
            "Na téhle adrese žádný kalendář není. Zkontroluj ji, nebo zkus Najít kalendáře.",
        )),
        Check::Unreachable(error) => Err(connection_error(error)),
        Check::Unexpected(error) => Err(FormError::at(FormField::Url, error)),
    }
}

/// Výsledek hledání kalendářů; žádný nalezený je chyba s návodem.
fn found(result: Result<Vec<Collection>, String>) -> Result<ProbeResult, FormError> {
    match result {
        Ok(list) if list.is_empty() => Err(FormError::at(
            FormField::Url,
            "Na téhle adrese se nenašel žádný kalendář pro úkoly. Zkontroluj adresu a přihlášení, nebo kalendář nejdřív založ ve službě.",
        )),
        Ok(list) => Ok(ProbeResult::Found(list)),
        Err(error) => Err(connection_error(error)),
    }
}

/// Odkud se vezme heslo pro ověření nebo uložení.
#[derive(Clone)]
enum Source {
    Typed(String),
    /// Čitelně v `sync.toml`.
    Plain(String),
    /// V klíčence pod tímto klíčem.
    Keyring(String),
}

impl Source {
    /// Přečte heslo; může čekat na klíčenku, takže jen na pozadí.
    fn read(&self) -> Result<String, FormError> {
        match self {
            Self::Typed(text) | Self::Plain(text) => Ok(text.clone()),
            Self::Keyring(key) => match secrets::unlock().and_then(|()| secrets::lookup(key)) {
                Ok(Some(text)) => Ok(text),
                Ok(None) => Err(FormError::at(FormField::Password, ASK_PASSWORD)),
                Err(detail) => {
                    let locked = secrets::is_locked(&detail);
                    Err(FormError {
                        field: (!locked).then_some(FormField::Password),
                        text: if locked {
                            format!(
                                "{} Uložené heslo z ní nejde přečíst, odemkni ji a zkus to znovu.",
                                secrets::LOCKED
                            )
                        } else {
                            format!("{ASK_PASSWORD} Uložené se z klíčenky nepodařilo přečíst.")
                        },
                        detail: Some(detail),
                    })
                }
            },
        }
    }
}

/// Zkontrolované připojení připravené k uložení (heslo ještě v klíčence není).
struct SavePlan {
    record: CalDavConnection,
    file: PathBuf,
    password: Source,
    /// Uživatel souhlasil s čitelným heslem v `sync.toml`.
    plain: bool,
    /// Odkazuje dosavadní záznam vaultu na heslo v klíčence? (Místo je v `record.password_slot`.)
    slot_used: bool,
}

/// Klíč hesla kalendáře na místě `slot`.
fn slot_key(vault: &Path, slot: u8) -> String {
    secrets::vault_slot_key(PASSWORD, vault, slot)
}

/// Klíče obou míst vaultu, i toho, které právě neplatí.
fn vault_keys(vault: &Path) -> Vec<String> {
    [0, 1].map(|slot| slot_key(vault, slot)).to_vec()
}

impl SavePlan {
    /// Uloží připojení i s heslem. Může čekat na odemčení klíčenky, takže běží na pozadí.
    ///
    /// Změna platí celá, nebo vůbec: nové heslo se zapíše pod nepoužívaný klíč a platit začne až
    /// atomickým zápisem `sync.toml`, který na něj odkáže. Chyba nebo pád aplikace kdykoli
    /// předtím nechá starý záznam se starým heslem.
    fn run(self) -> Result<Stored, SaveError> {
        let _gate = keyring_gate();
        let mut record = self.record;
        let now = record.password_slot.min(1);
        let current = slot_key(&record.vault, now);
        // Klíč, který po zápisu záznamu už neplatí.
        let replaced = self.slot_used.then(|| current.clone());
        let mut written = None;
        let mut old = None;
        match self.password {
            Source::Typed(text) if self.plain => {
                record.password = Some(text);
                record.password_slot = 0;
                old = replaced;
            }
            Source::Typed(text) => {
                // Platné heslo se nikdy nepřepisuje.
                let next = if self.slot_used { 1 - now } else { now };
                let key = slot_key(&record.vault, next);
                let folder = record
                    .vault
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Err(error) =
                    secrets::store(&key, &format!("heslo kalendáře ({folder})"), &text)
                {
                    // I nezdařený zápis mohl něco uložit.
                    let _ = secrets::clear(&key);
                    return Err(SaveError::NoKeyring(error));
                }
                record.password_slot = next;
                written = Some(key);
                old = replaced;
            }
            // Nezměněné heslo zůstane, kde je.
            Source::Plain(text) => record.password = Some(text),
            Source::Keyring(_) => {}
        }
        let plain = record.password.is_some().then(|| self.file.clone());
        let vault = record.vault.clone();
        if let Err(error) = SyncConnections::update(&self.file, |all| all.set_caldav(record)) {
            // Klíč, na který žádný záznam neodkazuje, nesmí zůstat.
            if let Some(key) = &written {
                let _ = secrets::clear(key);
            }
            return Err(SaveError::Form(error.into()));
        }
        let left = old.and_then(|key| secrets::clear(&key).err().map(|error| (key, error)));
        Ok(Stored {
            vault,
            plain,
            written,
            left,
        })
    }
}

/// Zkontroluje adresu, uživatele a interval z formuláře.
fn validate(form: &CalendarForm) -> Result<(), FormError> {
    let (url, user) = (form.url.trim(), form.user.trim());
    let bad_url = |text: &str| Err(FormError::at(FormField::Url, text));
    if url.is_empty() {
        return bad_url("Zadej adresu kalendáře, účtu nebo serveru.");
    }
    if url.starts_with("http://") {
        if !form.allow_http {
            return bad_url(HTTP_REFUSED);
        }
    } else if !url.starts_with("https://") {
        return bad_url("Adresa musí začínat https://.");
    }
    if user.is_empty() {
        return Err(FormError::at(FormField::User, "Zadej uživatele."));
    }
    if form.interval > MAX_SYNC_INTERVAL {
        return Err(FormError::at(
            FormField::Interval,
            format!("Interval je nejvýš {MAX_SYNC_INTERVAL} minut."),
        ));
    }
    // Zbytek (prázdný server, přihlášení v adrese, mezery) hlídá klient; heslo se tu nekontroluje.
    CalDav::new(url, user, "-", form.allow_http)
        .map(drop)
        .map_err(|error| FormError::at(FormField::Url, error))
}

/// Údaje jednoho běhu, přečtené v hlavním vlákně.
struct Job {
    vault: Vault,
    record: CalDavConnection,
    file: PathBuf,
    statuses: TaskStatuses,
    toggle: ToggleOptions,
    confirmed_deletes: Vec<String>,
    dry_run: bool,
    places: Places,
    /// Nastavení historie verzí (`None` = modul je vypnutý).
    history: Option<HistorySettings>,
}

/// Heslo pro běh; čeká na klíčenku, takže jen na pozadí. Heslo ze souboru se přesune do klíčenky
/// (a ze souboru zmizí), pokud klíčenka je; bez klíčenky se použije ze souboru.
fn run_password(record: &CalDavConnection, file: &Path) -> Result<String, String> {
    let _gate = keyring_gate();
    // U čitelného hesla na místo žádný záznam neodkazuje, přesun do něj nic platného nepřepíše.
    let key = slot_key(&record.vault, record.password_slot);
    if let Some(text) = record.password.as_ref().filter(|text| !text.is_empty()) {
        if secrets::store(&key, &key, text).is_ok() {
            // Nepovede-li se zápis, heslo v souboru zůstane a zkusí se to příště.
            let _ = SyncConnections::update(file, |all| {
                all.edit_caldav(&record.vault, |c| {
                    if c.password.as_ref() == Some(text) {
                        c.password = None;
                    }
                });
            });
        }
        return Ok(text.clone());
    }
    match secrets::lookup(&key) {
        Ok(Some(password)) => Ok(password),
        Ok(None) => Err("Chybí uložené heslo kalendáře. Zadej ho v Nastavení → Vaulty.".to_owned()),
        Err(error) if secrets::is_locked(&error) => Err(format!(
            "{} Odemkni ji a synchronizuj znovu.",
            secrets::LOCKED
        )),
        Err(error) => Err(error),
    }
}

/// Provede synchronizaci úkolů (na vlákně pozadí).
fn run(job: &Job) -> Result<Report, String> {
    let record = &job.record;
    let password = run_password(record, &job.file)?;
    let calendar = CalDav::new(&record.url, &record.user, &password, record.allow_http)?;
    run_with(job, &calendar)
}

/// Jeden běh nad kolekcí `calendar`: z údajů běhu sestaví nastavení pro jádro synchronizace.
fn run_with(job: &Job, calendar: &dyn Calendar) -> Result<Report, String> {
    // Každá poznámka jde do historie nejvýš jednou za běh.
    let kept: RefCell<BTreeSet<String>> = RefCell::new(BTreeSet::new());
    let place = |item: &Item| job.places.place(&job.vault, item, crate::clock::now());
    let keep = |file: &str| {
        if let Some(settings) = job.history
            && kept.borrow_mut().insert(file.to_owned())
        {
            keep_version(&job.vault, file, settings);
        }
    };
    engine::run(
        job.vault.root(),
        calendar,
        &Options {
            statuses: job.statuses.clone(),
            toggle: job.toggle.clone(),
            now: u64::try_from(jiff::Timestamp::now().as_second()).unwrap_or(0),
            confirmed_deletes: &job.confirmed_deletes,
            dry_run: job.dry_run,
            place: &place,
            keep: &keep,
        },
    )
}

/// Klíče hesla kalendáře, na které odkazuje platné připojení vaultu; smazat se nesmí.
pub(super) fn live_keys(all: &SyncConnections, vault: &Path) -> Option<String> {
    all.caldav(vault)
        .filter(|record| record.password.is_none())
        .map(|record| slot_key(&record.vault, record.password_slot))
}

impl Samar {
    /// Uživatel v dialogu potvrdil plán nebo mazání: synchronizace proběhne s nimi.
    pub(super) fn caldav_confirm(&mut self, first: bool, deletes: Vec<String>) {
        if first {
            self.caldav.first_approved = true;
            self.caldav.plan_waiting = false;
        }
        self.caldav.declined.clear();
        self.caldav.confirmed = deletes;
        self.caldav_start(true);
    }

    /// Uživatel dialog zavřel: odmítnutá mazání se automaticky znovu nenabízejí.
    pub(super) fn caldav_decline(&mut self, deletes: Vec<String>) {
        self.caldav.declined = deletes;
    }

    /// Zjistí připojený kalendář otevřeného vaultu. Jiný vault nebo jiná adresa začínají
    /// s prázdným stavem.
    pub(super) fn caldav_refresh(&mut self) -> Result<Option<CalDavConnection>, String> {
        let root = self
            .workspace
            .as_ref()
            .map(|ws| ws.vault().root().to_owned());
        let found = match (&root, self.sync_connections_file()) {
            (Some(root), Ok(file)) => SyncConnections::load(&file).map(|all| {
                all.caldav(root)
                    .filter(|record| !record.url.trim().is_empty())
                    .cloned()
            }),
            _ => Ok(None),
        };
        let record = found.as_ref().ok().and_then(Option::as_ref);
        let url = record.map(|c| c.url.clone());
        let interval = record.map_or(0, |c| c.interval.min(MAX_SYNC_INTERVAL));
        let other_vault = self.caldav.root != root;
        if other_vault || (self.caldav.url.is_some() && self.caldav.url != url) {
            self.caldav = CalDavState {
                running: self.caldav.running.take(),
                probe: self.caldav.probe.take(),
                save: self.caldav.save.take(),
                consent: self.caldav.consent.take(),
                disconnects: std::mem::take(&mut self.caldav.disconnects),
                ..CalDavState::default()
            };
            // Dialog s plánem starého připojení by potvrdil běh s novým.
            if matches!(self.prompt, Some(Prompt::ConfirmTasks { .. })) {
                self.prompt = None;
            }
        }
        if self.caldav.interval != interval {
            self.caldav.next = None;
        }
        self.caldav.root = root;
        self.caldav.url = url;
        self.caldav.interval = interval;
        found
    }

    /// Běží právě synchronizace úkolů?
    pub(super) fn caldav_running(&self) -> bool {
        self.caldav.running.is_some()
    }

    /// Běží právě synchronizace úkolů vaultu `vault`?
    fn caldav_running_for(&self, vault: &Path) -> bool {
        self.caldav
            .running
            .as_ref()
            .is_some_and(|run| run.root == vault || run.root == real_vault_path(vault))
    }

    /// Čeká se na výsledek ze serveru (běh, ověření, hledání kalendářů)? Aplikace kvůli němu tiká.
    pub(super) fn caldav_working(&self) -> bool {
        self.caldav_running()
            || self
                .caldav
                .probe
                .as_ref()
                .is_some_and(|probe| probe.run.is_some())
    }

    /// Zapisuje se do klíčenky (nebo z ní maže) heslo kalendáře?
    pub(super) fn caldav_keyring_writing(&self) -> bool {
        self.caldav.save.is_some() || !self.caldav.disconnects.is_empty()
    }

    /// Má aplikace tikat kvůli automatické synchronizaci úkolů?
    pub(super) fn caldav_scheduled(&self) -> bool {
        self.module_on(modules::CALDAV) && self.caldav.interval > 0
    }

    /// Text ve stavovém řádku a na kartě vaultu (`None`, když se úkoly nesynchronizují).
    pub(crate) fn caldav_status(&self) -> Option<(String, bool)> {
        if !self.module_on(modules::CALDAV) {
            return None;
        }
        if let Some(run) = &self.caldav.running
            && Some(&run.root) == self.caldav.root.as_ref()
        {
            return Some(("Úkoly: probíhá…".to_owned(), false));
        }
        if self.caldav.plan_waiting {
            return Some((
                "Úkoly: první synchronizace čeká na potvrzení".to_owned(),
                false,
            ));
        }
        match &self.caldav.last {
            Some((at, Ok(report))) => Some((
                format!("Úkoly {at}: {}", summary(report)),
                !report.errors.is_empty(),
            )),
            Some((at, Err(error))) => Some((format!("Úkoly {at}: nepovedlo se. {error}"), true)),
            None => None,
        }
    }

    /// Co se při posledním běhu nepovedlo (pro kartu vaultu).
    pub(super) fn caldav_errors(&self) -> &[String] {
        match &self.caldav.last {
            Some((_, Ok(report))) => &report.errors,
            _ => &[],
        }
    }

    /// Spustí synchronizaci úkolů. `manual` = příkaz uživatele (hlásí, proč se nespustila).
    pub(super) fn caldav_start(&mut self, manual: bool) {
        let tell = |app: &mut Self, text: &str| {
            if manual {
                app.inform(text);
            }
        };
        if !self.module_on(modules::CALDAV) {
            return tell(self, "Modul Úkoly v kalendáři je vypnutý.");
        }
        if self.caldav_running() {
            return tell(self, "Synchronizace úkolů už běží.");
        }
        // Oba běhy zapisují do stejných poznámek: vždy po sobě.
        if self.sync_running() {
            return tell(
                self,
                "Právě se synchronizují soubory. Úkoly synchronizuj, až skončí.",
            );
        }
        // Připojení se právě mění; běh by použil napůl uložené údaje.
        if self.caldav_keyring_writing() {
            return tell(self, "Ještě se ukládá připojení, zkus to za chvíli.");
        }
        let record = match self.caldav_refresh() {
            Ok(Some(record)) => record,
            Ok(None) => {
                if manual {
                    self.notice = Some(NOT_CONNECTED.to_owned());
                }
                return;
            }
            Err(error) => {
                if manual {
                    self.notice = Some(format!("Úkoly nejde synchronizovat. {error}"));
                }
                return;
            }
        };
        let (Some(root), Ok(file)) = (self.caldav.root.clone(), self.sync_connections_file())
        else {
            return;
        };
        let Some(remote) = remote_id(&record) else {
            if manual {
                self.notice =
                    Some("Adresa kalendáře není platná. Oprav ji v Nastavení → Vaulty.".to_owned());
            }
            return;
        };
        // První běh s tímto kalendářem jen ukáže plán; automaticky se nespouští vůbec.
        let dry_run = !self.caldav.first_approved && is_first_run(&root, &remote);
        if dry_run && !manual {
            return;
        }
        // Rozepsané se nejdřív uloží; do neuložené poznámky se nezapisuje.
        self.save();
        let Some(workspace) = &self.workspace else {
            return;
        };
        if workspace.note().is_some() && workspace.is_dirty(&self.editor) {
            if manual {
                self.notice = Some(
                    "Rozepsanou poznámku se nepodařilo uložit, úkoly se nesynchronizovaly. Ulož ji a zkus to znovu."
                        .to_owned(),
                );
            }
            return;
        }
        let (settings, _) = super::tasks::settings_of(workspace);
        let job = Job {
            vault: workspace.vault().clone(),
            file,
            statuses: settings.statuses.clone(),
            toggle: settings.toggle_options(crate::clock::today()),
            confirmed_deletes: std::mem::take(&mut self.caldav.confirmed),
            dry_run,
            places: self.caldav_places(workspace),
            history: self
                .module_on(modules::HISTORY)
                .then(|| workspace.history_settings()),
            record,
        };
        let url = job.record.url.clone();
        let started = Background::start("samar-caldav", move || {
            let result = run(&job);
            (job.dry_run, manual, result)
        });
        match started {
            Ok(run) => self.caldav.running = Some(Running { root, url, run }),
            Err(_) => {
                self.notice = Some("Synchronizaci úkolů se nepodařilo spustit.".to_owned());
            }
        }
    }

    /// Kam jdou nové úkoly ze služby podle voleb modulu a zapnutých modulů.
    fn caldav_places(&self, workspace: &crate::workspace::Workspace) -> Places {
        let schema = modules::caldav_settings();
        let value = |key: &str| {
            schema
                .iter()
                .find(|setting| setting.key == key)
                .map(|setting| workspace.layers().value(setting).0)
        };
        let to_daily = value("caldav.daily-note") != Some(Value::Bool(false));
        let inbox = match value("caldav.inbox") {
            Some(Value::Text(name)) => name,
            _ => DEFAULT_INBOX.to_owned(),
        };
        let daily = (to_daily && self.module_on(modules::DAILY_NOTES))
            .then(|| workspace.periodic(Period::Day));
        // Šablona s otázkami potřebuje dialog, který běh na pozadí nemá.
        let template = daily
            .as_ref()
            .and_then(|notes| notes.template.as_deref())
            .filter(|_| self.module_on(modules::TEMPLATES))
            .and_then(|name| workspace.read_template(name).ok())
            .filter(|text| samar_template::questions(text).is_empty());
        Places {
            daily,
            template,
            inbox,
        }
    }

    /// Převezme výsledky práce na pozadí: ověření, uložení a odpojení kalendáře a běh
    /// synchronizace; podle intervalu spustí další běh.
    pub(super) fn caldav_poll(&mut self, now: Instant) -> Task<Message> {
        if self.caldav_probe_poll() {
            self.calendar_probed();
            // Ověření mohlo klíčenku odemknout.
            self.keyring.opened = true;
            self.refresh_shown_vaults();
        }
        let mut task = Task::none();
        if let Some(done) = self.caldav_save_poll() {
            task = self.calendar_saved(done);
        }
        self.caldav_disconnect_poll();
        self.caldav_run_poll(now);
        task
    }

    /// Přečte výsledek dokončeného běhu a podle intervalu spustí další.
    fn caldav_run_poll(&mut self, now: Instant) {
        if let Some(run) = &self.caldav.running {
            let Some((dry_run, manual, result)) = run.run.take() else {
                return;
            };
            let current = Some(&run.root) == self.caldav.root.as_ref()
                && Some(&run.url) == self.caldav.url.as_ref();
            self.caldav.running = None;
            if result.is_ok() {
                // Heslo se přečetlo, klíčenka tedy nejspíš není zamčená.
                self.sweep_leftovers();
            }
            // Běh mohl klíčenku odemknout a přesunout do ní čitelné heslo.
            self.refresh_shown_vaults();
            if !current {
                return;
            }
            let at = crate::clock::now().strftime("%H:%M").to_string();
            let Ok(report) = &result else {
                self.caldav.last = Some((at, result));
                return;
            };
            if !dry_run && changed_notes(report) {
                if let Some(workspace) = &mut self.workspace {
                    workspace.refresh_tree();
                }
                // Změněné poznámky se do indexu promítnou hned, nečeká se na watcher.
                if let Some(indexer) = &self.indexer {
                    indexer.sync();
                }
            }
            if let Some(asked) = question(dry_run, manual, report, &self.caldav.declined)
                && (dry_run || self.prompt.is_none())
            {
                self.notice = None;
                self.caldav.plan_waiting = asked.first;
                self.prompt = Some(Prompt::ConfirmTasks {
                    first: asked.first,
                    lines: asked.lines,
                    deletes: asked.deletes,
                });
            }
            if !dry_run {
                self.caldav.last = Some((at, result));
            }
            return;
        }
        // Interval je v připojení mimo vault, aby vault nemohl sám plánovat synchronizace.
        let minutes = u64::from(self.caldav.interval);
        if minutes == 0 || !self.module_on(modules::CALDAV) {
            self.caldav.next = None;
            return;
        }
        match self.caldav.next {
            None => self.caldav.next = Some(now + Duration::from_secs(minutes * 60)),
            // Dokud běží synchronizace souborů, počká na její konec.
            Some(due) if now >= due && !self.sync_running() => {
                self.caldav.next = Some(now + Duration::from_secs(minutes * 60));
                self.caldav_start(false);
            }
            Some(_) => {}
        }
    }

    /// Soubor s připojeními a skutečná cesta vaultu.
    fn caldav_files(&self, vault: &Path) -> Result<(PathBuf, PathBuf), String> {
        Ok((self.sync_connections_file()?, real_vault_path(vault)))
    }

    /// Připojený kalendář vaultu (nemusí být otevřený). Čte soubor, takže se volá při otevření
    /// obrazovky a po změně, ne při každém vykreslení. Klíčenky se neptá.
    pub(crate) fn caldav_connection_of(&self, vault: &Path) -> Option<CalendarInfo> {
        let (file, vault) = self.caldav_files(vault).ok()?;
        let all = SyncConnections::load(&file).ok()?;
        let record = all.caldav(&vault)?;
        Some(CalendarInfo {
            url: record.url.clone(),
            user: record.user.clone(),
            allow_http: record.allow_http,
            interval: record.interval.min(MAX_SYNC_INTERVAL),
            password: match record.password.as_ref().filter(|text| !text.is_empty()) {
                Some(_) => SecretState::Plain,
                None => SecretState::Checking(slot_key(&record.vault, record.password_slot)),
            },
        })
    }

    /// Během běhu a práce s klíčenkou se připojení kalendáře nemění.
    fn caldav_idle(&self, vault: &Path) -> Result<(), String> {
        if self.caldav_running_for(vault) {
            Err("Úkoly tohoto vaultu se právě synchronizují, počkej na konec.".to_owned())
        } else if self.caldav_saving_for(vault) {
            Err("Připojení kalendáře se právě ukládá, počkej na klíčenku.".to_owned())
        } else if self.caldav_disconnecting(vault) {
            Err("Kalendář se právě odpojuje, počkej na klíčenku.".to_owned())
        } else {
            Ok(())
        }
    }

    /// Zkontroluje formulář, stejně pro uložení i ověření. Klíčenky se neptá.
    fn caldav_check(
        &self,
        vault: &Path,
        form: &CalendarForm,
        plain: bool,
    ) -> Result<SavePlan, FormError> {
        validate(form)?;
        let (file, vault) = self.caldav_files(vault)?;
        if !vault.is_dir() {
            return Err("Složka vaultu neexistuje.".to_owned().into());
        }
        let all = SyncConnections::load(&file)?;
        let (url, user) = (form.url.trim(), form.user.trim());
        let typed = form.password.clone().filter(|text| !text.is_empty());
        let existing = all.caldav(&vault);
        // Kde má heslo dosavadní záznam, i když patří jinému serveru: jeho místo se nepřepisuje.
        let slot = existing.map_or(0, |record| record.password_slot.min(1));
        let slot_used = existing.is_some_and(|record| record.password.is_none());
        // Uložené heslo patří jen ke stejnému serveru a uživateli.
        let saved = existing
            .filter(|record| same_server(&record.url, url) && record.user == user)
            .map(
                |record| match record.password.as_ref().filter(|t| !t.is_empty()) {
                    Some(text) => Source::Plain(text.clone()),
                    None => Source::Keyring(slot_key(&record.vault, slot)),
                },
            );
        let password = typed
            .map(Source::Typed)
            .or(saved)
            .ok_or_else(|| FormError::at(FormField::Password, ASK_PASSWORD))?;
        Ok(SavePlan {
            record: CalDavConnection {
                vault,
                url: url.to_owned(),
                user: user.to_owned(),
                allow_http: form.allow_http,
                interval: form.interval,
                password: None,
                password_slot: slot,
            },
            file,
            password,
            plain,
            slot_used,
        })
    }

    /// Připojí kalendář, nebo upraví jeho připojení. Chybu formuláře vrátí hned; uloží na pozadí
    /// (klíčenka může čekat na odemčení) a výsledek předá [`Self::caldav_save_poll`]. `plain` =
    /// uživatel souhlasil, že heslo bude čitelně v `sync.toml`.
    pub(super) fn caldav_save(
        &mut self,
        vault: &Path,
        form: &CalendarForm,
        plain: bool,
    ) -> Result<(), FormError> {
        if self.caldav.save.is_some() {
            return Err("Ještě se ukládá předchozí připojení, počkej na klíčenku."
                .to_owned()
                .into());
        }
        let plan = self.caldav_check(vault, form, plain)?;
        self.caldav_idle(&plan.record.vault)?;
        self.caldav.save = Some(SaveRun {
            vault: vault.to_owned(),
            form: form.clone(),
            run: Background::start("samar-caldav-save", move || plan.run())?,
        });
        Ok(())
    }

    /// Ukládá se právě připojení kalendáře vaultu `vault`?
    pub(super) fn caldav_saving_for(&self, vault: &Path) -> bool {
        self.caldav
            .save
            .as_ref()
            .is_some_and(|run| run.vault == vault || real_vault_path(&run.vault) == vault)
    }

    /// Převezme výsledek uložení, jakmile klíčenka odpoví.
    fn caldav_save_poll(&mut self) -> Option<SaveDone> {
        let result = self.caldav.save.as_ref()?.run.take()?;
        let SaveRun { vault, form, .. } = self.caldav.save.take()?;
        let result = result.map(|stored| {
            // Heslo, které po dřívějším odpojení mělo zmizet, zase platí.
            if let Some(key) = stored.written {
                self.leftover_forget(&stored.vault, &[key]);
            }
            // Staré heslo, které klíčenka nesmazala, se smaže později.
            if let Some((key, error)) = stored.left {
                self.leftover_add(&stored.vault, &[key], Some(&error));
            }
            let _ = self.caldav_refresh();
            match stored.plain {
                Some(file) => format!(
                    "Kalendář připojen. Heslo je čitelně v souboru {}.",
                    file.display()
                ),
                None => "Kalendář připojen.".to_owned(),
            }
        });
        Some(SaveDone {
            vault,
            form,
            result,
        })
    }

    /// Odpojí kalendář od vaultu. Úkoly v poznámkách, v kalendáři ani stav synchronizace ve
    /// vaultu se nemažou; heslo zmizí ze souboru hned a z klíčenky na pozadí.
    pub(super) fn caldav_disconnect(&mut self, shown: &Path) -> Result<(), String> {
        let (file, vault) = self.caldav_files(shown)?;
        self.caldav_idle(&vault)?;
        let removed = SyncConnections::update(&file, |all| all.remove_caldav(&vault))?
            .ok_or("K vaultu není připojený žádný kalendář.")?;
        if self
            .caldav
            .probe
            .as_ref()
            .is_some_and(|probe| probe.vault == vault)
        {
            self.caldav.probe = None;
        }
        let _ = self.caldav_refresh();
        // Smažou se obě místa: i to, na které záznam neodkazoval (zbytek po pádu při ukládání).
        let keys = vault_keys(&removed.vault);
        let expected = removed.password.is_none();
        let cleared = keys.clone();
        let run = Background::start("samar-caldav-disconnect", move || {
            let _gate = keyring_gate();
            cleared
                .iter()
                .map(|key| secrets::clear(key))
                .fold(Ok(()), Result::and)
        });
        match run {
            Ok(run) => self.caldav.disconnects.push(Disconnect {
                vault: shown.to_owned(),
                keys,
                expected,
                run,
            }),
            // Kalendář je odpojený; o zbylém hesle řekne karta.
            Err(error) if expected => self.leftover_add(&vault, &keys, Some(&error)),
            Err(_) => {}
        }
        Ok(())
    }

    /// Odpojuje se právě kalendář vaultu `vault`?
    pub(super) fn caldav_disconnecting(&self, vault: &Path) -> bool {
        self.caldav
            .disconnects
            .iter()
            .any(|run| run.vault == vault || real_vault_path(&run.vault) == real_vault_path(vault))
    }

    /// Převezme dokončená odpojení; heslo, které klíčenka nesmazala, si aplikace zapamatuje a
    /// karta vaultu nabídne nový pokus.
    fn caldav_disconnect_poll(&mut self) {
        let mut done = Vec::new();
        let mut index = 0;
        while let Some(run) = self.caldav.disconnects.get(index) {
            match run.run.take() {
                Some(result) => done.push((self.caldav.disconnects.remove(index), result)),
                None => index += 1,
            }
        }
        if done.is_empty() {
            return;
        }
        for (run, result) in done {
            match result {
                Ok(()) => self.leftover_forget(&run.vault, &run.keys),
                Err(error) if run.expected => {
                    self.leftover_add(&run.vault, &run.keys, Some(&error));
                }
                Err(_) => {}
            }
        }
        self.check_ring();
        self.refresh_vaults();
    }

    /// Ověří připojení z formuláře, nebo podle něj najde kalendáře pro úkoly. Formulář, který by
    /// nešel uložit, se serveru neposílá. Na server nic nezapisuje; výsledek vrací
    /// [`Self::caldav_probe_state`].
    pub(crate) fn caldav_probe(
        &mut self,
        vault: &Path,
        form: &CalendarForm,
        kind: ProbeKind,
    ) -> Result<(), FormError> {
        // Interval se serveru netýká, kontroluje se až při uložení.
        let form = CalendarForm {
            interval: 0,
            ..form.clone()
        };
        let plan = self.caldav_check(vault, &form, false)?;
        let (record, password) = (plan.record, plan.password);
        let vault = record.vault.clone();
        let run = Background::start("samar-caldav-test", move || {
            let password = password.read()?;
            let (url, user, http) = (&record.url, &record.user, record.allow_http);
            match kind {
                ProbeKind::Test => CalDav::new(url, user, &password, http)
                    .map_err(|error| FormError::at(FormField::Url, error))
                    .and_then(|calendar| verdict(calendar.check()))
                    .map(ProbeResult::Tested),
                ProbeKind::Find => found(CalDav::discover(url, user, &password, http)),
            }
        })?;
        self.caldav.probe = Some(ProbeRun {
            vault,
            state: ProbeState::Running(kind),
            run: Some(run),
        });
        Ok(())
    }

    /// Stav poslední zkoušky pro vault (`None` = nic se nezkoušelo).
    pub(crate) fn caldav_probe_state(&self, vault: &Path) -> Option<&ProbeState> {
        let probe = self.caldav.probe.as_ref()?;
        (probe.vault == vault || probe.vault == real_vault_path(vault)).then_some(&probe.state)
    }

    /// Zapomene výsledek zkoušky (uživatel formulář změnil nebo zavřel).
    pub(crate) fn caldav_probe_clear(&mut self) {
        self.caldav.probe = None;
    }

    /// Převezme výsledek dokončené zkoušky; `true`, když právě přišel.
    fn caldav_probe_poll(&mut self) -> bool {
        let Some(probe) = &mut self.caldav.probe else {
            return false;
        };
        let Some(result) = probe.run.as_ref().and_then(Background::take) else {
            return false;
        };
        probe.run = None;
        probe.state = ProbeState::Done(result);
        true
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::app::keyring::tests::settle;
    use crate::app::tests::{app, vault_dir};
    use samar_sync::caldav::client::{Changes, Condition, Fetched, Listed, Outcome};
    use samar_sync::caldav::{State, Todo};
    use std::collections::BTreeMap;
    use std::fs;

    fn item(summary: &str, due: Option<&str>) -> Item {
        Item {
            summary: summary.to_owned(),
            state: State::Open,
            due: due.map(str::to_owned),
            start: None,
            scheduled: None,
            done: None,
            priority: None,
            recurrence: None,
        }
    }

    fn daily(template: Option<&str>) -> PeriodicNotes {
        PeriodicNotes {
            folder: "Denní".to_owned(),
            format: "YYYY-MM-DD".to_owned(),
            template: template.map(str::to_owned),
        }
    }

    fn places(daily: Option<PeriodicNotes>, template: Option<&str>, inbox: &str) -> Places {
        Places {
            daily,
            template: template.map(str::to_owned),
            inbox: inbox.to_owned(),
        }
    }

    fn form(url: &str) -> CalendarForm {
        CalendarForm {
            url: url.to_owned(),
            user: "user".to_owned(),
            password: Some("heslo".to_owned()),
            ..CalendarForm::default()
        }
    }

    /// Globální nastavení v dočasné složce a aplikace nad ním.
    fn place() -> (tempfile::TempDir, Samar, PathBuf) {
        let config = tempfile::tempdir().unwrap();
        let mut app = app();
        app.global_config = Some(config.path().join("config.toml"));
        let file = config.path().join("sync.toml");
        (config, app, file)
    }

    /// Dočká se konce ukládání na pozadí.
    fn saved(app: &mut Samar) -> Result<String, SaveError> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            assert!(app.sync_tick().is_some(), "aplikace se budí");
            if let Some(done) = app.caldav_save_poll() {
                return done.result;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("ukládání neskončilo");
    }

    #[test]
    fn a_task_with_a_due_date_goes_to_the_daily_note_and_others_to_the_inbox() {
        let with_daily = places(Some(daily(None)), None, "Přijaté úkoly");
        assert_eq!(
            with_daily.target(&item("a", Some("2026-11-12"))),
            (
                "Denní/2026-11-12.md".to_owned(),
                Some(jiff::civil::date(2026, 11, 12))
            )
        );
        let inbox = ("Přijaté úkoly.md".to_owned(), None);
        assert_eq!(with_daily.target(&item("a", None)), inbox);
        assert_eq!(with_daily.target(&item("a", Some("nesmysl"))), inbox);
        // Vypnutá volba nebo modul denních poznámek: vše do sběrné poznámky.
        let without = places(None, None, "Přijaté úkoly");
        assert_eq!(without.target(&item("a", Some("2026-11-12"))), inbox);
        // Název poznámky je jen název v kořeni vaultu.
        for (written, name) in [
            ("Schránka", "Schránka"),
            (" Schránka.md ", "Schránka"),
            ("", DEFAULT_INBOX),
            ("../mimo", DEFAULT_INBOX),
            ("složka/poznámka", DEFAULT_INBOX),
            (".samar", DEFAULT_INBOX),
        ] {
            assert_eq!(inbox_name(written), name, "{written:?}");
        }
    }

    #[test]
    fn missing_notes_are_created_and_existing_ones_are_left_alone() {
        let dir = vault_dir(&[("Schránka.md", "moje\n")]);
        let vault = Vault::open(dir.path()).unwrap();
        let now = jiff::civil::datetime(2026, 1, 2, 8, 30, 0, 0);
        let read = |path: &str| fs::read_to_string(dir.path().join(path)).unwrap();
        // Existující sběrná poznámka se nepřepíše.
        let existing = places(None, None, "Schránka");
        assert_eq!(
            existing.place(&vault, &item("a", None), now).unwrap(),
            "Schránka.md"
        );
        assert_eq!(read("Schránka.md"), "moje\n");
        // Chybějící vznikne s nadpisem.
        let new = places(None, None, "Přijaté úkoly");
        let path = new
            .place(&vault, &item("a", Some("2026-11-12")), now)
            .unwrap();
        assert_eq!(path, "Přijaté úkoly.md");
        assert_eq!(read(&path), "# Přijaté úkoly\n");
        // Denní poznámka bez šablony je prázdná, se šablonou vyplněná dnem termínu.
        let plain = places(Some(daily(None)), None, "Schránka");
        let path = plain
            .place(&vault, &item("a", Some("2026-11-12")), now)
            .unwrap();
        assert_eq!(path, "Denní/2026-11-12.md");
        assert_eq!(read(&path), "");
        let templated = places(Some(daily(Some("den"))), Some("# {{title}}\n"), "Schránka");
        let path = templated
            .place(&vault, &item("a", Some("2026-11-13")), now)
            .unwrap();
        assert_eq!(read(&path), "# 2026-11-13\n");
        // Podruhé se už nic nezakládá ani nepřepisuje.
        fs::write(dir.path().join(&path), "upraveno\n").unwrap();
        assert_eq!(
            templated
                .place(&vault, &item("b", Some("2026-11-13")), now)
                .unwrap(),
            path
        );
        assert_eq!(read(&path), "upraveno\n");
    }

    #[test]
    fn the_first_run_is_known_by_the_state_file_of_the_same_calendar() {
        let dir = vault_dir(&[("a.md", "A")]);
        let record = CalDavConnection {
            url: "https://server.example/cal/ukoly".to_owned(),
            user: "user".to_owned(),
            ..CalDavConnection::default()
        };
        let remote = remote_id(&record).unwrap();
        assert_eq!(remote, "https://server.example/cal/ukoly/");
        assert!(is_first_run(dir.path(), &remote), "stav chybí");
        let state = dir.path().join(STATE_FILE);
        fs::create_dir_all(state.parent().unwrap()).unwrap();
        fs::write(&state, "{").unwrap();
        assert!(is_first_run(dir.path(), &remote), "stav nejde přečíst");
        fs::write(
            &state,
            r#"{"remote":"https://server.example/cal/jiny/","links":[]}"#,
        )
        .unwrap();
        assert!(is_first_run(dir.path(), &remote), "jiný kalendář");
        fs::write(&state, format!(r#"{{"remote":"{remote}","links":[]}}"#)).unwrap();
        assert!(!is_first_run(dir.path(), &remote));
        let bad = CalDavConnection {
            url: "ftp://server.example".to_owned(),
            ..record
        };
        assert!(remote_id(&bad).is_none());
    }

    #[test]
    fn a_dry_run_asks_about_the_plan_and_held_deletions_ask_before_deleting() {
        let report = Report {
            uploaded: 3,
            added_local: 2,
            changed_local: 1,
            ..Report::default()
        };
        let asked = question(true, true, &report, &[]).unwrap();
        assert!(asked.first && asked.deletes.is_empty());
        assert_eq!(
            asked.lines,
            [
                "Nahraje se do kalendáře: 3 úkoly",
                "Přibude v poznámkách: 2 úkoly",
                "Změní se v poznámkách: 1 úkol",
            ]
        );
        let nothing = question(true, true, &Report::default(), &[]).unwrap();
        assert_eq!(
            nothing.lines,
            ["Poznámky i kalendář jsou stejné, nic se nezmění."]
        );
        // Ostrý běh bez držených mazání se neptá.
        assert_eq!(question(false, true, &report, &[]), None);
        let held: Vec<String> = (0..5).map(|n| format!("/cal/{n}.ics")).collect();
        let report = Report {
            held_deletes: held.clone(),
            ..Report::default()
        };
        let asked = question(false, false, &report, &[]).unwrap();
        assert!(!asked.first);
        assert_eq!(asked.deletes, held, "potvrzuje se přesně držený seznam");
        assert!(asked.lines[0].contains("5 úkolů"), "{:?}", asked.lines);
        // Odmítnuté mazání automatický běh znovu nenabízí, ruční ano; jiný seznam taky.
        assert_eq!(question(false, false, &report, &held), None);
        assert!(question(false, true, &report, &held).is_some());
        assert!(question(false, false, &report, &held[..4]).is_some());
    }

    #[test]
    fn summaries_are_short_czech_and_mention_problems() {
        assert_eq!(summary(&Report::default()), "beze změn");
        let report = Report {
            uploaded: 2,
            changed_local: 1,
            added_local: 5,
            ..Report::default()
        };
        assert_eq!(summary(&report), "2 nahrány, 5 přidáno, 1 změněn");
        let report = Report {
            deleted_remote: 1,
            cancelled_local: 2,
            conflicts: 1,
            held_deletes: vec!["/cal/a.ics".to_owned(); 4],
            errors: vec!["x".to_owned()],
            ..Report::default()
        };
        assert_eq!(
            summary(&report),
            "1 smazán v kalendáři, 2 zrušeny, 1 konflikt, 4 smazání čeká na potvrzení, nepovedlo se: 1"
        );
    }

    #[test]
    fn checks_are_explained_with_what_to_do() {
        let error = verdict(Check::NotTasks).unwrap_err();
        assert_eq!(error.field, Some(FormField::Url));
        assert_eq!(
            error.text,
            "Na téhle adrese není kalendář pro úkoly. Zkus Najít kalendáře."
        );
        assert_eq!(
            verdict(Check::BadLogin).unwrap_err().field,
            Some(FormField::Password)
        );
        let error = verdict(Check::Unreachable(
            "Spojení s kalendářem se nezdařilo: timeout".to_owned(),
        ))
        .unwrap_err();
        assert!(error.text.starts_with("Server neodpovídá") && error.detail.is_some());
        assert_eq!(verdict(Check::Ok), Ok("Připojení funguje."));
        for (form, field) in [
            (CalendarForm::default(), FormField::Url),
            (form("http://server.example/cal"), FormField::Url),
            (form("server.example/cal"), FormField::Url),
            (
                CalendarForm {
                    user: " ".to_owned(),
                    ..form("https://server.example/cal")
                },
                FormField::User,
            ),
            (
                CalendarForm {
                    interval: MAX_SYNC_INTERVAL + 1,
                    ..form("https://server.example/cal")
                },
                FormField::Interval,
            ),
        ] {
            assert_eq!(validate(&form).unwrap_err().field, Some(field), "{form:?}");
        }
        assert!(validate(&form("https://server.example/cal")).is_ok());
    }

    #[test]
    fn connecting_keeps_the_password_in_the_keyring_and_disconnecting_removes_it() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let dir = vault_dir(&[("a.md", "A")]);
        let vault = real_vault_path(dir.path());
        let (_config, mut app, file) = place();
        let key = secrets::vault_key(PASSWORD, &vault);
        assert!(app.caldav_connection_of(&vault).is_none());
        let mut fields = form("https://server.example/cal/ukoly/");
        fields.interval = 15;
        app.caldav_save(&vault, &fields, false).unwrap();
        assert!(app.caldav_saving_for(&vault));
        assert!(app.caldav_save(&vault, &fields, false).is_err(), "už běží");
        assert_eq!(saved(&mut app).unwrap(), "Kalendář připojen.");
        let text = fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("[[caldav]]") && !text.contains("heslo"),
            "{text}"
        );
        assert_eq!(secrets::lookup(&key).unwrap().as_deref(), Some("heslo"));
        let info = app.caldav_connection_of(&vault).unwrap();
        assert_eq!(info.interval, 15);
        assert_eq!(info.password, SecretState::Checking(key.clone()));
        let all = SyncConnections::load(&file).unwrap();
        assert_eq!(live_keys(&all, &vault), Some(key.clone()));
        assert!(
            crate::app::sync_connections::live_keys(&all, &vault).contains(&key),
            "úklid klíčenky platné heslo nesmaže"
        );
        // Úprava bez hesla nechá uložené; jiný uživatel ho chce znovu.
        fields.password = None;
        fields.interval = 0;
        app.caldav_save(&vault, &fields, false).unwrap();
        assert!(saved(&mut app).is_ok());
        assert_eq!(secrets::lookup(&key).unwrap().as_deref(), Some("heslo"));
        fields.user = "jiny".to_owned();
        let error = app.caldav_save(&vault, &fields, false).unwrap_err();
        assert_eq!(error.field, Some(FormField::Password));
        // Odpojení smaže záznam i heslo, stav synchronizace ve vaultu nechá.
        let state = dir.path().join(STATE_FILE);
        fs::create_dir_all(state.parent().unwrap()).unwrap();
        fs::write(&state, "{}").unwrap();
        app.caldav_disconnect(&vault).unwrap();
        assert!(app.caldav_disconnecting(&vault));
        settle(&mut app);
        assert!(!app.caldav_disconnecting(&vault));
        assert!(app.caldav_connection_of(&vault).is_none());
        assert_eq!(secrets::lookup(&key).unwrap(), None);
        assert!(state.exists());
        assert!(app.caldav_disconnect(&vault).is_err(), "není co odpojit");
    }

    #[test]
    fn without_a_keyring_the_password_is_readable_only_with_consent_and_moves_later() {
        let dir = vault_dir(&[("a.md", "A")]);
        let vault = real_vault_path(dir.path());
        let (_config, mut app, file) = place();
        let fields = form("https://server.example/cal/ukoly/");
        {
            let _tool = secrets::tests::no_tool();
            app.caldav_save(&vault, &fields, false).unwrap();
            assert!(matches!(saved(&mut app), Err(SaveError::NoKeyring(_))));
            assert!(!file.exists(), "bez souhlasu se nic nezapíše");
            app.caldav_save(&vault, &fields, true).unwrap();
            assert!(saved(&mut app).unwrap().contains("sync.toml"));
            assert!(fs::read_to_string(&file).unwrap().contains("heslo"));
            assert_eq!(
                app.caldav_connection_of(&vault).unwrap().password,
                SecretState::Plain
            );
            // Další úprava se na čitelné heslo znovu neptá.
            let again = CalendarForm {
                password: None,
                interval: 5,
                ..fields.clone()
            };
            app.caldav_save(&vault, &again, false).unwrap();
            assert!(saved(&mut app).is_ok());
            assert!(fs::read_to_string(&file).unwrap().contains("heslo"));
        }
        // Klíčenka je zpátky: běh heslo přesune.
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let record = SyncConnections::load(&file)
            .unwrap()
            .caldav(&vault)
            .cloned()
            .unwrap();
        assert_eq!(run_password(&record, &file).unwrap(), "heslo");
        assert!(!fs::read_to_string(&file).unwrap().contains("heslo"));
        let key = secrets::vault_key(PASSWORD, &vault);
        assert_eq!(secrets::lookup(&key).unwrap().as_deref(), Some("heslo"));
        let record = SyncConnections::load(&file)
            .unwrap()
            .caldav(&vault)
            .cloned()
            .unwrap();
        assert_eq!(run_password(&record, &file).unwrap(), "heslo");
        // Bez hesla běh řekne, co udělat.
        secrets::clear(&key).unwrap();
        let error = run_password(&record, &file).unwrap_err();
        assert!(error.contains("Nastavení → Vaulty"), "{error}");
    }

    #[test]
    fn a_new_password_takes_the_other_slot_and_a_failed_write_keeps_the_old_one() {
        use std::os::unix::fs::PermissionsExt as _;
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let dir = vault_dir(&[("a.md", "A")]);
        let vault = real_vault_path(dir.path());
        let (config, mut app, file) = place();
        let keys = vault_keys(&vault);
        let stored = |slot: usize| secrets::lookup(&keys[slot]).unwrap();
        let record = || {
            SyncConnections::load(&file)
                .unwrap()
                .caldav(&vault)
                .cloned()
                .unwrap()
        };
        let fields = form("https://server.example/cal/ukoly/");
        app.caldav_save(&vault, &fields, false).unwrap();
        saved(&mut app).unwrap();
        assert_eq!((stored(0).as_deref(), stored(1)), (Some("heslo"), None));

        // Zápis záznamu selže: platí dál původní záznam i heslo a nové v klíčence nezůstane.
        let writable = |on: bool| {
            let mode = if on { 0o755 } else { 0o555 };
            fs::set_permissions(config.path(), fs::Permissions::from_mode(mode)).unwrap();
        };
        let before = fs::read_to_string(&file).unwrap();
        let changed = CalendarForm {
            password: Some("nove-heslo".to_owned()),
            interval: 30,
            ..fields.clone()
        };
        writable(false);
        app.caldav_save(&vault, &changed, false).unwrap();
        let result = saved(&mut app);
        writable(true);
        assert!(matches!(result, Err(SaveError::Form(_))), "{result:?}");
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert_eq!((stored(0).as_deref(), stored(1)), (Some("heslo"), None));
        assert_eq!(run_password(&record(), &file).unwrap(), "heslo");

        // Povedená změna přepne místo a staré heslo smaže.
        app.caldav_save(&vault, &changed, false).unwrap();
        saved(&mut app).unwrap();
        assert!(
            fs::read_to_string(&file)
                .unwrap()
                .contains("password-slot = 1")
        );
        assert_eq!(
            (stored(0), stored(1).as_deref()),
            (None, Some("nove-heslo"))
        );
        assert_eq!(run_password(&record(), &file).unwrap(), "nove-heslo");
        let all = SyncConnections::load(&file).unwrap();
        assert_eq!(live_keys(&all, &vault), Some(keys[1].clone()));
        assert_eq!(
            app.caldav_connection_of(&vault).unwrap().password,
            SecretState::Checking(keys[1].clone())
        );
        // Úprava bez hesla místo nemění; další heslo se vrátí na první.
        let kept = CalendarForm {
            password: None,
            ..fields.clone()
        };
        app.caldav_save(&vault, &kept, false).unwrap();
        saved(&mut app).unwrap();
        assert_eq!((record().password_slot, record().interval), (1, 0));
        assert_eq!(stored(1).as_deref(), Some("nove-heslo"));
        app.caldav_save(&vault, &fields, false).unwrap();
        saved(&mut app).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("password-slot"));
        assert_eq!((stored(0).as_deref(), stored(1)), (Some("heslo"), None));

        // Odpojení smaže obě místa, i zbytek, na který záznam neodkazoval.
        secrets::store(&keys[1], "zbytek", "zbytek").unwrap();
        app.caldav_disconnect(&vault).unwrap();
        settle(&mut app);
        assert_eq!((stored(0), stored(1)), (None, None));
    }

    /// Kalendář v paměti.
    #[derive(Default)]
    struct Memory {
        items: RefCell<BTreeMap<String, (u32, String)>>,
    }

    impl Memory {
        fn add(&self, name: &str, body: &str) {
            let data = format!("BEGIN:VCALENDAR\nBEGIN:VTODO\n{body}\nEND:VTODO\nEND:VCALENDAR\n");
            self.items
                .borrow_mut()
                .insert(format!("/ukoly/{name}.ics"), (1, data));
        }

        /// Změna položek s názvem z `summaries` jiným klientem.
        fn edit(&self, summaries: &[&str], change: impl Fn(&mut Todo)) {
            for entry in self.items.borrow_mut().values_mut() {
                let mut todo = Todo::parse(&entry.1).unwrap();
                let summary = todo.text("SUMMARY").unwrap_or_default();
                if summaries.contains(&summary.as_str()) {
                    change(&mut todo);
                    *entry = (entry.0 + 1, todo.render());
                }
            }
        }

        fn text(&self) -> String {
            let items = self.items.borrow();
            items.values().map(|(_, data)| data.clone()).collect()
        }
    }

    impl Calendar for Memory {
        fn id(&self) -> String {
            "https://server.example/ukoly/".to_owned()
        }

        fn changes(&self, _token: Option<&str>) -> Result<Changes, String> {
            let items = self.items.borrow();
            Ok(Changes {
                token: Some("t".to_owned()),
                changed: items
                    .iter()
                    .map(|(href, (version, _))| Listed {
                        href: href.clone(),
                        etag: format!("v{version}"),
                    })
                    .collect(),
                removed: Vec::new(),
                full: true,
            })
        }

        fn fetch(&self, hrefs: &[String]) -> Result<Vec<Fetched>, String> {
            let items = self.items.borrow();
            Ok(hrefs
                .iter()
                .filter_map(|href| {
                    let (version, data) = items.get(href)?;
                    Some(Fetched {
                        href: href.clone(),
                        etag: format!("v{version}"),
                        data: data.clone(),
                    })
                })
                .collect())
        }

        fn href_for(&self, uid: &str) -> String {
            format!("/ukoly/{uid}.ics")
        }

        fn put(&self, href: &str, data: &str, condition: Condition<'_>) -> Result<Outcome, String> {
            let mut items = self.items.borrow_mut();
            let current = items.get(href).map(|(version, _)| format!("v{version}"));
            let allowed = match condition {
                Condition::New => current.is_none(),
                Condition::Unchanged(etag) => current.as_deref() == Some(etag),
            };
            if !allowed {
                return Ok(Outcome::Conflict);
            }
            let version = items.get(href).map_or(1, |(version, _)| version + 1);
            items.insert(href.to_owned(), (version, data.to_owned()));
            Ok(Outcome::Done(Some(format!("v{version}"))))
        }

        fn delete(&self, href: &str, etag: &str) -> Result<Outcome, String> {
            let mut items = self.items.borrow_mut();
            match items.get(href) {
                Some((version, _)) if format!("v{version}") != etag => Ok(Outcome::Conflict),
                _ => {
                    items.remove(href);
                    Ok(Outcome::Done(None))
                }
            }
        }
    }

    /// Údaje běhu nad vaultem ve složce `root` s výchozím nastavením úkolů.
    fn job(root: &Path, places: Places, history: bool) -> Job {
        Job {
            vault: Vault::open(root).unwrap(),
            record: CalDavConnection::default(),
            file: PathBuf::new(),
            statuses: TaskStatuses::default(),
            toggle: ToggleOptions::new(jiff::civil::date(2027, 1, 1)),
            confirmed_deletes: Vec::new(),
            dry_run: false,
            places,
            history: history.then(HistorySettings::default),
        }
    }

    #[test]
    fn a_run_uploads_tasks_places_new_ones_and_keeps_a_losing_note_once() {
        let plan =
            "- [ ] N\u{e1}kup 📅 2027-01-05\n- [ ] Dopis 📅 2027-01-06\n- [ ] Bez term\u{ed}nu\n";
        let dir = vault_dir(&[("Plan.md", plan)]);
        let read = |path: &str| fs::read_to_string(dir.path().join(path)).unwrap();
        let calendar = Memory::default();
        calendar.add("a", "UID:a\nSUMMARY:Zavolat\nDUE;VALUE=DATE:20270109");

        // Úkoly s termínem se nahrají; položka ze služby skončí v denní poznámce dne termínu.
        let daily_job = job(
            dir.path(),
            places(Some(daily(None)), None, "Schr\u{e1}nka"),
            true,
        );
        let report = run_with(&daily_job, &calendar).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!((report.uploaded, report.added_local), (2, 1));
        assert!(calendar.text().contains("SUMMARY:Dopis"));
        assert!(!calendar.text().contains("Bez term"));
        let note = read("Denn\u{ed}/2027-01-09.md");
        assert!(
            note.contains("- [ ] Zavolat") && note.contains("2027-01-09"),
            "{note}"
        );
        assert_eq!(read("Plan.md"), plan);
        let quiet = run_with(&daily_job, &calendar).unwrap();
        assert_eq!(
            (quiet.uploaded, quiet.added_local, quiet.changed_local),
            (0, 0, 0)
        );

        // S vypnutou volbou (nebo modulem denních poznámek) jde nový úkol do sběrné poznámky.
        calendar.add("b", "UID:b\nSUMMARY:Podat\nDUE;VALUE=DATE:20270110");
        let inbox_job = job(dir.path(), places(None, None, "Schr\u{e1}nka"), true);
        let report = run_with(&inbox_job, &calendar).unwrap();
        assert_eq!(report.added_local, 1);
        let inbox = read("Schr\u{e1}nka.md");
        assert!(
            inbox.starts_with("# Schr\u{e1}nka\n") && inbox.contains("- [ ] Podat"),
            "{inbox}"
        );
        assert!(!dir.path().join("Denn\u{ed}/2027-01-10.md").exists());

        // Dva prohrané konflikty v jedné poznámce: do historie jde jen jednou.
        let vault = Vault::open(dir.path()).unwrap();
        let versions = || samar_core::history::snapshots(&vault, "Plan.md").len();
        assert_eq!(versions(), 0);
        let conflict = |local: &str, remote: &str| {
            calendar.edit(&["N\u{e1}kup", "Dopis"], |todo| {
                todo.set("DUE", "VALUE=DATE", remote);
                todo.set("LAST-MODIFIED", "", "20990101T000000Z");
            });
            fs::write(dir.path().join("Plan.md"), plan.replace("2027-01-0", local)).unwrap();
        };
        conflict("2027-02-0", "20270120");
        let report = run_with(&inbox_job, &calendar).unwrap();
        assert_eq!(report.conflicts, 2, "{report:?}");
        assert_eq!(read("Plan.md").matches("📅 2027-01-20").count(), 2);
        assert_eq!(versions(), 1);
        // S vypnutou historií se neukládá nic.
        conflict("2027-03-0", "20270125");
        let report =
            run_with(&job(dir.path(), inbox_job.places.clone(), false), &calendar).unwrap();
        assert_eq!(report.conflicts, 2, "{report:?}");
        assert_eq!(read("Plan.md").matches("📅 2027-01-25").count(), 2);
        assert_eq!(versions(), 1);
    }

    /// Otevře vault s připojeným kalendářem a zapnutým modulem.
    fn connected(interval: u32) -> (tempfile::TempDir, tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", "- [ ] úkol 📅 2026-11-12\n")]);
        let (config, mut app, file) = place();
        SyncConnections::update(&file, |all| {
            all.set_caldav(CalDavConnection {
                vault: dir.path().to_owned(),
                url: "https://server.example/cal/ukoly/".to_owned(),
                user: "user".to_owned(),
                interval,
                ..CalDavConnection::default()
            });
        })
        .unwrap();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        (dir, config, app)
    }

    #[test]
    fn nothing_runs_without_the_module_a_connection_or_during_a_file_sync() {
        let _tool = secrets::tests::no_tool();
        let dir = vault_dir(&[("a.md", "A")]);
        let (_config, mut app, _file) = place();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(app.module_on(modules::CALDAV));
        let _ = app.update(Message::CalDavNow);
        assert!(!app.caldav_running());
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("Nastavení → Vaulty"))
        );
        assert!(app.caldav_status().is_none());
        // Automatický běh první synchronizaci nespustí.
        let (_dir, _config, mut app) = connected(1);
        assert_eq!(app.caldav.interval, 1);
        assert!(app.caldav_scheduled());
        app.caldav_start(false);
        assert!(!app.caldav_running(), "první běh jen ručně, s plánem");
        let start = Instant::now();
        let _ = app.caldav_poll(start);
        assert!(app.caldav.next.is_some());
        let _ = app.caldav_poll(start + Duration::from_secs(120));
        assert!(!app.caldav_running());
    }

    #[test]
    fn the_dialog_confirms_exactly_the_held_deletions_and_enter_never_deletes() {
        let _tool = secrets::tests::no_tool();
        let (_dir, _config, mut app) = connected(0);
        let held = vec!["/cal/a.ics".to_owned(), "/cal/b.ics".to_owned()];
        let ask = |app: &mut Samar, first| {
            app.prompt = Some(Prompt::ConfirmTasks {
                first,
                lines: vec!["plán".to_owned()],
                deletes: held.clone(),
            });
        };
        // Enter mazání nepotvrdí.
        ask(&mut app, false);
        let _ = app.update(Message::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
            modifiers: iced::keyboard::Modifiers::empty(),
            handled: false,
        });
        assert!(app.prompt.is_none() && app.caldav.confirmed.is_empty());
        assert_eq!(app.caldav.declined, held);
        // Zrušení taky ne.
        ask(&mut app, false);
        let _ = app.update(Message::PromptCancel);
        assert!(app.caldav.confirmed.is_empty() && !app.caldav.first_approved);
        // Potvrzení pustí běh přesně s tím seznamem; bez klíčenky skončí chybou s návodem.
        ask(&mut app, true);
        app.caldav.plan_waiting = true;
        let _ = app.update(Message::PromptSubmit);
        assert!(app.caldav.first_approved && !app.caldav.plan_waiting);
        assert!(app.caldav.declined.is_empty());
        assert!(app.caldav_running(), "běh se spustil");
        assert!(app.caldav.confirmed.is_empty(), "seznam převzal běh");
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.caldav_running() && Instant::now() < deadline {
            assert!(app.sync_tick().is_some(), "aplikace se budí");
            std::thread::sleep(Duration::from_millis(10));
            let _ = app.update(Message::Tick(Instant::now()));
        }
        let (status, failed) = app.caldav_status().unwrap();
        assert!(failed && status.starts_with("Úkoly "), "{status}");
    }

    #[test]
    fn approvals_and_results_stay_with_their_vault_and_calendar() {
        let _tool = secrets::tests::no_tool();
        let (dir, config, mut app) = connected(5);
        app.caldav.first_approved = true;
        app.caldav.declined = vec!["/cal/x.ics".to_owned()];
        app.caldav.last = Some(("10:00".to_owned(), Ok(Report::default())));
        assert_eq!(
            app.caldav_status(),
            Some(("Úkoly 10:00: beze změn".to_owned(), false))
        );
        // Obnovení beze změny stav nechá.
        app.caldav_refresh().unwrap();
        assert!(app.caldav.first_approved);
        // Jiná adresa téhož vaultu: souhlas s plánem neplatí a dialog zmizí.
        app.prompt = Some(Prompt::ConfirmTasks {
            first: true,
            lines: Vec::new(),
            deletes: Vec::new(),
        });
        SyncConnections::update(&config.path().join("sync.toml"), |all| {
            all.edit_caldav(dir.path(), |c| {
                c.url = "https://server.example/cal/jiny/".to_owned();
            });
        })
        .unwrap();
        app.caldav_refresh().unwrap();
        assert!(!app.caldav.first_approved && app.prompt.is_none());
        assert!(app.caldav.declined.is_empty() && app.caldav_status().is_none());
        // Jiný vault taky začíná s prázdným stavem a bez intervalu.
        app.caldav.last = Some(("10:00".to_owned(), Ok(Report::default())));
        let other = vault_dir(&[("b.md", "B")]);
        let _ = app.update(Message::OpenVault(other.path().to_owned()));
        assert!(app.caldav_status().is_none() && app.caldav.interval == 0);
        assert!(!app.caldav_scheduled());
    }
}
