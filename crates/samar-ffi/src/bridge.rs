//! Sdílená infrastruktura JNI: převod argumentů, výsledků a chyb a ochrana před panikou.
//!
//! Každý export v [`crate::exports`] má stejný tvar: zavolá jeden z obalů ([`json`], [`bytes`],
//! [`unit`], [`long`]) a v uzávěru přečte argumenty a zavolá čistou funkci z [`crate::api`].
//! Obal:
//!
//! 1. převezme `EnvUnowned` přes `with_env` (inicializace `jni`, ochrana před panikou v JNI),
//! 2. tělo spustí v `catch_unwind`, panika se změní na [`FfiError`] s kódem `panic`,
//! 3. výsledek převede na typ Javy (JSON jako `String`, PNG jako `byte[]`, `long`, nic),
//! 4. chybu vyhodí jako `SamarException` se zprávou v JSON (`{"code","message"}`) a vrátí
//!    výchozí hodnotu (`null`/`0`), kterou Kotlin kvůli výjimce nikdy neuvidí.
//!
//! Selže-li samo JNI (např. nedostatek paměti při tvorbě řetězce), vyhodí `jni` výjimku
//! `RuntimeException` (`ThrowRuntimeExAndDefault`); Kotlin ji obalí do `SamarException(internal)`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JString};
use jni::refs::Reference as _;
use jni::strings::JNIString;
use jni::sys::{jint, jlong};
use jni::{Env, EnvUnowned, jni_str};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{FfiError, FfiResult};

/// Spustí tělo exportu s ochranou před panikou.
fn guarded<'local, T>(
    env: &mut Env<'local>,
    body: impl FnOnce(&mut Env<'local>) -> FfiResult<T>,
) -> FfiResult<T> {
    match catch_unwind(AssertUnwindSafe(|| body(env))) {
        Ok(result) => result,
        Err(payload) => Err(FfiError::panic(payload.as_ref())),
    }
}

/// Vyhodí `io.github.luquas95.samar.core.SamarException(String json)`. Výsledek `throw_new`
/// se zahazuje: po úspěšném vyhození vrací `Err(JavaException)`, což je tu očekávaný stav.
fn throw(env: &mut Env<'_>, error: &FfiError) {
    if env.exception_check() {
        // Výjimka z Javy už čeká (např. z volání JNI); má přednost.
        return;
    }
    let message = JNIString::new(error.to_json());
    let _ = env.throw_new(
        jni_str!("io/github/luquas95/samar/core/SamarException"),
        message,
    );
}

/// Export, který vrací JSON (`String` v Kotlinu).
pub fn json<'local, T: Serialize>(
    unowned: &mut EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> FfiResult<T>,
) -> JString<'local> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'local>> {
            let result = guarded(env, body).and_then(|value| to_json(&value));
            match result {
                Ok(text) => JString::from_str(env, text),
                Err(error) => {
                    throw(env, &error);
                    Ok(JString::default())
                }
            }
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Export, který vrací binární data (`ByteArray` v Kotlinu), např. PNG.
pub fn bytes<'local>(
    unowned: &mut EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> FfiResult<Vec<u8>>,
) -> JByteArray<'local> {
    unowned
        .with_env(|env| -> jni::errors::Result<JByteArray<'local>> {
            match guarded(env, body) {
                Ok(data) => env.byte_array_from_slice(&data),
                Err(error) => {
                    throw(env, &error);
                    Ok(JByteArray::default())
                }
            }
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Export bez návratové hodnoty (`Unit` v Kotlinu).
pub fn unit<'local>(
    unowned: &mut EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> FfiResult<()>,
) {
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            if let Err(error) = guarded(env, body) {
                throw(env, &error);
            }
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Export, který vrací `Long` (handle vaultu).
pub fn long<'local>(
    unowned: &mut EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> FfiResult<i64>,
) -> jlong {
    unowned
        .with_env(|env| -> jni::errors::Result<jlong> {
            match guarded(env, body) {
                Ok(value) => Ok(value),
                Err(error) => {
                    throw(env, &error);
                    Ok(0)
                }
            }
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Povinný řetězec z Kotlinu (`String`). `null` je chyba argumentu.
pub fn string(env: &Env<'_>, value: &JString<'_>) -> FfiResult<String> {
    if value.is_null() {
        return Err(FfiError::invalid("Chybí povinný textový argument."));
    }
    value
        .try_to_string(env)
        .map_err(|error| FfiError::internal(format!("Řetězec z JNI nejde přečíst: {error}")))
}

/// Volitelný řetězec z Kotlinu (`String?`): `null` = `None`.
pub fn opt_string(env: &Env<'_>, value: &JString<'_>) -> FfiResult<Option<String>> {
    if value.is_null() {
        Ok(None)
    } else {
        string(env, value).map(Some)
    }
}

/// JSON argument z Kotlinu (`String` s JSON, např. seznam rozbalených složek).
pub fn from_json<T: DeserializeOwned>(env: &Env<'_>, value: &JString<'_>) -> FfiResult<T> {
    let text = string(env, value)?;
    Ok(serde_json::from_str(&text)?)
}

/// Počet (limit) z Kotlinu: záporný je chyba argumentu.
pub fn count(value: jint) -> FfiResult<usize> {
    usize::try_from(value).map_err(|_| FfiError::invalid(format!("Neplatný počet {value}.")))
}

/// Výsledek jako JSON text.
pub fn to_json<T: Serialize>(value: &T) -> FfiResult<String> {
    serde_json::to_string(value)
        .map_err(|error| FfiError::internal(format!("Výsledek nejde převést na JSON: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_must_not_be_negative() {
        assert_eq!(count(5), Ok(5));
        assert!(count(-1).is_err());
    }

    #[test]
    fn results_serialize_to_json() {
        assert_eq!(to_json(&vec!["a.md"]), Ok(r#"["a.md"]"#.to_owned()));
    }
}
