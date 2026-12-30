//! Připojení synchronizace pro každý vault zvlášť: `sync.toml` vedle globálního `config.toml`.
//!
//! Soubor je záměrně mimo vaulty: vault (cizí nebo synchronizovaný) nesmí určit, na který server
//! se posílají soubory a přihlášení. Hesla patří do systémové klíčenky; do tohoto souboru se
//! dostanou jen bez ní, a soubor je proto čitelný jen pro uživatele (práva 0600).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::error::io_message;

/// Název souboru ve složce globálního nastavení.
pub const SYNC_CONNECTIONS_FILE: &str = "sync.toml";

/// Nejdelší interval automatické synchronizace v minutách (stejný jako u volby `sync.interval`).
pub const MAX_SYNC_INTERVAL: u32 = 1440;

/// Úpravy souboru (hlavní vlákno a běh synchronizace) jdou po jedné, ať se nepřepíšou.
static EDIT: Mutex<()> = Mutex::new(());

/// Připojení jednoho vaultu.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct SyncConnection {
    /// Kořen vaultu (skutečná cesta bez symbolických odkazů, když jde zjistit).
    pub vault: PathBuf,
    pub url: String,
    pub user: String,
    pub allow_http: bool,
    pub encrypt: bool,
    /// Automatická synchronizace po minutách; 0 = jen ručně.
    pub interval: u32,
    /// Přenášet i nastavení vaultu.
    pub settings: bool,
    /// Uživatel vault odpojil: neplatí pro něj ani dosavadní společné připojení.
    pub disconnected: bool,
    /// Heslo, jen když není k dispozici systémová klíčenka.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Heslo k šifrování, jen když není k dispozici systémová klíčenka.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    /// Pod kterým ze dvou klíčů vaultu je v klíčence platné heslo (0 nebo 1). Nové heslo se píše
    /// pod ten druhý a platit začne až zápisem tohoto souboru, takže ho nezdařená úprava ani pád
    /// aplikace nespojí se starým záznamem.
    #[serde(skip_serializing_if = "is_first")]
    pub password_slot: u8,
    /// Totéž pro heslo k šifrování.
    #[serde(skip_serializing_if = "is_first")]
    pub passphrase_slot: u8,
}

/// První klíč se do souboru nepíše.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_first(slot: &u8) -> bool {
    *slot == 0
}

impl Default for SyncConnection {
    fn default() -> Self {
        Self {
            vault: PathBuf::new(),
            url: String::new(),
            user: String::new(),
            allow_http: false,
            encrypt: false,
            interval: 0,
            settings: true,
            disconnected: false,
            password: None,
            passphrase: None,
            password_slot: 0,
            passphrase_slot: 0,
        }
    }
}

/// Hesla se nevypisují ani v ladicím výstupu.
impl std::fmt::Debug for SyncConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncConnection")
            .field("vault", &self.vault)
            .field("url", &self.url)
            .field("user", &self.user)
            .field("disconnected", &self.disconnected)
            .finish_non_exhaustive()
    }
}

/// Připojení vaultu ke kalendáři s úkoly (CalDAV): tabulka `[[caldav]]` ve stejném souboru.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct CalDavConnection {
    /// Kořen vaultu (skutečná cesta bez symbolických odkazů, když jde zjistit).
    pub vault: PathBuf,
    /// Adresa kolekce s úkoly.
    pub url: String,
    pub user: String,
    pub allow_http: bool,
    /// Automatická synchronizace po minutách; 0 = jen ručně.
    pub interval: u32,
    /// Heslo, jen když není k dispozici systémová klíčenka.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Pod kterým ze dvou klíčů vaultu je v klíčence platné heslo (0 nebo 1). Nové heslo se píše
    /// pod ten druhý a platit začne až zápisem tohoto souboru, takže ho nezdařená úprava ani pád
    /// aplikace nespojí se starým záznamem.
    #[serde(skip_serializing_if = "is_first")]
    pub password_slot: u8,
}

/// Heslo se nevypisuje ani v ladicím výstupu.
impl std::fmt::Debug for CalDavConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalDavConnection")
            .field("vault", &self.vault)
            .field("url", &self.url)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Všechna připojení ze `sync.toml`, nejvýš jedno pro vault od každého druhu.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConnections {
    #[serde(rename = "connection")]
    connections: Vec<SyncConnection>,
    /// Kalendáře s úkoly; soubor bez nich tabulku nemá.
    #[serde(rename = "caldav", skip_serializing_if = "Vec::is_empty")]
    calendars: Vec<CalDavConnection>,
}

/// Skutečná cesta vaultu; když složka neexistuje, cesta beze změny.
pub fn real_vault_path(vault: &Path) -> PathBuf {
    fs::canonicalize(vault).unwrap_or_else(|_| vault.to_owned())
}

/// Adresa rozložená na server (malými písmeny, bez výchozího portu) a cestu bez krajních
/// lomítek. Protokol se nerozlišuje: `http` a `https` vedou na stejnou složku.
fn address(url: &str) -> (String, &str) {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let default_port = if scheme.eq_ignore_ascii_case("http") {
        ":80"
    } else {
        ":443"
    };
    let host = host.strip_suffix(default_port).unwrap_or(&host).to_owned();
    (host, path.trim_matches('/'))
}

/// Vedou obě adresy na stejnou složku na serveru?
pub fn same_remote(a: &str, b: &str) -> bool {
    address(a) == address(b)
}

/// Leží jedna složka uvnitř druhé (stejný server, ne stejná složka)?
pub fn nested_remote(a: &str, b: &str) -> bool {
    inside_remote(a, b) || inside_remote(b, a)
}

/// Leží složka `inner` uvnitř složky `outer` (stejný server)? Kořen serveru obsahuje vše.
pub fn inside_remote(inner: &str, outer: &str) -> bool {
    let ((inner_host, inner), (outer_host, outer)) = (address(inner), address(outer));
    inner_host == outer_host
        && inner != outer
        && (outer.is_empty()
            || inner
                .strip_prefix(outer)
                .is_some_and(|rest| rest.starts_with('/')))
}

/// Vedou obě adresy na stejný server (na složce nezáleží)?
pub fn same_server(a: &str, b: &str) -> bool {
    address(a).0 == address(b).0
}

impl SyncConnections {
    /// Umístění vedle globálního `config.toml`.
    pub fn beside(global_config: &Path) -> PathBuf {
        global_config.with_file_name(SYNC_CONNECTIONS_FILE)
    }

    /// Načte připojení; chybějící soubor = žádné, rozbitý = chyba (nesmí se přepsat).
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            // Text chyby od `toml` cituje řádek souboru, kde může být heslo: ven jde jen místo.
            Ok(text) => toml::from_str(&text).map_err(|e: toml::de::Error| {
                let line = e
                    .span()
                    .and_then(|span| text.get(..span.start))
                    .map_or(1, |before| before.matches('\n').count() + 1);
                format!("{}: neplatný obsah (řádek {line}).", path.display())
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {}", path.display(), io_message(&error))),
        }
    }

    /// Zapíše soubor atomicky, s právy jen pro uživatele.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let failed = |error: std::io::Error| format!("{}: {}", path.display(), io_message(&error));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(failed)?;
        }
        let text = toml::to_string(self).map_err(|e| format!("{}: {e}", path.display()))?;
        private_file(path).map_err(failed)?;
        write_atomic(path, text.as_bytes()).map_err(failed)
    }

    /// Načte soubor, upraví a zapíše (nezměněný se nezapisuje). Vrátí, co vrátila úprava.
    pub fn update<T>(path: &Path, change: impl FnOnce(&mut Self) -> T) -> Result<T, String> {
        let _guard = EDIT.lock().unwrap_or_else(PoisonError::into_inner);
        let before = Self::load(path)?;
        let mut after = before.clone();
        let result = change(&mut after);
        if after != before {
            after.save(path)?;
        }
        Ok(result)
    }

    fn position(&self, vault: &Path) -> Option<usize> {
        let real = real_vault_path(vault);
        self.connections
            .iter()
            .position(|c| c.vault == vault || c.vault == real || real_vault_path(&c.vault) == real)
    }

    /// Záznam vaultu (i odpojeného).
    pub fn get(&self, vault: &Path) -> Option<&SyncConnection> {
        self.position(vault).map(|i| &self.connections[i])
    }

    /// Přidá záznam, nebo nahradí dosavadní záznam stejného vaultu.
    pub fn set(&mut self, mut connection: SyncConnection) {
        connection.vault = real_vault_path(&connection.vault);
        match self.position(&connection.vault) {
            Some(i) => self.connections[i] = connection,
            None => self.connections.push(connection),
        }
    }

    /// Upraví záznam vaultu, je-li.
    pub fn edit(&mut self, vault: &Path, change: impl FnOnce(&mut SyncConnection)) {
        if let Some(i) = self.position(vault) {
            change(&mut self.connections[i]);
        }
    }

    /// Odebere záznam vaultu.
    pub fn remove(&mut self, vault: &Path) -> Option<SyncConnection> {
        self.position(vault).map(|i| self.connections.remove(i))
    }

    fn calendar_position(&self, vault: &Path) -> Option<usize> {
        let real = real_vault_path(vault);
        self.calendars
            .iter()
            .position(|c| c.vault == vault || c.vault == real || real_vault_path(&c.vault) == real)
    }

    /// Kalendář s úkoly připojený k vaultu.
    pub fn caldav(&self, vault: &Path) -> Option<&CalDavConnection> {
        self.calendar_position(vault).map(|i| &self.calendars[i])
    }

    /// Přidá kalendář vaultu, nebo nahradí dosavadní.
    pub fn set_caldav(&mut self, mut connection: CalDavConnection) {
        connection.vault = real_vault_path(&connection.vault);
        match self.calendar_position(&connection.vault) {
            Some(i) => self.calendars[i] = connection,
            None => self.calendars.push(connection),
        }
    }

    /// Upraví kalendář vaultu, je-li.
    pub fn edit_caldav(&mut self, vault: &Path, change: impl FnOnce(&mut CalDavConnection)) {
        if let Some(i) = self.calendar_position(vault) {
            change(&mut self.calendars[i]);
        }
    }

    /// Odebere kalendář vaultu.
    pub fn remove_caldav(&mut self, vault: &Path) -> Option<CalDavConnection> {
        self.calendar_position(vault)
            .map(|i| self.calendars.remove(i))
    }

    /// Jiný připojený vault než `vault`, který už adresu používá.
    pub fn used_by(&self, url: &str, vault: &Path) -> Option<&Path> {
        let own = self.position(vault);
        self.connections
            .iter()
            .enumerate()
            .find(|(i, c)| Some(*i) != own && !c.disconnected && same_remote(&c.url, url))
            .map(|(_, c)| c.vault.as_path())
    }

    /// Jiný připojený vault stejného uživatele, jehož složka je uvnitř `url`, nebo ji obsahuje.
    pub fn nested_with(&self, url: &str, user: &str, vault: &Path) -> Option<&Path> {
        let own = self.position(vault);
        self.connections
            .iter()
            .enumerate()
            .find(|(i, c)| {
                Some(*i) != own
                    && !c.disconnected
                    && c.user.trim() == user.trim()
                    && nested_remote(&c.url, url)
            })
            .map(|(_, c)| c.vault.as_path())
    }
}

/// Soubor bude čitelný jen pro uživatele dřív, než se do něj cokoli zapíše (`write_atomic`
/// přebírá práva stávajícího souboru).
#[cfg(unix)]
pub(crate) fn private_file(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        }
        Err(error) => Err(error),
    }
}

#[cfg(not(unix))]
pub(crate) fn private_file(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(vault: &Path, url: &str) -> SyncConnection {
        SyncConnection {
            vault: vault.to_owned(),
            url: url.to_owned(),
            user: "user".to_owned(),
            ..SyncConnection::default()
        }
    }

    #[test]
    fn connections_survive_a_round_trip_and_a_missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = SyncConnections::beside(&dir.path().join("samar").join("config.toml"));
        assert!(file.ends_with("samar/sync.toml"));
        assert_eq!(
            SyncConnections::load(&file).unwrap(),
            SyncConnections::default()
        );
        let mut all = SyncConnections::default();
        let mut one = connection(
            Path::new("/mnt/Žluťoučký vault"),
            "https://dav.example.com/a",
        );
        one.interval = 15;
        one.settings = false;
        all.set(one);
        all.set(connection(
            Path::new("/mnt/projekty"),
            "https://dav.example.com/b",
        ));
        all.save(&file).unwrap();
        assert_eq!(SyncConnections::load(&file).unwrap(), all);
        let text = fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("[[connection]]") && text.contains("allow-http"),
            "{text}"
        );
        assert!(!text.contains("pass"), "prázdná hesla se nepíšou: {text}");
        all.edit(Path::new("/mnt/projekty"), |c| c.password_slot = 1);
        all.save(&file).unwrap();
        assert_eq!(SyncConnections::load(&file).unwrap(), all);
    }

    fn calendar(vault: &Path, url: &str) -> CalDavConnection {
        CalDavConnection {
            vault: vault.to_owned(),
            url: url.to_owned(),
            user: "user".to_owned(),
            ..CalDavConnection::default()
        }
    }

    #[test]
    fn calendars_and_webdav_connections_share_the_file_without_losing_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sync.toml");
        let (a, b) = (Path::new("/mnt/projekty"), Path::new("/mnt/denik"));
        // Soubor bez kalendářů tabulku `[[caldav]]` nemá.
        SyncConnections::update(&file, |all| {
            all.set(connection(a, "https://server.example/dav/a"));
        })
        .unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("caldav"));
        let mut one = calendar(a, "https://server.example/cal/ukoly/");
        one.interval = 30;
        SyncConnections::update(&file, |all| {
            all.set_caldav(one.clone());
            all.set_caldav(calendar(b, "https://server.example/cal/jine/"));
        })
        .unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("[[connection]]") && text.contains("[[caldav]]"),
            "{text}"
        );
        assert!(
            !text.contains("password"),
            "prázdné heslo se nepíše: {text}"
        );
        // Zápis připojení WebDAV kalendáře nechá a naopak.
        SyncConnections::update(&file, |all| all.edit(a, |c| c.interval = 5)).unwrap();
        SyncConnections::update(&file, |all| {
            all.set(connection(b, "https://server.example/dav/b"));
        })
        .unwrap();
        let all = SyncConnections::load(&file).unwrap();
        assert_eq!(all.caldav(a), Some(&one));
        assert_eq!(
            all.caldav(b).unwrap().url,
            "https://server.example/cal/jine/"
        );
        SyncConnections::update(&file, |all| {
            all.edit_caldav(a, |c| c.password = Some("heslo".to_owned()));
            assert!(all.remove_caldav(b).is_some());
        })
        .unwrap();
        let mut all = SyncConnections::load(&file).unwrap();
        assert_eq!(all.caldav(a).unwrap().password.as_deref(), Some("heslo"));
        assert!(all.caldav(b).is_none() && all.remove_caldav(b).is_none());
        assert_eq!(all.get(a).unwrap().interval, 5);
        assert_eq!(all.get(b).unwrap().url, "https://server.example/dav/b");
        assert!(!format!("{:?}", all.caldav(a).unwrap()).contains("heslo"));
        // Odebrání WebDAV kalendář nechá.
        SyncConnections::update(&file, |all| all.remove(a)).unwrap();
        let all = SyncConnections::load(&file).unwrap();
        assert!(all.get(a).is_none() && all.caldav(a).is_some());
    }

    #[test]
    fn missing_fields_have_defaults_and_a_broken_file_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sync.toml");
        fs::write(
            &file,
            "[[connection]]\nvault = \"/mnt/projekty\"\nurl = \"https://dav.example.com/a\"\n",
        )
        .unwrap();
        let all = SyncConnections::load(&file).unwrap();
        let one = all.get(Path::new("/mnt/projekty")).unwrap();
        assert!(one.settings && !one.disconnected && one.interval == 0);
        let broken = "[[connection]]\npassword = \"tajne-heslo\" x\n";
        fs::write(&file, broken).unwrap();
        let error = SyncConnections::update(&file, |c| c.remove(Path::new("/a"))).unwrap_err();
        assert!(
            error.contains("řádek 2") && !error.contains("tajne"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), broken);
    }

    #[test]
    fn records_are_replaced_edited_and_removed_by_vault() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("projekty");
        fs::create_dir(&vault).unwrap();
        let mut all = SyncConnections::default();
        all.set(connection(&vault, "https://dav.example.com/a"));
        // Stejný vault zapsaný jinak je pořád jeden záznam.
        let other = vault.join("..").join("projekty");
        all.set(connection(&other, "https://dav.example.com/b"));
        assert_eq!(all.connections.len(), 1);
        assert_eq!(all.get(&vault).unwrap().url, "https://dav.example.com/b");
        all.edit(&other, |c| c.interval = 5);
        assert_eq!(all.get(&vault).unwrap().interval, 5);
        assert!(all.remove(&other).is_some());
        assert!(all.get(&vault).is_none() && all.remove(&vault).is_none());
    }

    #[test]
    fn a_folder_inside_or_around_another_vaults_folder_is_found() {
        let mut all = SyncConnections::default();
        let (a, b) = (Path::new("/mnt/a"), Path::new("/mnt/b"));
        let mut own = connection(a, "https://dav.example.com/dav/osobni/");
        own.user = "user".to_owned();
        all.set(own);
        for nested in [
            "https://dav.example.com/dav",
            "https://DAV.example.com:443/dav/",
            "https://dav.example.com",
            "https://dav.example.com/dav/osobni/denik",
        ] {
            assert_eq!(all.nested_with(nested, "user", b), Some(a), "{nested}");
            assert_eq!(all.nested_with(nested, "jiny", b), None, "{nested}");
            assert_eq!(all.nested_with(nested, "user", a), None, "{nested}");
        }
        for apart in [
            "https://dav.example.com/dav/osobni",
            "https://dav.example.com/dav/osobni2",
            "https://dav.example.com/dav/pracovni",
            "https://jiny.example.com/dav",
        ] {
            assert_eq!(all.nested_with(apart, "user", b), None, "{apart}");
        }
        all.edit(a, |c| c.disconnected = true);
        assert_eq!(
            all.nested_with("https://dav.example.com/dav", "user", b),
            None
        );
    }

    #[test]
    fn an_address_used_by_another_vault_is_found() {
        let mut all = SyncConnections::default();
        let (a, b) = (Path::new("/mnt/a"), Path::new("/mnt/b"));
        all.set(connection(a, "https://dav.example.com/poznamky"));
        for same in [
            "https://dav.example.com/poznamky/",
            " https://DAV.example.com:443/poznamky",
            "http://dav.example.com/poznamky",
        ] {
            assert_eq!(all.used_by(same, b), Some(a), "{same}");
        }
        assert_eq!(all.used_by("https://dav.example.com/poznamky", a), None);
        assert_eq!(all.used_by("https://dav.example.com/Poznamky", b), None);
        assert_eq!(
            all.used_by("https://dav.example.com:8443/poznamky", b),
            None
        );
        all.edit(a, |c| c.disconnected = true);
        assert_eq!(all.used_by("https://dav.example.com/poznamky", b), None);
        assert!(same_server(
            "https://dav.example.com/a",
            "https://dav.example.com/b"
        ));
        assert!(!same_server(
            "https://dav.example.com/a",
            "https://jiny.example.com/a"
        ));
    }

    #[test]
    #[cfg(unix)]
    fn the_file_is_readable_only_by_the_user_and_debug_hides_passwords() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sync.toml");
        let mut one = connection(Path::new("/mnt/a"), "https://dav.example.com/a");
        one.password = Some("tajne-heslo".to_owned());
        assert!(!format!("{one:?}").contains("tajne"));
        SyncConnections::update(&file, |c| c.set(one.clone())).unwrap();
        let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        // I soubor, kterému práva někdo uvolnil.
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        SyncConnections::update(&file, |c| c.edit(Path::new("/mnt/a"), |c| c.interval = 1))
            .unwrap();
        assert_eq!(mode(&file), 0o600);
    }
}
