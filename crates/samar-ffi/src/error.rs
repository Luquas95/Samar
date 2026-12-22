//! Jednotný model chyb hranice (viz interní dokument FFI, oddíl „Chyby“).
//!
//! Každá chyba má stálý strojový kód ([`ErrorCode`]) a český text pro uživatele. Přes hranici jde
//! jako JSON `{"code":"not_found","message":"…"}` ve zprávě výjimky `SamarException`.

use std::fmt;
use std::io::ErrorKind;

use serde::Serialize;

/// Výsledek funkcí hranice.
pub type FfiResult<T> = Result<T, FfiError>;

/// Strojový kód chyby. Hodnoty jsou součástí kontraktu: Kotlin podle nich rozhoduje
/// (např. `permission_denied` = požádat o oprávnění k úložišti). Nové kódy jen přidávat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Neplatný parametr (prázdná cesta, špatný formát data, neznámá hodnota výčtu, rozbitý JSON).
    InvalidArgument,
    /// Handle vaultu neexistuje (už zavřený nebo nikdy neotevřený).
    InvalidHandle,
    /// Soubor, složka, šablona nebo poznámka neexistuje.
    NotFound,
    /// Cíl už existuje.
    AlreadyExists,
    /// Cesta vede mimo vault.
    OutsideVault,
    /// Systém odepřel přístup (chybí `MANAGE_EXTERNAL_STORAGE`).
    PermissionDenied,
    /// Jiná chyba čtení nebo zápisu.
    Io,
    /// Soubor není platný (není UTF-8, rozbitý TOML…).
    InvalidFile,
    /// Soubor se mezitím změnil, operace se neprovedla (zkusit znovu po obnovení).
    Changed,
    /// Chyba indexu (SQLite). Index je cache, jde sestavit znovu.
    Index,
    /// Chyba nastavení (`config.toml`).
    Config,
    /// Chyba šablony.
    Template,
    /// Chyba synchronizace (server, síť, heslo, hrozba hromadného smazání).
    Sync,
    /// Diagram nebo vzorec nejde vykreslit.
    Render,
    /// Funkce hranice zatím nemá tělo (rozpracované, viz interní plán Androidu).
    NotImplemented,
    /// Panika v Rustu zachycená na hranici (chyba v jádru).
    Panic,
    /// Jiná vnitřní chyba (JSON, zámek…).
    Internal,
}

/// Chyba hranice: kód a text pro uživatele.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FfiError {
    pub code: ErrorCode,
    pub message: String,
}

impl FfiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArgument, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// Jednotná chyba funkce, která ještě nemá tělo. Jediné místo, kde vzniká
    /// [`ErrorCode::NotImplemented`]; podle jména funkce se dá dohledat v interním plánu Androidu.
    pub fn not_implemented(function: &str) -> Self {
        Self::new(
            ErrorCode::NotImplemented,
            format!("Funkce „{function}“ zatím není v jádru hotová."),
        )
    }

    /// Panika zachycená na hranici (`catch_unwind`).
    pub fn panic(payload: &(dyn std::any::Any + Send)) -> Self {
        let detail = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "neznámá příčina".to_owned());
        Self::new(ErrorCode::Panic, format!("Vnitřní chyba jádra: {detail}"))
    }

    /// JSON pro zprávu výjimky `SamarException`. Selhat nemůže (dvě pole s řetězci), přesto má
    /// záložní ruční tvar, aby se chyba nikdy neztratila.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            format!(
                "{{\"code\":\"internal\",\"message\":{:?}}}",
                self.message.replace('"', "'")
            )
        })
    }
}

impl fmt::Display for FfiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FfiError {}

fn io_code(kind: ErrorKind) -> ErrorCode {
    match kind {
        ErrorKind::NotFound => ErrorCode::NotFound,
        ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
        ErrorKind::AlreadyExists => ErrorCode::AlreadyExists,
        _ => ErrorCode::Io,
    }
}

impl From<samar_core::VaultError> for FfiError {
    fn from(error: samar_core::VaultError) -> Self {
        use samar_core::VaultError as E;
        let code = match &error {
            E::NotADirectory(_) | E::Missing(_) => ErrorCode::NotFound,
            E::OutsideVault(_) => ErrorCode::OutsideVault,
            E::AlreadyExists(_) => ErrorCode::AlreadyExists,
            E::MoveIntoItself(_) => ErrorCode::InvalidArgument,
            E::Io { source, .. } => io_code(source.kind()),
            E::Invalid { .. } => ErrorCode::InvalidFile,
            E::Trash { .. } | E::Watch(_) => ErrorCode::Io,
        };
        Self::new(code, error.to_string())
    }
}

impl From<samar_index::IndexError> for FfiError {
    fn from(error: samar_index::IndexError) -> Self {
        use samar_index::IndexError as E;
        let message = error.to_string();
        match error {
            E::Vault(inner) => inner.into(),
            E::Changed(_) => Self::new(ErrorCode::Changed, message),
            E::Sqlite(_) => Self::new(ErrorCode::Index, message),
        }
    }
}

impl From<std::io::Error> for FfiError {
    fn from(error: std::io::Error) -> Self {
        Self::new(io_code(error.kind()), error.to_string())
    }
}

impl From<serde_json::Error> for FfiError {
    /// Chyba JSON je skoro vždy rozbitý vstup z Kotlinu (výstup se serializuje z vlastních typů).
    fn from(error: serde_json::Error) -> Self {
        Self::invalid(format!("Neplatný JSON: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_serialize_with_a_stable_code() {
        let error = FfiError::new(ErrorCode::NotFound, "„a.md“ neexistuje");
        assert_eq!(
            error.to_json(),
            r#"{"code":"not_found","message":"„a.md“ neexistuje"}"#
        );
        assert_eq!(
            FfiError::not_implemented("search").code,
            ErrorCode::NotImplemented
        );
    }

    #[test]
    fn missing_files_and_denied_access_have_their_own_codes() {
        let denied = std::io::Error::from(ErrorKind::PermissionDenied);
        assert_eq!(FfiError::from(denied).code, ErrorCode::PermissionDenied);
        let missing = samar_core::VaultError::Missing("a.md".into());
        assert_eq!(FfiError::from(missing).code, ErrorCode::NotFound);
    }

    #[test]
    fn panics_keep_their_message() {
        let payload: Box<dyn std::any::Any + Send> = Box::new("boom");
        let error = FfiError::panic(payload.as_ref());
        assert_eq!(error.code, ErrorCode::Panic);
        assert!(error.message.contains("boom"));
    }
}
