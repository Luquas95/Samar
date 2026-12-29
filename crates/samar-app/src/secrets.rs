//! Hesla v systémové klíčence (Secret Service: GNOME Keyring, KeePassXC, KWallet…) přes
//! `secret-tool` z libsecret (ADR 0047). Heslo jde programu jen přes standardní vstup, nikdy
//! v argumentech (ty vidí ostatní procesy). Bez klíčenky zůstane heslo v globálním `config.toml`.
//!
//! [`store`], [`lookup`] a [`clear`] čekají na odpověď klíčenky (i na její odemčení uživatelem).
//! Volají se proto jen z vláken na pozadí (`app/keyring.rs`), nikdy z obsluhy zpráv ani z kreslení.

use std::io::Write as _;
use std::process::{Command, Stdio};

/// Volby, které se ukládají do klíčenky místo do `config.toml`.
pub(crate) const SECRET_KEYS: [&str; 3] = ["sync.password", "sync.passphrase", "jira.token"];

/// Program na klíčenku v testech (`None` = žádný). Testy se nikdy nedotknou skutečné klíčenky.
#[cfg(test)]
pub(crate) static TEST_TOOL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn program() -> String {
    #[cfg(test)]
    {
        TEST_TOOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| "/nonexistent/secret-tool".to_owned())
    }
    #[cfg(not(test))]
    {
        "secret-tool".to_owned()
    }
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
    let mut child = Command::new(program())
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
        Err(format!(
            "Klíčenka heslo neuložila: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Heslo z klíčenky (`None`, když tam není).
pub(crate) fn lookup(key: &str) -> Result<Option<String>, String> {
    if cfg!(target_os = "android") {
        return Ok(None);
    }
    let output = Command::new(program())
        .arg("lookup")
        .args(attributes(key))
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| unavailable(&e))?;
    if !output.status.success() {
        // `secret-tool lookup` skončí kódem 1 i tehdy, když záznam neexistuje.
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return if error.is_empty() {
            Ok(None)
        } else {
            Err(format!("Klíčenka heslo nevydala: {error}"))
        };
    }
    let secret = String::from_utf8(output.stdout)
        .map_err(|_| "Heslo v klíčence není platný text.".to_owned())?;
    Ok(Some(secret).filter(|s| !s.is_empty()))
}

/// Smaže heslo z klíčenky (nevadí, když tam nebylo).
pub(crate) fn clear(key: &str) -> Result<(), String> {
    if cfg!(target_os = "android") {
        return Ok(());
    }
    Command::new(program())
        .arg("clear")
        .args(attributes(key))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(drop)
        .map_err(|e| unavailable(&e))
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
    /// klíče, které obsahují text ze souboru `fail`, odmítne uložit.
    pub(crate) fn fake_tool(dir: &std::path::Path) -> MutexGuard<'static, ()> {
        use std::os::unix::fs::PermissionsExt;
        let guard = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let script = dir.join("secret-tool");
        let store = dir.join("store");
        std::fs::create_dir_all(&store).expect("složka");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\ncmd=$1; shift\n\
                 while [ -e '{hold}' ]; do sleep 0.02; done\n\
                 case $cmd in\n store)\n \
                 if [ -e '{fail}' ]; then case \"$5\" in *\"$(cat '{fail}')\"*) \
                 echo odmítnuto >&2; exit 1;; esac; fi\n \
                 cat > '{store}'/\"$5\";;\n \
                 lookup) cat '{store}'/\"$4\" 2>/dev/null || exit 1;;\n \
                 clear) rm -f '{store}'/\"$4\";;\nesac\n",
                log = dir.join("args.log").display(),
                hold = dir.join("hold").display(),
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
