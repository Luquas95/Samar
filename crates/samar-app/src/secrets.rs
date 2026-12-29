//! Hesla v systémové klíčence (Secret Service: GNOME Keyring, KeePassXC, KWallet…) přes
//! `secret-tool` z libsecret (ADR 0047). Heslo jde programu jen přes standardní vstup, nikdy
//! v argumentech (ty vidí ostatní procesy). Bez klíčenky se heslo uloží čitelně do souboru, jen
//! když s tím uživatel souhlasí.
//!
//! O odemčení zamčené klíčenky si `secret-tool` řekne jen při `store` a při `lookup` záznamu, který
//! v ní je. Nenalezený `lookup` a každý `clear` jen skončí kódem 1; proto je tu [`unlock`].
//!
//! [`store`], [`lookup`], [`clear`] a [`unlock`] čekají na odpověď klíčenky (i na její odemčení uživatelem).
//! Volají se proto jen z vláken na pozadí (`app/keyring.rs`), nikdy z obsluhy zpráv ani z kreslení.

use std::io::Write as _;
use std::process::{Command, Stdio};

/// Volby, které se ukládají do klíčenky místo do `config.toml`.
pub(crate) const SECRET_KEYS: [&str; 3] = ["sync.password", "sync.passphrase", "jira.token"];

/// Program na klíčenku v testech (`None` = žádný). Testy se nikdy nedotknou skutečné klíčenky.
#[cfg(test)]
pub(crate) static TEST_TOOL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Příkaz pro program `name`; v testech leží vedle falešného `secret-tool`.
fn program(name: &str) -> Command {
    #[cfg(test)]
    {
        let tool = TEST_TOOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| "/nonexistent/secret-tool".to_owned());
        Command::new(std::path::Path::new(&tool).with_file_name(name))
    }
    #[cfg(not(test))]
    {
        Command::new(name)
    }
}

/// Chyba, když uživatel klíčenku neodemkl; technický důvod může být za ní.
pub(crate) const LOCKED: &str = "Systémová klíčenka je zamčená.";

/// Co dělat, když se klíčenku nedaří odemknout z aplikace (běží bez programu na výzvu k odemčení).
pub(crate) const UNLOCK_HINT: &str = "Když se výzva k odemčení neukáže, odemkni klíčenku v systému, \
     např. v aplikaci Hesla a klíče, a zkus to znovu.";

/// Klíč zástupného záznamu, kterým si aplikace říká o odemčení ([`unlock`]).
const UNLOCK_KEY: &str = "unlock";

/// Je `error` chyba zamčené klíčenky ([`LOCKED`])?
pub(crate) fn is_locked(error: &str) -> bool {
    error.starts_with(LOCKED)
}

/// Dotazy na vlastnost `Locked` výchozí kolekce Secret Service. Druhý program je náhrada, když
/// první v systému není.
const LOCKED_QUERIES: [(&str, &[&str]); 2] = [
    (
        "gdbus",
        &[
            "call",
            "--session",
            "--timeout",
            "5",
            "--dest",
            "org.freedesktop.secrets",
            "--object-path",
            "/org/freedesktop/secrets/aliases/default",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.freedesktop.Secret.Collection",
            "Locked",
        ],
    ),
    (
        "busctl",
        &[
            "--user",
            "--timeout=5",
            "get-property",
            "org.freedesktop.secrets",
            "/org/freedesktop/secrets/aliases/default",
            "org.freedesktop.Secret.Collection",
            "Locked",
        ],
    ),
];

/// Je výchozí klíčenka zamčená? Jen se ptá, o odemčení nežádá. `None` = nejde zjistit (chybí
/// `gdbus` i `busctl`, klíčenka neběží).
pub(crate) fn default_locked() -> Option<bool> {
    if cfg!(target_os = "android") {
        return None;
    }
    LOCKED_QUERIES.iter().find_map(|(name, args)| {
        let output = program(name)
            .args(*args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        locked_answer(&String::from_utf8_lossy(&output.stdout))
    })
}

/// Odpověď `gdbus` („(<true>,)“) nebo `busctl` („b true“).
fn locked_answer(text: &str) -> Option<bool> {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .find_map(|word| word.parse().ok())
}

/// Neúspěch `secret-tool` s chybovým výstupem `stderr` způsobila zamčená klíčenka: vrátí její
/// chybu. Po zrušené výzvě k odemčení nemusí `secret-tool` vypsat nic.
fn locked_error(stderr: &str) -> Option<String> {
    let text = stderr.to_lowercase();
    let told = ["locked", "dismissed", "cancel"]
        .iter()
        .any(|word| text.contains(word));
    (told || default_locked() == Some(true)).then(|| {
        if stderr.is_empty() {
            LOCKED.to_owned()
        } else {
            format!("{LOCKED} ({stderr})")
        }
    })
}

/// Nechá uživatele odemknout zamčenou výchozí klíčenku. Když to odmítne nebo to nejde, vrátí chybu
/// [`LOCKED`]; odemčenou (nebo když zámek nejde zjistit) nechá být.
///
/// Výzvu vyvolá uložením zástupného záznamu, který se hned smaže. Přímé volání
/// `org.freedesktop.Secret.Service.Unlock` přes `gdbus` nestačí: výzva patří spojení, které o ni
/// požádalo, a zanikne s ním dřív, než ji další příkaz stihne ukázat.
pub(crate) fn unlock() -> Result<(), String> {
    if default_locked() != Some(true) {
        return Ok(());
    }
    store(UNLOCK_KEY, "odemčení klíčenky", "-")?;
    // Zbylý zástupný záznam ničemu nevadí, příště se přepíše.
    let _ = clear(UNLOCK_KEY);
    Ok(())
}

/// Klíč hesla jednoho vaultu: `sync.password@<otisk cesty>`. Cesta se předává skutečná
/// (`real_vault_path`), stejná složka tak má vždy stejný klíč.
pub(crate) fn vault_key(base: &str, vault: &std::path::Path) -> String {
    use sha2::Digest as _;
    let hash: String = sha2::Sha256::digest(vault.as_os_str().as_encoded_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{base}@{hash}")
}

/// Klíč hesla vaultu na místě `slot` (viz `SyncConnection::password_slot`); první místo má klíč
/// bez přípony.
pub(crate) fn vault_slot_key(base: &str, vault: &std::path::Path, slot: u8) -> String {
    let key = vault_key(base, vault);
    if slot == 0 {
        key
    } else {
        format!("{key}.{slot}")
    }
}

/// Patří volba do klíčenky?
pub(crate) fn is_secret(key: &str) -> bool {
    SECRET_KEYS.contains(&key)
}

/// Popisek akce, která uloženou tajnou volbu smaže.
pub(crate) fn delete_label(key: &str) -> &'static str {
    if key.ends_with("token") {
        "Smazat uložený token"
    } else if key.contains("pass") {
        "Smazat uložené heslo"
    } else {
        "Smazat uloženou hodnotu"
    }
}

/// Je volba přihlašovací údaj, který se v Nastavení nesmí ukázat čitelně? Každá volba
/// z klíčenky a navíc každá, která má v názvu klíče token, heslo, passphrase, secret nebo API
/// klíč (pojistka pro nové volby, které by do `SECRET_KEYS` někdo zapomněl dát).
pub(crate) fn is_masked(key: &str) -> bool {
    let name = key.to_ascii_lowercase();
    is_secret(key)
        || [
            "token",
            "password",
            "passphrase",
            "secret",
            "api-key",
            "apikey",
            "api_key",
        ]
        .iter()
        .any(|word| name.contains(word))
}

/// Atributy záznamu v klíčence.
fn attributes(key: &str) -> [&str; 4] {
    ["application", "samar", "key", key]
}

fn unavailable(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        "Systémová klíčenka není k dispozici (chybí secret-tool z balíčku libsecret).".to_owned()
    } else {
        format!("Systémová klíčenka není k dispozici: {error}")
    }
}

/// Uloží heslo do klíčenky.
pub(crate) fn store(key: &str, label: &str, secret: &str) -> Result<(), String> {
    if cfg!(target_os = "android") {
        return Err("Klíčenka na Androidu zatím není podporovaná.".to_owned());
    }
    let mut child = program("secret-tool")
        .arg("store")
        .arg(format!("--label=Samar: {label}"))
        .args(attributes(key))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| unavailable(&e))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(secret.as_bytes()).map_err(|e| {
            format!(
                "Heslo nejde předat klíčence: {}",
                samar_core::io_message(&e)
            )
        })?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Klíčenka neodpověděla: {}", samar_core::io_message(&e)))?;
    if output.status.success() {
        Ok(())
    } else {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(locked_error(&error).unwrap_or_else(|| format!("Klíčenka heslo neuložila: {error}")))
    }
}

/// Heslo z klíčenky (`None`, když tam není). O odemčení zamčené klíčenky si řekne, jen když v ní
/// záznam je; jinak a po odmítnutí vrátí chybu [`LOCKED`]. Jistou výzvu zajistí [`unlock`].
pub(crate) fn lookup(key: &str) -> Result<Option<String>, String> {
    if cfg!(target_os = "android") {
        return Ok(None);
    }
    let output = program("secret-tool")
        .arg("lookup")
        .args(attributes(key))
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| unavailable(&e))?;
    if !output.status.success() {
        // `secret-tool lookup` skončí kódem 1 bez textu, když záznam neexistuje i když uživatel
        // klíčenku neodemkl.
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return if let Some(locked) = locked_error(&error) {
            Err(locked)
        } else if error.is_empty() {
            Ok(None)
        } else {
            Err(format!("Klíčenka heslo nevydala: {error}"))
        };
    }
    let secret = String::from_utf8(output.stdout)
        .map_err(|_| "Heslo v klíčence není platný text.".to_owned())?;
    Ok(Some(secret).filter(|s| !s.is_empty()))
}

/// Smaže heslo z klíčenky (nevadí, když tam nebylo). O odemčení nežádá, se zamčenou klíčenkou vrátí
/// chybu [`LOCKED`].
pub(crate) fn clear(key: &str) -> Result<(), String> {
    if cfg!(target_os = "android") {
        return Ok(());
    }
    let output = program("secret-tool")
        .arg("clear")
        .args(attributes(key))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| unavailable(&e))?;
    if output.status.success() {
        return Ok(());
    }
    // Kódem 1 bez textu skončí, když nic nenašel, i když je klíčenka zamčená.
    let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    match locked_error(&error) {
        Some(locked) => Err(locked),
        None if error.is_empty() => Ok(()),
        None => Err(format!("Klíčenka heslo nesmazala: {error}")),
    }
}

// Dva atributy místo `all(test, unix)`: clippy pozná testovací modul jen podle `cfg(test)`
// (`allow-expect-in-tests` v `clippy.toml`).
#[cfg(test)]
#[cfg(unix)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Testy, které mění `TEST_TOOL`, běží po jednom.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Falešný `secret-tool` ve složce `dir` (ukládá do souborů a zapisuje si argumenty); platí,
    /// dokud žije vrácený zámek. Dokud je ve složce soubor `hold`, neodpoví (zamčená klíčenka);
    /// klíče, které obsahují text ze souboru `fail`, odmítne uložit. Se souborem `locked` je
    /// zamčená a odemčení uživatel odmítne; je-li ve složce i soubor `accept`, odemkne ji. O
    /// odemčení žádá jako skutečný program jen `store` a `lookup` existujícího záznamu, `clear`
    /// nikdy. Na zámek odpovídá falešný `gdbus` vedle.
    pub(crate) fn fake_tool(dir: &std::path::Path) -> MutexGuard<'static, ()> {
        use std::os::unix::fs::PermissionsExt;
        let guard = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let script = dir.join("secret-tool");
        let store = dir.join("store");
        let gdbus = dir.join("gdbus");
        let locked = dir.join("locked");
        std::fs::write(
            &gdbus,
            format!(
                "#!/bin/sh\nif [ -e '{}' ]; then echo '(<true>,)'; else echo '(<false>,)'; fi\n",
                locked.display()
            ),
        )
        .expect("skript");
        std::fs::set_permissions(&gdbus, std::fs::Permissions::from_mode(0o755)).expect("práva");
        std::fs::create_dir_all(&store).expect("složka");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\ncmd=$1; shift\n\
                 while [ -e '{hold}' ]; do sleep 0.02; done\n\
                 if [ -e '{locked}' ]; then ask=; case $cmd in store) ask=1;; \
                 lookup) if [ -e '{store}'/\"$4\" ]; then ask=1; fi;; esac\n\
                 if [ -n \"$ask\" ] && [ -e '{accept}' ]; then rm -f '{locked}'; else \
                 if [ $cmd = store ]; then cat > /dev/null; fi; exit 1; fi; fi\n\
                 case $cmd in\n store)\n \
                 if [ -e '{fail}' ]; then case \"$5\" in *\"$(cat '{fail}')\"*) \
                 echo odmítnuto >&2; exit 1;; esac; fi\n \
                 cat > '{store}'/\"$5\";;\n \
                 lookup) cat '{store}'/\"$4\" 2>/dev/null || exit 1;;\n \
                 clear) rm '{store}'/\"$4\" 2>/dev/null || exit 1;;\nesac\n",
                log = dir.join("args.log").display(),
                hold = dir.join("hold").display(),
                locked = locked.display(),
                accept = dir.join("accept").display(),
                fail = dir.join("fail").display(),
                store = store.display(),
            ),
        )
        .expect("skript");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("práva");
        *TEST_TOOL.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(script.display().to_string());
        guard
    }

    /// Vrátí `TEST_TOOL` na „žádný program“.
    pub(crate) fn no_tool() -> MutexGuard<'static, ()> {
        let guard = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        *TEST_TOOL.lock().unwrap_or_else(PoisonError::into_inner) = None;
        guard
    }

    #[test]
    fn secrets_round_trip_and_never_appear_in_arguments() {
        let dir = tempfile::tempdir().expect("složka");
        let _tool = fake_tool(dir.path());
        assert_eq!(lookup("sync.password"), Ok(None));
        store("sync.password", "heslo WebDAV", "tajné-heslo-123").expect("uloženo");
        assert_eq!(
            lookup("sync.password"),
            Ok(Some("tajné-heslo-123".to_owned()))
        );
        clear("sync.password").expect("smazáno");
        assert_eq!(lookup("sync.password"), Ok(None));
        let args = std::fs::read_to_string(dir.path().join("args.log")).expect("log");
        assert!(!args.contains("tajné-heslo-123"), "{args}");
        assert!(
            args.contains("application samar key sync.password"),
            "{args}"
        );
    }

    #[test]
    fn a_locked_keyring_is_not_a_missing_password() {
        let dir = tempfile::tempdir().expect("složka");
        let _tool = fake_tool(dir.path());
        store("sync.password", "x", "tajne").expect("uloženo");
        assert_eq!(default_locked(), Some(false));
        std::fs::write(dir.path().join("locked"), "").expect("zámek");
        assert_eq!(default_locked(), Some(true));
        // Uživatel odemčení odmítl: `secret-tool` skončí kódem 1 bez textu.
        assert_eq!(lookup("sync.password"), Err(LOCKED.to_owned()));
        assert_eq!(store("sync.password", "x", "y"), Err(LOCKED.to_owned()));
        // Bez programu na dotaz se chování nemění.
        std::fs::remove_file(dir.path().join("gdbus")).expect("bez gdbus");
        assert_eq!(default_locked(), None);
        assert_eq!(lookup("sync.password"), Ok(None));
        // Odemčení heslo vydá.
        std::fs::write(dir.path().join("accept"), "").expect("odemčení");
        assert_eq!(lookup("sync.password"), Ok(Some("tajne".to_owned())));
    }

    #[test]
    fn unlocking_works_even_when_nothing_is_stored() {
        let dir = tempfile::tempdir().expect("složka");
        let _tool = fake_tool(dir.path());
        let locked = dir.path().join("locked");
        assert_eq!(unlock(), Ok(()));
        assert!(!dir.path().join("args.log").exists(), "odemčenou nechá být");
        std::fs::write(&locked, "").expect("zámek");
        assert_eq!(unlock(), Err(LOCKED.to_owned()), "uživatel odmítl");
        std::fs::write(dir.path().join("accept"), "").expect("odemčení");
        // Hledání chybějícího záznamu ani mazání o odemčení nepožádá.
        assert_eq!(lookup("jira.token"), Err(LOCKED.to_owned()));
        assert_eq!(clear("jira.token"), Err(LOCKED.to_owned()));
        assert!(locked.exists());
        assert_eq!(unlock(), Ok(()));
        assert!(!locked.exists());
        assert_eq!(lookup("jira.token"), Ok(None));
        assert_eq!(clear("jira.token"), Ok(()));
        let left = std::fs::read_dir(dir.path().join("store")).expect("složka");
        assert_eq!(left.count(), 0, "zástupný záznam zmizel");
    }

    #[test]
    fn answers_about_the_lock_are_read_from_both_programs() {
        for (text, expected) in [
            ("(<true>,)\n", Some(true)),
            ("(<false>,)\n", Some(false)),
            ("b true\n", Some(true)),
            ("b false\n", Some(false)),
            ("", None),
            ("s \"nic\"", None),
        ] {
            assert_eq!(locked_answer(text), expected, "{text}");
        }
        let told = locked_error("Cannot create an item in a locked collection").expect("zámek");
        assert!(is_locked(&told) && told.contains("locked collection"));
    }

    #[test]
    fn every_vault_has_its_own_stable_key() {
        let key = |path: &str| vault_key("sync.password", std::path::Path::new(path));
        assert_eq!(key("/mnt/projekty"), key("/mnt/projekty"));
        assert_ne!(key("/mnt/projekty"), key("/mnt/jiny"));
        assert!(key("/mnt/projekty").starts_with("sync.password@"));
        assert!(!key("/mnt/projekty").contains("projekty"));
        assert!(is_masked(&key("/mnt/projekty")));
    }

    #[test]
    fn a_missing_tool_is_reported() {
        let _tool = no_tool();
        let error = store("sync.password", "x", "y").expect_err("chybí");
        assert!(error.contains("libsecret"), "{error}");
        assert!(lookup("sync.password").is_err());
        assert!(is_secret("sync.passphrase") && !is_secret("sync.url"));
    }
}
