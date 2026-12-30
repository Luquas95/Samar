//! Běh uživatelských skriptů: QuickJS pro bloky v poznámkách, Wasm host pro rozšíření.
//!
//! Zatím umí jen vyhodnotit krátký skript (výraz nebo několik příkazů) a vrátit jeho hodnotu
//! jako text, což potřebují šablony (`{{js: … }}`). Skript nemá přístup k disku ani k síti
//! (QuickJS bez modulů `std`/`os`) a běh je omezený časem i pamětí.

mod block;
mod blocks;
mod declarative;
#[cfg(feature = "wasm")]
mod wasm;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub use block::{
    Action, BlockOutput, Card, ChartKind, Hit, Host, Inline, MapMarker, Node, Page, ScriptError,
    ScriptInput, Series, TaskInfo, TimelineEvent, module_name, run_block,
};
pub use blocks::{STATIC_BLOCKS, static_nodes};
pub use declarative::{CompileError, DECLARATIVE, MAP_LANGUAGE, compile};
#[cfg(feature = "wasm")]
pub use wasm::{
    ExtensionHost, Extensions, FileProblem, PageData, Permissions, Unapproved, log_safe,
    unreadable_file,
};

use rquickjs::{CatchResultExt, Coerced, Context, Ctx, IntoJs, Object, Runtime};

/// Omezení běhu skriptu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Nejdelší doba běhu; pak se skript přeruší.
    pub time: Duration,
    /// Nejvíc paměti v bajtech.
    pub memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(1),
            memory: 32 * 1024 * 1024,
        }
    }
}

/// Hodnota předaná skriptu jako globální proměnná.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptValue {
    Text(String),
    Number(f64),
    Bool(bool),
    List(Vec<ScriptValue>),
    Object(BTreeMap<String, ScriptValue>),
}

impl From<&str> for ScriptValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for ScriptValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl<'js> IntoJs<'js> for &ScriptValue {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<rquickjs::Value<'js>> {
        match self {
            ScriptValue::Text(text) => text.as_str().into_js(ctx),
            ScriptValue::Number(number) => number.into_js(ctx),
            ScriptValue::Bool(value) => value.into_js(ctx),
            ScriptValue::List(items) => {
                let array = rquickjs::Array::new(ctx.clone())?;
                for (index, item) in items.iter().enumerate() {
                    array.set(index, item)?;
                }
                Ok(array.into_value())
            }
            ScriptValue::Object(fields) => {
                let object = Object::new(ctx.clone())?;
                for (key, value) in fields {
                    object.set(key.as_str(), value)?;
                }
                Ok(object.into_value())
            }
        }
    }
}

/// Vyhodnotí `code` (výraz nebo příkazy; výsledkem je hodnota posledního) s globálními
/// proměnnými `globals` a vrátí výsledek jako text. `undefined` a `null` dají prázdný text.
/// Chyba (syntaxe, výjimka, překročený čas nebo paměť) se vrátí jako text.
pub fn eval_to_string(
    code: &str,
    globals: &BTreeMap<String, ScriptValue>,
    limits: Limits,
) -> Result<String, String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    runtime.set_memory_limit(limits.memory);
    runtime.set_max_stack_size(1024 * 1024);
    let deadline = Instant::now() + limits.time;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    context.with(|ctx| {
        let global = ctx.globals();
        for (name, value) in globals {
            global
                .set(name.as_str(), value)
                .map_err(|error| error.to_string())?;
        }
        let value = ctx
            .eval::<rquickjs::Value, _>(code)
            .catch(&ctx)
            .map_err(|error| {
                if Instant::now() > deadline {
                    format!("skript běžel déle než {} ms", limits.time.as_millis())
                } else {
                    error.to_string()
                }
            })?;
        if value.is_undefined() || value.is_null() {
            return Ok(String::new());
        }
        let text: Coerced<String> = value.get().catch(&ctx).map_err(|e| e.to_string())?;
        Ok(text.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(code: &str) -> Result<String, String> {
        let mut globals = BTreeMap::new();
        globals.insert("title".to_owned(), ScriptValue::from("Plán"));
        let mut here = BTreeMap::new();
        here.insert("folder".to_owned(), ScriptValue::from("Projekty"));
        here.insert(
            "tags".to_owned(),
            ScriptValue::List(vec!["a".into(), "b".into()]),
        );
        globals.insert("here".to_owned(), ScriptValue::Object(here));
        eval_to_string(code, &globals, Limits::default())
    }

    #[test]
    fn expressions_statements_and_globals() {
        assert_eq!(eval("1 + 2").unwrap(), "3");
        assert_eq!(eval("title.toUpperCase()").unwrap(), "PLÁN");
        assert_eq!(
            eval("const x = here.folder; x + '/' + title").unwrap(),
            "Projekty/Plán"
        );
        assert_eq!(eval("here.tags.join(', ')").unwrap(), "a, b");
        assert_eq!(eval("undefined").unwrap(), "");
        assert_eq!(eval("null").unwrap(), "");
        assert_eq!(eval("[1, 2]").unwrap(), "1,2");
    }

    #[test]
    fn errors_and_limits_are_reported() {
        assert!(eval("throw new Error('ne')").unwrap_err().contains("ne"));
        assert!(eval("1 +").is_err());
        assert!(eval("neznama").unwrap_err().contains("neznama"));
        let slow = eval_to_string(
            "while (true) {}",
            &BTreeMap::new(),
            Limits {
                time: Duration::from_millis(50),
                ..Limits::default()
            },
        );
        assert!(slow.unwrap_err().contains("déle"));
        let big = eval_to_string(
            "let a = []; while (true) a.push('x'.repeat(1000));",
            &BTreeMap::new(),
            Limits {
                time: Duration::from_secs(5),
                memory: 4 * 1024 * 1024,
            },
        );
        assert!(big.is_err());
    }

    #[test]
    fn no_file_or_network_access() {
        assert!(eval("typeof require").unwrap() == "undefined");
        assert!(eval("typeof std").unwrap() == "undefined");
        assert!(eval("typeof fetch").unwrap() == "undefined");
    }
}
