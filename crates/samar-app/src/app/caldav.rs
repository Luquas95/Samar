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
use samar_sync::caldav::sync::{self as engine, Conflict, HeldDelete, Options, Report};

use super::keyring::{Background, SecretState};
use super::keyring_cleanup::keyring_gate;
use super::sync::{SHOWN_NAMES, STAYS_WAITING, Status, named, waiting_deletes};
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

/// Uložené heslo patřilo jinému serveru nebo uživateli.
const ASK_PASSWORD_AGAIN: &str = "Server nebo uživatel se změnil, zadej heslo znovu.";

const HTTP_REFUSED: &str = "Adresa začíná http://, heslo i úkoly by šly bez šifrování. Použij https://, nebo níže zapni Povolit nešifrované http://.";

/// Adresa po uložení není kalendář pro úkoly; aplikace rovnou hledá, co na serveru je.
const NOT_A_CALENDAR: &str = "Na téhle adrese není kalendář pro úkoly, připojení se neuložilo. Hledám kalendáře na serveru, vyber jeden níže.";

/// Připojení je uložené, server se ale nepodařilo zastihnout.
pub(crate) const UNVERIFIED: &str = "Uloženo, zatím neověřeno";

/// Ověří adresu a přihlášení na serveru.
pub(crate) type Verify = fn(&CalDavConnection, &str) -> Check;

/// Skutečné ověření na serveru.
#[cfg(not(test))]
fn server_check(record: &CalDavConnection, password: &str) -> Check {
    match CalDav::new(&record.url, &record.user, password, record.allow_http) {
        Ok(calendar) => calendar.check(),
        Err(error) => Check::Unexpected(error),
    }
}

/// Testy na síť nesahají: adresa platí za ověřenou, dokud test neurčí jinak
/// ([`CalDavState::verify`]).
#[cfg(test)]
fn server_check(_: &CalDavConnection, _: &str) -> Check {
    Check::Ok
}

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
    /// Vault se s tímto kalendářem ještě nesynchronizoval.
    pub first: bool,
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
    run: Background<Result<Stored, Unsaved>>,
}

/// Proč se připojení neuložilo.
#[derive(Debug)]
enum Unsaved {
    Error(SaveError),
    /// Na adrese není kalendář pro úkoly: formulář má rovnou hledat kalendáře.
    NotCalendar,
}

impl From<SaveError> for Unsaved {
    fn from(error: SaveError) -> Self {
        Self::Error(error)
    }
}

/// Uložené připojení.
#[derive(Debug)]
struct Stored {
    vault: PathBuf,
    /// Server adresu i přihlášení potvrdil; jinak neodpovídal a nese technický důvod.
    unverified: Option<String>,
    /// Vault se s tímto kalendářem ještě nespojoval (nové připojení nebo jiný kalendář).
    fresh: bool,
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
    /// Adresa není kalendář pro úkoly: formulář má rovnou hledat kalendáře na serveru.
    pub find: bool,
    /// Nové připojení otevřeného vaultu: rovnou se má spočítat plán první synchronizace.
    pub plan: bool,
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
    /// Konflikty posledního běhu, který nějaké měl. Zůstávají i po dalších bězích bez
    /// konfliktu, aby šlo dohledat, co se zahodilo; smaže je až odpojení kalendáře.
    conflicts: Vec<Conflict>,
    /// Čas běhu, ve kterém ty konflikty vznikly.
    conflicts_at: String,
    /// Mazání, která čekala na potvrzení, než poslední běh selhal: chyba běhu čekající dotaz
    /// neschová.
    held: Vec<HeldDelete>,
    /// Co o minulých bězích říká stavový soubor vaultu (čas posledního běhu, počet čekajících
    /// mazání). Platí, dokud v tomto spuštění aplikace žádný běh neskončil.
    earlier: Option<(String, usize, bool)>,
    /// Kdy se spustí další automatická synchronizace.
    next: Option<Instant>,
    /// Mazání potvrzená v dialogu; použijí se v dalším běhu.
    confirmed: Vec<String>,
    /// Uživatel schválil plán první synchronizace (dál už se jen synchronizuje).
    first_approved: bool,
    /// Plán první synchronizace je spočítaný a čeká na potvrzení.
    plan_waiting: bool,
    /// Ověření adresy při uložení; `None` = skutečný server (testy si dosadí vlastní odpověď).
    verify: Option<Verify>,
    /// Vault, adresa a interval, ke kterým stav patří (`None` = není připojený).
    root: Option<PathBuf>,
    url: Option<String>,
    interval: u32,
    probe: Option<ProbeRun>,
    save: Option<SaveRun>,
    pub(super) consent: Option<Consent>,
    disconnects: Vec<Disconnect>,
}

/// Čekající změny jen ruší úkoly v poznámkách a v kalendáři nic nemažou.
fn only_cancels(held: &[HeldDelete]) -> bool {
    !held.is_empty() && held.iter().all(|held| held.local)
}

/// „N smazání čeká na potvrzení“; když se nic nemaže a úkoly se jen označí jako zrušené,
/// „N zrušení…“, stejně jako se jmenuje dotaz.
fn waiting_tasks(held: &[HeldDelete]) -> String {
    let text = waiting_deletes(held.len());
    if only_cancels(held) {
        text.replace("smazání", "zrušení")
    } else {
        text
    }
}

/// Totéž pro stav ze stavového souboru, kde se ví jen počet a druh změny.
fn waiting_earlier(count: usize, cancels: bool) -> String {
    let text = waiting_deletes(count);
    if cancels {
        text.replace("smazání", "zrušení")
    } else {
        text
    }
}

/// Dotaz, který má běh uživateli položit.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Question {
    /// Plán první synchronizace (jinak mazání, které čeká na potvrzení).
    first: bool,
    lines: Vec<String>,
    deletes: Vec<String>,
    /// Kde by čekající mazání něco změnilo.
    side: Side,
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
    .map(|(count, what)| format!("{what}: {}.", tasks(count)))
    .collect();
    if !report.conflicts.is_empty() {
        lines.push(format!(
            "Na obou stranách se liší: {}. Platí novější změna.",
            plural(report.conflicts.len(), "údaj", "údaje", "údajů")
        ));
        lines.extend(conflict_lines(&report.conflicts));
    }
    if !report.held_deletes.is_empty() {
        lines.push(format!(
            "Na potvrzení čeká smazání: {}.",
            tasks(report.held_deletes.len())
        ));
        lines.extend(named_deletes(&report.held_deletes));
    }
    if lines.is_empty() {
        lines.push("Poznámky i kalendář jsou stejné, nic se nezmění.".to_owned());
    }
    lines.extend(report.errors.iter().cloned());
    lines
}

/// Čekající mazání jmenovitě, zvlášť kalendář a zvlášť poznámky; z každé skupiny nejvýš
/// [`SHOWN_NAMES`] názvů.
fn named_deletes(held: &[HeldDelete]) -> Vec<String> {
    [
        (false, "Smaže se v kalendáři:"),
        (true, "Označí se jako zrušené v poznámkách:"),
    ]
    .into_iter()
    .filter_map(|(local, title)| {
        let names: Vec<&str> = held
            .iter()
            .filter(|held| held.local == local)
            .map(|held| match held.summary.trim() {
                "" => "(bez názvu)",
                name => name,
            })
            .collect();
        named(title, &names)
    })
    .collect()
}

/// Kde by čekající mazání něco změnilo; podle toho se jmenuje dotaz i jeho tlačítko.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// Úkoly se jen označí v poznámkách jako zrušené.
    Notes,
    /// Úkoly se smažou v kalendáři.
    Calendar,
    Both,
}

impl Side {
    fn of(held: &[HeldDelete]) -> Self {
        let notes = held.iter().any(|held| held.local);
        let calendar = held.iter().any(|held| !held.local);
        match (notes, calendar) {
            (true, false) => Self::Notes,
            (false, _) => Self::Calendar,
            (true, true) => Self::Both,
        }
    }

    /// Nadpis dotazu na čekající mazání.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Notes => "Potvrdit zrušení úkolů",
            Self::Calendar => "Potvrdit smazání úkolů v kalendáři",
            Self::Both => "Potvrdit zrušení a smazání úkolů",
        }
    }

    /// Tlačítko, které čekající mazání potvrdí, a jeho bublina.
    pub(crate) fn confirm(self) -> (&'static str, &'static str) {
        match self {
            Self::Notes => (
                "Označit jako zrušené",
                "Označit uvedené úkoly v poznámkách jako zrušené a synchronizovat",
            ),
            Self::Calendar => (
                "Smazat v kalendáři",
                "Smazat uvedené úkoly v kalendáři a synchronizovat",
            ),
            Self::Both => (
                "Potvrdit a synchronizovat",
                "Provést synchronizaci úkolů i s uvedeným zrušením a smazáním",
            ),
        }
    }
}

/// Řádky pro dialog s mazáním, které čeká na potvrzení. O úkolech, které se v poznámkách jen
/// označí jako zrušené, se neříká, že zmizí.
fn delete_lines(held: &[HeldDelete]) -> Vec<String> {
    let (first, last) = match Side::of(held) {
        Side::Notes => (
            format!(
                "Synchronizace by najednou označila jako zrušené {}. Z\u{a0}poznámek nic nezmizí.",
                tasks(held.len())
            ),
            "Častěji je to chyba (vyprázdněný kalendář) než záměr. Potvrď to jen tehdy, když jsi \
             ty úkoly v kalendáři opravdu smazal.",
        ),
        Side::Calendar => (
            format!(
                "Synchronizace by najednou smazala v kalendáři {}.",
                tasks(held.len())
            ),
            "Častěji je to chyba (přesunutá složka) než záměr. Potvrď to jen tehdy, když ty \
             úkoly z poznámek opravdu měly zmizet.",
        ),
        Side::Both => (
            format!(
                "Synchronizace by najednou smazala nebo zrušila {}.",
                tasks(held.len())
            ),
            "Častěji je to chyba (přesunutá složka, vyprázdněný kalendář) než záměr. Potvrď to \
             jen tehdy, když to tak opravdu má být.",
        ),
    };
    let mut lines = vec![first];
    lines.extend(named_deletes(held));
    lines.push(last.to_owned());
    lines.push(STAYS_WAITING.to_owned());
    lines
}

/// Jeden konflikt: který úkol, čí hodnota zůstala a která se zahodila.
fn conflict_line(conflict: &Conflict) -> String {
    // Příčestí se shoduje s rodem údaje: „ponechán termín“, „ponechána priorita“.
    let ending = match conflict.field {
        "priorita" => "a",
        "plánované datum" | "datum dokončení" | "opakování" => "o",
        _ => "",
    };
    let value = |value: &str| match value.trim() {
        "" => "(prázdné)".to_owned(),
        // V uvozovkách, aby hodnota nesplynula s větou kolem.
        value => format!("„{value}“"),
    };
    let (kept_from, dropped_from) = if conflict.note_won {
        ("z poznámky", "z kalendáře")
    } else {
        ("z kalendáře", "z poznámky")
    };
    let name = match conflict.summary.trim() {
        "" => "(bez názvu)",
        name => name,
    };
    format!(
        "{name}: ponechán{ending} {} {} {kept_from}, {dropped_from} zahozen{ending} {}.",
        conflict.field,
        value(&conflict.kept),
        value(&conflict.dropped)
    )
}

/// Konflikty jmenovitě, nejvýš [`SHOWN_NAMES`] a počet zbylých.
fn conflict_lines(conflicts: &[Conflict]) -> Vec<String> {
    let mut lines: Vec<String> = conflicts
        .iter()
        .take(SHOWN_NAMES)
        .map(conflict_line)
        .collect();
    if conflicts.len() > SHOWN_NAMES {
        lines.push(format!("a další {}", conflicts.len() - SHOWN_NAMES));
    }
    lines
}

/// Cesty položek, kterými se čekající mazání potvrzuje.
fn hrefs(held: &[HeldDelete]) -> Vec<String> {
    held.iter().map(|held| held.href.clone()).collect()
}

/// Dotaz na mazání, které po běhu čeká na potvrzení.
fn delete_question(held: &[HeldDelete]) -> Option<Question> {
    (!held.is_empty()).then(|| Question {
        first: false,
        lines: delete_lines(held),
        deletes: hrefs(held),
        side: Side::of(held),
    })
}

/// Na co se má běh hned zeptat. Automatický běh dialog neotevírá: čekající mazání ukáže stavový
/// řádek a karta vaultu a dotaz otevře až uživatel ([`Samar::caldav_ask`]).
fn question(dry_run: bool, manual: bool, report: &Report) -> Option<Question> {
    if dry_run {
        return Some(Question {
            first: true,
            lines: plan_lines(report),
            deletes: hrefs(&report.held_deletes),
            side: Side::of(&report.held_deletes),
        });
    }
    delete_question(&report.held_deletes).filter(|_| manual)
}

/// Souhrn běhu pro stavový řádek a kartu vaultu.
fn summary(report: &Report) -> String {
    // Konflikty první: stavový řádek dlouhý souhrn zkrátí a o ně nesmí přijít.
    let mut parts: Vec<String> = [
        (
            report.conflicts.len(),
            ["konflikt", "konflikty", "konfliktů"],
        ),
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
        (
            report.changed_local,
            [
                "změněn v poznámkách",
                "změněny v poznámkách",
                "změněno v poznámkách",
            ],
        ),
        (report.cancelled_local, ["zrušen", "zrušeny", "zrušeno"]),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, [one, few, many])| plural(count, one, few, many))
    .collect();
    // „Beze změn“ vedle chyby nebo čekajícího mazání by mátlo.
    if parts.is_empty() && report.errors.is_empty() && report.held_deletes.is_empty() {
        parts.push("beze změn".to_owned());
    }
    if !report.held_deletes.is_empty() {
        parts.push(waiting_tasks(&report.held_deletes));
    }
    if !report.errors.is_empty() {
        parts.push(format!("nepovedlo se: {}", report.errors.len()));
    }
    parts.join(", ")
}

/// Chyba běhu srozumitelně: věta pro uživatele a technický důvod stranou.
fn run_error(error: &str) -> (String, Option<String>) {
    let error = connection_error(error.to_owned());
    (error.text, error.detail)
}

/// Je chyba běhu nedostupný server?
fn is_unreachable(error: &str) -> bool {
    error.starts_with(UNREACHABLE)
}

/// Začátek chyby klienta, když se se serverem nejde spojit.
const UNREACHABLE: &str = "Spojení s kalendářem se nezdařilo";

/// Chyba spojení se serverem srozumitelně, technický důvod stranou.
fn connection_error(error: String) -> FormError {
    if is_unreachable(&error) {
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
    /// Vault dosud připojený nebyl, nebo byl k jinému kalendáři.
    fresh: bool,
}

/// Platí uložené heslo i pro adresu a uživatele z formuláře? Patří jen ke stejnému serveru a
/// uživateli.
pub(crate) fn keeps_password(saved_url: &str, saved_user: &str, form: &CalendarForm) -> bool {
    same_server(saved_url, form.url.trim()) && saved_user == form.user.trim()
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
    ///
    /// Předtím adresu ověří jako „Ověřit připojení“: co není kalendář pro úkoly nebo kam se nejde
    /// přihlásit, se neuloží. Server, který neodpovídá, uložení nebrání.
    fn run(self, verify: Verify) -> Result<Stored, Unsaved> {
        let mut unverified = None;
        match self.password.read() {
            Ok(password) => match verify(&self.record, &password) {
                Check::Ok => {}
                Check::Unreachable(error) => unverified = Some(error),
                Check::NotTasks => return Err(Unsaved::NotCalendar),
                check => {
                    if let Err(error) = verdict(check) {
                        return Err(SaveError::Form(error).into());
                    }
                }
            },
            // Heslo v klíčence chybí: bez něj připojení nemá smysl.
            Err(error) if error.detail.is_none() => return Err(SaveError::Form(error).into()),
            // Klíčenka neodpověděla; nezměněné heslo v ní zůstává, ověří ho první běh.
            Err(error) => unverified = error.detail,
        }
        let stored = self.store()?;
        Ok(Stored {
            unverified,
            ..stored
        })
    }

    /// Zapíše heslo a záznam připojení.
    fn store(self) -> Result<Stored, SaveError> {
        let _gate = keyring_gate();
        let fresh = self.fresh;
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
            // Čitelné heslo, se kterým uživatel souhlasil právě teď, zůstane v souboru.
            Source::Plain(text) if self.plain => record.password = Some(text),
            // Jinak se ho uložení pokusí přesunout do klíčenky; bez ní zůstane, kde je. Běh
            // synchronizace se o přesun nepokouší, klíčenka by se ptala při každém.
            Source::Plain(text) => {
                // Na místo u čitelného hesla žádný záznam neodkazuje, nic platného se nepřepíše.
                let key = slot_key(&record.vault, now);
                if secrets::store(&key, &key, &text).is_ok() {
                    written = Some(key);
                } else {
                    let _ = secrets::clear(&key);
                    record.password = Some(text);
                }
            }
            Source::Keyring(_) => {}
        }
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
            unverified: None,
            fresh,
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
    statuses: TaskStatuses,
    toggle: ToggleOptions,
    confirmed_deletes: Vec<String>,
    dry_run: bool,
    places: Places,
    /// Nastavení historie verzí (`None` = modul je vypnutý).
    history: Option<HistorySettings>,
}

/// Heslo pro běh; čeká na klíčenku, takže jen na pozadí. Čitelné heslo ze souboru se použije tak,
/// jak je: do klíčenky ho přesouvá jen uložení připojení ([`SavePlan::store`]), jinak by se
/// klíčenka ptala při každém běhu.
fn run_password(record: &CalDavConnection) -> Result<String, String> {
    if let Some(text) = record.password.as_ref().filter(|text| !text.is_empty()) {
        return Ok(text.clone());
    }
    let _gate = keyring_gate();
    let key = slot_key(&record.vault, record.password_slot);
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
    let password = run_password(record)?;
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
        self.caldav.confirmed = deletes;
        self.caldav_start(true);
    }

    /// Otevře dotaz synchronizace nad oknem. Klávesnici si vezme: co uživatel právě píše, nesmí
    /// skončit v poznámce a Enter patří dotazu.
    fn caldav_show(&mut self, asked: Question) {
        self.caldav.plan_waiting = asked.first;
        self.ask_over_settings(Prompt::ConfirmTasks {
            first: asked.first,
            lines: asked.lines,
            deletes: asked.deletes,
            side: asked.side,
        });
    }

    /// Kliknutí na stav úkolů: otevře dotaz, který čeká na potvrzení (plán první synchronizace
    /// znovu spočítá), jinak Nastavení → Vaulty.
    pub(super) fn caldav_ask(&mut self) -> Task<Message> {
        if self.prompt.is_some() {
            return Task::none();
        }
        if self.caldav.plan_waiting {
            self.caldav_start(true);
            return Task::none();
        }
        // Po spuštění aplikace se ví jen počet: které úkoly to jsou, zjistí běh a zeptá se.
        if self.caldav_held_earlier() > 0 {
            self.caldav_start(true);
            return Task::none();
        }
        match delete_question(self.caldav_held()) {
            Some(asked) => {
                self.caldav_show(asked);
                Task::none()
            }
            None => self.open_vaults(),
        }
    }

    /// Otevře Nastavení na stránce Vaulty.
    pub(super) fn open_vaults(&mut self) -> Task<Message> {
        let opened = self.open_settings();
        let shown = self.settings_update(super::settings::SettingsMessage::Section(
            super::settings::VAULTS,
        ));
        Task::batch([opened, shown])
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
                verify: self.caldav.verify,
                ..CalDavState::default()
            };
            // Dialog s plánem starého připojení by potvrdil běh s novým.
            if matches!(self.prompt, Some(Prompt::ConfirmTasks { .. })) {
                self.sync_prompt_gone();
            }
        }
        if self.caldav.interval != interval {
            self.caldav.next = None;
        }
        if (other_vault || self.caldav.url != url) && self.caldav.last.is_none() {
            self.caldav.earlier = match (&root, &url) {
                (Some(root), Some(_)) => engine::earlier(root).and_then(|(at, held, cancels)| {
                    let at = crate::clock::local(jiff::Timestamp::try_from(at).ok()?);
                    Some((at.strftime("%-d. %-m. v %H:%M").to_string(), held, cancels))
                }),
                _ => None,
            };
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

    /// Stav pro stavový řádek a kartu vaultu (`None`, když se úkoly nesynchronizují). Text pro
    /// stavový řádek je vždy krátký a na jeden řádek; podrobnosti jsou v bublině a na kartě.
    pub(crate) fn caldav_state(&self) -> Option<Status> {
        if !self.module_on(modules::CALDAV) {
            return None;
        }
        if let Some(run) = &self.caldav.running
            && Some(&run.root) == self.caldav.root.as_ref()
        {
            return Some(Status::plain("Úkoly: probíhá…"));
        }
        if self.caldav.plan_waiting {
            return Some(Status {
                asks: true,
                ..Status::plain("Úkoly: první synchronizace čeká na potvrzení")
            });
        }
        match &self.caldav.last {
            Some((at, Ok(report))) => {
                let full = format!("Úkoly {at}: {}", summary(report));
                let held = report.held_deletes.len();
                Some(Status {
                    label: if held > 0 {
                        format!("Úkoly: {}", waiting_tasks(&report.held_deletes))
                    } else if report.errors.is_empty() && !report.conflicts.is_empty() {
                        // Krátce, aby se vešel i do úzkého okna; zbytek souhrnu je v bublině.
                        format!(
                            "Úkoly {at}: {}",
                            plural(report.conflicts.len(), "konflikt", "konflikty", "konfliktů")
                        )
                    } else if report.errors.is_empty() {
                        full.lines().next().unwrap_or_default().to_owned()
                    } else {
                        format!("Úkoly: nepovedlo se ({})", report.errors.len())
                    },
                    full,
                    // Do bubliny: co se nepovedlo a co se při konfliktu zahodilo.
                    detail: Some(
                        report
                            .errors
                            .iter()
                            .cloned()
                            .chain(self.caldav_conflicts())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                    .filter(|detail| !detail.is_empty()),
                    bad: !report.errors.is_empty(),
                    asks: held > 0,
                    stays: !report.conflicts.is_empty(),
                })
            }
            Some((at, Err(error))) => {
                let (text, detail) = run_error(error);
                // Mazání, které čekalo před chybou, čeká dál a kliknutí otevře jeho dotaz.
                let held = self.caldav_held().len();
                Some(Status {
                    label: if held > 0 {
                        format!("Úkoly: nepovedlo se, {}", waiting_tasks(self.caldav_held()))
                    } else {
                        "Úkoly: nepovedlo se".to_owned()
                    },
                    full: format!("Úkoly {at}: nepovedlo se. {text}"),
                    detail,
                    bad: true,
                    asks: held > 0,
                    stays: false,
                })
            }
            // Po spuštění aplikace: mazání, které čekalo minule, čeká dál a je to vidět.
            None => match &self.caldav.earlier {
                Some((at, held, cancels)) if *held > 0 => {
                    let waiting = waiting_earlier(*held, *cancels);
                    Some(Status {
                        asks: true,
                        full: format!("Poslední synchronizace {at}: {waiting}."),
                        ..Status::plain(&format!("Úkoly: {waiting}"))
                    })
                }
                _ => None,
            },
        }
    }

    /// Kdy se úkoly synchronizovaly naposledy, podle stavového souboru (dokud v tomto spuštění
    /// žádný běh neskončil).
    pub(super) fn caldav_earlier(&self) -> Option<&str> {
        match (&self.caldav.last, &self.caldav.earlier) {
            (None, Some((at, ..))) => Some(at),
            _ => None,
        }
    }

    /// Věta o čekajícím mazání pro kartu vaultu.
    pub(super) fn caldav_waiting_text(&self) -> String {
        match self.caldav_held() {
            [] => waiting_earlier(self.caldav_held_earlier(), self.caldav_cancels_earlier()),
            held => waiting_tasks(held),
        }
    }

    /// Odkaz, který čekající dotaz otevře: jmenuje se podle toho, co dotaz udělá.
    pub(super) fn caldav_ask_label(&self) -> &'static str {
        let cancels = match self.caldav_held() {
            [] => self.caldav_held_earlier() > 0 && self.caldav_cancels_earlier(),
            held => only_cancels(held),
        };
        if cancels {
            "Potvrdit zrušení…"
        } else {
            "Potvrdit mazání…"
        }
    }

    /// Kolik mazání čeká podle stavového souboru, když o nich tohle spuštění ještě neví.
    fn caldav_held_earlier(&self) -> usize {
        match (&self.caldav.last, &self.caldav.earlier) {
            (None, Some((_, held, _))) if self.caldav.held.is_empty() => *held,
            _ => 0,
        }
    }

    /// Čekající změny ze stavového souboru jen ruší úkoly v poznámkách.
    fn caldav_cancels_earlier(&self) -> bool {
        matches!(&self.caldav.earlier, Some((_, _, true)))
    }

    /// Pro testy rozhraní: poslední běh skončil s tímto výsledkem.
    #[cfg(test)]
    pub(crate) fn caldav_finished(&mut self, report: Report) {
        self.caldav_done("10:00".to_owned(), Ok(report));
    }

    /// Zapíše výsledek běhu. Konflikty si pamatuje, dokud je nenahradí běh s dalšími.
    /// Chyba běhu nechá čekat mazání, které čekalo před ní.
    fn caldav_done(&mut self, at: String, result: Result<Report, String>) {
        match &result {
            Ok(report) if !report.conflicts.is_empty() => {
                self.caldav.conflicts = report.conflicts.clone();
                self.caldav.conflicts_at = at.clone();
            }
            Ok(_) => {}
            Err(_) => {
                if let Some((_, Ok(before))) = self.caldav.last.take() {
                    self.caldav.held = before.held_deletes;
                }
            }
        }
        self.caldav.last = Some((at, result));
    }

    /// Mazání, která čekají na potvrzení: z posledního běhu, po jeho chybě ta z běhu před ním.
    pub(super) fn caldav_held(&self) -> &[HeldDelete] {
        match &self.caldav.last {
            Some((_, Ok(report))) => &report.held_deletes,
            _ => &self.caldav.held,
        }
    }

    /// Co se při posledním konfliktu zahodilo (pro kartu vaultu a bublinu stavu): nadpis a pod
    /// ním úkoly jmenovitě. Bez konfliktu nic.
    pub(crate) fn caldav_conflicts(&self) -> Vec<String> {
        let conflicts = &self.caldav.conflicts;
        if conflicts.is_empty() || !self.module_on(modules::CALDAV) {
            return Vec::new();
        }
        let mut lines = vec![format!(
            "Konflikty z {} (platí novější změna):",
            self.caldav.conflicts_at
        )];
        lines.extend(conflict_lines(conflicts));
        lines
    }

    /// Pro testy rozhraní: odpověď serveru při ověření ukládaného připojení.
    #[cfg(test)]
    pub(crate) fn caldav_verify_with(&mut self, verify: Verify) {
        self.caldav.verify = Some(verify);
    }

    /// Krátký text stavu a jestli jde o chybu.
    #[cfg(test)]
    pub(crate) fn caldav_status(&self) -> Option<(String, bool)> {
        self.caldav_state().map(|state| (state.label, state.bad))
    }

    /// Kolik mazání čeká na potvrzení (plán první synchronizace se nepočítá, během běhu nic).
    pub(super) fn caldav_deletes_waiting(&self) -> usize {
        if self.caldav.plan_waiting || self.caldav_running() || !self.module_on(modules::CALDAV) {
            return 0;
        }
        self.caldav_held().len().max(self.caldav_held_earlier())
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
        let Some(root) = self.caldav.root.clone() else {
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
            // Běh mohl klíčenku odemknout a vault se mohl poprvé synchronizovat.
            self.refresh_shown_vaults();
            if !current {
                return;
            }
            let at = crate::clock::now().strftime("%H:%M").to_string();
            let Ok(report) = &result else {
                self.caldav_done(at, result);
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
            if let Some(asked) = question(dry_run, manual, report) {
                if self.prompt.is_none() {
                    self.caldav_show(asked);
                } else {
                    // Jiný dotaz má přednost; tenhle otevře kliknutí na stav úkolů.
                    self.caldav.plan_waiting = asked.first;
                }
            }
            if !dry_run {
                self.caldav_done(at, result);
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
            first: remote_id(record).is_none_or(|remote| is_first_run(&record.vault, &remote)),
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
        let password = typed.map(Source::Typed).or(saved).ok_or_else(|| {
            FormError::at(
                FormField::Password,
                if existing.is_some() {
                    ASK_PASSWORD_AGAIN
                } else {
                    ASK_PASSWORD
                },
            )
        })?;
        let record = CalDavConnection {
            vault,
            url: url.to_owned(),
            user: user.to_owned(),
            allow_http: form.allow_http,
            interval: form.interval,
            password: None,
            password_slot: slot,
        };
        let fresh = existing.is_none_or(|old| remote_id(old) != remote_id(&record));
        Ok(SavePlan {
            record,
            file,
            password,
            plain,
            slot_used,
            fresh,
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
        let verify = self.caldav.verify.unwrap_or(server_check);
        self.caldav.save = Some(SaveRun {
            vault: vault.to_owned(),
            form: form.clone(),
            run: Background::start("samar-caldav-save", move || plan.run(verify))?,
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
        let (mut find, mut plan) = (false, false);
        let result = match result {
            Ok(stored) => {
                // Heslo, které po dřívějším odpojení mělo zmizet, zase platí.
                if let Some(key) = stored.written {
                    self.leftover_forget(&stored.vault, &[key]);
                }
                // Staré heslo, které klíčenka nesmazala, se smaže později.
                if let Some((key, error)) = stored.left {
                    self.leftover_add(&stored.vault, &[key], Some(&error));
                }
                let _ = self.caldav_refresh();
                // Nový kalendář otevřeného vaultu: plán první synchronizace hned, bez hledání
                // tlačítka. Server, který neodpovídá, by plán stejně nespočítal.
                plan = stored.fresh
                    && stored.unverified.is_none()
                    && self.caldav.root.as_deref().is_some_and(|root| {
                        root == stored.vault || real_vault_path(root) == stored.vault
                    });
                let text = match &stored.unverified {
                    Some(_) => format!("{UNVERIFIED}: server neodpovídá."),
                    None => "Kalendář připojen.".to_owned(),
                };
                // Že je heslo čitelně v souboru, říká řádek „Heslo“ na kartě; dvakrát to nezazní.
                Ok(text)
            }
            Err(Unsaved::NotCalendar) => {
                find = true;
                Err(SaveError::Form(FormError::at(
                    FormField::Url,
                    NOT_A_CALENDAR,
                )))
            }
            Err(Unsaved::Error(error)) => Err(error),
        };
        Some(SaveDone {
            vault,
            form,
            result,
            find,
            plan,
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
        let asked = question(true, true, &report).unwrap();
        assert!(asked.first && asked.deletes.is_empty());
        assert_eq!(
            asked.lines,
            [
                "Nahraje se do kalendáře: 3 úkoly.",
                "Přibude v poznámkách: 2 úkoly.",
                "Změní se v poznámkách: 1 úkol.",
            ]
        );
        let nothing = question(true, true, &Report::default()).unwrap();
        assert_eq!(
            nothing.lines,
            ["Poznámky i kalendář jsou stejné, nic se nezmění."]
        );
        // Ostrý běh bez držených mazání se neptá.
        assert_eq!(question(false, true, &report), None);
        // Sedm úkolů zmizelo z poznámek (smažou se v kalendáři), jeden z kalendáře.
        let mut held: Vec<HeldDelete> = (1..=7)
            .map(|n| HeldDelete {
                href: format!("/cal/{n}.ics"),
                summary: format!("Úkol {n}"),
                local: false,
            })
            .collect();
        held.push(HeldDelete {
            href: "/cal/8.ics".to_owned(),
            summary: "Zavolat".to_owned(),
            local: true,
        });
        let report = Report {
            held_deletes: held.clone(),
            ..Report::default()
        };
        let asked = question(false, true, &report).unwrap();
        assert!(!asked.first);
        assert_eq!(
            asked.deletes,
            hrefs(&held),
            "potvrzuje se přesně držený seznam"
        );
        // Dotaz říká jmenovitě, co zmizí kde; dlouhý seznam zkrátí.
        assert_eq!(
            asked.lines[..3],
            [
                "Synchronizace by najednou smazala nebo zrušila 8 úkolů.",
                "Smaže se v kalendáři: Úkol 1, Úkol 2, Úkol 3, Úkol 4, Úkol 5 a další 2",
                "Označí se jako zrušené v poznámkách: Zavolat",
            ],
            "{:?}",
            asked.lines
        );
        assert!(asked.lines[3].starts_with("Častěji je to chyba"));
        assert_eq!(asked.lines[4], STAYS_WAITING);
        // Oba směry: obecný nadpis i tlačítko.
        assert_eq!(asked.side, Side::Both);
        assert_eq!(Side::Both.confirm().0, "Potvrdit a synchronizovat");
        // Jen zrušení v poznámkách: nic nezmizí a tlačítko nemluví o mazání.
        let notes = delete_question(&held[7..]).unwrap();
        assert_eq!(notes.side, Side::Notes);
        assert_eq!(Side::Notes.title(), "Potvrdit zrušení úkolů");
        assert_eq!(Side::Notes.confirm().0, "Označit jako zrušené");
        assert_eq!(
            notes.lines[0],
            "Synchronizace by najednou označila jako zrušené 1 úkol. Z\u{a0}poznámek nic nezmizí."
        );
        assert!(
            !notes.lines.iter().any(|line| line.contains("zmizet")),
            "{:?}",
            notes.lines
        );
        // Jen mazání v kalendáři.
        let calendar = delete_question(&held[..7]).unwrap();
        assert_eq!(calendar.side, Side::Calendar);
        assert_eq!(Side::Calendar.confirm().0, "Smazat v kalendáři");
        assert_eq!(
            calendar.lines[0],
            "Synchronizace by najednou smazala v kalendáři 7 úkolů."
        );
        // Automatický běh dialog neotevírá; dotaz čeká, až ho uživatel otevře sám.
        assert_eq!(question(false, false, &report), None);
        assert_eq!(delete_question(&report.held_deletes), Some(asked));
        // Plán první synchronizace čekající mazání vyjmenuje taky.
        let plan = question(true, true, &report).unwrap();
        assert!(plan.first && plan.deletes.len() == 8);
        assert!(plan.lines.iter().any(|line| line.ends_with("Zavolat")));
    }

    /// Konflikt termínu úkolu `summary`; `note_won` = zůstala hodnota z poznámky.
    fn conflict(summary: &str, note_won: bool) -> Conflict {
        Conflict {
            summary: summary.to_owned(),
            field: "termín",
            kept: "2027-02-01".to_owned(),
            dropped: "2027-03-01".to_owned(),
            note_won,
        }
    }

    #[test]
    fn a_conflict_names_the_task_and_the_dropped_value_and_stays_until_the_next_one() {
        assert_eq!(
            conflict_line(&conflict("Objednat revizi", true)),
            "Objednat revizi: ponechán termín „2027-02-01“ z poznámky, z kalendáře zahozen \
             „2027-03-01“."
        );
        assert_eq!(
            conflict_line(&conflict("Objednat revizi", false)),
            "Objednat revizi: ponechán termín „2027-02-01“ z kalendáře, z poznámky zahozen \
             „2027-03-01“."
        );
        // Rod příčestí podle údaje; chybějící hodnota a název se řeknou neutrálně.
        let priority = Conflict {
            summary: " ".to_owned(),
            field: "priorita",
            kept: "vysoká".to_owned(),
            dropped: String::new(),
            note_won: true,
        };
        assert_eq!(
            conflict_line(&priority),
            "(bez názvu): ponechána priorita „vysoká“ z poznámky, z kalendáře zahozena (prázdné)."
        );
        let many = vec![conflict("Úkol", true); 7];
        let lines = conflict_lines(&many);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[5], "a další 2");

        let _tool = secrets::tests::no_tool();
        let (_dir, _config, mut app) = connected(0);
        assert!(app.caldav_conflicts().is_empty());
        app.caldav_finished(Report {
            conflicts: vec![conflict("Objednat revizi", true), conflict("Dopis", false)],
            ..Report::default()
        });
        let lines = app.caldav_conflicts();
        assert_eq!(lines[0], "Konflikty z 10:00 (platí novější změna):");
        assert!(lines[1].starts_with("Objednat revizi: ponechán termín") && lines.len() == 3);
        // Stavový řádek má jen počet; jména jsou v bublině.
        let state = app.caldav_state().unwrap();
        assert_eq!(state.label, "Úkoly 10:00: 2 konflikty");
        assert!(state.detail.unwrap().contains("Dopis: ponechán termín"));
        // Další běh bez konfliktu seznam nesmaže.
        app.caldav_finished(Report::default());
        assert_eq!(app.caldav_conflicts(), lines);
        let state = app.caldav_state().unwrap();
        assert_eq!(state.label, "Úkoly 10:00: beze změn");
        assert!(state.detail.unwrap().contains("Objednat revizi"));
        // Běh s jiným konfliktem ho nahradí.
        app.caldav_finished(Report {
            conflicts: vec![conflict("Nákup", true)],
            ..Report::default()
        });
        let lines = app.caldav_conflicts();
        assert!(
            lines.len() == 2 && lines[1].starts_with("Nákup"),
            "{lines:?}"
        );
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
        assert_eq!(
            summary(&report),
            "2 nahrány, 5 přidáno, 1 změněn v poznámkách"
        );
        let held = HeldDelete {
            href: "/cal/a.ics".to_owned(),
            summary: "Úkol".to_owned(),
            local: false,
        };
        let report = Report {
            deleted_remote: 1,
            cancelled_local: 2,
            conflicts: vec![conflict("Úkol", true)],
            held_deletes: vec![held; 4],
            errors: vec!["x".to_owned()],
            ..Report::default()
        };
        assert_eq!(
            summary(&report),
            "1 konflikt, 1 smazán v kalendáři, 2 zrušeny, 4 smazání čekají na potvrzení, nepovedlo se: 1"
        );
        // „Beze změn“ vedle chyby by mátlo.
        let failed = Report {
            errors: vec!["x".to_owned()],
            ..Report::default()
        };
        assert_eq!(summary(&failed), "nepovedlo se: 1");
    }

    #[test]
    fn the_status_bar_text_is_one_short_line_and_details_go_to_the_bubble() {
        let _tool = secrets::tests::no_tool();
        let (_dir, _config, mut app) = connected(0);
        let label = |app: &Samar| {
            let state = app.caldav_state().unwrap();
            let shown = crate::app::notice::status_label(&state.label);
            assert!(
                !shown.contains('\n') && shown.chars().count() <= 60,
                "{shown}"
            );
            (shown, state)
        };
        // Chyba je ve stavovém řádku jen krátce; celý text a technický důvod jsou stranou.
        let technical = "Spojení s kalendářem se nezdařilo: io: Connection refused\nřádek 2";
        app.caldav.last = Some(("10:00".to_owned(), Err(technical.to_owned())));
        let (shown, state) = label(&app);
        assert_eq!(shown, "Úkoly: nepovedlo se");
        assert!(state.bad && !state.asks);
        assert_eq!(
            state.full,
            "Úkoly 10:00: nepovedlo se. Server neodpovídá. Zkontroluj adresu a připojení k síti."
        );
        assert_eq!(state.detail.as_deref(), Some(technical));
        assert!(state.tip().contains("Nastavení → Vaulty") && state.tip().contains("refused"));
        // Jiná chyba běhu zůstane, jak je, ve stavovém řádku ale taky není.
        app.caldav.last = Some(("10:00".to_owned(), Err("x".repeat(300))));
        let (shown, state) = label(&app);
        assert_eq!(shown, "Úkoly: nepovedlo se");
        assert!(state.full.ends_with(&"x".repeat(300)) && state.detail.is_none());
        // Dlouhý souhrn se zkrátí výpustkou.
        let report = Report {
            uploaded: 12,
            changed_remote: 13,
            deleted_remote: 14,
            added_local: 15,
            changed_local: 16,
            cancelled_local: 17,
            ..Report::default()
        };
        app.caldav.last = Some(("10:00".to_owned(), Ok(report.clone())));
        let (shown, state) = label(&app);
        assert!(
            shown.ends_with('…') && state.full.chars().count() > 60,
            "{shown}"
        );
        assert!(!state.bad && !state.asks && !state.stays);
        // Konflikt je krátký údaj, který ve stavovém řádku zůstává; celý souhrn je v bublině.
        let report = Report {
            conflicts: vec![conflict("Úkol", true); 18],
            ..report
        };
        app.caldav.last = Some(("10:00".to_owned(), Ok(report)));
        let (shown, state) = label(&app);
        assert_eq!(shown, "Úkoly 10:00: 18 konfliktů");
        assert!(state.stays && !state.bad && !state.asks);
        assert!(state.full.contains("12 nahráno"), "{}", state.full);
        // Po spuštění aplikace je čekající mazání ze stavového souboru vidět, dokud neskončí běh.
        app.caldav.last = None;
        app.caldav.earlier = Some(("1. 1. v 10:00".to_owned(), 2, false));
        let (shown, state) = label(&app);
        assert_eq!(shown, "Úkoly: 2 smazání čekají na potvrzení");
        assert!(
            state.asks
                && state
                    .full
                    .starts_with("Poslední synchronizace 1. 1. v 10:00")
        );
        assert_eq!(app.caldav_deletes_waiting(), 2);
        assert_eq!(app.caldav_earlier(), Some("1. 1. v 10:00"));
        // Když by se jen rušily úkoly v poznámkách, mluví se o zrušení jako za běhu.
        app.caldav.earlier = Some(("1. 1. v 10:00".to_owned(), 2, true));
        assert_eq!(label(&app).0, "Úkoly: 2 zrušení čekají na potvrzení");
        assert_eq!(app.caldav_ask_label(), "Potvrdit zrušení…");
        // Čekající mazání je krátká výzva, na kterou jde kliknout.
        let report = Report {
            held_deletes: vec![
                HeldDelete {
                    href: "/cal/a.ics".to_owned(),
                    summary: "Zavolat".to_owned(),
                    local: false,
                };
                4
            ],
            ..Report::default()
        };
        app.caldav.last = Some(("10:00".to_owned(), Ok(report)));
        let (shown, state) = label(&app);
        assert_eq!(shown, "Úkoly: 4 smazání čekají na potvrzení");
        assert!(state.asks && state.tip().contains("otevřeš dotaz"));
        // Kliknutí dotaz otevře; Enter ho nepotvrdí.
        let _ = app.update(Message::CalDavAsk);
        let Some(Prompt::ConfirmTasks {
            first,
            lines,
            deletes,
            side,
        }) = &app.prompt
        else {
            panic!("dotaz na mazání");
        };
        assert!(!first && deletes.len() == 4 && *side == Side::Calendar);
        assert!(
            lines[1].starts_with("Smaže se v kalendáři: Zavolat"),
            "{lines:?}"
        );
        let _ = app.update(Message::PromptCancel);
        assert!(
            app.prompt.is_none() && app.caldav_state().unwrap().asks,
            "čeká dál"
        );
        // Chyba dalšího běhu čekající mazání neschová: stav ho hlásí dál a kliknutí otevře dotaz.
        app.caldav_done("10:05".to_owned(), Err("x".to_owned()));
        let state = app.caldav_state().unwrap();
        assert_eq!(
            state.label,
            "Úkoly: nepovedlo se, 4 smazání čekají na potvrzení"
        );
        assert!(state.bad && state.asks && app.caldav_deletes_waiting() == 4);
        let _ = app.update(Message::CalDavAsk);
        assert!(matches!(
            &app.prompt,
            Some(Prompt::ConfirmTasks { first: false, deletes, .. }) if deletes.len() == 4
        ));
        let _ = app.update(Message::PromptCancel);
        app.caldav_done("10:06".to_owned(), Ok(Report::default()));
        assert_eq!(app.caldav_deletes_waiting(), 0);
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
            // Že je heslo čitelně v souboru, říká řádek „Heslo“ na kartě, zpráva to neopakuje.
            assert_eq!(saved(&mut app).unwrap(), "Kalendář připojen.");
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
        // Klíčenka je zpátky. Běh čitelné heslo jen použije: o přesun se nepokouší, klíčenka by
        // se jinak ptala při každém.
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let record = || {
            SyncConnections::load(&file)
                .unwrap()
                .caldav(&vault)
                .cloned()
                .unwrap()
        };
        let key = secrets::vault_key(PASSWORD, &vault);
        assert_eq!(run_password(&record()).unwrap(), "heslo");
        assert!(fs::read_to_string(&file).unwrap().contains("heslo"));
        assert_eq!(secrets::lookup(&key).unwrap(), None);
        // Přesune ho až uložení připojení.
        let again = CalendarForm {
            password: None,
            ..fields.clone()
        };
        app.caldav_save(&vault, &again, false).unwrap();
        assert_eq!(saved(&mut app).unwrap(), "Kalendář připojen.");
        assert!(!fs::read_to_string(&file).unwrap().contains("heslo"));
        assert_eq!(secrets::lookup(&key).unwrap().as_deref(), Some("heslo"));
        assert_eq!(run_password(&record()).unwrap(), "heslo");
        // Bez hesla běh řekne, co udělat.
        secrets::clear(&key).unwrap();
        let error = run_password(&record()).unwrap_err();
        assert!(error.contains("Nastavení → Vaulty"), "{error}");
    }

    #[test]
    fn saving_checks_the_address_like_the_test_button() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let dir = vault_dir(&[("a.md", "A")]);
        let vault = real_vault_path(dir.path());
        let (_config, mut app, file) = place();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let fields = form("https://server.example/dav/");
        let save = |app: &mut Samar, check: Verify, fields: &CalendarForm| {
            app.caldav.verify = Some(check);
            app.caldav_save(&vault, fields, false).unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                assert!(Instant::now() < deadline, "uložení neskončilo");
                if let Some(done) = app.caldav_save_poll() {
                    return done;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // Adresa účtu není kalendář: nic se neuloží a formulář má hledat kalendáře.
        let done = save(&mut app, |_, _| Check::NotTasks, &fields);
        let Err(SaveError::Form(error)) = &done.result else {
            panic!("{:?}", done.result);
        };
        assert_eq!(error.field, Some(FormField::Url));
        assert!(done.find && !done.plan && !file.exists());
        // Špatné heslo patří k poli hesla.
        let done = save(&mut app, |_, _| Check::BadLogin, &fields);
        let Err(SaveError::Form(error)) = &done.result else {
            panic!("{:?}", done.result);
        };
        assert_eq!(error.field, Some(FormField::Password));
        assert!(!done.find && !file.exists());
        assert_eq!(
            secrets::lookup(&secrets::vault_key(PASSWORD, &vault)).unwrap(),
            None
        );
        // Server, který neodpovídá, uložení nebrání; plán se ale nepočítá.
        let unreachable: Verify = |_, _| Check::Unreachable(format!("{UNREACHABLE}: timeout"));
        let done = save(&mut app, unreachable, &fields);
        assert_eq!(
            done.result.as_ref().unwrap(),
            "Uloženo, zatím neověřeno: server neodpovídá."
        );
        assert!(!done.plan && file.exists());
        assert!(app.caldav_connection_of(&vault).unwrap().first);
        // Jiný, ověřený kalendář otevřeného vaultu: rovnou plán první synchronizace.
        let other = form("https://server.example/dav/ukoly/");
        let done = save(&mut app, |_, _| Check::Ok, &other);
        assert_eq!(done.result.as_ref().unwrap(), "Kalendář připojen.");
        assert!(done.plan && !done.find);
        // Úprava téhož připojení plán znovu neukazuje.
        let edited = CalendarForm {
            password: None,
            interval: 10,
            ..other.clone()
        };
        let done = save(&mut app, |_, _| Check::Ok, &edited);
        assert!(done.result.is_ok() && !done.plan);
        // Po změně serveru nebo uživatele se heslo zadává znovu.
        let moved = CalendarForm {
            url: "https://jiny.example/dav/ukoly/".to_owned(),
            ..edited.clone()
        };
        let error = app.caldav_save(&vault, &moved, false).unwrap_err();
        assert_eq!(error.field, Some(FormField::Password));
        assert_eq!(error.text, ASK_PASSWORD_AGAIN);
        assert!(keeps_password(&other.url, &other.user, &edited));
        assert!(!keeps_password(&other.url, &other.user, &moved));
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
        assert_eq!(run_password(&record()).unwrap(), "heslo");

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
        assert_eq!(run_password(&record()).unwrap(), "nove-heslo");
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
        assert_eq!(report.conflicts.len(), 2, "{report:?}");
        assert_eq!(read("Plan.md").matches("📅 2027-01-20").count(), 2);
        assert_eq!(versions(), 1);
        // S vypnutou historií se neukládá nic.
        conflict("2027-03-0", "20270125");
        let report =
            run_with(&job(dir.path(), inbox_job.places.clone(), false), &calendar).unwrap();
        assert_eq!(report.conflicts.len(), 2, "{report:?}");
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
                side: Side::Both,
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
        // Zrušení taky ne.
        ask(&mut app, false);
        let _ = app.update(Message::PromptCancel);
        assert!(app.caldav.confirmed.is_empty() && !app.caldav.first_approved);
        // Potvrzení pustí běh přesně s tím seznamem; bez klíčenky skončí chybou s návodem.
        ask(&mut app, true);
        app.caldav.plan_waiting = true;
        let _ = app.update(Message::PromptSubmit);
        assert!(app.caldav.first_approved && !app.caldav.plan_waiting);
        assert!(app.caldav_running(), "běh se spustil");
        assert!(app.caldav.confirmed.is_empty(), "seznam převzal běh");
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.caldav_running() && Instant::now() < deadline {
            assert!(app.sync_tick().is_some(), "aplikace se budí");
            std::thread::sleep(Duration::from_millis(10));
            let _ = app.update(Message::Tick(Instant::now()));
        }
        let (status, failed) = app.caldav_status().unwrap();
        assert!(failed && status == "Úkoly: nepovedlo se", "{status}");
    }

    #[test]
    fn approvals_and_results_stay_with_their_vault_and_calendar() {
        let _tool = secrets::tests::no_tool();
        let (dir, config, mut app) = connected(5);
        app.caldav.first_approved = true;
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
            side: Side::Both,
        });
        SyncConnections::update(&config.path().join("sync.toml"), |all| {
            all.edit_caldav(dir.path(), |c| {
                c.url = "https://server.example/cal/jiny/".to_owned();
            });
        })
        .unwrap();
        app.caldav_refresh().unwrap();
        assert!(!app.caldav.first_approved && app.prompt.is_none());
        assert!(app.caldav_status().is_none());
        // Jiný vault taky začíná s prázdným stavem a bez intervalu.
        app.caldav.last = Some(("10:00".to_owned(), Ok(Report::default())));
        let other = vault_dir(&[("b.md", "B")]);
        let _ = app.update(Message::OpenVault(other.path().to_owned()));
        assert!(app.caldav_status().is_none() && app.caldav.interval == 0);
        assert!(!app.caldav_scheduled());
    }
}
