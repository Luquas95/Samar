/// Chyba indexu. Index je jen cache, takže se dá smazat a sestavit znovu (ADR 0004).
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("databáze indexu: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Vault(#[from] samar_core::VaultError),
    #[error("„{0}“ se mezitím změnila, operace se neprovedla. Zkus to znovu.")]
    Changed(String),
}
