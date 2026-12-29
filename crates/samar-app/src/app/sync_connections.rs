//! Připojení WebDAV každého vaultu zvlášť: které platí, připojení, odpojení a ověření.
//!
//! Připojení jsou v `sync.toml` vedle globálního `config.toml` a hesla v klíčence pod klíčem
//! vaultu, nikdy ve vaultu samotném: cizí vault by jinak posílal soubory na vlastní server.
//! Dosavadní společné připojení (`sync.*` v globálním `config.toml`) platí dál jen pro vaulty,
//! které se s ním už synchronizovaly.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
    Failed(String),
}

impl SyncTestOutcome {
    pub fn message(&self) -> String {
        match self {
            Self::Ok => "Připojení funguje.".to_owned(),
            Self::BadLogin => "Server odmítl uživatele nebo heslo.".to_owned(),
            Self::MissingFolder => {
                "Přihlášení funguje, ale složka na serveru zatím není. Založí ji první synchronizace."
                    .to_owned()
            }
            Self::Unreachable(error) | Self::Failed(error) => error.clone(),
            Self::HttpRefused => HTTP_REFUSED.to_owned(),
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
    state: SyncTestState,
    slot: Arc<Mutex<Option<SyncTestOutcome>>>,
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
fn validate(form: &SyncForm) -> Result<(), String> {
    let (url, user) = (form.url.trim(), form.user.trim());
    if url.is_empty() {
        return Err("Zadej adresu složky na serveru WebDAV.".to_owned());
    }
    if user.is_empty() {
        return Err("Zadej uživatele.".to_owned());
    }
    if url.starts_with("http://") {
        if !form.allow_http {
            return Err(HTTP_REFUSED.to_owned());
        }
    } else if !url.starts_with("https://") {
        return Err("Adresa musí začínat https://.".to_owned());
    }
    if form.interval > MAX_SYNC_INTERVAL {
        return Err(format!("Interval je nejvýš {MAX_SYNC_INTERVAL} minut."));
    }
    // Zbytek (prázdný server, přihlášení v adrese, mezery) hlídá klient; heslo se tu nekontroluje.
    WebDav::new(url, user, "-", form.allow_http).map(drop)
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

/// Heslo z formuláře, jinak uložené; `ask` vyzve k zadání, když není ani jedno.
fn form_or_saved(
    text: &Option<String>,
    saved: Option<&Secret>,
    ask: &str,
) -> Result<String, String> {
    if let Some(text) = filled(text) {
        return Ok(text.clone());
    }
    match saved.map(Secret::peek) {
        Some(Ok(Some(text))) => Ok(text),
        Some(Err(error)) => Err(format!("{ask} Uložené nejde přečíst: {error}")),
        _ => Err(ask.to_owned()),
    }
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
    /// poslat do [`Self::sync_connect`], hesla se zkopírují. Ptá se klíčenky, viz výše.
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
        } else {
            Ok(())
        }
    }

    /// Připojí vault, nebo upraví jeho připojení. Prázdné heslo znamená uložené (vlastní, jinak
    /// společné); heslo k jinému serveru nebo uživateli se ale musí zadat znovu.
    pub(crate) fn sync_connect(&mut self, vault: &Path, form: &SyncForm) -> Result<(), String> {
        validate(form)?;
        let files = self.sync_files_or_error()?;
        let vault = real_vault_path(vault);
        if !vault.is_dir() {
            return Err(format!("Složka vaultu {} neexistuje.", vault_name(&vault)));
        }
        self.sync_idle(&vault)?;
        let all = SyncConnections::load(&files.1)?;
        let (url, user) = (form.url.trim(), form.user.trim());
        if let Some(other) = self.sync_address_owner(&vault, url, &all, &files) {
            return Err(format!(
                "Tuhle složku na serveru už používá vault {}. Zvol jinou, jinak by se poznámky smíchaly.",
                vault_name(&other)
            ));
        }
        let had_own = all.get(&vault).is_some_and(|c| !c.disconnected);
        let previous = self.sync_previous(&vault, &all, &files);
        let password = form_or_saved(
            &form.password,
            previous
                .as_ref()
                .filter(|c| same_server(&c.url, url) && c.user == user)
                .map(|c| &c.password),
            "Zadej heslo.",
        )?;
        let passphrase = if form.encrypt {
            let passphrase = form_or_saved(
                &form.passphrase,
                previous
                    .as_ref()
                    .filter(|c| had_own || c.encrypt)
                    .map(|c| &c.passphrase),
                "Zadej heslo k šifrování.",
            )?;
            if passphrase.chars().count() < MIN_PASSPHRASE {
                return Err(format!(
                    "Heslo k šifrování musí mít aspoň {MIN_PASSPHRASE} znaků."
                ));
            }
            Some(passphrase)
        } else {
            // Vypnuté šifrování heslo nezahodí: bez něj by nešly přečíst soubory na serveru.
            previous
                .filter(|_| had_own)
                .and_then(|c| c.passphrase.peek().ok().flatten())
        };

        let folder = vault
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut keyring_error = None;
        let mut keep = |base: &str, label: &str, text: String| {
            let key = secrets::vault_key(base, &vault);
            match secrets::store(&key, &format!("{label} ({folder})"), &text) {
                Ok(()) => None,
                Err(error) => {
                    keyring_error = Some(error);
                    Some(text)
                }
            }
        };
        let record = SyncConnection {
            vault: vault.clone(),
            url: url.to_owned(),
            user: user.to_owned(),
            allow_http: form.allow_http,
            encrypt: form.encrypt,
            interval: form.interval,
            settings: form.settings,
            disconnected: false,
            password: keep(PASSWORD, "heslo WebDAV", password),
            passphrase: passphrase.and_then(|p| keep(PASSPHRASE, "heslo k šifrování", p)),
        };
        if let Err(error) = SyncConnections::update(&files.1, |all| all.set(record)) {
            if !had_own {
                let _ = clear_secrets(&vault);
            }
            return Err(error);
        }
        let _ = self.sync_refresh();
        if let Some(error) = keyring_error {
            self.notice = Some(format!(
                "{error} Heslo je čitelně v souboru {}.",
                files.1.display()
            ));
        }
        Ok(())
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
    ) -> Result<(), String> {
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
                Effective::None => return Err("Vault není připojený.".to_owned()),
            },
        };
        let slot = Arc::new(Mutex::new(None));
        let mut run = TestRun {
            vault,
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
                    *slot
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(outcome);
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

    /// Převezme výsledek dokončeného ověření.
    pub(super) fn sync_test_poll(&mut self) {
        if let Some(test) = &mut self.sync.test {
            let outcome = test
                .slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some(outcome) = outcome {
                test.state = SyncTestState::Done(outcome);
            }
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
        Ok(None) => return SyncTestOutcome::Failed("Zadej heslo.".to_owned()),
        Err(error) => return SyncTestOutcome::Failed(error),
    };
    match WebDav::new(url, user, &password, allow_http) {
        Err(error) => SyncTestOutcome::Failed(error),
        Ok(dav) => match dav.check() {
            Check::Ok => SyncTestOutcome::Ok,
            Check::BadLogin => SyncTestOutcome::BadLogin,
            Check::MissingFolder => SyncTestOutcome::MissingFolder,
            Check::Unreachable(error) => SyncTestOutcome::Unreachable(error),
            Check::Unexpected(error) => SyncTestOutcome::Failed(error),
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
                app.notice
                    .as_deref()
                    .is_some_and(|n| n.contains("sync.toml")),
                "{:?}",
                app.notice
            );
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
