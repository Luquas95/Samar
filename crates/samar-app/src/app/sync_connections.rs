//! Připojení WebDAV každého vaultu zvlášť: které platí, připojení, odpojení a ověření.
//!
//! Připojení jsou v `sync.toml` vedle globálního `config.toml` a hesla v klíčence pod klíčem
//! vaultu, nikdy ve vaultu samotném: cizí vault by jinak posílal soubory na vlastní server.
//! Dosavadní společné připojení (`sync.*` v globálním `config.toml`) platí dál jen pro vaulty,
//! které se s ním už synchronizovaly.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use samar_core::settings::{Layers, Value, read_table};
use samar_core::sync_connections::{
    MAX_SYNC_INTERVAL, SyncConnection, SyncConnections, inside_remote, nested_remote,
    real_vault_path, same_remote, same_server,
};
use samar_core::{ServerContact, UiState};
use samar_sync::engine;
use samar_sync::webdav::{Check, WebDav};

use super::keyring::{Background, SecretState};
use super::keyring_cleanup::keyring_gate;
use super::{Samar, modules};
use crate::secrets;

const PASSWORD: &str = "sync.password";
const PASSPHRASE: &str = "sync.passphrase";
const MIN_PASSPHRASE: usize = 8;

/// Hláška, když vault nemá připojení.
pub(super) const NOT_CONNECTED: &str =
    "Tento vault není připojený k WebDAV. Připojení se nastavuje v Nastavení → Vaulty.";

/// Formulář připojení. Prázdné (`None`) heslo znamená „nech uložené“.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SyncForm {
    pub url: String,
    pub user: String,
    pub password: Option<String>,
    pub allow_http: bool,
    pub encrypt: bool,
    pub passphrase: Option<String>,
    /// Minuty; 0 = jen ručně.
    pub interval: u32,
    /// Přenášet i nastavení vaultu.
    pub settings: bool,
}

impl Default for SyncForm {
    fn default() -> Self {
        Self {
            url: String::new(),
            user: String::new(),
            password: None,
            allow_http: false,
            encrypt: false,
            passphrase: None,
            interval: 0,
            settings: true,
        }
    }
}

/// Hesla se nevypisují ani v ladicím výstupu (formulář může být součástí zprávy).
impl std::fmt::Debug for SyncForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncForm")
            .field("url", &self.url)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Předvyplnění formuláře z platného připojení; hesla zůstanou prázdná.
impl From<&SyncConnectionInfo> for SyncForm {
    fn from(info: &SyncConnectionInfo) -> Self {
        Self {
            url: info.url.clone(),
            user: info.user.clone(),
            password: None,
            allow_http: info.allow_http,
            encrypt: info.encrypt,
            passphrase: None,
            interval: info.interval,
            settings: info.settings,
        }
    }
}

/// Pole formuláře, kterého se chyba týká.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormField {
    Url,
    User,
    Password,
    Passphrase,
    Interval,
}

/// Chyba připojení: co ukázat, u kterého pole (`None` = týká se celého připojení) a technický
/// detail pro bublinu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FormError {
    pub field: Option<FormField>,
    pub text: String,
    pub detail: Option<String>,
}

impl FormError {
    pub(super) fn at(field: FormField, text: impl Into<String>) -> Self {
        Self {
            field: Some(field),
            text: text.into(),
            detail: None,
        }
    }
}

impl From<String> for FormError {
    fn from(text: String) -> Self {
        Self {
            field: None,
            text,
            detail: None,
        }
    }
}

/// Proč se připojení neuložilo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SaveError {
    Form(FormError),
    /// Klíčenka heslo nepřevzala (technický důvod). Bez souhlasu se nikam jinam nezapíše.
    NoKeyring(String),
}

impl From<FormError> for SaveError {
    fn from(error: FormError) -> Self {
        Self::Form(error)
    }
}

/// Co se o připojení ukazuje; hesla tu nejsou, jen jestli jsou uložená. Na to se klíčenky zeptá
/// až [`Samar::check_secrets`] na pozadí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyncConnectionInfo {
    pub url: String,
    pub user: String,
    pub allow_http: bool,
    pub encrypt: bool,
    pub interval: u32,
    pub settings: bool,
    pub password: SecretState,
    pub passphrase: SecretState,
}

/// Stav připojení vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncConnectionState {
    /// Vlastní záznam vaultu.
    Own(SyncConnectionInfo),
    /// Dosavadní společné připojení, se kterým se vault už synchronizoval.
    Inherited(SyncConnectionInfo),
    Disconnected,
    /// `sync.toml` nejde přečíst; dokud ho uživatel neopraví, nic se nesynchronizuje.
    Broken(String),
}

/// Výsledek ověření připojení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncTestOutcome {
    Ok,
    BadLogin,
    /// Přihlášení prošlo, složka na serveru zatím není (založí ji první synchronizace).
    MissingFolder,
    Unreachable(String),
    /// Adresa `http://` bez povolení nešifrovaného spojení; nic se neposlalo.
    HttpRefused,
    /// Jiný problém (neplatná adresa, chybějící heslo, server bez WebDAV).
    Failed(FormError),
}

impl SyncTestOutcome {
    /// Dobrá zpráva, nebo chyba k zobrazení.
    pub fn verdict(&self) -> Result<&'static str, FormError> {
        match self {
            Self::Ok => Ok("Připojení funguje."),
            Self::MissingFolder => Ok(
                "Přihlášení funguje, ale složka na serveru zatím není. Založí ji první synchronizace.",
            ),
            Self::BadLogin => Err(FormError::at(
                FormField::Password,
                "Server odmítl uživatele nebo heslo.",
            )),
            Self::Unreachable(error) => Err(FormError {
                field: None,
                text: "Server neodpovídá. Zkontroluj adresu a připojení k síti.".to_owned(),
                detail: Some(error.clone()),
            }),
            Self::HttpRefused => Err(FormError::at(FormField::Url, HTTP_REFUSED)),
            Self::Failed(error) => Err(error.clone()),
        }
    }
}

const HTTP_REFUSED: &str = "Adresa začíná http://, heslo i soubory by šly bez šifrování. Použij https://, nebo níže zapni Povolit nešifrované http://.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncTestState {
    Running,
    Done(SyncTestOutcome),
}

/// Poslední ověření připojení.
#[derive(Debug)]
pub(super) struct TestRun {
    vault: PathBuf,
    login: Login,
    /// Zkoušelo se heslo napsané ve formuláři (`None` = uložené).
    typed: Option<Typed>,
    state: SyncTestState,
    slot: Arc<Mutex<Option<SyncTestOutcome>>>,
}

/// Adresa a uživatel, pro které výsledek ověření platí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Login {
    pub url: String,
    pub user: String,
}

/// Heslo z formuláře; v ladicím výstupu není.
#[derive(Clone, PartialEq, Eq)]
struct Typed(String);

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Typed")
    }
}

/// Ukládání připojení na pozadí: klíčenka může čekat na odemčení.
#[derive(Debug)]
pub(super) struct SaveRun {
    vault: PathBuf,
    form: SyncForm,
    run: Background<Result<Stored, SaveError>>,
}

/// Uložené připojení.
#[derive(Debug)]
struct Stored {
    vault: PathBuf,
    login: Login,
    /// Soubor, ve kterém zůstalo čitelné heslo.
    plain: Option<PathBuf>,
    /// Klíče, pod kterými jsou v klíčence nově platná hesla.
    written: Vec<String>,
    /// Neplatné klíče, které klíčenka nesmazala, a proč.
    left: Option<(Vec<String>, String)>,
}

/// Odpojení vaultu na pozadí: z klíčenky se mažou jeho hesla.
#[derive(Debug)]
pub(super) struct Disconnect {
    vault: PathBuf,
    /// Klíče všech hesel, která vault v klíčence mohl mít.
    keys: Vec<String>,
    /// Heslo v klíčence opravdu mělo být; jinak o neúspěchu není co říct.
    expected: bool,
    run: Background<Result<(), String>>,
}

/// Dokončené ukládání: `Ok` nese potvrzení pro uživatele.
#[derive(Debug)]
pub(super) struct SaveDone {
    pub vault: PathBuf,
    pub form: SyncForm,
    pub result: Result<String, SaveError>,
}

/// Odkud se vezme heslo, které se ukládá.
enum Source {
    Typed(String),
    Saved(Secret),
}

impl Source {
    /// Heslo z formuláře, jinak uložené; `None`, když není ani jedno.
    fn of(typed: &Option<String>, saved: Option<Secret>) -> Option<Self> {
        filled(typed)
            .cloned()
            .map(Self::Typed)
            .or(saved.map(Self::Saved))
    }

    /// Heslo, na kterém uživatel čeká: zamčenou klíčenku si nechá odemknout.
    fn read(&self, field: FormField, ask: &str) -> Result<String, FormError> {
        match self {
            Self::Typed(text) => Ok(text.clone()),
            Self::Saved(secret) => match secret.unlock().and_then(|()| secret.peek()) {
                Ok(Some(text)) => Ok(text),
                Ok(None) => Err(FormError::at(field, ask)),
                Err(detail) => Err(unread(field, ask, detail)),
            },
        }
    }

    /// Heslo, bez kterého se práce obejde: kvůli němu se o odemčení nežádá.
    fn glance(&self) -> Option<String> {
        match self {
            Self::Typed(text) => Some(text.clone()),
            Self::Saved(secret) => secret.peek().ok().flatten(),
        }
    }

    /// Je heslo už teď čitelně v `sync.toml`? Pak s tím uživatel souhlasil.
    fn already_plain(&self) -> bool {
        matches!(
            self,
            Self::Saved(Secret::Plain {
                place: Place::Connections { .. },
                ..
            })
        )
    }
}

/// Klíč v klíčence, pod kterým má připojení vaultu platné heslo.
#[derive(Debug, Clone, Copy, Default)]
struct Slot {
    now: u8,
    /// Záznam na klíč opravdu odkazuje (heslo není čitelně v souboru a připojení je vlastní).
    used: bool,
}

impl Slot {
    fn of(slot: u8, text: &Option<String>) -> Self {
        Self {
            now: slot,
            used: text.is_none(),
        }
    }

    /// Kam zapsat nové heslo: platné se nikdy nepřepisuje.
    fn next(self) -> u8 {
        match (self.used, self.now) {
            (false, now) => now,
            (true, 0) => 1,
            (true, _) => 0,
        }
    }
}

/// Co uložení změnilo v klíčence.
#[derive(Debug, Default)]
struct Changes {
    /// Nově zapsané klíče; při neúspěchu se smažou.
    written: Vec<String>,
    /// Klíče, které po zápisu záznamu už neplatí.
    replaced: Vec<String>,
}

/// Smaže klíče z klíčenky; vrátí první chybu, ale zkusí všechny.
fn clear_keys(keys: &[String]) -> Result<(), String> {
    keys.iter()
        .map(|key| secrets::clear(key))
        .fold(Ok(()), Result::and)
}

/// Zkontrolované připojení připravené k uložení (hesla ještě v klíčence nejsou).
struct SavePlan {
    record: SyncConnection,
    file: PathBuf,
    password: Source,
    passphrase: Option<Source>,
    /// Kde má hesla dosavadní vlastní připojení.
    slots: (Slot, Slot),
    /// Uživatel souhlasil s čitelným heslem v `sync.toml`.
    plain: bool,
}

const ASK_PASSWORD: &str = "Zadej heslo.";
const ASK_PASSPHRASE: &str = "Zadej heslo k šifrování.";

/// Uložené heslo klíčenka nevydala. Se zamčenou klíčenkou nejde o chybu v poli.
fn unread(field: FormField, ask: &str, detail: String) -> FormError {
    let locked = secrets::is_locked(&detail);
    FormError {
        field: (!locked).then_some(field),
        text: if locked {
            format!(
                "{} Uložené heslo z ní nejde přečíst, odemkni ji a zkus to znovu.",
                secrets::LOCKED
            )
        } else {
            format!("{ask} Uložené se z klíčenky nepodařilo přečíst.")
        },
        detail: Some(detail),
    }
}

impl SavePlan {
    /// Uloží připojení i s hesly. Může čekat na odemčení klíčenky, takže běží na pozadí.
    ///
    /// Změna platí celá, nebo vůbec: nová hesla se zapíšou pod nepoužívané klíče a platit začnou
    /// až atomickým zápisem `sync.toml`, který na ně odkáže. Chyba nebo pád aplikace kdykoli
    /// předtím nechá starý záznam se starými hesly.
    fn run(self) -> Result<Stored, SaveError> {
        let _gate = keyring_gate();
        let file = self.file.clone();
        let (record, changes) = self.store_secrets()?;
        let mut stored = Stored {
            vault: record.vault.clone(),
            login: Login {
                url: record.url.clone(),
                user: record.user.clone(),
            },
            plain: (record.password.is_some() || record.passphrase.is_some()).then(|| file.clone()),
            written: Vec::new(),
            left: None,
        };
        if let Err(error) = SyncConnections::update(&file, |all| all.set(record)) {
            // Klíč, na který žádný záznam neodkazuje, nevadí: přepíše ho další úprava a smaže
            // odpojení.
            let _ = clear_keys(&changes.written);
            return Err(SaveError::Form(error.into()));
        }
        stored.left = clear_keys(&changes.replaced)
            .err()
            .map(|error| (changes.replaced, error));
        stored.written = changes.written;
        Ok(stored)
    }

    /// Zapíše nová hesla do klíčenky a vrátí záznam, který na ně odkazuje. Při chybě v klíčence
    /// nic nového nezůstane.
    fn store_secrets(self) -> Result<(SyncConnection, Changes), SaveError> {
        let password = self.password.read(FormField::Password, ASK_PASSWORD)?;
        let passphrase = match &self.passphrase {
            Some(source) if self.record.encrypt => {
                let text = source.read(FormField::Passphrase, ASK_PASSPHRASE)?;
                check_passphrase(&text)?;
                Some(text)
            }
            // Vypnuté šifrování heslo nezahodí: bez něj by nešly přečíst soubory na serveru.
            Some(source) => source.glance(),
            None => None,
        };
        let mut record = self.record.clone();
        let mut changes = Changes::default();
        let store = || -> Result<(), SaveError> {
            (record.password, record.password_slot) = self.keep(
                (PASSWORD, "heslo WebDAV"),
                &self.password,
                password,
                self.slots.0,
                &mut changes,
            )?;
            if let (Some(source), Some(text)) = (&self.passphrase, passphrase) {
                (record.passphrase, record.passphrase_slot) = self.keep(
                    (PASSPHRASE, "heslo k šifrování"),
                    source,
                    text,
                    self.slots.1,
                    &mut changes,
                )?;
            }
            Ok(())
        };
        match store() {
            Ok(()) => Ok((record, changes)),
            Err(error) => {
                let _ = clear_keys(&changes.written);
                Err(error)
            }
        }
    }

    /// Uloží jedno heslo; vrátí text k zápisu do `sync.toml` (bez klíčenky) a platné místo.
    fn keep(
        &self,
        (base, label): (&str, &str),
        source: &Source,
        text: String,
        slot: Slot,
        changes: &mut Changes,
    ) -> Result<(Option<String>, u8), SaveError> {
        let vault = &self.record.vault;
        let current = secrets::vault_slot_key(base, vault, slot.now);
        // Nezměněné heslo zůstane, kde je.
        if matches!(source, Source::Saved(Secret::Keyring(saved)) if slot.used && *saved == current)
        {
            return Ok((None, slot.now));
        }
        if self.plain {
            if slot.used {
                changes.replaced.push(current);
            }
            return Ok((Some(text), 0));
        }
        let next = slot.next();
        let key = secrets::vault_slot_key(base, vault, next);
        let folder = vault
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Zapisuje se před voláním: i nezdařený zápis mohl něco uložit.
        changes.written.push(key.clone());
        match secrets::store(&key, &format!("{label} ({folder})"), &text) {
            Ok(()) => {
                if slot.used {
                    changes.replaced.push(current);
                }
                Ok((None, next))
            }
            Err(_) if source.already_plain() => Ok((Some(text), slot.now)),
            Err(error) => Err(SaveError::NoKeyring(error)),
        }
    }
}

fn check_passphrase(text: &str) -> Result<(), FormError> {
    if text.chars().count() < MIN_PASSPHRASE {
        return Err(FormError::at(
            FormField::Passphrase,
            format!("Heslo k šifrování musí mít aspoň {MIN_PASSPHRASE} znaků."),
        ));
    }
    Ok(())
}

/// Kde je uložené heslo.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Secret {
    /// Čitelně v souboru (bez klíčenky).
    Plain {
        text: String,
        key: String,
        place: Place,
    },
    Keyring(String),
}

/// Soubor s čitelným heslem.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Place {
    /// Globální `config.toml`.
    Config(PathBuf),
    /// Záznam vaultu v `sync.toml`.
    Connections { file: PathBuf, vault: PathBuf },
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Plain { .. } => "Secret::Plain",
            Self::Keyring(_) => "Secret::Keyring",
        })
    }
}

impl Secret {
    /// Nechá uživatele odemknout klíčenku, pokud v ní heslo je; jen na pozadí.
    fn unlock(&self) -> Result<(), String> {
        match self {
            Self::Plain { .. } => Ok(()),
            Self::Keyring(_) => secrets::unlock(),
        }
    }

    /// Přečte heslo; čeká na klíčenku, takže jen na pozadí.
    fn peek(&self) -> Result<Option<String>, String> {
        match self {
            Self::Plain { text, .. } => Ok(Some(text.clone())),
            Self::Keyring(key) => secrets::lookup(key),
        }
    }

    /// Heslo pro běh; čeká na klíčenku, takže jen na pozadí. Čitelné heslo ze souboru se použije
    /// tak, jak je: do klíčenky ho přesouvá jen uložení připojení ([`SavePlan::keep`]). Běh se
    /// o přesun nepokouší, jinak by se klíčenka, která heslo nepřevzala, ptala při každém.
    pub(super) fn resolve(&self) -> Result<Option<String>, String> {
        if let Self::Plain { text, .. } = self {
            return Ok(Some(text.clone()));
        }
        let _gate = keyring_gate();
        self.peek()
    }
}

/// Údaje jednoho připojení včetně odkazu na hesla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Connection {
    pub url: String,
    pub user: String,
    pub allow_http: bool,
    pub encrypt: bool,
    pub interval: u32,
    pub settings: bool,
    pub password: Secret,
    pub passphrase: Secret,
}

impl Connection {
    /// Záznam vaultu ze `sync.toml` (soubor `file`).
    fn own(record: &SyncConnection, file: &Path) -> Self {
        let secret = |text: &Option<String>, base: &str, slot: u8| {
            let key = secrets::vault_slot_key(base, &record.vault, slot);
            match text.as_ref().filter(|t| !t.is_empty()) {
                Some(text) => Secret::Plain {
                    text: text.clone(),
                    key,
                    place: Place::Connections {
                        file: file.to_owned(),
                        vault: record.vault.clone(),
                    },
                },
                None => Secret::Keyring(key),
            }
        };
        Self {
            url: record.url.clone(),
            user: record.user.clone(),
            allow_http: record.allow_http,
            encrypt: record.encrypt,
            interval: record.interval.min(MAX_SYNC_INTERVAL),
            settings: record.settings,
            password: secret(&record.password, PASSWORD, record.password_slot),
            passphrase: secret(&record.passphrase, PASSPHRASE, record.passphrase_slot),
        }
    }

    /// Dosavadní společné připojení z globálního `config.toml` (`None` = není nastavené).
    fn legacy(config: &Path) -> Option<Self> {
        let layers = Layers {
            global: read_table(config).ok()?,
            ..Layers::default()
        };
        let schema = modules::sync_settings();
        let value = |key: &str| {
            schema
                .iter()
                .find(|s| s.key == key)
                .map(|s| layers.global_value(s).0)
        };
        let text = |key: &str| match value(key) {
            Some(Value::Text(text)) => text,
            _ => String::new(),
        };
        let secret = |key: &str| {
            let text = text(key);
            if text.is_empty() {
                Secret::Keyring(key.to_owned())
            } else {
                Secret::Plain {
                    text,
                    key: key.to_owned(),
                    place: Place::Config(config.to_owned()),
                }
            }
        };
        Some(Self {
            url: Some(text("sync.url")).filter(|url| !url.trim().is_empty())?,
            user: text("sync.user"),
            allow_http: value("sync.allow-http") == Some(Value::Bool(true)),
            encrypt: value("sync.encrypt") == Some(Value::Bool(true)),
            interval: match value("sync.interval") {
                Some(Value::Int(n)) => u32::try_from(n).unwrap_or(0).min(MAX_SYNC_INTERVAL),
                _ => 0,
            },
            // Výchozí je zapnuto; vypíná jen výslovné „ne“.
            settings: value("sync.settings") != Some(Value::Bool(false)),
            password: secret(PASSWORD),
            passphrase: secret(PASSPHRASE),
        })
    }

    fn info(&self) -> SyncConnectionInfo {
        let state = |secret: &Secret| match secret {
            Secret::Plain { .. } => SecretState::Plain,
            Secret::Keyring(key) => SecretState::Checking(key.clone()),
        };
        SyncConnectionInfo {
            url: self.url.clone(),
            user: self.user.clone(),
            allow_http: self.allow_http,
            encrypt: self.encrypt,
            interval: self.interval,
            settings: self.settings,
            password: state(&self.password),
            passphrase: state(&self.passphrase),
        }
    }
}

/// Připojení, které pro vault platí.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Effective {
    Own(Connection),
    Inherited(Connection),
    None,
}

/// Které připojení platí pro `vault`: vlastní záznam (i „odpojeno“) má přednost, společné
/// připojení jen tehdy, když se s ním vault už synchronizoval.
fn effective(
    vault: &Path,
    all: &SyncConnections,
    file: &Path,
    legacy: Option<Connection>,
) -> Effective {
    match all.get(vault) {
        Some(record) if record.disconnected || record.url.trim().is_empty() => Effective::None,
        Some(record) => Effective::Own(Connection::own(record, file)),
        None => match legacy {
            Some(legacy) if !engine::is_first_run(vault, &engine::remote_id(&legacy.url)) => {
                Effective::Inherited(legacy)
            }
            _ => Effective::None,
        },
    }
}

/// Zkontroluje adresu a uživatele z formuláře.
fn validate(form: &SyncForm) -> Result<(), FormError> {
    let (url, user) = (form.url.trim(), form.user.trim());
    let bad_url = |text: &str| Err(FormError::at(FormField::Url, text));
    if url.is_empty() {
        return bad_url("Zadej adresu složky na serveru WebDAV.");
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
    WebDav::new(url, user, "-", form.allow_http)
        .map(drop)
        .map_err(|error| FormError::at(FormField::Url, error))
}

/// „projekty“ (~/cesta/projekty)
fn vault_name(vault: &Path) -> String {
    let path = crate::view::tilde(vault);
    match vault.file_name() {
        Some(name) => format!("„{}“ ({path})", name.to_string_lossy()),
        None => format!("„{path}“"),
    }
}

fn filled(text: &Option<String>) -> Option<&String> {
    text.as_ref().filter(|t| !t.is_empty())
}

impl Samar {
    /// Globální `config.toml` a `sync.toml` vedle něj.
    fn sync_files(&self) -> Option<(PathBuf, PathBuf)> {
        let config = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.config_files().0.map(Path::to_owned))
            .or_else(|| self.global_config.clone())?;
        let connections = SyncConnections::beside(&config);
        Some((config, connections))
    }

    fn sync_files_or_error(&self) -> Result<(PathBuf, PathBuf), String> {
        self.sync_files()
            .ok_or_else(|| "Není známá složka globálního nastavení (chybí HOME).".to_owned())
    }

    /// Soubor s připojeními vaultů (`sync.toml`).
    pub(super) fn sync_connections_file(&self) -> Result<PathBuf, String> {
        Ok(self.sync_files_or_error()?.1)
    }

    pub(super) fn sync_effective(&self, vault: &Path) -> Result<Effective, String> {
        let Some((config, file)) = self.sync_files() else {
            return Ok(Effective::None);
        };
        let all = SyncConnections::load(&file)?;
        Ok(effective(vault, &all, &file, Connection::legacy(&config)))
    }

    /// Stav připojení vaultu (nemusí být otevřený). Čte soubory, takže se volá při otevření
    /// obrazovky a po změně, ne při každém vykreslení. Klíčenky se neptá: hesla v ní jsou
    /// [`SecretState::Checking`].
    pub(crate) fn sync_connection_of(&self, vault: &Path) -> SyncConnectionState {
        match self.sync_effective(vault) {
            Ok(Effective::Own(connection)) => SyncConnectionState::Own(connection.info()),
            Ok(Effective::Inherited(connection)) => {
                SyncConnectionState::Inherited(connection.info())
            }
            Ok(Effective::None) => SyncConnectionState::Disconnected,
            Err(error) => SyncConnectionState::Broken(error),
        }
    }

    /// Dosavadní společné připojení, které jde převzít: formulář z něj (`SyncForm::from`) stačí
    /// poslat do [`Self::sync_save`], hesla se zkopírují.
    pub(crate) fn sync_legacy_available(&self) -> Option<SyncConnectionInfo> {
        Some(Connection::legacy(&self.sync_files()?.0)?.info())
    }

    /// Připojení, ze kterého si formulář s prázdným heslem bere uložená hesla: vlastní, jinak
    /// společné.
    fn sync_previous(
        &self,
        vault: &Path,
        all: &SyncConnections,
        files: &(PathBuf, PathBuf),
    ) -> Option<Connection> {
        match all.get(vault) {
            Some(record) if !record.disconnected => Some(Connection::own(record, &files.1)),
            _ => Connection::legacy(&files.0),
        }
    }

    /// Jiný vault, který už adresu používá (vlastním připojením, nebo zděděným společným).
    fn sync_address_owner(
        &self,
        vault: &Path,
        url: &str,
        all: &SyncConnections,
        files: &(PathBuf, PathBuf),
    ) -> Option<PathBuf> {
        if let Some(other) = all.used_by(url, vault) {
            return Some(other.to_owned());
        }
        let legacy = Connection::legacy(&files.0).filter(|c| same_remote(&c.url, url))?;
        self.sync_inherited_by(vault, &legacy, all, files)
    }

    /// Jiný vault stejného uživatele, jehož složka na serveru je uvnitř `url`, nebo ji obsahuje,
    /// a adresa té složky.
    fn sync_nested_owner(
        &self,
        vault: &Path,
        (url, user): (&str, &str),
        all: &SyncConnections,
        files: &(PathBuf, PathBuf),
    ) -> Option<(PathBuf, String)> {
        if let Some(record) = all
            .nested_with(url, user, vault)
            .and_then(|other| all.get(other))
        {
            return Some((record.vault.clone(), record.url.clone()));
        }
        let legacy = Connection::legacy(&files.0)
            .filter(|c| c.user.trim() == user && nested_remote(&c.url, url))?;
        let other = self.sync_inherited_by(vault, &legacy, all, files)?;
        Some((other, legacy.url))
    }

    /// Známý vault (jiný než `vault`), pro který platí společné připojení `legacy`.
    fn sync_inherited_by(
        &self,
        vault: &Path,
        legacy: &Connection,
        all: &SyncConnections,
        files: &(PathBuf, PathBuf),
    ) -> Option<PathBuf> {
        let open = self.workspace.as_ref().map(|ws| ws.vault().root());
        self.recent
            .paths()
            .iter()
            .map(PathBuf::as_path)
            .chain(open)
            .find(|other| {
                real_vault_path(other) != vault
                    && matches!(
                        effective(other, all, &files.1, Some(legacy.clone())),
                        Effective::Inherited(_)
                    )
            })
            .map(Path::to_owned)
    }

    /// Během běhu se připojení vaultu nemění: běh by mohl vrátit smazané heslo.
    fn sync_idle(&self, vault: &Path) -> Result<(), String> {
        if self.sync_running_for(vault) {
            Err("Synchronizace tohoto vaultu právě probíhá, počkej na její konec.".to_owned())
        } else if self.sync_saving_for(vault) {
            Err("Připojení tohoto vaultu se právě ukládá, počkej na klíčenku.".to_owned())
        } else if self.sync_disconnecting(vault) {
            Err("Vault se právě odpojuje, počkej na klíčenku.".to_owned())
        } else {
            Ok(())
        }
    }

    /// Zkontroluje formulář a připraví uložení, pokud se s připojením zrovna nepracuje.
    fn sync_prepare(
        &self,
        vault: &Path,
        form: &SyncForm,
        plain: bool,
    ) -> Result<SavePlan, FormError> {
        let plan = self.sync_check(vault, form, plain)?;
        self.sync_idle(&plan.record.vault)?;
        Ok(plan)
    }

    /// Zkontroluje formulář, stejně pro uložení i ověření. Klíčenky se neptá.
    fn sync_check(
        &self,
        vault: &Path,
        form: &SyncForm,
        plain: bool,
    ) -> Result<SavePlan, FormError> {
        validate(form)?;
        let files = self.sync_files_or_error()?;
        let vault = real_vault_path(vault);
        if !vault.is_dir() {
            return Err(format!("Složka vaultu {} neexistuje.", vault_name(&vault)).into());
        }
        let all = SyncConnections::load(&files.1)?;
        let (url, user) = (form.url.trim(), form.user.trim());
        if let Some(other) = self.sync_address_owner(&vault, url, &all, &files) {
            return Err(FormError::at(
                FormField::Url,
                format!(
                    "Tuhle složku na serveru už používá vault {}. Zvol jinou, jinak by se poznámky smíchaly.",
                    vault_name(&other)
                ),
            ));
        }
        if let Some((other, taken)) = self.sync_nested_owner(&vault, (url, user), &all, &files) {
            let relation = if inside_remote(url, &taken) {
                "je uvnitř složky, kterou používá vault"
            } else {
                "obsahuje složku, kterou používá vault"
            };
            return Err(FormError::at(
                FormField::Url,
                format!(
                    "Tahle složka {relation} {}. Zvol jinou, jinak by se poznámky smíchaly.",
                    vault_name(&other)
                ),
            ));
        }
        let own = all.get(&vault).filter(|c| !c.disconnected);
        let had_own = own.is_some();
        let slots: (Slot, Slot) = own.map_or_else(Default::default, |c| {
            (
                Slot::of(c.password_slot, &c.password),
                Slot::of(c.passphrase_slot, &c.passphrase),
            )
        });
        let previous = self.sync_previous(&vault, &all, &files);
        let password = Source::of(
            &form.password,
            previous
                .as_ref()
                .filter(|c| same_server(&c.url, url) && c.user == user)
                .map(|c| c.password.clone()),
        )
        .ok_or_else(|| FormError::at(FormField::Password, ASK_PASSWORD))?;
        let passphrase = if form.encrypt {
            let source = Source::of(
                &form.passphrase,
                previous
                    .filter(|c| had_own || c.encrypt)
                    .map(|c| c.passphrase),
            )
            .ok_or_else(|| FormError::at(FormField::Passphrase, ASK_PASSPHRASE))?;
            if let Source::Typed(text) = &source {
                check_passphrase(text)?;
            }
            Some(source)
        } else {
            previous
                .filter(|_| had_own)
                .map(|c| Source::Saved(c.passphrase))
        };
        Ok(SavePlan {
            record: SyncConnection {
                vault,
                url: url.to_owned(),
                user: user.to_owned(),
                allow_http: form.allow_http,
                encrypt: form.encrypt,
                interval: form.interval,
                settings: form.settings,
                password_slot: slots.0.now,
                passphrase_slot: slots.1.now,
                ..SyncConnection::default()
            },
            file: files.1,
            password,
            passphrase,
            slots,
            plain,
        })
    }

    /// Připojí vault, nebo upraví jeho připojení. Prázdné heslo znamená uložené (vlastní, jinak
    /// společné); heslo k jinému serveru nebo uživateli se ale musí zadat znovu.
    ///
    /// Chybu formuláře vrátí hned. Uloží na pozadí ([`SavePlan::run`], klíčenka může čekat na
    /// odemčení) a výsledek předá [`Self::sync_save_poll`]. `plain` = uživatel souhlasil, že heslo bude
    /// čitelně v `sync.toml`.
    pub(super) fn sync_save(
        &mut self,
        vault: &Path,
        form: &SyncForm,
        plain: bool,
    ) -> Result<(), FormError> {
        if self.sync_saving() {
            return Err("Ještě se ukládá předchozí připojení, počkej na klíčenku."
                .to_owned()
                .into());
        }
        let plan = self.sync_prepare(vault, form, plain)?;
        self.sync.save = Some(SaveRun {
            vault: vault.to_owned(),
            form: form.clone(),
            run: Background::start("samar-sync-save", move || plan.run())?,
        });
        Ok(())
    }

    /// Ukládá se právě nějaké připojení?
    pub(super) fn sync_saving(&self) -> bool {
        self.sync.save.is_some()
    }

    /// Ukládá se právě připojení vaultu `vault`?
    pub(super) fn sync_saving_for(&self, vault: &Path) -> bool {
        self.sync
            .save
            .as_ref()
            .is_some_and(|run| run.vault == vault || real_vault_path(&run.vault) == vault)
    }

    /// Převezme výsledek uložení, jakmile klíčenka odpoví.
    pub(super) fn sync_save_poll(&mut self) -> Option<SaveDone> {
        let result = self.sync.save.as_ref()?.run.take()?;
        let SaveRun { vault, form, .. } = self.sync.save.take()?;
        Some(SaveDone {
            result: result.map(|stored| self.sync_stored(stored, &form)),
            vault,
            form,
        })
    }

    /// Nové připojení začalo platit; vrátí potvrzení pro uživatele.
    fn sync_stored(&mut self, stored: Stored, form: &SyncForm) -> String {
        let Stored {
            vault,
            login,
            plain,
            written,
            left,
        } = stored;
        self.leftover_forget(&vault, &written);
        if let Some((keys, error)) = left {
            self.leftover_add(&vault, &keys, Some(&error));
        }
        // Klíčenka heslo převzala: dokončí se i dřívější úklid.
        self.keyring.opened |= plain.is_none();
        // Ověření platí dál jen pro stejné údaje; heslo napsané ve formuláři muselo projít
        // ověřením právě teď.
        let typed = filled(&form.password).cloned().map(Typed);
        let tested = self.sync.test.as_ref().is_some_and(|test| {
            test.vault == vault && test.login == login && test.typed == typed && test.passed()
        });
        if tested {
            self.sync_contacted(&vault, &login, false);
        } else if typed.is_some() {
            self.sync_contact_forget(&vault);
        }
        let _ = self.sync_refresh();
        // Že je heslo čitelně v souboru, říká řádek „Heslo“ na kartě; dvakrát to nezazní.
        // Server tyhle údaje už někdy přijal (ověření, dřívější synchronizace)?
        let known = self
            .sync
            .contacts
            .get(&contact_key(&vault))
            .is_some_and(|contact| contact.url == login.url && contact.user == login.user);
        if known {
            "Připojení uloženo.".to_owned()
        } else {
            format!("{}.", super::caldav::UNVERIFIED)
        }
    }

    /// Kdy server uložené připojení vaultu naposledy přijal: „Ověřeno …“, nebo „Poslední
    /// synchronizace …“ (co bylo později). `None` = ještě nikdy.
    pub(super) fn sync_verified(&self, vault: &Path, info: &SyncConnectionInfo) -> Option<String> {
        let contact = self.sync.contacts.get(&contact_key(vault))?;
        if contact.url != info.url || contact.user != info.user {
            return None;
        }
        let (what, at) = match (contact.verified, contact.synced) {
            (Some(verified), synced) if synced.is_none_or(|synced| synced < verified) => {
                ("Ověřeno", verified)
            }
            (_, synced) => ("Poslední synchronizace", synced?),
        };
        let at = crate::clock::local(jiff::Timestamp::from_second(at).ok()?);
        let format = if at.year() == crate::clock::today().year() {
            "%-d. %-m. v %H:%M"
        } else {
            "%-d. %-m. %Y v %H:%M"
        };
        Some(format!("{what} {}", at.strftime(format)))
    }

    /// Doplní, co se o spojení vaultů se servery ví z minulých běhů aplikace.
    fn sync_contacts_load(&mut self) {
        if let Some(path) = &self.ui_state_path {
            for (vault, contact) in UiState::load(path).servers {
                self.sync.contacts.entry(vault).or_insert(contact);
            }
        }
    }

    /// Načte poslední spojení se servery. Vault synchronizovaný starší verzí, která si čas
    /// nepamatovala, ho má podle stavu synchronizace ve vaultu.
    pub(super) fn sync_contacts_refresh<'a>(
        &mut self,
        vaults: impl Iterator<Item = (&'a Path, &'a SyncConnectionInfo)>,
    ) {
        self.sync_contacts_load();
        for (vault, info) in vaults {
            if self.sync_verified(vault, info).is_some() {
                continue;
            }
            let synced = engine::last_run(vault, &engine::remote_id(&info.url))
                .and_then(|time| jiff::Timestamp::try_from(time).ok());
            if let Some(synced) = synced {
                self.sync.contacts.insert(
                    contact_key(vault),
                    ServerContact {
                        url: info.url.clone(),
                        user: info.user.clone(),
                        verified: None,
                        synced: Some(synced.as_second()),
                    },
                );
            }
        }
    }

    /// Server připojení vaultu právě přijal; `synced` = proběhla i synchronizace.
    pub(super) fn sync_contacted(&mut self, vault: &Path, login: &Login, synced: bool) {
        self.sync_contacts_load();
        let key = contact_key(vault);
        let mut contact = self
            .sync
            .contacts
            .remove(&key)
            .filter(|known| known.url == login.url && known.user == login.user)
            .unwrap_or_else(|| ServerContact {
                url: login.url.clone(),
                user: login.user.clone(),
                ..ServerContact::default()
            });
        let now = Some(jiff::Timestamp::now().as_second());
        if synced {
            contact.synced = now;
        } else {
            contact.verified = now;
        }
        self.sync_contact_write(&key, Some(contact.clone()));
        self.sync.contacts.insert(key, contact);
    }

    /// Dosavadní ověření už neplatí (jiné heslo, odpojení).
    fn sync_contact_forget(&mut self, vault: &Path) {
        let key = contact_key(vault);
        self.sync.contacts.remove(&key);
        self.sync_contact_write(&key, None);
    }

    /// Zapíše stav do `ui-state.toml` mimo vault. Je to jen údaj pro stránku Vaulty, nezdařený
    /// zápis proto práci nepřeruší: po restartu se čas ukáže starší.
    fn sync_contact_write(&self, key: &str, contact: Option<ServerContact>) {
        let Some(path) = &self.ui_state_path else {
            return;
        };
        let mut state = UiState::load(path);
        let before = state.servers.get(key).cloned();
        if before == contact {
            return;
        }
        match contact {
            Some(contact) => state.servers.insert(key.to_owned(), contact),
            None => state.servers.remove(key),
        };
        let _ = state.save(path);
    }

    /// Uložení bez čekání na pozadí; bez klíčenky zapíše heslo do `sync.toml`.
    #[cfg(test)]
    pub(super) fn sync_connect(&mut self, vault: &Path, form: &SyncForm) -> Result<(), String> {
        let mut plan = self
            .sync_prepare(vault, form, false)
            .map_err(|error| error.text)?;
        let mut stored = plan.run();
        if matches!(stored, Err(SaveError::NoKeyring(_))) {
            plan = self
                .sync_prepare(vault, form, true)
                .map_err(|error| error.text)?;
            stored = plan.run();
        }
        let stored = stored.map_err(|error| match error {
            SaveError::Form(error) => error.text,
            SaveError::NoKeyring(error) => error,
        })?;
        self.sync_stored(stored, form);
        Ok(())
    }

    /// Odpojí vault od serveru. Soubory na serveru, ve vaultu ani místní stav synchronizace se
    /// nemažou; z klíčenky na pozadí zmizí hesla vaultu (společná zůstanou jiným vaultům) a konec
    /// ohlásí [`Self::sync_disconnect_poll`].
    pub(crate) fn sync_disconnect(&mut self, shown: &Path) -> Result<(), String> {
        let files = self.sync_files_or_error()?;
        let vault = real_vault_path(shown);
        self.sync_idle(&vault)?;
        let all = SyncConnections::load(&files.1)?;
        let legacy = Connection::legacy(&files.0);
        let own = match effective(&vault, &all, &files.1, legacy.clone()) {
            Effective::Own(connection) => Some(connection),
            Effective::Inherited(_) => None,
            Effective::None => return Err("Vault není připojený.".to_owned()),
        };
        SyncConnections::update(&files.1, |all| {
            all.remove(&vault);
            // Bez záznamu by mohlo znovu začít platit společné připojení (i po převzetí).
            if effective(&vault, all, &files.1, legacy) != Effective::None {
                all.set(SyncConnection {
                    vault: vault.clone(),
                    disconnected: true,
                    ..SyncConnection::default()
                });
            }
        })?;
        if self.sync.test.as_ref().is_some_and(|t| t.vault == vault) {
            self.sync.test = None;
        }
        self.sync_contact_forget(&vault);
        let _ = self.sync_refresh();
        let keys = own.as_ref().map(|_| vault_keys(&vault)).unwrap_or_default();
        let in_keyring = |secret: &Secret| matches!(secret, Secret::Keyring(_));
        let expected = own
            .is_some_and(|c| in_keyring(&c.password) || (c.encrypt && in_keyring(&c.passphrase)))
            || self.leftover_of(&vault).is_some();
        // Zapíše se předem: mazání může přerušit i konec aplikace.
        if expected {
            self.leftover_add(&vault, &keys, None);
        }
        let cleared = keys.clone();
        let run = Background::start("samar-sync-disconnect", move || {
            let _gate = keyring_gate();
            clear_keys(&cleared)
        });
        match run {
            Ok(run) => self.keyring.disconnects.push(Disconnect {
                vault: shown.to_owned(),
                keys,
                expected,
                run,
            }),
            // Vault je odpojený; o zbylém hesle řekne karta.
            Err(error) if expected => self.leftover_add(&vault, &[], Some(&error)),
            Err(_) => {}
        }
        Ok(())
    }

    /// Odpojuje se právě vault `vault`?
    pub(super) fn sync_disconnecting(&self, vault: &Path) -> bool {
        self.keyring
            .disconnects
            .iter()
            .any(|run| run.vault == vault || real_vault_path(&run.vault) == real_vault_path(vault))
    }

    /// Vaulty, jejichž odpojení skončilo; `true` = heslo v klíčence zůstalo, nebo mohlo zůstat
    /// (`leftover_of`).
    pub(super) fn sync_disconnect_poll(&mut self) -> Vec<(PathBuf, bool)> {
        let mut done = Vec::new();
        let mut index = 0;
        while let Some(run) = self.keyring.disconnects.get(index) {
            match run.run.take() {
                Some(result) => done.push((self.keyring.disconnects.remove(index), result)),
                None => index += 1,
            }
        }
        done.into_iter()
            .map(|(run, result)| {
                let failed = match result {
                    Ok(()) => {
                        self.leftover_forget(&run.vault, &run.keys);
                        false
                    }
                    Err(error) if run.expected => {
                        self.leftover_add(&run.vault, &[], Some(&error));
                        true
                    }
                    Err(_) => false,
                };
                (run.vault, failed)
            })
            .collect()
    }

    /// Ověří na pozadí připojení z formuláře, nebo (`None`) připojení, které pro vault platí.
    /// Formulář, který by nešel uložit, se serveru neposílá: výsledkem je hned stejná chyba jako
    /// u uložení. Na server nic nezapisuje. Výsledek vrací [`Self::sync_test_state`]; aplikace se kvůli němu
    /// sama budí (`sync_tick`).
    pub(crate) fn sync_test(
        &mut self,
        vault: &Path,
        form: Option<&SyncForm>,
    ) -> Result<(), FormError> {
        let vault = real_vault_path(vault);
        let (url, user, allow_http, password) = match form {
            Some(form) => (
                form.url.trim().to_owned(),
                form.user.trim().to_owned(),
                form.allow_http,
                self.sync_check(&vault, form, false)
                    .map(|plan| plan.password),
            ),
            None => match self.sync_effective(&vault)? {
                Effective::Own(c) | Effective::Inherited(c) => {
                    (c.url, c.user, c.allow_http, Ok(Source::Saved(c.password)))
                }
                Effective::None => return Err("Vault není připojený.".to_owned().into()),
            },
        };
        let slot = Arc::new(Mutex::new(None));
        let mut run = TestRun {
            vault,
            login: Login {
                url: url.clone(),
                user: user.clone(),
            },
            typed: form.and_then(|form| filled(&form.password).cloned().map(Typed)),
            state: SyncTestState::Running,
            slot: Arc::clone(&slot),
        };
        if url.trim().starts_with("http://") && !allow_http {
            run.state = SyncTestState::Done(SyncTestOutcome::HttpRefused);
        } else {
            match password {
                Err(error) => run.state = SyncTestState::Done(SyncTestOutcome::Failed(error)),
                Ok(password) => {
                    std::thread::Builder::new()
                        .name("samar-sync-test".to_owned())
                        .spawn(move || {
                            let outcome = match password.read(FormField::Password, ASK_PASSWORD) {
                                Ok(password) => check(&url, &user, &password, allow_http),
                                Err(error) => SyncTestOutcome::Failed(error),
                            };
                            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
                        })
                        .map_err(|error| format!("Ověření se nepodařilo spustit: {error}"))?;
                }
            }
        }
        self.sync.test = Some(run);
        Ok(())
    }

    /// Stav posledního ověření pro vault (`None` = neověřovalo se).
    pub(crate) fn sync_test_state(&self, vault: &Path) -> Option<&SyncTestState> {
        let test = self.sync.test.as_ref()?;
        (test.vault == vault || test.vault == real_vault_path(vault)).then_some(&test.state)
    }

    /// Zapomene výsledek ověření (uživatel formulář změnil nebo zavřel).
    pub(crate) fn sync_test_clear(&mut self) {
        self.sync.test = None;
    }

    pub(super) fn sync_testing(&self) -> bool {
        self.sync
            .test
            .as_ref()
            .is_some_and(|t| t.state == SyncTestState::Running)
    }

    /// Převezme výsledek dokončeného ověření; `true`, když právě přišel.
    pub(super) fn sync_test_poll(&mut self) -> bool {
        let Some(test) = &mut self.sync.test else {
            return false;
        };
        let Some(outcome) = test
            .slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return false;
        };
        test.state = SyncTestState::Done(outcome);
        // Heslo napsané ve formuláři ještě uložené není; to rozhodne až uložení. Neúspěch čas
        // posledního úspěchu nemaže, chybu ukazuje formulář.
        if test.typed.is_none() && test.passed() {
            let (vault, login) = (test.vault.clone(), test.login.clone());
            self.sync_contacted(&vault, &login, false);
        }
        true
    }
}

impl TestRun {
    fn passed(&self) -> bool {
        matches!(&self.state, SyncTestState::Done(outcome) if outcome.verdict().is_ok())
    }
}

/// Klíč vaultu ve stavu aplikace: skutečná cesta jako text.
fn contact_key(vault: &Path) -> String {
    real_vault_path(vault).display().to_string()
}

/// Klíče všech hesel vaultu, i na místech, která právě neplatí.
fn vault_keys(vault: &Path) -> Vec<String> {
    [PASSWORD, PASSPHRASE]
        .into_iter()
        .flat_map(|base| [0, 1].map(|slot| secrets::vault_slot_key(base, vault, slot)))
        .collect()
}

/// Klíče, na které odkazuje platné připojení vaultu; smazat se nesmí.
pub(super) fn live_keys(all: &SyncConnections, vault: &Path) -> Vec<String> {
    // Heslo připojeného kalendáře platí bez ohledu na připojení WebDAV.
    let calendar = super::caldav::live_keys(all, vault);
    let Some(record) = all.get(vault).filter(|record| !record.disconnected) else {
        return calendar.into_iter().collect();
    };
    let password = record
        .password
        .is_none()
        .then(|| secrets::vault_slot_key(PASSWORD, vault, record.password_slot));
    let passphrase = (record.encrypt && record.passphrase.is_none())
        .then(|| secrets::vault_slot_key(PASSPHRASE, vault, record.passphrase_slot));
    password
        .into_iter()
        .chain(passphrase)
        .chain(calendar)
        .collect()
}

/// Vlastní ověření (na vlákně pozadí).
fn check(url: &str, user: &str, password: &str, allow_http: bool) -> SyncTestOutcome {
    match WebDav::new(url, user, password, allow_http) {
        Err(error) => SyncTestOutcome::Failed(FormError::at(FormField::Url, error)),
        Ok(dav) => match dav.check() {
            Check::Ok => SyncTestOutcome::Ok,
            Check::BadLogin => SyncTestOutcome::BadLogin,
            Check::MissingFolder => SyncTestOutcome::MissingFolder,
            Check::Unreachable(error) => SyncTestOutcome::Unreachable(error),
            Check::Unexpected(error) => SyncTestOutcome::Failed(error.into()),
        },
    }
}

#[cfg(test)]
#[cfg(unix)]
pub(super) mod tests {
    use super::*;
    use crate::app::Message;
    use crate::app::keyring::tests::settle;
    use crate::app::tests::app;
    use std::fs;
    use std::io::{Read as _, Write as _};
    use std::time::{Duration, Instant};

    const LEGACY_URL: &str = "https://dav.example.com/spolecne";
    const LEGACY: &str = "[modules]\nsync = true\n[sync]\nurl = \"https://dav.example.com/spolecne\"\nuser = \"user\"\ninterval = 5\nsettings = false\n";

    /// Izolované prostředí: globální nastavení a vaulty v dočasné složce.
    struct Place {
        dir: tempfile::TempDir,
    }

    impl Place {
        fn new(config: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let place = Self { dir };
            fs::create_dir_all(place.config().parent().unwrap()).unwrap();
            fs::write(place.config(), config).unwrap();
            place
        }

        fn config(&self) -> PathBuf {
            self.dir.path().join("config").join("config.toml")
        }

        fn file(&self) -> PathBuf {
            SyncConnections::beside(&self.config())
        }

        fn vault(&self, name: &str) -> PathBuf {
            let vault = self.dir.path().join(name);
            fs::create_dir_all(vault.join(".samar")).unwrap();
            fs::write(vault.join("a.md"), "A").unwrap();
            real_vault_path(&vault)
        }

        /// Vault, který se s adresou už synchronizoval.
        fn synced(&self, name: &str, url: &str) -> PathBuf {
            let vault = self.vault(name);
            let state = format!(
                r#"{{"remote":"{}","files":{{"a.md":{{"hash":"x","etag":"y","size":1,"mtime":0}}}}}}"#,
                engine::remote_id(url)
            );
            fs::write(vault.join(".samar/sync-state.json"), state).unwrap();
            assert!(!engine::is_first_run(&vault, &engine::remote_id(url)));
            vault
        }

        fn app(&self) -> Samar {
            let mut app = app();
            app.global_config = Some(self.config());
            app
        }
    }

    fn form(url: &str) -> SyncForm {
        SyncForm {
            url: url.to_owned(),
            user: "user".to_owned(),
            password: Some("tajne-heslo".to_owned()),
            ..SyncForm::default()
        }
    }

    fn password_of(vault: &Path) -> Option<String> {
        secrets::lookup(&secrets::vault_key(PASSWORD, vault)).unwrap()
    }

    /// Je heslo uložené? Zeptá se klíčenky hned.
    fn saved_in(state: &SecretState) -> bool {
        match state {
            SecretState::Checking(key) => secrets::lookup(key).is_ok_and(|text| text.is_some()),
            other => matches!(other, SecretState::Saved | SecretState::Plain),
        }
    }

    /// Odpojí vault a dočká se klíčenky.
    fn disconnect(app: &mut Samar, vault: &Path) {
        app.sync_disconnect(vault).unwrap();
        assert!(app.sync_disconnecting(vault));
        settle(app);
        assert!(!app.sync_disconnecting(vault));
    }

    /// Hesla, která by použil běh synchronizace.
    fn valid_secrets(app: &Samar, vault: &Path) -> (Option<String>, Option<String>) {
        let Effective::Own(connection) = app.sync_effective(vault).unwrap() else {
            panic!("vlastní");
        };
        (
            connection.password.peek().unwrap(),
            connection.passphrase.peek().unwrap(),
        )
    }

    /// Celý obsah falešné klíčenky.
    fn keyring(tools: &Path) -> std::collections::BTreeMap<String, String> {
        fs::read_dir(tools.join("store"))
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect()
    }

    fn encrypted(url: &str, password: &str, passphrase: &str) -> SyncForm {
        SyncForm {
            password: Some(password.to_owned()),
            encrypt: true,
            passphrase: Some(passphrase.to_owned()),
            ..form(url)
        }
    }

    #[test]
    fn a_failed_second_password_leaves_the_keyring_and_the_file_as_they_were() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new("");
        let (own, fresh) = (place.vault("projekty"), place.vault("jiny"));
        let mut app = place.app();
        let url = "https://dav.example.com/a";
        app.sync_connect(&own, &encrypted(url, "stare-heslo", "stare-sifrovani"))
            .unwrap();
        let before = (
            keyring(tools.path()),
            fs::read_to_string(place.file()).unwrap(),
        );
        fs::write(tools.path().join("fail"), PASSPHRASE).unwrap();
        for (vault, url) in [(&own, url), (&fresh, "https://dav.example.com/b")] {
            let changed = encrypted(url, "nove-heslo", "nove-sifrovani");
            app.sync_save(vault, &changed, false).unwrap();
            assert!(matches!(saved(&mut app), Err(SaveError::NoKeyring(_))));
            let after = (
                keyring(tools.path()),
                fs::read_to_string(place.file()).unwrap(),
            );
            assert_eq!(after, before);
        }
        // Bez chyby projdou obě a stará z klíčenky zmizí.
        fs::remove_file(tools.path().join("fail")).unwrap();
        let changed = encrypted(url, "nove-heslo", "nove-sifrovani");
        app.sync_save(&own, &changed, false).unwrap();
        saved(&mut app).unwrap();
        assert_eq!(
            valid_secrets(&app, &own),
            (Some("nove-heslo".into()), Some("nove-sifrovani".into()))
        );
        assert_eq!(keyring(tools.path()).len(), 2);
        // Změna jen jednoho hesla druhé nechá a odpojení smaže obě, ať jsou kdekoli.
        app.sync_connect(&own, &form(url)).unwrap();
        assert_eq!(
            valid_secrets(&app, &own),
            (Some("tajne-heslo".into()), Some("nove-sifrovani".into()))
        );
        disconnect(&mut app, &own);
        assert!(keyring(tools.path()).is_empty());
    }

    #[test]
    fn a_failed_write_of_the_file_returns_the_keyring() {
        use std::os::unix::fs::PermissionsExt as _;
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new("");
        let (own, fresh) = (place.vault("projekty"), place.vault("jiny"));
        let mut app = place.app();
        let folder = place.config().parent().unwrap().to_owned();
        let writable = |on: bool| {
            let mode = if on { 0o755 } else { 0o555 };
            fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
        };
        let fails = |app: &mut Samar, vault: &Path, url: &str| {
            let before = (keyring(tools.path()), fs::read_to_string(place.file()).ok());
            writable(false);
            let changed = encrypted(url, "nove-heslo", "nove-sifrovani");
            app.sync_save(vault, &changed, false).unwrap();
            let result = saved(app);
            writable(true);
            assert!(matches!(result, Err(SaveError::Form(_))), "{result:?}");
            let after = (keyring(tools.path()), fs::read_to_string(place.file()).ok());
            assert_eq!(after, before);
        };
        // Nové připojení, dokud `sync.toml` vůbec není.
        fails(&mut app, &fresh, "https://dav.example.com/b");
        let url = "https://dav.example.com/a";
        app.sync_connect(&own, &encrypted(url, "stare-heslo", "stare-sifrovani"))
            .unwrap();
        fails(&mut app, &own, url);
        fails(&mut app, &fresh, "https://dav.example.com/b");
        assert_eq!(
            valid_secrets(&app, &own),
            (Some("stare-heslo".into()), Some("stare-sifrovani".into()))
        );
    }

    #[test]
    fn a_crash_before_the_file_is_written_keeps_the_old_passwords() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new("");
        let vault = place.vault("projekty");
        let mut app = place.app();
        let url = "https://dav.example.com/a";
        app.sync_connect(&vault, &encrypted(url, "stare-heslo", "stare-sifrovani"))
            .unwrap();
        // Hesla jsou v klíčence, na zápis souboru už nedošlo.
        let changed = encrypted(url, "nove-heslo", "nove-sifrovani");
        let plan = app.sync_prepare(&vault, &changed, false).unwrap();
        assert!(plan.store_secrets().is_ok());
        assert_eq!(keyring(tools.path()).len(), 4);
        assert_eq!(
            valid_secrets(&app, &vault),
            (Some("stare-heslo".into()), Some("stare-sifrovani".into()))
        );
        // Další úprava i odpojení zbytky uklidí.
        app.sync_connect(&vault, &changed).unwrap();
        assert_eq!(keyring(tools.path()).len(), 2);
        assert_eq!(
            valid_secrets(&app, &vault),
            (Some("nove-heslo".into()), Some("nove-sifrovani".into()))
        );
    }

    #[test]
    fn the_shared_connection_applies_only_to_vaults_synced_with_it() {
        let _tool = secrets::tests::no_tool();
        let place = Place::new(LEGACY);
        let (synced, fresh) = (place.synced("projekty", LEGACY_URL), place.vault("jiny"));
        let app = place.app();
        let SyncConnectionState::Inherited(info) = app.sync_connection_of(&synced) else {
            panic!("zděděné");
        };
        assert_eq!((info.url.as_str(), info.interval), (LEGACY_URL, 5));
        assert!(!info.settings && !saved_in(&info.password));
        assert_eq!(
            app.sync_connection_of(&fresh),
            SyncConnectionState::Disconnected
        );
        assert_eq!(app.sync_legacy_available().unwrap().url, LEGACY_URL);
        // Vault synchronizovaný s jiným serverem společné připojení také nedostane.
        let elsewhere = place.synced("dalsi", "https://jiny.example.com/x");
        assert_eq!(
            app.sync_connection_of(&elsewhere),
            SyncConnectionState::Disconnected
        );
    }

    #[test]
    fn connecting_keeps_passwords_in_the_keyring_per_vault() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new("");
        let (a, b) = (place.vault("projekty"), place.vault("jiny"));
        let mut app = place.app();
        assert!(app.sync_legacy_available().is_none());
        let mut first = form("https://dav.example.com/a/ ");
        first.encrypt = true;
        first.passphrase = Some("sifrovaci-heslo".to_owned());
        first.interval = 10;
        app.sync_connect(&a, &first).unwrap();
        let mut second = form("https://dav.example.com/b");
        second.password = Some("jine-heslo".to_owned());
        app.sync_connect(&b, &second).unwrap();
        assert_eq!(password_of(&a).as_deref(), Some("tajne-heslo"));
        assert_eq!(password_of(&b).as_deref(), Some("jine-heslo"));
        let written = fs::read_to_string(place.file()).unwrap();
        assert!(!written.contains("heslo"), "{written}");
        assert!(!a.join(".samar/config.toml").exists());

        let SyncConnectionState::Own(info) = app.sync_connection_of(&a) else {
            panic!("vlastní");
        };
        assert!(saved_in(&info.password) && saved_in(&info.passphrase) && info.encrypt);
        // Úprava bez hesel nechá uložená.
        let mut edited = SyncForm::from(&info);
        edited.interval = 30;
        app.sync_connect(&a, &edited).unwrap();
        assert_eq!(password_of(&a).as_deref(), Some("tajne-heslo"));
        // Uložené heslo se nepošle na jiný server ani pod jiným uživatelem.
        edited.url = "https://jiny.example.com/a".to_owned();
        assert_eq!(app.sync_connect(&a, &edited).unwrap_err(), "Zadej heslo.");

        disconnect(&mut app, &a);
        assert_eq!(password_of(&a), None);
        assert_eq!(
            secrets::lookup(&secrets::vault_key(PASSPHRASE, &a)),
            Ok(None)
        );
        assert_eq!(password_of(&b).as_deref(), Some("jine-heslo"));
        assert_eq!(
            app.sync_connection_of(&a),
            SyncConnectionState::Disconnected
        );
        assert!(app.sync_disconnect(&a).is_err());
        assert!(a.join("a.md").exists());
    }

    #[test]
    fn invalid_forms_and_used_addresses_are_rejected() {
        let _tool = secrets::tests::no_tool();
        let place = Place::new(LEGACY);
        let (a, b) = (place.vault("projekty"), place.vault("jiny"));
        let inherited = place.synced("zdedeny", LEGACY_URL);
        let mut app = place.app();
        app.recent.add(&inherited);
        let mut bad = |change: &dyn Fn(&mut SyncForm)| {
            let mut form = form("https://dav.example.com/a");
            change(&mut form);
            app.sync_connect(&a, &form).unwrap_err()
        };
        assert!(bad(&|f| f.url = "  ".into()).contains("adresu"));
        assert!(bad(&|f| f.user = " ".into()).contains("uživatele"));
        assert!(bad(&|f| f.url = "http://dav.example.com/a".into()).contains("http://"));
        assert!(bad(&|f| f.url = "ftp://dav.example.com".into()).contains("https://"));
        assert!(!bad(&|f| f.url = "https://u:p@dav.example.com".into()).is_empty());
        assert!(bad(&|f| f.interval = 5000).contains("Interval"));
        assert!(bad(&|f| f.encrypt = true).contains("šifrování"));
        assert!(
            bad(&|f| {
                f.encrypt = true;
                f.passphrase = Some("kratke".into());
            })
            .contains("8 znaků")
        );
        // Bez klíčenky a uloženého hesla je heslo povinné.
        assert!(bad(&|f| f.password = None).contains("heslo"));
        assert!(!place.file().exists(), "nic se nezapsalo");

        app.sync_connect(&a, &form("https://dav.example.com/a"))
            .unwrap();
        let error = app
            .sync_connect(&b, &form("https://dav.example.com/a/"))
            .unwrap_err();
        assert!(error.contains("„projekty“"), "{error}");
        let error = app.sync_connect(&b, &form(LEGACY_URL)).unwrap_err();
        assert!(error.contains("„zdedeny“"), "{error}");
        // Odpojením se adresa uvolní.
        disconnect(&mut app, &inherited);
        app.sync_connect(&b, &form(LEGACY_URL)).unwrap();
    }

    #[test]
    fn taking_over_and_disconnecting_the_shared_connection() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        secrets::store(PASSWORD, "x", "spolecne-heslo").unwrap();
        let place = Place::new(LEGACY);
        let vault = place.synced("projekty", LEGACY_URL);
        let mut app = place.app();
        let info = app.sync_legacy_available().unwrap();
        assert!(saved_in(&info.password));
        app.sync_connect(&vault, &SyncForm::from(&info)).unwrap();
        assert!(matches!(
            app.sync_connection_of(&vault),
            SyncConnectionState::Own(_)
        ));
        assert_eq!(password_of(&vault).as_deref(), Some("spolecne-heslo"));
        // Po odpojení převzatého připojení se společné nesmí vrátit.
        disconnect(&mut app, &vault);
        assert_eq!(
            app.sync_connection_of(&vault),
            SyncConnectionState::Disconnected
        );
        assert_eq!(
            secrets::lookup(PASSWORD).unwrap().as_deref(),
            Some("spolecne-heslo"),
            "společné heslo zůstává jiným vaultům"
        );
        assert!(vault.join(".samar/sync-state.json").exists());

        // Totéž pro vault, který připojení jen zdědil.
        let other = place.synced("jiny", LEGACY_URL);
        disconnect(&mut app, &other);
        assert_eq!(
            app.sync_connection_of(&other),
            SyncConnectionState::Disconnected
        );
        // A připojit ho jde znovu.
        app.sync_connect(&other, &SyncForm::from(&info)).unwrap();
        assert!(matches!(
            app.sync_connection_of(&other),
            SyncConnectionState::Own(_)
        ));
    }

    #[test]
    fn without_a_keyring_the_password_waits_in_sync_toml_and_moves_later() {
        let place = Place::new("");
        let vault = place.vault("projekty");
        let mut app = place.app();
        {
            let _tool = secrets::tests::no_tool();
            app.sync_connect(&vault, &form("https://dav.example.com/a"))
                .unwrap();
            assert!(
                fs::read_to_string(place.file())
                    .unwrap()
                    .contains("tajne-heslo")
            );
            assert!(matches!(
                app.sync_connection_of(&vault),
                SyncConnectionState::Own(info) if info.password == SecretState::Plain
            ));
        }
        // Klíčenka je zpátky. Běh čitelné heslo jen použije: o přesun se nepokouší, klíčenka by
        // se jinak ptala při každém.
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let Effective::Own(connection) = app.sync_effective(&vault).unwrap() else {
            panic!("vlastní");
        };
        assert!(!format!("{connection:?}").contains("tajne-heslo"));
        assert_eq!(
            connection.password.resolve().unwrap().as_deref(),
            Some("tajne-heslo")
        );
        assert!(
            fs::read_to_string(place.file())
                .unwrap()
                .contains("tajne-heslo")
        );
        assert_eq!(password_of(&vault), None);
        // Přesune ho až uložení připojení.
        let unchanged = SyncForm {
            password: None,
            ..form("https://dav.example.com/a")
        };
        app.sync_connect(&vault, &unchanged).unwrap();
        assert!(
            !fs::read_to_string(place.file())
                .unwrap()
                .contains("tajne-heslo")
        );
        assert_eq!(password_of(&vault).as_deref(), Some("tajne-heslo"));
    }

    /// Dočká se konce ukládání na pozadí.
    fn saved(app: &mut Samar) -> Result<String, SaveError> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            assert!(app.sync_tick().is_some(), "aplikace se budí");
            if let Some(done) = app.sync_save_poll() {
                return done.result;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("ukládání neskončilo");
    }

    #[test]
    fn saving_in_the_background_never_writes_a_readable_password_without_consent() {
        let place = Place::new("");
        let vault = place.vault("projekty");
        let mut app = place.app();
        let mut fields = form("https://dav.example.com/a");
        {
            let _tool = secrets::tests::no_tool();
            app.sync_save(&vault, &fields, false).unwrap();
            assert!(app.sync_saving_for(&vault));
            assert!(app.sync_save(&vault, &fields, false).is_err(), "už běží");
            assert!(matches!(saved(&mut app), Err(SaveError::NoKeyring(_))));
            assert!(!place.file().exists(), "bez souhlasu se nic nezapíše");
            app.sync_save(&vault, &fields, true).unwrap();
            // Že je heslo čitelně v souboru, říká řádek „Heslo“ na kartě, zpráva to neopakuje.
            assert_eq!(saved(&mut app).unwrap(), "Uloženo, zatím neověřeno.");
            assert!(
                fs::read_to_string(place.file())
                    .unwrap()
                    .contains("password")
            );
            // Další úprava se na čitelné heslo znovu neptá.
            fields.password = None;
            fields.interval = 5;
            app.sync_save(&vault, &fields, false).unwrap();
            assert!(saved(&mut app).is_ok());
        }
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        app.sync_save(&vault, &fields, false).unwrap();
        assert_eq!(saved(&mut app).unwrap(), "Uloženo, zatím neověřeno.");
        assert!(
            !fs::read_to_string(place.file())
                .unwrap()
                .contains("tajne-heslo")
        );
        assert_eq!(password_of(&vault).as_deref(), Some("tajne-heslo"));
        assert!(!app.sync_saving());
    }

    #[test]
    fn errors_name_their_field_and_hide_technical_details() {
        let _tool = secrets::tests::no_tool();
        let place = Place::new("");
        let vault = place.vault("projekty");
        let mut app = place.app();
        let mut field = |change: &dyn Fn(&mut SyncForm)| {
            let mut form = form("https://dav.example.com/a");
            change(&mut form);
            app.sync_save(&vault, &form, false).unwrap_err().field
        };
        assert_eq!(field(&|f| f.url = "ftp://x".into()), Some(FormField::Url));
        assert_eq!(field(&|f| f.user.clear()), Some(FormField::User));
        assert_eq!(field(&|f| f.password = None), Some(FormField::Password));
        assert_eq!(field(&|f| f.encrypt = true), Some(FormField::Passphrase));
        assert_eq!(field(&|f| f.interval = 5000), Some(FormField::Interval));

        let refused = SyncTestOutcome::Unreachable("Connection refused".to_owned())
            .verdict()
            .unwrap_err();
        assert_eq!(
            refused.text,
            "Server neodpovídá. Zkontroluj adresu a připojení k síti."
        );
        assert_eq!(refused.detail.as_deref(), Some("Connection refused"));
    }

    #[test]
    fn a_successful_test_is_remembered_only_for_the_tested_login() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new("");
        let vault = place.vault("projekty");
        let mut app = place.app();
        let mut fields = form(&answering("207 Multi-Status"));
        fields.allow_http = true;
        app.sync_test(&vault, Some(&fields)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !app.sync_test_poll() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let info = |app: &Samar| match app.sync_connection_of(&vault) {
            SyncConnectionState::Own(info) => info,
            other => panic!("{other:?}"),
        };
        app.sync_connect(&vault, &fields).unwrap();
        assert!(app.sync_verified(&vault, &info(&app)).is_some());
        // Interval ověření neruší, jiné heslo ano.
        let mut edited = SyncForm::from(&info(&app));
        edited.interval = 5;
        app.sync_connect(&vault, &edited).unwrap();
        assert!(app.sync_verified(&vault, &info(&app)).is_some());
        edited.password = Some("jine-heslo".to_owned());
        app.sync_connect(&vault, &edited).unwrap();
        assert!(app.sync_verified(&vault, &info(&app)).is_none());
    }

    #[test]
    fn the_last_contact_with_the_server_survives_a_restart() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new("");
        let vault = place.vault("projekty");
        let state = place.dir.path().join("state/ui-state.toml");
        let start = || {
            let mut app = place.app();
            app.ui_state_path = Some(state.clone());
            app
        };
        // Co ukáže karta vaultu po otevření stránky.
        let shown = |app: &mut Samar, vault: &Path| match app.sync_connection_of(vault) {
            SyncConnectionState::Own(info) => {
                app.sync_contacts_refresh([(vault, &info)].into_iter());
                app.sync_verified(vault, &info)
            }
            other => panic!("{other:?}"),
        };
        let mut app = start();
        app.sync_connect(&vault, &form("https://dav.example.com/projekty"))
            .unwrap();
        assert_eq!(shown(&mut app, &vault), None);
        let login = Login {
            url: "https://dav.example.com/projekty".to_owned(),
            user: "user".to_owned(),
        };
        app.sync_contacted(&vault, &login, false);
        let text = shown(&mut start(), &vault).unwrap();
        assert!(text.starts_with("Ověřeno "), "{text}");
        app.sync_contacted(&vault, &login, true);
        let text = shown(&mut start(), &vault).unwrap();
        assert!(text.starts_with("Poslední synchronizace "), "{text}");
        let saved = fs::read_to_string(&state).unwrap();
        assert!(!saved.contains("tajne-heslo"), "{saved}");
        assert!(!fs::read_to_string(place.file()).unwrap().contains("synced"));
        // Odpojení záznam smaže.
        disconnect(&mut app, &vault);
        assert!(!fs::read_to_string(&state).unwrap().contains("dav.example"));
        // Vault synchronizovaný dřívější verzí pozná stránka podle stavu synchronizace.
        let url = "https://dav.example.com/drivejsi";
        let older = place.synced("drivejsi", url);
        let mut app = start();
        app.sync_connect(&older, &form(url)).unwrap();
        let text = shown(&mut app, &older).unwrap();
        assert!(text.starts_with("Poslední synchronizace "), "{text}");
    }

    #[test]
    fn a_folder_nested_with_another_vault_is_rejected() {
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        let place = Place::new(LEGACY);
        let (own, other) = (place.vault("osobni"), place.vault("dalsi"));
        let inherited = place.synced("stary", LEGACY_URL);
        let mut app = place.app();
        app.recent.add(&inherited);
        app.sync_connect(&own, &form("https://dav.example.com/dav/osobni"))
            .unwrap();
        let contains = "obsahuje složku, kterou používá vault";
        let inside = "je uvnitř složky, kterou používá vault";
        for (url, relation, name) in [
            ("https://dav.example.com/dav", contains, "osobni"),
            ("https://dav.example.com/dav/osobni/denik", inside, "osobni"),
            ("https://dav.example.com/spolecne/a", inside, "stary"),
        ] {
            let error = app.sync_save(&other, &form(url), false).unwrap_err();
            assert_eq!(error.field, Some(FormField::Url), "{url}");
            let start = format!("Tahle složka {relation} „{name}“ (");
            assert!(error.text.starts_with(&start), "{url}: {}", error.text);
            // Ověření řekne totéž co uložení a serveru se neptá.
            app.sync_test(&other, Some(&form(url))).unwrap();
            assert_eq!(
                app.sync_test_state(&other),
                Some(&SyncTestState::Done(SyncTestOutcome::Failed(error)))
            );
        }
        // Tutéž složku odmítne ověření také.
        let taken = form("https://dav.example.com/dav/osobni/");
        let error = app.sync_save(&other, &taken, false).unwrap_err();
        app.sync_test(&other, Some(&taken)).unwrap();
        assert_eq!(
            app.sync_test_state(&other),
            Some(&SyncTestState::Done(SyncTestOutcome::Failed(error)))
        );
        app.sync_connect(&other, &form("https://dav.example.com/dav/pracovni"))
            .unwrap();
    }

    #[test]
    fn a_broken_file_stops_everything_and_is_kept() {
        let place = Place::new(LEGACY);
        let vault = place.synced("projekty", LEGACY_URL);
        fs::write(place.file(), "[[connection").unwrap();
        let mut app = place.app();
        let _ = app.update(Message::OpenVault(vault.clone()));
        assert!(matches!(
            app.sync_connection_of(&vault),
            SyncConnectionState::Broken(_)
        ));
        assert!(
            app.sync_connect(&vault, &form("https://dav.example.com/a"))
                .is_err()
        );
        assert!(app.sync_disconnect(&vault).is_err());
        let _ = app.update(Message::SyncNow);
        assert!(!app.sync_running());
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("sync.toml"))
        );
        assert_eq!(fs::read_to_string(place.file()).unwrap(), "[[connection");
    }

    /// Server, který na jeden požadavek odpoví daným stavem.
    pub(crate) fn answering(status: &'static str) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/dav", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut buffer = [0u8; 4096];
            // Tělo dotazu končí značkou; teprve pak se odpoví a zavře.
            while !String::from_utf8_lossy(&seen).contains("</d:propfind>") {
                match stream.read(&mut buffer) {
                    Ok(n) if n > 0 => seen.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
        });
        url
    }

    #[test]
    fn a_connection_test_runs_in_the_background_and_wakes_the_app() {
        let _tool = secrets::tests::no_tool();
        let place = Place::new("");
        let vault = place.vault("projekty");
        let mut app = place.app();
        assert!(app.sync_test(&vault, None).is_err(), "není připojený");
        for (status, expected) in [
            ("207 Multi-Status", SyncTestOutcome::Ok),
            ("401 Unauthorized", SyncTestOutcome::BadLogin),
            ("404 Not Found", SyncTestOutcome::MissingFolder),
        ] {
            let mut form = form(&answering(status));
            form.allow_http = true;
            app.sync_test(&vault, Some(&form)).unwrap();
            assert_eq!(app.sync_test_state(&vault), Some(&SyncTestState::Running));
            assert!(app.sync_tick().is_some(), "aplikace se budí");
            let deadline = Instant::now() + Duration::from_secs(20);
            while app.sync_testing() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
                let _ = app.update(Message::Tick(Instant::now()));
            }
            assert_eq!(
                app.sync_test_state(&vault),
                Some(&SyncTestState::Done(expected))
            );
        }
        assert!(app.sync_tick().is_none());
        // Nešifrované spojení bez povolení se vůbec nezkouší.
        app.sync_test(&vault, Some(&form("http://dav.example.com/a")))
            .unwrap();
        assert_eq!(
            app.sync_test_state(&vault),
            Some(&SyncTestState::Done(SyncTestOutcome::HttpRefused))
        );
        assert!(app.sync_test_state(&place.vault("jiny")).is_none());
        assert!(!place.file().exists());
    }
}
