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
    #[error("{path}: {source}")]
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
