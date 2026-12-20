//! Běh bloku ` ```samar-js ` (ADR 0029): skript je ES modul, který přes globální API
//! (`vault`, `here`, `tasks`, `state`, `open`, `ui`, `console`) čte data vaultu a popisuje
//! výstup. Výstup je seznam uzlů ([`Node`]), které nativně vykreslí aplikace. Skript nemá
//! přístup k disku ani k síti; číst smí jen poznámky (přes [`Host`]) a importovat moduly ze
//! složky `.samar/scripts/`.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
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
    /// Skript běží kvůli kliknutí na tlačítko s tímto pořadím (`ui.button`): po doběhnutí se
    /// zavolá jeho obsluha.
    pub event: Option<usize>,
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

/// Kus textu: prostý text, nebo odkaz na poznámku (`ui.link`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Inline {
    Text(String),
    Link { target: String, label: String },
}

impl Inline {
    /// Text, jak se ukáže.
    pub fn label(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Link { label, .. } => label,
        }
    }
}

/// Karta (`ui.card`, položka `ui.grid`): titulek a řádky obsahu.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Card {
    #[serde(default)]
    pub title: Vec<Inline>,
    #[serde(default)]
    pub body: Vec<Vec<Inline>>,
}

/// Druh grafu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Bar,
    Line,
    Pie,
}

/// Řada hodnot grafu.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Series {
    #[serde(default)]
    pub name: String,
    pub values: Vec<f64>,
}

/// Událost osy (blok `timeline`): datum jako zapsané a popis.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TimelineEvent {
    pub date: String,
    pub text: Vec<Inline>,
}

/// Značka mapy. U mapy z dlaždic je `x` zeměpisná délka a `y` šířka; u mapy s vlastním obrázkem
/// jsou `x` a `y` pixely obrázku.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MapMarker {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub label: String,
    /// Poznámka, kterou značka otevře.
    #[serde(default)]
    pub link: Option<String>,
}

/// Uzel výstupu skriptu.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Node {
    /// Řádek textu (`ui.text`, `console.log`), může obsahovat odkazy.
    Text {
        parts: Vec<Inline>,
    },
    /// Nadpis úrovně 1–6.
    Header {
        level: u8,
        text: String,
    },
    List {
        items: Vec<Vec<Inline>>,
        ordered: bool,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Card(Card),
    Grid {
        columns: usize,
        cards: Vec<Card>,
    },
    /// Průběh 0–1; barva podle hodnoty, nebo `color` (`#rrggbb`, název tónu).
    Progress {
        value: f64,
        label: String,
        color: Option<String>,
    },
    /// Hodnoty po dnech (`RRRR-MM-DD`), posledních nejvýš 53 týdnů.
    Heatmap {
        days: Vec<(String, f64)>,
        label: String,
        color: Option<String>,
    },
    Chart {
        kind: ChartKind,
        title: String,
        labels: Vec<String>,
        series: Vec<Series>,
    },
    /// Vzorec v LaTeXu (blok `$$…$$`); `display` ho vysází velký a vystředěný.
    Math {
        latex: String,
        #[serde(default)]
        display: bool,
    },
    /// Diagram mermaid (blok ` ```mermaid `); kreslí ho aplikace nativním rendererem. `max_width`
    /// je šířka, do které se má diagram vejít (0 = bez omezení).
    Mermaid {
        source: String,
        #[serde(default)]
        max_width: f32,
    },
    /// Sloupce vedle sebe (blok `columns`); každý sloupec je seznam uzlů.
    Columns {
        columns: Vec<Vec<Node>>,
    },
    /// Osa událostí (blok `timeline`).
    Timeline {
        events: Vec<TimelineEvent>,
    },
    /// Mapa (blok `map`): dlaždice OpenStreetMap, nebo vlastní obrázek jako podklad.
    Map {
        /// Obrázek podkladu (cíl jako v `![[…]]`); bez něj se kreslí dlaždice.
        #[serde(default)]
        image: Option<String>,
        /// Střed: délka a šířka (dlaždice), nebo pixel obrázku.
        #[serde(default)]
        center: Option<(f64, f64)>,
        #[serde(default)]
        zoom: Option<u8>,
        /// Výška plochy mapy v pixelech.
        height: f32,
        markers: Vec<MapMarker>,
    },
    /// Textové pole navázané na `state[key]`.
    Input {
        key: String,
        label: String,
        placeholder: String,
        value: String,
    },
    /// Tlačítko; `index` je pořadí tlačítka v bloku (obsluha se volá při kliknutí).
    Button {
        label: String,
        index: usize,
    },
}

/// Akce, kterou skript žádá po aplikaci.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Action {
    /// Otevřít poznámku (`open()`).
    Open { target: String },
    /// Nastavit hodnotu `state[key]` (`setState`) a blok spočítat znovu.
    Set { key: String, value: String },
    /// Spustit příkaz aplikace podle jména akce (`run("daily-note")`).
    Command { id: String },
    /// Vložit šablonu do poznámky (blok `button` s `action: template`).
    Template { name: String },
}

/// Chyba skriptu s řádkem v bloku (od 1), je-li známý.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub line: Option<usize>,
    pub message: String,
}

impl ScriptError {
    /// Česky, o jakou chybu interpretu jde (UX-59), podle názvu chyby JavaScriptu na začátku
    /// zprávy (`ReferenceError: …`). Vlastní české zprávy (limit času, chyby dotazů) nic nevrátí.
    pub fn kind_cs(&self) -> Option<&'static str> {
        let name = self.message.split(':').next()?.trim();
        Some(match name {
            "ReferenceError" => "neznámý název (proměnná nebo funkce neexistuje)",
            "SyntaxError" => "chyba v zápisu kódu",
            "TypeError" => "hodnota nemá očekávaný typ",
            "RangeError" => "hodnota je mimo povolený rozsah",
            "InternalError" => "vnitřní chyba interpretu (třeba příliš hluboké volání)",
            "URIError" => "chybná adresa",
            "EvalError" => "chyba při vyhodnocení kódu",
            "AggregateError" => "několik chyb najednou",
            "Error" => "skript ohlásil chybu",
            _ => return None,
        })
    }

    /// Text pro uživatele: český popis a za ním původní zpráva interpretu v uvozovkách;
    /// bez známého druhu jen zpráva.
    pub fn describe(&self) -> String {
        match self.kind_cs() {
            Some(kind) => format!("{kind}. Interpret hlásí: „{}“", self.message),
            None => self.message.clone(),
        }
    }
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
    // Konec limitu se nastaví až před spuštěním bloku (viz níže); do té doby se nepřerušuje.
    let start: Arc<OnceLock<Instant>> = Arc::new(OnceLock::new());
    let limit = start.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        limit
            .get()
            .is_some_and(|deadline| Instant::now() > *deadline)
    })));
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
        // Časový limit platí pro skript bloku, ne pro přípravu prostředí (prelude je náš kód
        // s pevnou délkou). Kdyby se počítala i příprava, na vytíženém stroji by krátký limit
        // mohl vypršet už v ní a chyba by nebyla „běžel déle“ (#272).
        let deadline = Instant::now() + limits.time;
        let _ = start.set(deadline);
        let result = Module::evaluate(ctx.clone(), BLOCK_MODULE, source)
            .and_then(|promise| promise.finish::<()>())
            .catch(&ctx);
        if let Err(caught) = result {
            output.error = Some(script_error(&caught, Instant::now() > deadline, limits));
        } else if let Some(index) = input.event {
            // Obsluha tlačítka běží až po vykreslení celého bloku.
            let fired = ctx
                .eval::<(), _>(format!("globalThis.__fire({index})"))
                .catch(&ctx);
            if let Err(caught) = fired {
                output.error = Some(script_error(&caught, Instant::now() > deadline, limits));
            }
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
            event: None,
        }
    }

    /// Spustí blok s velkorysým časovým limitem: krátké skripty testů nesmí selhat jen proto,
    /// že je stroj vytížený. Samotný limit hlídá `limits_open_and_sandbox` (#272).
    fn run(source: &str) -> BlockOutput {
        run_block(
            source,
            &input(),
            Rc::new(TestHost),
            Limits {
                time: Duration::from_secs(60),
                ..Limits::default()
            },
        )
    }

    fn texts(output: &BlockOutput) -> Vec<String> {
        output
            .nodes
            .iter()
            .filter_map(|node| match node {
                Node::Text { parts } => Some(parts.iter().map(Inline::label).collect()),
                _ => None,
            })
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
    fn interpreter_errors_get_a_czech_description() {
        let error = run("neexistujici_funkce();").error.unwrap();
        assert_eq!(
            error.kind_cs(),
            Some("neznámý název (proměnná nebo funkce neexistuje)")
        );
        let text = error.describe();
        assert!(text.starts_with("neznámý název"), "{text}");
        assert!(text.contains("„ReferenceError: "), "{text}");
        let error = run("const x = 1;\nconst x = 2;").error.unwrap();
        assert!(error.describe().starts_with("chyba v zápisu kódu. "));
        // Vlastní české zprávy zůstanou beze změny.
        let own = ScriptError {
            line: None,
            message: "skript běžel déle než 500 ms".into(),
        };
        assert_eq!(own.kind_cs(), None);
        assert_eq!(own.describe(), "skript běžel déle než 500 ms");
    }

    #[test]
    fn ui_nodes_describe_tables_cards_charts_and_controls() {
        let out = run(r##"
const ps = vault.pages({ folder: "Projekty" });
ui.header("Přehled");
ui.text("Projekt", ui.link(ps[0]), "a", ui.link("C", "céčko"));
ui.list(ps.map(p => [ui.link(p), " – ", p.props.stav]), { ordered: true });
ui.table(["Poznámka", "Stav"], ps.map(p => [ui.link(p), p.props.stav]));
ui.card("Karta", "a\nb");
ui.grid(ps.map(p => ({ title: ui.link(p), body: [p.props.stav] })), { columns: 2 });
ui.progress(3, { max: 4 });
ui.progress(0.2, { label: "málo", color: "#ff0000" });
ui.heatmap({ "2026-11-01": 2, "2026-11-03": 5 });
ui.chart({ type: "pie", labels: ["a", "b"], values: [1, "2"] });
const q = ui.input("hledat", { placeholder: "slovo" });
ui.button("Otevřít A", () => open("Projekty/A.md"));
"##);
        assert_eq!(out.error, None, "{out:?}");
        let link = |target: &str, label: &str| Inline::Link {
            target: target.into(),
            label: label.into(),
        };
        assert_eq!(
            out.nodes[0],
            Node::Header {
                level: 2,
                text: "Přehled".into()
            }
        );
        let Node::Text { parts } = &out.nodes[1] else {
            panic!("{:?}", out.nodes[1]);
        };
        assert_eq!(parts[2], link("Projekty/A.md", "A"));
        assert_eq!(parts[6], link("C.md", "céčko"));
        let Node::Table { headers, rows } = &out.nodes[3] else {
            panic!();
        };
        assert_eq!(headers, &["Poznámka", "Stav"]);
        assert_eq!(rows[1][1], [Inline::Text("běží".into())]);
        let Node::Card(card) = &out.nodes[4] else {
            panic!();
        };
        assert_eq!(card.body.len(), 2);
        assert!(matches!(&out.nodes[5], Node::Grid { columns: 2, cards } if cards.len() == 2));
        assert_eq!(
            out.nodes[6],
            Node::Progress {
                value: 0.75,
                label: "75 %".into(),
                color: None
            }
        );
        assert!(
            matches!(&out.nodes[8], Node::Heatmap { days, .. } if days.len() == 2 && days[1].1 == 5.0)
        );
        assert!(
            matches!(&out.nodes[9], Node::Chart { kind: ChartKind::Pie, series, .. } if series[0].values == [1.0, 2.0])
        );
        assert_eq!(
            out.nodes[10],
            Node::Input {
                key: "hledat".into(),
                label: "hledat".into(),
                placeholder: "slovo".into(),
                value: String::new()
            }
        );
        assert_eq!(
            out.nodes[11],
            Node::Button {
                label: "Otevřít A".into(),
                index: 0
            }
        );
        // Bez kliknutí se obsluha nevolá.
        assert!(out.actions.is_empty());
    }

    #[test]
    fn a_click_runs_the_button_handler_with_state() {
        let source = r#"
const n = Number(state.n || 0);
ui.text(`n = ${n}`, ui.input("jméno"));
ui.button("+1", () => setState("n", n + 1));
ui.button("Otevřít", { open: "C.md" });
ui.button("Denní", { command: "daily-note", set: { n: 0 } });
"#;
        let mut data = input();
        data.state.insert("n".into(), "4".into());
        data.state.insert("jméno".into(), "Eva".into());
        data.event = Some(0);
        let out = run_block(source, &data, Rc::new(TestHost), Limits::default());
        assert_eq!(texts(&out), ["n = 4 Eva"]);
        assert_eq!(
            out.actions,
            [Action::Set {
                key: "n".into(),
                value: "5".into()
            }]
        );
        data.event = Some(1);
        let out = run_block(source, &data, Rc::new(TestHost), Limits::default());
        assert_eq!(
            out.actions,
            [Action::Open {
                target: "C.md".into()
            }]
        );
        data.event = Some(2);
        let out = run_block(source, &data, Rc::new(TestHost), Limits::default());
        assert_eq!(
            out.actions,
            [
                Action::Command {
                    id: "daily-note".into()
                },
                Action::Set {
                    key: "n".into(),
                    value: "0".into()
                }
            ]
        );
        // Chyba v obsluze se ohlásí.
        let mut broken = input();
        broken.event = Some(0);
        let out = run_block(
            "ui.button('x', () => nic());",
            &broken,
            Rc::new(TestHost),
            Limits::default(),
        );
        assert!(out.error.unwrap().message.contains("ReferenceError"));
    }

    fn table(out: &BlockOutput) -> (Vec<String>, Vec<Vec<String>>) {
        let node = out.nodes.iter().find(|n| matches!(n, Node::Table { .. }));
        let Some(Node::Table { headers, rows }) = node else {
            panic!("{out:?}");
        };
        let rows = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| cell.iter().map(Inline::label).collect())
                    .collect()
            })
            .collect();
        (headers.clone(), rows)
    }

    #[test]
    fn map_blocks_collect_markers_from_notes_with_coordinates() {
        let mut input = input();
        let mut praha = page("Místa/Praha.md", &["místo"], "");
        praha
            .props
            .insert("location".into(), serde_json::json!(["50.08", "14.43"]));
        let mut brno = page("Místa/Brno.md", &["místo"], "");
        brno.props
            .insert("location".into(), serde_json::json!("49.19, 16.6"));
        let mut broken = page("Místa/Chyba.md", &["místo"], "");
        broken
            .props
            .insert("location".into(), serde_json::json!("999, 1"));
        input.pages.extend([praha, brno, broken]);
        let script = crate::compile("map", "tag: místo\nmarker: 1, 2 | Ručně").unwrap();
        let out = run_block(&script, &input, Rc::new(TestHost), Limits::default());
        assert_eq!(out.error, None, "{out:?}");
        let Some(Node::Map {
            image,
            markers,
            height,
            ..
        }) = out.nodes.first()
        else {
            panic!("{out:?}");
        };
        assert_eq!(*image, None);
        assert_eq!(*height, 320.0);
        let labels: Vec<&str> = markers.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, ["Ručně", "Praha", "Brno"]);
        assert_eq!(markers[1].link.as_deref(), Some("Místa/Praha.md"));
        assert!((markers[1].x - 14.43).abs() < 1e-9 && (markers[1].y - 50.08).abs() < 1e-9);

        // Obrázek jako podklad: značky z poznámek se nepřidávají.
        let script =
            crate::compile("map", "image: svět.png\ntag: místo\nmarker: 10, 20 | Bod").unwrap();
        let out = run_block(&script, &input, Rc::new(TestHost), Limits::default());
        let Some(Node::Map { image, markers, .. }) = out.nodes.first() else {
            panic!("{out:?}");
        };
        assert_eq!(image.as_deref(), Some("svět.png"));
        assert_eq!(markers.len(), 1);
    }

    #[test]
    fn declarative_queries_bases_and_widgets_run() {
        let compiled = |lang: &str, source: &str| run(&crate::compile(lang, source).unwrap());
        let out = compiled(
            "query",
            "TABLE stav as \"Stav\", file.folder\nFROM #projekt\nSORT stav desc",
        );
        assert_eq!(out.error, None, "{out:?}");
        let (headers, rows) = table(&out);
        assert_eq!(headers, ["Poznámka", "Stav", "file.folder"]);
        assert_eq!(
            rows,
            [["A", "hotovo", "Projekty"], ["B", "běží", "Projekty"]]
        );

        let out = compiled(
            "query",
            "list stav\nfrom \"Projekty\"\nwhere stav = \"běží\"",
        );
        let Some(Node::List { items, .. }) = out.nodes.first() else {
            panic!("{out:?}");
        };
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].iter().map(Inline::label).collect::<String>(),
            "B – běží"
        );
        let out = compiled("query", "cards stav\nfrom #nic");
        assert_eq!(texts(&out), ["Žádné poznámky."]);
        // Neznámá vlastnost je prázdná, ne chyba.
        let out = compiled("query", "table chybí\nwhere chybí = undefined");
        assert_eq!(out.error, None, "{out:?}");

        let out = compiled(
            "base",
            "filters:\n  and:\n    - file.inFolder(\"Projekty\")\nformulas:\n  hotovo: 'stav == \"hotovo\" ? \"ano\" : \"ne\"'\nviews:\n  - type: table\n    order: [file.name, formula.hotovo, stav]\n    sort:\n      - property: file.name\n        direction: DESC\n  - type: cards\n    name: Karty\n    limit: 1\n",
        );
        assert_eq!(out.error, None, "{out:?}");
        let (headers, rows) = table(&out);
        assert_eq!(headers, ["Název", "hotovo", "stav"]);
        assert_eq!(rows, [["B", "ne", "běží"], ["A", "ano", "hotovo"]]);
        assert!(
            out.nodes
                .iter()
                .any(|n| matches!(n, Node::Grid { cards, .. } if cards.len() == 1))
        );

        // Řazení bez ohledu na diakritiku a velikost písmen.
        let out = run(&crate::compile("query", "list\nsort file.name desc").unwrap());
        let Some(Node::List { items, .. }) = out.nodes.first() else {
            panic!("{out:?}");
        };
        let names: Vec<&str> = items.iter().map(|i| i[0].label()).collect();
        assert_eq!(names, ["C", "B", "A"]);
        let out = compiled("progress", "value: 7\nmax: 10\nlabel: Fáze 0");
        assert_eq!(
            out.nodes,
            [Node::Progress {
                value: 0.7,
                label: "Fáze 0".into(),
                color: None
            }]
        );
        let out = compiled("progress", "tasks: this");
        assert!(
            matches!(&out.nodes[0], Node::Progress { value, label, .. } if *value == 0.0 && label == "0/1")
        );
        let out = compiled("heatmap", "source: notes\nfolder: Projekty\nlabel: Úpravy");
        assert!(
            matches!(&out.nodes[0], Node::Heatmap { days, label, .. } if days == &[("2026-11-14".to_owned(), 2.0)] && label == "Úpravy")
        );

        let mut data = input();
        data.event = Some(0);
        let source =
            crate::compile("button", "label: Nová\naction: template\ntemplate: denni").unwrap();
        let out = run_block(&source, &data, Rc::new(TestHost), Limits::default());
        assert_eq!(
            out.actions,
            [Action::Template {
                name: "denni".into()
            }]
        );
        let source = crate::compile("button", "label: Úkoly\nopen: Úkoly").unwrap();
        let out = run_block(&source, &data, Rc::new(TestHost), Limits::default());
        assert_eq!(
            out.actions,
            [Action::Open {
                target: "Úkoly".into()
            }]
        );
    }

    fn list_items(out: &BlockOutput) -> Vec<String> {
        let node = out.nodes.iter().find(|n| matches!(n, Node::List { .. }));
        let Some(Node::List { items, .. }) = node else {
            panic!("{out:?}");
        };
        items
            .iter()
            .map(|item| item.iter().map(Inline::label).collect())
            .collect()
    }

    fn run_language(language: &str, source: &str) -> BlockOutput {
        let script = crate::compile(language, source).unwrap();
        run(&script)
    }

    #[test]
    fn dataview_queries_run_as_query_blocks() {
        // Klauzule za sebou na jednom řádku, jako je píše Dataview.
        let out = run_language(
            "dataview",
            "LIST FROM \"Projekty\" WHERE stav != \"hotovo\" SORT file.name",
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(list_items(&out), ["B"]);

        let out = run_language(
            "dataview",
            "TABLE WITHOUT ID file.link AS \"Projekt\", stav AS \"Stav\"\nFROM #projekt\nSORT file.name DESC\nLIMIT 5",
        );
        assert_eq!(out.error, None, "{out:?}");
        let (headers, rows) = table(&out);
        assert_eq!(headers, ["Projekt", "Stav"]);
        assert_eq!(rows, [["B", "běží"], ["A", "hotovo"]]);

        // Funkce DQL ve WHERE a tagy s mřížkou.
        let out = run_language(
            "dataview",
            "LIST WITHOUT ID file.name\nWHERE contains(file.tags, \"#stav/hotovo\") and length(stav) > 0",
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(list_items(&out), ["A"]);
        let out = run_language("dataview", "LIST\nFROM \"\"\nWHERE icontains(stav, \"BĚ\")");
        assert_eq!(list_items(&out), ["B"]);
    }

    #[test]
    fn unsupported_dataview_clauses_explain_themselves() {
        for (source, needle, line) in [
            ("TASK FROM #projekt", "tasks", 1),
            ("LIST\nFROM #a\nGROUP stav", "GROUP BY", 3),
            ("TABLE x FLATTEN", "FLATTEN", 1),
            ("LIST FROM [[C]]", "odkazy", 1),
        ] {
            let error = crate::compile("dataview", source).unwrap_err();
            assert!(error.message.contains(needle), "{source}: {error:?}");
            assert_eq!(error.line, Some(line), "{source}");
        }
        // Slova, která po převodu na malá písmena změní délku v bajtech, nesmí shodit rozbor.
        let _ = crate::compile("dataview", "LIST İİİİ WHERE İ = 1 and Ⱥx = 2");
        // Chyba v pozdější klauzule ukáže řádek bloku, ne řádek přeloženého dotazu.
        let error = crate::compile("dataview", "LIST\n\nFROM Projekty").unwrap_err();
        assert_eq!(error.line, Some(3));
    }

    #[test]
    fn dataview_groups_and_flattens_in_written_order() {
        // GROUP BY: sloupec skupiny, `rows.file.link` jako odkazy, skupiny seřazené podle klíče.
        let out = run_language(
            "dataview",
            "TABLE rows.file.link AS \"Poznámky\" FROM #projekt GROUP BY stav",
        );
        assert_eq!(out.error, None, "{out:?}");
        let (headers, rows) = table(&out);
        assert_eq!(headers, ["stav", "Poznámky"]);
        assert_eq!(rows, [["běží", "B"], ["hotovo", "A"]]);

        let out = run_language(
            "dataview",
            "TABLE length(rows) AS \"Počet\"\nGROUP BY length(file.tags) > 0 AS projektove",
        );
        assert_eq!(out.error, None, "{out:?}");
        let (headers, rows) = table(&out);
        assert_eq!(headers, ["projektove", "Počet"]);
        assert_eq!(rows, [["ne", "1"], ["ano", "2"]]);

        // Více odkazů v buňce zůstane oddělených čárkou.
        let out = run_language(
            "dataview",
            "TABLE rows.file.link AS \"Poznámky\" GROUP BY file.folder",
        );
        let (_, rows) = table(&out);
        assert_eq!(rows, [["Projekty", "A, B"], ["—", "C"]]);

        // FLATTEN: řádek pro každý tag, další klauzule vidí jednotlivou hodnotu.
        let out = run_language(
            "dataview",
            "LIST WITHOUT ID file.name + \": \" + file.tags FROM #projekt FLATTEN file.tags SORT file.tags",
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(
            list_items(&out),
            [
                "A: projekt",
                "B: projekt",
                "A: stav/hotovo",
                "B: stav/rozpracováno"
            ]
        );
        let out = run_language(
            "dataview",
            "LIST WITHOUT ID t FROM #projekt FLATTEN file.tags AS t WHERE startswith(t, \"stav/\")",
        );
        assert_eq!(list_items(&out), ["stav/hotovo", "stav/rozpracováno"]);

        // Kroky po GROUP BY běží nad skupinami; prázdný klíč je poslední.
        let out = run_language(
            "dataview",
            "LIST rows.file.name GROUP BY stav WHERE length(rows) = 1 LIMIT 2",
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(list_items(&out), ["běží – B", "hotovo – A"]);
    }

    /// Bloky `dataview` a `dataviewjs` z fixtury vaultu z Obsidianu se přeloží a spustí.
    #[test]
    fn dataview_blocks_of_the_fixture_vault_run() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/vault/Obsidian/Kompatibilita.md"
        );
        let text = std::fs::read_to_string(path).expect("fixture");
        let mut blocks: Vec<(String, String)> = Vec::new();
        let mut current: Option<(String, String)> = None;
        for line in text.lines() {
            match (&mut current, line) {
                (None, "```dataview" | "```dataviewjs") => {
                    current = Some((line[3..].to_owned(), String::new()));
                }
                (Some(_), "```") => blocks.extend(current.take()),
                (Some((_, body)), l) => {
                    body.push_str(l);
                    body.push('\n');
                }
                (None, _) => {}
            }
        }
        let languages: Vec<&str> = blocks.iter().map(|(l, _)| l.as_str()).collect();
        let expected = [
            "dataview",
            "dataview",
            "dataviewjs",
            "dataview",
            "dataview",
            "dataview",
        ];
        assert_eq!(languages, expected);
        let mut outputs = Vec::new();
        for (language, source) in &blocks {
            match crate::compile(language, source) {
                Ok(script) => {
                    let out = run(&script);
                    assert_eq!(out.error, None, "{source}: {out:?}");
                    outputs.push(out);
                }
                // Co Samar nemá, ohlásí chybou (blok CALENDAR).
                Err(error) => {
                    assert!(source.starts_with("CALENDAR"), "{source}: {error:?}");
                    assert!(error.message.contains("CALENDAR"), "{error:?}");
                }
            }
        }
        assert_eq!(outputs.len(), 5);
        // TABLE … FROM "Projekty": obě poznámky složky.
        let (headers, rows) = table(&outputs[0]);
        assert_eq!(headers.last().map(String::as_str), Some("Změněno"));
        assert_eq!(rows.len(), 2);
        // dataviewjs: nadpis, seznam a tabulka.
        assert!(outputs[2].nodes.contains(&Node::Header {
            level: 3,
            text: "Projekty".into()
        }));
        assert_eq!(list_items(&outputs[2]), ["A", "B"]);
        let (headers, rows) = table(&outputs[2]);
        assert_eq!(headers, ["Poznámka", "Priorita"]);
        assert_eq!(rows.len(), 2);
        // GROUP BY se jménem skupiny.
        let (headers, rows) = table(&outputs[3]);
        assert_eq!(headers, ["Složka", "Počet", "Poznámky"]);
        assert_eq!(rows, [["Projekty", "2", "A, B"]]);
        // FLATTEN: řádek pro každý tag, seřazeno podle tagu.
        let (headers, rows) = table(&outputs[4]);
        assert_eq!(headers, ["Poznámka", "Tag"]);
        let tags: Vec<String> = rows.iter().map(|row| row.join(": ")).collect();
        let expected = [
            "A: projekt",
            "B: projekt",
            "A: stav/hotovo",
            "B: stav/rozpracováno",
        ];
        assert_eq!(tags, expected);
    }

    #[test]
    fn dataviewjs_runs_over_the_dv_layer() {
        let out = run_language(
            "dataviewjs",
            r##"
const projekty = dv.pages('"Projekty" and #projekt').where(p => p.stav).sort(p => p.file.name, "desc");
dv.header(2, "Projekty");
dv.table(["Projekt", "Stav"], projekty.map(p => [p.file.link, p.stav]));
dv.list(dv.pages("-#projekt").file.name);
dv.el("h3", "Tato poznámka: " + dv.current().file.name);
dv.paragraph(dv.fileLink("Projekty/A.md", false, "Áčko"));
dv.container.createEl("p", { text: "z kontejneru" });
"##,
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(
            out.nodes[0],
            Node::Header {
                level: 2,
                text: "Projekty".into()
            }
        );
        let (headers, rows) = table(&out);
        assert_eq!(headers, ["Projekt", "Stav"]);
        assert_eq!(rows, [["B", "běží"], ["A", "hotovo"]]);
        assert_eq!(list_items(&out), ["C"]);
        assert!(out.nodes.contains(&Node::Header {
            level: 3,
            text: "Tato poznámka: C".into()
        }));
        assert_eq!(texts(&out), ["Áčko", "z kontejneru"]);

        // Funkce, kterou Samar nemá, skončí srozumitelnou chybou.
        let out = run_language("dataviewjs", "dv.taskList(dv.pages().file.tasks);");
        let error = out.error.expect("chyba");
        assert!(error.message.contains("dv.taskList"), "{error:?}");
        assert!(error.message.contains("nepodporuje"), "{error:?}");
        // Neznámý zdroj dv.pages.
        let out = run_language("dataviewjs", "dv.pages('[[C]]');");
        assert!(out.error.unwrap().message.contains("zdroj"));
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
        // Nekonečná smyčka se přeruší vždy (limit běží až od spuštění bloku, ne od přípravy
        // prostředí), takže výsledek nezávisí na vytížení stroje.
        let error = out.error.unwrap();
        assert_eq!(error.message, "skript běžel déle než 50 ms");
        assert_eq!(error.line, None);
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
