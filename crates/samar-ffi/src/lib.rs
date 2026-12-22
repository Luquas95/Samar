//! Rozhraní jádra pro Android (ADR 0051): knihovna `libsamar_ffi.so`, kterou volá aplikace
//! v Kotlinu přes JNI.
//!
//! Kontrakt je v interním dokumentu FFI (funkce, tvary JSON, chyby, vlákna). Stručně:
//!
//! - **Hrubé API:** desítky funkcí s řetězci, čísly a JSON, žádné objekty Javy.
//! - **Handle:** otevřený vault je neprůhledné číslo `Long` ([`handle`]).
//! - **Data:** složitější výsledky jako JSON ([`dto`], `serde_json`); pozice v textu v UTF-16
//!   ([`text`]).
//! - **Chyby:** výjimka `SamarException` se zprávou `{"code","message"}` ([`error`]); panika se
//!   zachytí na hranici a nikdy neshodí aplikaci ([`bridge`]).
//! - **Vlákna:** všechny funkce blokují volající vlákno; Kotlin je volá z `Dispatchers.IO`
//!   (`VaultRepository`), synchronizaci z WorkManageru.
//!
//! Na Icedu ani na `samar-app` nezávisí (pravidlo architektury).

pub mod api;
mod bridge;
pub mod dto;
pub mod error;
mod exports;
pub mod handle;
pub mod text;

#[cfg(test)]
mod test_support;

/// Verze kontraktu (interní dokument FFI). Zvýší se při každé nekompatibilní změně funkcí nebo
/// tvarů JSON; Kotlin ji ověří při startu (`SamarCore.CONTRACT_VERSION`).
pub const CONTRACT_VERSION: u32 = 2;
