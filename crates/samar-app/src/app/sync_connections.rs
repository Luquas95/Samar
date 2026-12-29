//! Připojení WebDAV každého vaultu zvlášť: které platí, připojení, odpojení a ověření.
//!
//! Připojení jsou v `sync.toml` vedle globálního `config.toml` a hesla v klíčence pod klíčem
//! vaultu, nikdy ve vaultu samotném: cizí vault by jinak posílal soubory na vlastní server.
//! Dosavadní společné připojení (`sync.*` v globálním `config.toml`) platí dál jen pro vaulty,
//! které se s ním už synchronizovaly.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use samar_core::settings::{Layers, Value, read_table, write_value};
use samar_core::sync_connections::{
    MAX_SYNC_INTERVAL, SyncConnection, SyncConnections, real_vault_path, same_remote, same_server,
};
use samar_sync::engine;
use samar_sync::webdav::{Check, WebDav};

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

/// Co se o připojení ukazuje; hesla tu nejsou, jen jestli jsou uložená.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyncConnectionInfo {
    pub url: String,
    pub user: String,
    pub allow_http: bool,
    pub encrypt: bool,
    pub interval: u32,
    pub settings: bool,
    pub password_saved: bool,
    pub passphrase_saved: bool,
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
            Self::BadLogin => Err("Server odmítl uživatele nebo heslo.".to_owned().into()),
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

const HTTP_REFUSED: &str = "Adresa začíná http://, heslo i soubory by šly bez šifrování. Použij https://, nebo nešifrované spojení povol.";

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
struct Login {
    url: String,
    user: String,
}

/// Heslo z formuláře; v ladicím výstupu není.
#[derive(Clone, PartialEq, Eq)]
struct Typed(String);

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Typed")
    }
}

/// Úspěšné ověření uloženého připojení. Drží se jen v paměti, do ukončení aplikace.
#[derive(Debug)]
pub(super) struct Verified {
    login: Login,
    at: String,
}

/// Ukládání připojení na pozadí: klíčenka může čekat na odemčení.
#[derive(Debug)]
pub(super) struct SaveRun {
    vault: PathBuf,
    form: SyncForm,
    target: SaveTarget,
    slot: Arc<Mutex<Option<Result<SyncConnection, SaveError>>>>,
}

/// Kam se připojení po uložení hesel zapíše.
#[derive(Debug, Clone)]
struct SaveTarget {
    file: PathBuf,
    /// Vault už vlastní připojení měl.
    had_own: bool,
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

    fn read(&self, field: FormField, ask: &str) -> Result<String, FormError> {
        match self {
            Self::Typed(text) => Ok(text.clone()),
            Self::Saved(secret) => match secret.peek() {
                Ok(Some(text)) => Ok(text),
                Ok(None) => Err(FormError::at(field, ask)),
                Err(detail) => Err(FormError {
                    field: Some(field),
                    text: format!("{ask} Uložené se z klíčenky nepodařilo přečíst."),
                    detail: Some(detail),
                }),
            },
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

/// Zkontrolované připojení připravené k uložení (hesla ještě v klíčence nejsou).
struct SavePlan {
    record: SyncConnection,
    target: SaveTarget,
    password: Source,
    passphrase: Option<Source>,
    /// Uživatel souhlasil s čitelným heslem v `sync.toml`.
    plain: bool,
}

const ASK_PASSWORD: &str = "Zadej heslo.";
const ASK_PASSPHRASE: &str = "Zadej heslo k šifrování.";

impl SavePlan {
    /// Uloží hesla do klíčenky a vrátí záznam k zápisu. Může čekat na odemčení klíčenky, takže
    /// v aplikaci běží na pozadí.
    fn store_secrets(self) -> Result<SyncConnection, SaveError> {
        let mut record = self.record;
        let password = self.password.read(FormField::Password, ASK_PASSWORD)?;
        let passphrase = match &self.passphrase {
            Some(source) if record.encrypt => {
                let text = source.read(FormField::Passphrase, ASK_PASSPHRASE)?;
                check_passphrase(&text)?;
                Some(text)
            }
            // Vypnuté šifrování heslo nezahodí: bez něj by nešly přečíst soubory na serveru.
            Some(source) => source.read(FormField::Passphrase, "").ok(),
            None => None,
        };
        let folder = record
            .vault
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let keep = |base: &str, label: &str, source: &Source, text: String| {
            let key = secrets::vault_key(base, &record.vault);
            if self.plain {
                return Ok(Some(text));
            }
            if matches!(source, Source::Saved(Secret::Keyring(saved)) if *saved == key) {
                return Ok(None);
            }
            match secrets::store(&key, &format!("{label} ({folder})"), &text) {
                Ok(()) => Ok(None),
                Err(_) if source.already_plain() => Ok(Some(text)),
                Err(error) => Err(SaveError::NoKeyring(error)),
            }
        };
        let stored =
            keep(PASSWORD, "heslo WebDAV", &self.password, password).and_then(|password| {
                let passphrase = match (&self.passphrase, passphrase) {
                    (Some(source), Some(text)) => {
                        keep(PASSPHRASE, "heslo k šifrování", source, text)?
                    }
                    _ => None,
                };
                Ok((password, passphrase))
            });
        match stored {
            Ok((password, passphrase)) => {
                record.password = password;
                record.passphrase = passphrase;
                Ok(record)
            }
            Err(error) => {
                if !self.target.had_own {
                    let _ = clear_secrets(&record.vault);
                }
                Err(error)
            }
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
    /// Přečte heslo (může spustit `secret-tool`).
    fn peek(&self) -> Result<Option<String>, String> {
        match self {
            Self::Plain { text, .. } => Ok(Some(text.clone())),
            Self::Keyring(key) => secrets::lookup(key),
        }
    }

    /// Heslo pro běh. Heslo ze souboru se přesune do klíčenky (a ze souboru zmizí), pokud
    /// klíčenka je; bez klíčenky se použije ze souboru.
    pub(super) fn resolve(&self) -> Result<Option<String>, String> {
        if let Self::Plain { text, key, place } = self
            && secrets::store(key, key, text).is_ok()
        {
            // Nepovede-li se zápis, heslo v souboru zůstane a zkusí se to příště.
            let _ = match place {
                Place::Config(file) => write_value(file, key, None),
                Place::Connections { file, vault } => SyncConnections::update(file, |all| {
                    all.edit(vault, |c| {
                        let field = if key.starts_with(PASSWORD) {
                            &mut c.password
                        } else {
                            &mut c.passphrase
                        };
                        if field.as_ref() == Some(text) {
                            *field = None;
                        }
                    });
                }),
            };
        }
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
        let secret = |text: &Option<String>, base: &str| {
            let key = secrets::vault_key(base, &record.vault);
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
            password: secret(&record.password, PASSWORD),
            passphrase: secret(&record.passphrase, PASSPHRASE),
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
        let saved = |secret: &Secret| matches!(secret.peek(), Ok(Some(_)));
        SyncConnectionInfo {
            url: self.url.clone(),
            user: self.user.clone(),
            allow_http: self.allow_http,
            encrypt: self.encrypt,
            interval: self.interval,
            settings: self.settings,
            password_saved: saved(&self.password),
            passphrase_saved: saved(&self.passphrase),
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

/// „projekty“ (/cesta/projekty)
fn vault_name(vault: &Path) -> String {
    match vault.file_name() {
        Some(name) => format!("„{}“ ({})", name.to_string_lossy(), vault.display()),
        None => format!("„{}“", vault.display()),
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

    pub(super) fn sync_effective(&self, vault: &Path) -> Result<Effective, String> {
        let Some((config, file)) = self.sync_files() else {
            return Ok(Effective::None);
        };
        let all = SyncConnections::load(&file)?;
        Ok(effective(vault, &all, &file, Connection::legacy(&config)))
    }

    /// Stav připojení vaultu (nemusí být otevřený). Čte soubory a ptá se klíčenky, takže se volá
    /// při otevření obrazovky a po změně, ne při každém vykreslení.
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
    /// poslat do [`Self::sync_save`], hesla se zkopírují. Ptá se klíčenky, viz výše.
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
        } else {
            Ok(())
        }
    }

    /// Zkontroluje formulář a připraví uložení. Klíčenky se neptá.
    fn sync_prepare(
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
        self.sync_idle(&vault)?;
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
        let had_own = all.get(&vault).is_some_and(|c| !c.disconnected);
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
                ..SyncConnection::default()
            },
            target: SaveTarget {
                file: files.1,
                had_own,
            },
            password,
            passphrase,
            plain,
        })
    }

    /// Připojí vault, nebo upraví jeho připojení. Prázdné heslo znamená uložené (vlastní, jinak
    /// společné); heslo k jinému serveru nebo uživateli se ale musí zadat znovu.
    ///
    /// Chybu formuláře vrátí hned. Hesla uloží do klíčenky na pozadí (může čekat na odemčení)
    /// a výsledek předá [`Self::sync_save_poll`]. `plain` = uživatel souhlasil, že heslo bude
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
        let slot = Arc::new(Mutex::new(None));
        let run = SaveRun {
            vault: vault.to_owned(),
            form: form.clone(),
            target: plan.target.clone(),
            slot: Arc::clone(&slot),
        };
        std::thread::Builder::new()
            .name("samar-sync-save".to_owned())
            .spawn(move || {
                let result = plan.store_secrets();
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            })
            .map_err(|error| format!("Uložení se nepodařilo spustit: {error}"))?;
        self.sync.save = Some(run);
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

    /// Dokončí uložení, jakmile klíčenka odpoví: zapíše připojení do `sync.toml`.
    pub(super) fn sync_save_poll(&mut self) -> Option<SaveDone> {
        let result = self
            .sync
            .save
            .as_ref()?
            .slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        let run = self.sync.save.take()?;
        let result = result.and_then(|record| {
            self.sync_store_record(&run.target, record, &run.form)
                .map_err(|error| SaveError::Form(error.into()))
        });
        Some(SaveDone {
            vault: run.vault,
            form: run.form,
            result,
        })
    }

    /// Zapíše záznam do `sync.toml`; vrátí potvrzení pro uživatele.
    fn sync_store_record(
        &mut self,
        target: &SaveTarget,
        record: SyncConnection,
        form: &SyncForm,
    ) -> Result<String, String> {
        let vault = record.vault.clone();
        let login = Login {
            url: record.url.clone(),
            user: record.user.clone(),
        };
        let plain = record.password.is_some() || record.passphrase.is_some();
        if let Err(error) = SyncConnections::update(&target.file, |all| all.set(record)) {
            if !target.had_own {
                let _ = clear_secrets(&vault);
            }
            return Err(error);
        }
        // Ověření platí dál jen pro stejné údaje; heslo napsané ve formuláři muselo projít
        // ověřením právě teď.
        let typed = filled(&form.password).cloned().map(Typed);
        let tested = self.sync.test.as_ref().is_some_and(|test| {
            test.vault == vault && test.login == login && test.typed == typed && test.passed()
        });
        if tested {
            self.sync.verified.insert(vault, Verified::now(login));
        } else if typed.is_some() {
            self.sync.verified.remove(&vault);
        }
        let _ = self.sync_refresh();
        Ok(if plain {
            format!(
                "Připojení uloženo. Heslo je čitelně v souboru {}.",
                target.file.display()
            )
        } else {
            "Připojení uloženo.".to_owned()
        })
    }

    /// Kdy se v tomto běhu aplikace naposledy ověřilo uložené připojení vaultu.
    pub(super) fn sync_verified(&self, vault: &Path, info: &SyncConnectionInfo) -> Option<&str> {
        let verified = self
            .sync
            .verified
            .get(vault)
            .or_else(|| self.sync.verified.get(&real_vault_path(vault)))?;
        (verified.login.url == info.url && verified.login.user == info.user)
            .then_some(verified.at.as_str())
    }

    /// Uložení bez čekání na pozadí; bez klíčenky zapíše heslo do `sync.toml`.
    #[cfg(test)]
    pub(super) fn sync_connect(&mut self, vault: &Path, form: &SyncForm) -> Result<(), String> {
        let mut plan = self
            .sync_prepare(vault, form, false)
            .map_err(|error| error.text)?;
        let target = plan.target.clone();
        let mut stored = plan.store_secrets();
        if matches!(stored, Err(SaveError::NoKeyring(_))) {
            plan = self
                .sync_prepare(vault, form, true)
                .map_err(|error| error.text)?;
            stored = plan.store_secrets();
        }
        let record = stored.map_err(|error| match error {
            SaveError::Form(error) => error.text,
            SaveError::NoKeyring(error) => error,
        })?;
        self.sync_store_record(&target, record, form).map(drop)
    }

    /// Odpojí vault od serveru. Soubory na serveru, ve vaultu ani místní stav synchronizace se
    /// nemažou; z klíčenky zmizí hesla vaultu (společná zůstanou jiným vaultům).
    pub(crate) fn sync_disconnect(&mut self, vault: &Path) -> Result<(), String> {
        let files = self.sync_files_or_error()?;
        let vault = real_vault_path(vault);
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
        self.sync.verified.remove(&vault);
        let _ = self.sync_refresh();
        if let Some(own) = own
            && let Err(error) = clear_secrets(&vault)
            && matches!(own.password, Secret::Keyring(_))
        {
            self.notice = Some(format!(
                "Vault je odpojený, ale jeho heslo mohlo zůstat v klíčence. {error}"
            ));
        }
        Ok(())
    }

    /// Ověří na pozadí připojení z formuláře, nebo (`None`) připojení, které pro vault platí. Na
    /// server nic nezapisuje. Výsledek vrací [`Self::sync_test_state`]; aplikace se kvůli němu
    /// sama budí (`sync_tick`).
    pub(crate) fn sync_test(
        &mut self,
        vault: &Path,
        form: Option<&SyncForm>,
    ) -> Result<(), FormError> {
        let vault = real_vault_path(vault);
        let (url, user, allow_http, given, saved) = match form {
            Some(form) => {
                let (url, user) = (form.url.trim(), form.user.trim());
                let given = filled(&form.password).cloned();
                let saved = if given.is_none() {
                    let files = self.sync_files_or_error()?;
                    let all = SyncConnections::load(&files.1)?;
                    self.sync_previous(&vault, &all, &files)
                        .filter(|c| same_server(&c.url, url) && c.user == user)
                        .map(|c| c.password)
                } else {
                    None
                };
                (
                    url.to_owned(),
                    user.to_owned(),
                    form.allow_http,
                    given,
                    saved,
                )
            }
            None => match self.sync_effective(&vault)? {
                Effective::Own(c) | Effective::Inherited(c) => {
                    (c.url, c.user, c.allow_http, None, Some(c.password))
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
            typed: given.clone().map(Typed),
            state: SyncTestState::Running,
            slot: Arc::clone(&slot),
        };
        if url.trim().starts_with("http://") && !allow_http {
            run.state = SyncTestState::Done(SyncTestOutcome::HttpRefused);
        } else if let Some(Err(error)) = form.map(validate) {
            run.state = SyncTestState::Done(SyncTestOutcome::Failed(error));
        } else {
            std::thread::Builder::new()
                .name("samar-sync-test".to_owned())
                .spawn(move || {
                    let password = match (given, saved) {
                        (Some(password), _) => Ok(Some(password)),
                        (None, Some(saved)) => saved.peek(),
                        (None, None) => Ok(None),
                    };
                    let outcome = check(&url, &user, password, allow_http);
                    *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
                })
                .map_err(|error| format!("Ověření se nepodařilo spustit: {error}"))?;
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
        // Heslo napsané ve formuláři ještě uložené není; to rozhodne až uložení.
        if test.typed.is_none() {
            if test.passed() {
                let verified = Verified::now(test.login.clone());
                self.sync.verified.insert(test.vault.clone(), verified);
            } else if self
                .sync
                .verified
                .get(&test.vault)
                .is_some_and(|verified| verified.login == test.login)
            {
                self.sync.verified.remove(&test.vault);
            }
        }
        true
    }
}

impl TestRun {
    fn passed(&self) -> bool {
        matches!(&self.state, SyncTestState::Done(outcome) if outcome.verdict().is_ok())
    }
}

impl Verified {
    fn now(login: Login) -> Self {
        Self {
            login,
            at: crate::clock::now()
                .strftime("%-d. %-m. v %H:%M")
                .to_string(),
        }
    }
}

fn clear_secrets(vault: &Path) -> Result<(), String> {
    let password = secrets::clear(&secrets::vault_key(PASSWORD, vault));
    let passphrase = secrets::clear(&secrets::vault_key(PASSPHRASE, vault));
    password.and(passphrase)
}

/// Vlastní ověření (na vlákně pozadí).
fn check(
    url: &str,
    user: &str,
    password: Result<Option<String>, String>,
    allow_http: bool,
) -> SyncTestOutcome {
    let password = match password {
        Ok(Some(password)) => password,
        Ok(None) => {
            return SyncTestOutcome::Failed(FormError::at(FormField::Password, ASK_PASSWORD));
        }
        Err(detail) => {
            return SyncTestOutcome::Failed(FormError {
                field: Some(FormField::Password),
                text: format!("{ASK_PASSWORD} Uložené se z klíčenky nepodařilo přečíst."),
                detail: Some(detail),
            });
        }
    };
    match WebDav::new(url, user, &password, allow_http) {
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
mod tests {
    use super::*;
    use crate::app::Message;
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
        assert!(!info.settings && !info.password_saved);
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
        assert!(info.password_saved && info.passphrase_saved && info.encrypt);
        // Úprava bez hesel nechá uložená.
        let mut edited = SyncForm::from(&info);
        edited.interval = 30;
        app.sync_connect(&a, &edited).unwrap();
        assert_eq!(password_of(&a).as_deref(), Some("tajne-heslo"));
        // Uložené heslo se nepošle na jiný server ani pod jiným uživatelem.
        edited.url = "https://jiny.example.com/a".to_owned();
        assert_eq!(app.sync_connect(&a, &edited).unwrap_err(), "Zadej heslo.");

        app.sync_disconnect(&a).unwrap();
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
        app.sync_disconnect(&inherited).unwrap();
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
        assert!(info.password_saved);
        app.sync_connect(&vault, &SyncForm::from(&info)).unwrap();
        assert!(matches!(
            app.sync_connection_of(&vault),
            SyncConnectionState::Own(_)
        ));
        assert_eq!(password_of(&vault).as_deref(), Some("spolecne-heslo"));
        // Po odpojení převzatého připojení se společné nesmí vrátit.
        app.sync_disconnect(&vault).unwrap();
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
        app.sync_disconnect(&other).unwrap();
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
                SyncConnectionState::Own(info) if info.password_saved
            ));
        }
        // Klíčenka je zpátky: běh heslo přesune.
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
            assert!(saved(&mut app).unwrap().contains("sync.toml"));
            // Další úprava se na čitelné heslo znovu neptá.
            fields.password = None;
            fields.interval = 5;
            app.sync_save(&vault, &fields, false).unwrap();
            assert!(saved(&mut app).is_ok());
        }
        let tools = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(tools.path());
        app.sync_save(&vault, &fields, false).unwrap();
        assert_eq!(saved(&mut app).unwrap(), "Připojení uloženo.");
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
    fn answering(status: &'static str) -> String {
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
