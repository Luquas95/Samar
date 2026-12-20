use std::io;
use std::path::PathBuf;

/// Chyba při práci s vaultem.
#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("{0} není složka")]
    NotADirectory(PathBuf),
    #[error("cesta „{0}“ leží mimo vault")]
    OutsideVault(String),
    #[error("„{0}“ už existuje")]
    AlreadyExists(String),
    #[error("„{0}“ neexistuje")]
    Missing(String),
    #[error("složku „{0}“ nejde přesunout do ní samé")]
    MoveIntoItself(String),
    #[error("přesun do koše selhal ({path}): {message}")]
    Trash { path: PathBuf, message: String },
    #[error("{path}: {}", io_message(.source))]
    Io { path: PathBuf, source: io::Error },
    #[error("neplatný soubor {path}: {message}")]
    Invalid { path: PathBuf, message: String },
    #[error("sledování vaultu selhalo: {0}")]
    Watch(#[from] notify::Error),
}

impl VaultError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

/// Česká hláška k systémové chybě (UX-58). Běžné druhy (`io::ErrorKind`) mají vlastní text,
/// chyby s vlastní zprávou (`io::Error::new`, `io::Error::other`) zůstanou, jak jsou, a ostatní
/// dostanou český úvod před systémovým textem. Začíná malým písmenem, aby šla vložit za dvojtečku.
pub fn io_message(error: &io::Error) -> String {
    use io::ErrorKind as K;
    if error.get_ref().is_some() {
        return error.to_string();
    }
    let text = match error.kind() {
        K::NotFound => "soubor nebo složka neexistuje",
        K::PermissionDenied => "chybí oprávnění",
        K::AlreadyExists => "soubor nebo složka už existuje",
        K::StorageFull | K::QuotaExceeded => "na disku není místo",
        K::ReadOnlyFilesystem => "disk je jen pro čtení",
        K::IsADirectory => "je to složka, ne soubor",
        K::NotADirectory => "není to složka",
        K::DirectoryNotEmpty => "složka není prázdná",
        K::InvalidFilename => "neplatný název souboru",
        K::FileTooLarge => "soubor je příliš velký",
        K::CrossesDevices => "přesun mezi různými disky není možný",
        K::ResourceBusy | K::ExecutableFileBusy => "soubor právě používá jiný program",
        K::InvalidData => "soubor není platný text (UTF-8)",
        K::UnexpectedEof => "soubor nečekaně skončil",
        K::TimedOut => "vypršel časový limit",
        K::Interrupted => "operace byla přerušena",
        K::Unsupported => "operace není podporovaná",
        K::OutOfMemory => "došla paměť",
        K::StaleNetworkFileHandle | K::NetworkDown | K::NetworkUnreachable => {
            "síťový disk není dostupný"
        }
        K::BrokenPipe => "spojení s programem se přerušilo",
        _ => return format!("systémová chyba: {error}"),
    };
    text.to_owned()
}

/// [`io_message`] pro `map_err`: `.map_err(samar_core::io_text)`.
pub fn io_text(error: io::Error) -> String {
    io_message(&error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_io_errors_are_czech() {
        let os = |code| io_message(&io::Error::from_raw_os_error(code));
        // Linux: ENOENT, EACCES, ENOSPC, EEXIST.
        assert_eq!(os(2), "soubor nebo složka neexistuje");
        assert_eq!(os(13), "chybí oprávnění");
        assert_eq!(os(28), "na disku není místo");
        assert_eq!(os(17), "soubor nebo složka už existuje");
        assert_eq!(
            io_message(&io::Error::from(io::ErrorKind::PermissionDenied)),
            "chybí oprávnění"
        );
    }

    #[test]
    fn unknown_io_errors_keep_the_system_text_after_a_czech_intro() {
        // EIO nemá vlastní druh.
        let message = io_message(&io::Error::from_raw_os_error(5));
        assert!(message.starts_with("systémová chyba: "), "{message}");
        assert!(message.contains("os error 5"), "{message}");
    }

    #[test]
    fn own_messages_stay() {
        let error = io::Error::other("lze vložit jen soubor, ne složku");
        assert_eq!(io_message(&error), "lze vložit jen soubor, ne složku");
    }

    #[test]
    fn vault_io_error_is_czech() {
        let error = VaultError::io("a.md", io::Error::from_raw_os_error(13));
        assert_eq!(error.to_string(), "a.md: chybí oprávnění");
    }
}
