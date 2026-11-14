//! Běh bloku ` ```samar-js ` (ADR 0029): skript je ES modul, který přes globální API
//! (`vault`, `here`, `tasks`, `state`, `open`, `ui`, `console`) čte data vaultu a popisuje
//! výstup. Výstup je seznam uzlů ([`Node`]), které nativně vykreslí aplikace. Skript nemá
//! přístup k disku ani k síti; číst smí jen poznámky (přes [`Host`]) a importovat moduly ze
//! složky `.samar/scripts/`.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Module, Runtime};
use serde::{Deserialize, Serialize};

use crate::Limits;

const PRELUDE: &str = include_str!("prelude.js");
/// Název modulu bloku ve stacku chyb (podle něj se hledá číslo řádku).
const BLOCK_MODULE: &str = "block.js";

/// Poznámka vaultu, jak ji vidí skript.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    /// Cesta od kořene vaultu (`Projekty/Web.md`).
    pub path: String,
    /// Název bez složky a `.md`.
    pub name: String,
    /// Složka (`""` = kořen).
    pub folder: String,
    /// Název z indexu (první nadpis nebo název souboru).
    pub title: String,
    pub tags: Vec<String>,
    /// Vlastnosti frontmatteru: text, nebo seznam textů.
    pub props: BTreeMap<String, serde_json::Value>,
    /// Čas změny `RRRR-MM-DDTHH:MM:SS` (místní čas).
    pub mtime: String,
    pub size: u64,
}

/// Úkol vaultu, jak ho vidí skript.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskInfo {
    pub text: String,
    pub status: String,
    /// Hotový (`x`, `X`).
    pub done: bool,
    /// Zrušený (`-`).
    pub cancelled: bool,
    pub path: String,
    pub line: usize,
    pub heading: Option<String>,
    pub due: Option<String>,
    pub scheduled: Option<String>,
    pub start: Option<String>,
    pub completed: Option<String>,
    pub priority: Option<u8>,
}

/// Data, se kterými skript běží.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ScriptInput {
    pub pages: Vec<Page>,
    pub tasks: Vec<TaskInfo>,
    /// Cesta poznámky s blokem.
    pub here: Option<String>,
    /// Hodnoty interaktivních prvků bloku (`state`).
    pub state: BTreeMap<String, String>,
}

/// Nález fulltextu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub path: String,
    pub title: String,
    pub snippet: String,
}

/// Co skript smí od aplikace: číst poznámky, hledat a načíst sdílený modul.
pub trait Host {
    /// Text poznámky (cesta od kořene vaultu), nebo `None`.
    fn read(&self, path: &str) -> Option<String>;
    fn search(&self, query: &str, limit: usize) -> Vec<Hit>;
    /// Zdroj modulu `name` (`util.js`) ze složky `.samar/scripts/`.
    fn module(&self, name: &str) -> Result<String, String>;
}

/// Uzel výstupu skriptu.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Node {
    Text { text: String },
}

/// Akce, kterou skript žádá po aplikaci.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Action {
    /// Otevřít poznámku (`open()`).
    Open { target: String },
}

/// Chyba skriptu s řádkem v bloku (od 1), je-li známý.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub line: Option<usize>,
    pub message: String,
}

/// Výsledek běhu bloku: výstup (i částečný, když skript spadl), chyba a akce.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlockOutput {
    pub nodes: Vec<Node>,
    pub error: Option<ScriptError>,
    pub actions: Vec<Action>,
}

/// Normalizuje název modulu z `import`: `util`, `util.js` i `./util.js` → `util.js`.
/// Cesty ven (`..`, absolutní) odmítne.
pub fn module_name(name: &str) -> Option<String> {
    let name = name.trim().trim_start_matches("./");
    if name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name
            .split('/')
            .any(|part| part.is_empty() || part == ".." || part == ".")
    {
        return None;
    }
    Some(if name.ends_with(".js") || name.ends_with(".mjs") {
        name.to_owned()
    } else {
        format!("{name}.js")
    })
}

struct ScriptsResolver;

impl Resolver for ScriptsResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        module_name(name).ok_or_else(|| {
            rquickjs::Error::new_resolving_message(
                base,
                name,
                "moduly jsou jen soubory ve složce .samar/scripts",
            )
        })
    }
}

struct ScriptsLoader(Rc<dyn Host>);

impl Loader for ScriptsLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, rquickjs::module::Declared>> {
        let source = self
            .0
            .module(name)
            .map_err(|message| rquickjs::Error::new_loading_message(name, message))?;
        Module::declare(ctx.clone(), name, source)
    }
}

/// Číslo řádku bloku ze stacku nebo zprávy chyby (`block.js:3`).
fn error_line(text: &str) -> Option<usize> {
    let at = text.find(&format!("{BLOCK_MODULE}:"))? + BLOCK_MODULE.len() + 1;
    let digits: String = text[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn script_error(caught: &CaughtError<'_>, timed_out: bool, limits: Limits) -> ScriptError {
    if timed_out {
        return ScriptError {
            line: None,
            message: format!("skript běžel déle než {} ms", limits.time.as_millis()),
        };
    }
    let (message, stack) = match caught {
        CaughtError::Exception(exception) => (
            exception
                .message()
                .map(|m| {
                    let name: Option<String> = exception.get("name").ok();
                    match name {
                        Some(name) if !name.is_empty() => format!("{name}: {m}"),
                        _ => m,
                    }
                })
                .unwrap_or_else(|| caught.to_string()),
            exception.stack().unwrap_or_default(),
        ),
        _ => (caught.to_string(), String::new()),
    };
    ScriptError {
        line: error_line(&stack).or_else(|| error_line(&message)),
        message: message.trim().to_owned(),
    }
}

/// Spustí blok `source` s daty `input`. Chyba v datech nebo prostředí se vrátí jako chyba
/// skriptu bez řádku; výstup vytvořený před chybou zůstane.
pub fn run_block(
    source: &str,
    input: &ScriptInput,
    host: Rc<dyn Host>,
    limits: Limits,
) -> BlockOutput {
    let fail = |message: String| BlockOutput {
        error: Some(ScriptError {
            line: None,
            message,
        }),
        ..BlockOutput::default()
    };
    let data = match serde_json::to_string(input) {
        Ok(data) => data,
        Err(error) => return fail(error.to_string()),
    };
    let Ok(runtime) = Runtime::new() else {
        return fail("QuickJS nejde spustit".to_owned());
    };
    runtime.set_memory_limit(limits.memory);
    runtime.set_max_stack_size(1024 * 1024);
    let deadline = Instant::now() + limits.time;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    runtime.set_loader(ScriptsResolver, ScriptsLoader(host.clone()));
    let Ok(context) = Context::full(&runtime) else {
        return fail("QuickJS nejde spustit".to_owned());
    };
    context.with(|ctx| {
        let mut output = BlockOutput::default();
        let globals = ctx.globals();
        let reader = host.clone();
        let searcher = host.clone();
        let setup = globals
            .set("__data", data)
            .and_then(|()| {
                globals.set(
                    "__read",
                    Function::new(ctx.clone(), move |path: String| reader.read(&path))?,
                )
            })
            .and_then(|()| {
                globals.set(
                    "__search",
                    Function::new(ctx.clone(), move |query: String, limit: f64| {
                        let limit = if limit.is_finite() && limit >= 1.0 {
                            (limit as usize).min(200)
                        } else {
                            20
                        };
                        serde_json::to_string(&searcher.search(&query, limit))
                            .unwrap_or_else(|_| "[]".to_owned())
                    })?,
                )
            });
        if let Err(error) = setup {
            return fail(error.to_string());
        }
        if let Err(caught) = ctx.eval::<(), _>(PRELUDE).catch(&ctx) {
            return fail(format!("prelude: {caught}"));
        }
        let result = Module::evaluate(ctx.clone(), BLOCK_MODULE, source)
            .and_then(|promise| promise.finish::<()>())
            .catch(&ctx);
        if let Err(caught) = result {
            output.error = Some(script_error(&caught, Instant::now() > deadline, limits));
        }
        // Výstup a akce i po chybě (co skript stihl).
        let collected: Option<String> = ctx
            .eval("JSON.stringify([globalThis.__out, globalThis.__actions])")
            .ok();
        if let Some(json) = collected {
            match serde_json::from_str::<(Vec<serde_json::Value>, Vec<Action>)>(&json) {
                Ok((nodes, actions)) => {
                    output.actions = actions;
                    output.nodes = nodes
                        .into_iter()
                        .filter_map(|node| serde_json::from_value(node).ok())
                        .collect();
                }
                Err(error) => {
                    output.error.get_or_insert(ScriptError {
                        line: None,
                        message: error.to_string(),
                    });
                }
            }
        }
        output
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct TestHost;

    impl Host for TestHost {
        fn read(&self, path: &str) -> Option<String> {
            (path == "Projekty/A.md").then(|| "# A\ntext".to_owned())
        }
        fn search(&self, query: &str, _limit: usize) -> Vec<Hit> {
            vec![Hit {
                path: "B.md".into(),
                title: "B".into(),
                snippet: format!("[{query}]"),
            }]
        }
        fn module(&self, name: &str) -> Result<String, String> {
            match name {
                "util.js" => Ok("export const twice = (x) => x * 2;".into()),
                "lib/deep.js" => {
                    Ok("import { twice } from './util.js'; export const four = twice(2);".into())
                }
                _ => Err(format!("modul {name} neexistuje")),
            }
        }
    }

    fn page(path: &str, tags: &[&str], stav: &str) -> Page {
        let name = path.rsplit('/').next().unwrap().trim_end_matches(".md");
        Page {
            path: path.into(),
            name: name.into(),
            folder: path.rsplit_once('/').map_or("", |(f, _)| f).into(),
            title: name.into(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            props: BTreeMap::from([("stav".to_owned(), serde_json::Value::from(stav))]),
            mtime: "2026-11-14T10:00:00".into(),
            size: 10,
        }
    }

    fn input() -> ScriptInput {
        ScriptInput {
            pages: vec![
                page("Projekty/A.md", &["projekt", "stav/hotovo"], "hotovo"),
                page("Projekty/B.md", &["projekt", "stav/rozpracováno"], "běží"),
                page("C.md", &[], ""),
            ],
            tasks: vec![TaskInfo {
                text: "Udělat".into(),
                status: " ".into(),
                done: false,
                cancelled: false,
                path: "C.md".into(),
                line: 3,
                heading: None,
                due: Some("2026-11-20".into()),
                scheduled: None,
                start: None,
                completed: None,
                priority: None,
            }],
            here: Some("C.md".into()),
            state: BTreeMap::new(),
        }
    }

    fn run(source: &str) -> BlockOutput {
        run_block(source, &input(), Rc::new(TestHost), Limits::default())
    }

    fn texts(output: &BlockOutput) -> Vec<String> {
        output
            .nodes
            .iter()
            .map(|Node::Text { text }| text.clone())
            .collect()
    }

    #[test]
    fn the_api_sees_pages_tasks_and_the_note() {
        let out = run(r#"
const pages = vault.pages({ folder: "Projekty", tag: "stav/*" });
const done = pages.filter(p => p.tags.includes("stav/hotovo")).length;
ui.text(`${done}/${pages.length} hotovo`);
ui.text(pages.map(p => p.tag("stav/")).join(", "));
ui.text(here.name, tasks.length, tasks[0].due);
console.log(vault.read("Projekty/A").split("\n")[0], vault.read("nic"));
ui.text(vault.search("slon")[0].snippet, vault.page("B").props.stav);
ui.text(vault.pages(p => p.props.stav === "").map(p => p.link));
"#);
        assert_eq!(out.error, None);
        assert_eq!(
            texts(&out),
            [
                "1/2 hotovo",
                "stav/hotovo, stav/rozpracováno",
                "C 1 2026-11-20",
                "# A ",
                "[slon] běží",
                r#"["[[C|C]]"]"#
            ]
        );
    }

    #[test]
    fn modules_are_imported_from_the_scripts_folder_only() {
        let out = run(
            "import { twice } from 'util'; import { four } from './lib/deep.js'; ui.text(twice(21), four);",
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(texts(&out), ["42 4"]);
        let out = run("import x from '../tajné.js';");
        assert!(out.error.unwrap().message.contains("scripts"));
        let out = run("import x from 'chybí';");
        assert!(out.error.unwrap().message.contains("neexistuje"));
        assert_eq!(module_name("a/b"), Some("a/b.js".into()));
        assert_eq!(module_name("/etc/x"), None);
        assert_eq!(module_name("a/../b"), None);
    }

    #[test]
    fn errors_report_the_line_and_keep_the_output_so_far() {
        let out = run("ui.text('před');\n\nnení_definováno();\nui.text('po');");
        assert_eq!(texts(&out), ["před"]);
        let error = out.error.unwrap();
        assert_eq!(error.line, Some(3));
        assert!(error.message.contains("ReferenceError"), "{error:?}");
        let out = run("const x = 1;\nconst x = 2;");
        let error = out.error.unwrap();
        assert!(error.message.contains("SyntaxError"), "{error:?}");
        assert_eq!(error.line, Some(2));
        let out = run("throw 'jen text';");
        assert!(out.error.unwrap().message.contains("jen text"));
    }

    #[test]
    fn limits_open_and_sandbox() {
        let out = run_block(
            "while (true) {}",
            &input(),
            Rc::new(TestHost),
            Limits {
                time: Duration::from_millis(50),
                ..Limits::default()
            },
        );
        assert!(out.error.unwrap().message.contains("déle"));
        let out = run("open('Projekty/A.md'); open(vault.page('B'));");
        assert_eq!(
            out.actions,
            [
                Action::Open {
                    target: "Projekty/A.md".into()
                },
                Action::Open {
                    target: "Projekty/B.md".into()
                }
            ]
        );
        let out = run("ui.text(typeof require, typeof fetch, typeof std, typeof os);");
        assert_eq!(texts(&out), ["undefined undefined undefined undefined"]);
        // Data nejde změnit.
        let out = run("tasks[0].text = 'x';");
        assert!(out.error.is_some());
    }
}
