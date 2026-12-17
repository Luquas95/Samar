//! Nastavení: čtení vrstev `config.toml` a zápis jedné volby (ADR 0010).
//!
//! Schéma voleb mobilní verze drží Kotlin (`ui/settings`); jádro čte a zapisuje hodnoty
//! se zachováním komentářů (`samar_core::settings::write_value`). Volby synchronizace (`sync.*`)
//! se čtou jen z globální vrstvy (ADR 0038), stejně jako na desktopu.

use samar_core::settings::{Value, write_value};

use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};

/// `readConfig()`: vrstva `vault`, `global` nebo `merged` jako JSON objekt.
pub fn read_config(state: &VaultState, scope: &str) -> FfiResult<serde_json::Value> {
    let loaded = lock(&state.config);
    let table = match scope {
        "vault" => loaded.layers.vault.clone(),
        "global" => loaded.layers.global.clone(),
        "merged" => loaded.layers.merged(),
        other => {
            return Err(FfiError::invalid(format!(
                "Neznámá vrstva nastavení „{other}“ (vault, global, merged)."
            )));
        }
    };
    serde_json::to_value(&table)
        .map_err(|error| FfiError::internal(format!("Nastavení nejde převést na JSON: {error}")))
}

/// Hodnota volby z JSON: `true`/`false`, celé číslo, řetězec; `null` = odebrat (výchozí).
fn value_of(json: &serde_json::Value) -> FfiResult<Option<Value>> {
    match json {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::Bool(flag) => Ok(Some(Value::Bool(*flag))),
        serde_json::Value::Number(number) => number
            .as_i64()
            .map(|n| Some(Value::Int(n)))
            .ok_or_else(|| FfiError::invalid(format!("Volba musí být celé číslo, ne {number}."))),
        serde_json::Value::String(text) => Ok(Some(Value::Text(text.clone()))),
        other => Err(FfiError::invalid(format!(
            "Volba nemůže mít hodnotu {other} (jen bool, celé číslo, text, null)."
        ))),
    }
}

/// `writeSetting()`: zapíše volbu `key` (cesta s tečkami, `tasks.done-date`) do vrstvy `vault`
/// nebo `global`, znovu načte nastavení a vrátí varování.
pub fn write_setting(
    state: &VaultState,
    scope: &str,
    key: &str,
    value: &serde_json::Value,
) -> FfiResult<Vec<String>> {
    let path = match scope {
        "vault" => state.vault.config_file(),
        "global" => state.global_config.clone(),
        other => {
            return Err(FfiError::invalid(format!(
                "Do vrstvy „{other}“ nejde zapisovat (vault, global)."
            )));
        }
    };
    if key.trim().is_empty() {
        return Err(FfiError::invalid("Chybí klíč volby."));
    }
    let value = value_of(value)?;
    write_value(&path, key, value.as_ref())
        .map_err(|error| FfiError::new(ErrorCode::Config, error))?;
    Ok(state.reload_config())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn settings_are_written_and_read_back() {
        let vault = TestVault::new(&[]);
        let value = serde_json::json!(false);
        write_setting(&vault.state, "vault", "tasks.done-date", &value).expect("zápis");
        let config = read_config(&vault.state, "vault").expect("čtení");
        assert_eq!(config["tasks"]["done-date"], serde_json::json!(false));
        write_setting(
            &vault.state,
            "global",
            "sync.url",
            &serde_json::json!("https://x.example"),
        )
        .expect("globální");
        let merged = read_config(&vault.state, "merged").expect("sloučené");
        assert_eq!(
            merged["sync"]["url"],
            serde_json::json!("https://x.example")
        );
        assert!(write_setting(&vault.state, "jinde", "a", &value).is_err());
        assert!(value_of(&serde_json::json!([1])).is_err());
    }
}
