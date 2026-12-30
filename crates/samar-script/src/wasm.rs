//! Host Wasm rozšíření (ADR 0032): komponenty podle WIT `samar:api` (`wit/samar-api.wit`)
//! běží ve wasmtime. Zkompilovaný kód se drží v cache na disku (wasmtime cache), takže další
//! start nekompiluje. Rozšíření nemá přístup k souborům ani k síti; poznámky čte a píše jen přes
//! `host` a jen s oprávněním (`read`, `write`), síť (WASI sockets) dostane jen s `network`.
//! Každé vykreslení má vlastní instanci s omezeným palivem (čas) a pamětí.

use std::path::Path;
use std::sync::Arc;

use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Cache, CacheConfig, Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::Node;

wasmtime::component::bindgen!({
    path: "wit",
    world: "extension",
});

use samar::api::host;

/// Nejvíc paliva na jedno volání (zhruba instrukce; stovky milionů = desetiny sekundy).
const FUEL: u64 = 400_000_000;
/// Nejvíc paměti instance.
const MEMORY: usize = 64 * 1024 * 1024;

/// Co rozšíření smí (`[extensions.název]` v `config.toml`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Permissions {
    pub read: bool,
    pub write: bool,
    pub network: bool,
    /// Oprávnění, která nastavení dává, ale neplatí, protože soubor není schválený.
    pub unapproved: Option<Unapproved>,
}

/// Oprávnění čekající na schválení souboru; uživatel se dozví skutečnou příčinu odmítnutí.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unapproved {
    pub read: bool,
    pub write: bool,
    /// Soubor už schválený byl a od té doby se změnil.
    pub changed: bool,
}

/// Poznámka pro rozšíření.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageData {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub title: String,
    pub tags: Vec<String>,
    pub props: Vec<(String, String)>,
    pub mtime: String,
}

/// Přístup k vaultu pro rozšíření (dává aplikace).
pub trait ExtensionHost: Send + Sync {
    fn pages(&self) -> Vec<PageData>;
    fn read(&self, path: &str) -> Option<String>;
    fn write(&self, path: &str, text: &str) -> Result<(), String>;
}

/// Stav instance: WASI (bez souborů a bez sítě, není-li povolena), vault a limity.
struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    host: Arc<dyn ExtensionHost>,
    permissions: Permissions,
    limits: StoreLimits,
    name: String,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl State {
    fn denied(&self, what: &str) -> String {
        let waiting = self.permissions.unapproved.filter(|waiting| match what {
            "read" => waiting.read,
            _ => waiting.write,
        });
        if let Some(waiting) = waiting {
            return if waiting.changed {
                "Soubor rozšíření se od schválení změnil. Schval ho znovu v Nastavení → Bloky a skripty → Rozšíření."
            } else {
                "Soubor rozšíření ještě není schválený. Schval ho v Nastavení → Bloky a skripty → Rozšíření."
            }
            .to_owned();
        }
        let action = match what {
            "read" => "číst poznámky",
            _ => "měnit poznámky",
        };
        format!(
            "Rozšíření {} nesmí {action}. Povolíš to v Nastavení → Bloky a skripty → Rozšíření.",
            self.name
        )
    }
}

impl host::Host for State {
    fn pages(&mut self) -> Result<Vec<host::Page>, String> {
        if !self.permissions.read {
            return Err(self.denied("read"));
        }
        Ok(self
            .host
            .pages()
            .into_iter()
            .map(|p| host::Page {
                path: p.path,
                name: p.name,
                folder: p.folder,
                title: p.title,
                tags: p.tags,
                props: p.props,
                mtime: p.mtime,
            })
            .collect())
    }

    fn read_note(&mut self, path: String) -> Result<String, String> {
        if !self.permissions.read {
            return Err(self.denied("read"));
        }
        self.host
            .read(&path)
            .ok_or_else(|| format!("Poznámka {path} neexistuje. Zkontroluj její cestu v bloku."))
    }

    fn write_note(&mut self, path: String, text: String) -> Result<(), String> {
        if !self.permissions.write {
            return Err(self.denied("write"));
        }
        self.host.write(&path, &text)
    }

    fn log(&mut self, message: String) {
        // Bez řídicích znaků (escape sekvence terminálu, falešné řádky logu) a nejvýš 500 znaků.
        eprintln!("rozšíření {}: {}", log_safe(&self.name), log_safe(&message));
    }
}

/// Text pro log: bez řídicích znaků (escape sekvence terminálu, falešné řádky logu) a nejvýš
/// 500 znaků. Název rozšíření i text chyby mohou pocházet ze souboru, který napsal někdo jiný.
pub fn log_safe(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(500)
        .collect()
}

/// Technickou příčinu zapíše do logu a vrátí `text`, který uživateli řekne, co s tím.
fn failure(name: &str, detail: &dyn std::fmt::Display, text: String) -> String {
    eprintln!(
        "rozšíření {}: {}",
        log_safe(name),
        log_safe(&detail.to_string())
    );
    text
}

/// Soubor rozšíření nejde přečíst.
pub fn unreadable_file(name: &str) -> String {
    format!("Soubor {name}.wasm nejde přečíst. Zkontroluj, jestli k němu máš přístup.")
}

/// Proč soubor rozšíření nejde načíst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileProblem {
    /// Není to platná komponenta.
    Damaged,
    /// Komponenta je platná, ale s touhle verzí aplikace nejde spustit.
    Incompatible,
}

impl FileProblem {
    /// Věta pro uživatele o souboru rozšíření `name`.
    pub fn message(self, name: &str) -> String {
        match self {
            Self::Damaged => format!("Soubor {name}.wasm je poškozený nebo to není rozšíření."),
            Self::Incompatible => incompatible(name),
        }
    }
}

/// Technickou příčinu zapíše do logu a vrátí `problem`.
fn rejected(name: &str, detail: &wasmtime::Error, problem: FileProblem) -> FileProblem {
    eprintln!(
        "rozšíření {}: {}",
        log_safe(name),
        log_safe(&format!("{detail:#}"))
    );
    problem
}

/// Rozšíření je v pořádku komponenta, ale s touhle verzí aplikace nejde spustit.
fn incompatible(name: &str) -> String {
    format!(
        "Rozšíření {name} nejde spustit, nejspíš je pro jinou verzi Samaru. Zkus jeho jiné vydání."
    )
}

/// Rozšíření při běhu spadlo.
fn crashed(name: &str) -> String {
    format!(
        "Rozšíření {name} při běhu selhalo. Zkontroluj zápis bloku, nebo zkus jiné vydání rozšíření."
    )
}

/// Rozšíření vrátilo něco, co vykreslit nejde.
fn unreadable(name: &str) -> String {
    format!("Rozšíření {name} vrátilo výstup, kterému Samar nerozumí. Zkus jeho jiné vydání.")
}

/// Běh rozšíření v aplikaci nejde připravit.
fn no_engine(detail: &dyn std::fmt::Display) -> String {
    eprintln!("rozšíření: {}", log_safe(&detail.to_string()));
    "Rozšíření teď nejdou spustit. Zkontroluj místo na disku a spusť Samar znovu.".to_owned()
}

/// Načtené rozšíření.
struct Loaded {
    name: String,
    component: Component,
    permissions: Permissions,
    languages: Vec<String>,
}

/// Wasm rozšíření vaultu.
pub struct Extensions {
    engine: Engine,
    linker: Linker<State>,
    loaded: Vec<Loaded>,
}

impl std::fmt::Debug for Extensions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let loaded: Vec<(&str, &[String])> = self
            .loaded
            .iter()
            .map(|l| (l.name.as_str(), l.languages.as_slice()))
            .collect();
        f.debug_struct("Extensions")
            .field("loaded", &loaded)
            .finish_non_exhaustive()
    }
}

/// Pro načtení a dotaz na jazyky stačí prázdný vault.
struct NoVault;

impl ExtensionHost for NoVault {
    fn pages(&self) -> Vec<PageData> {
        Vec::new()
    }
    fn read(&self, _path: &str) -> Option<String> {
        None
    }
    fn write(&self, _path: &str, _text: &str) -> Result<(), String> {
        Err("vault není k dispozici".to_owned())
    }
}

impl Extensions {
    /// Engine s palivem a cache zkompilovaného kódu ve složce `cache_dir`; bez ní se kompiluje
    /// při každém načtení. Cache musí být mimo vault (ve složce uživatele): zkompilovaný kód
    /// z cizí (sdílené, synchronizované) složky by se spustil bez kontroly.
    pub fn new(cache_dir: Option<&Path>) -> Result<Self, String> {
        let mut config = Config::new();
        config.consume_fuel(true);
        if let Some(dir) = cache_dir {
            let mut cache = CacheConfig::new();
            cache.with_directory(dir);
            let cache = Cache::new(cache).map_err(|e| no_engine(&e))?;
            config.cache(Some(cache));
        }
        let engine = Engine::new(&config).map_err(|e| no_engine(&e))?;
        let mut linker = Linker::new(&engine);
        // Nový Rust (std pro wasm32-wasip2) volá `wasi:cli/exit.exit-with-code`; od WASI 0.2.12
        // (wasmtime-wasi 4x) je stabilní a linkuje se vždy, bez zvláštní volby.
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(|e| no_engine(&e))?;
        Extension::add_to_linker::<State, wasmtime::component::HasSelf<State>>(
            &mut linker,
            |state| state,
        )
        .map_err(|e| no_engine(&e))?;
        Ok(Self {
            engine,
            linker,
            loaded: Vec::new(),
        })
    }

    fn store(
        &self,
        name: &str,
        permissions: Permissions,
        host: Arc<dyn ExtensionHost>,
    ) -> Store<State> {
        let mut wasi = WasiCtxBuilder::new();
        if permissions.network {
            wasi.inherit_network().allow_ip_name_lookup(true);
        }
        let mut store = Store::new(
            &self.engine,
            State {
                wasi: wasi.build(),
                table: ResourceTable::new(),
                host,
                permissions,
                limits: StoreLimitsBuilder::new()
                    .memory_size(MEMORY)
                    .memories(4)
                    .instances(16)
                    .tables(16)
                    .table_elements(100_000)
                    .trap_on_grow_failure(true)
                    .build(),
                name: name.to_owned(),
            },
        );
        store.limiter(|state| &mut state.limits);
        // Nové úložiště má palivo nula; nastavení na kladnou hodnotu neselže.
        let _ = store.set_fuel(FUEL);
        store
    }

    /// Načte rozšíření ze souboru `.wasm` (komponenty) a zeptá se ho na jazyky bloků.
    pub fn load(
        &mut self,
        name: &str,
        file: &Path,
        permissions: Permissions,
    ) -> Result<(), String> {
        let bytes = std::fs::read(file).map_err(|e| failure(name, &e, unreadable_file(name)))?;
        self.load_bytes(name, &bytes, permissions)
            .map_err(|problem| problem.message(name))
    }

    /// Je obsah souboru `.wasm` platná komponenta? Ověřuje se stejně jako při načtení
    /// ([`Self::load_bytes`]), rozšíření se ale nespustí.
    pub fn check_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), FileProblem> {
        self.component(name, bytes).map(|_| ())
    }

    fn component(&self, name: &str, bytes: &[u8]) -> Result<Component, FileProblem> {
        Component::from_binary(&self.engine, bytes)
            .map_err(|e| rejected(name, &e, FileProblem::Damaged))
    }

    /// Načte rozšíření z obsahu souboru `.wasm`; oprávnění tak platí přesně pro bajty, jejichž
    /// otisk volající ověřil (soubor se mezitím nedá podměnit).
    pub fn load_bytes(
        &mut self,
        name: &str,
        bytes: &[u8],
        permissions: Permissions,
    ) -> Result<(), FileProblem> {
        let component = self.component(name, bytes)?;
        let mut store = self.store(name, permissions, Arc::new(NoVault));
        let instance = Extension::instantiate(&mut store, &component, &self.linker)
            .map_err(|e| rejected(name, &e, FileProblem::Incompatible))?;
        let languages = instance
            .samar_api_blocks()
            .call_languages(&mut store)
            .map_err(|e| rejected(name, &e, FileProblem::Incompatible))?;
        self.loaded.retain(|l| l.name != name);
        self.loaded.push(Loaded {
            name: name.to_owned(),
            component,
            permissions,
            languages,
        });
        Ok(())
    }

    /// Jazyky bloků všech načtených rozšíření.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.loaded
            .iter()
            .flat_map(|l| l.languages.iter().map(String::as_str))
    }

    /// Vykreslí blok jazyka `language` rozšířením, které ho umí.
    pub fn render(
        &self,
        language: &str,
        source: &str,
        note: &str,
        host: Arc<dyn ExtensionHost>,
    ) -> Result<Vec<Node>, String> {
        let loaded = self
            .loaded
            .iter()
            .find(|l| l.languages.iter().any(|x| x == language))
            .ok_or_else(|| format!("Blok {language} neumí žádné zapnuté rozšíření."))?;
        let name = loaded.name.as_str();
        let mut store = self.store(name, loaded.permissions, host);
        let instance = Extension::instantiate(&mut store, &loaded.component, &self.linker)
            .map_err(|e| failure(name, &format_args!("{e:#}"), incompatible(name)))?;
        let json = instance
            .samar_api_blocks()
            .call_render(&mut store, language, source, note)
            .map_err(|e| {
                let text = if store.get_fuel().is_ok_and(|fuel| fuel == 0) {
                    format!("Rozšíření {name} běželo příliš dlouho. Zkus blok zmenšit.")
                } else {
                    crashed(name)
                };
                failure(name, &format_args!("{e:#}"), text)
            })??;
        let nodes: Vec<serde_json::Value> = serde_json::from_str(&json)
            .map_err(|e| failure(name, &format_args!("JSON: {e}"), unreadable(name)))?;
        nodes
            .into_iter()
            .map(|node| {
                serde_json::from_value(node.clone()).map_err(|e| {
                    failure(name, &format_args!("neznámý uzel: {e}"), unreadable(name))
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn log_text_has_no_control_characters_and_is_capped() {
        let dirty = format!("a\u{1b}[31mb\nc{}", "x".repeat(600));
        let clean = log_safe(&dirty);
        assert!(clean.starts_with("a [31mb c"));
        assert!(!clean.chars().any(char::is_control));
        assert_eq!(clean.chars().count(), 500);
    }

    use super::*;
    use std::sync::Mutex;

    /// Vault pro testy: jedna poznámka a zápis do paměti.
    #[derive(Default)]
    struct TestVault {
        written: Mutex<Vec<(String, String)>>,
    }

    impl ExtensionHost for TestVault {
        fn pages(&self) -> Vec<PageData> {
            Vec::new()
        }
        fn read(&self, path: &str) -> Option<String> {
            (path == "a.md").then(|| "---\ntags: [x]\n---\nslon slon slon žirafa žirafa myš\n```\nkód kód kód kód\n```\n".to_owned())
        }
        fn write(&self, path: &str, text: &str) -> Result<(), String> {
            if let Ok(mut written) = self.written.lock() {
                written.push((path.to_owned(), text.to_owned()));
            }
            Ok(())
        }
    }

    fn example() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/extensions/slova.wasm")
    }

    #[test]
    fn the_example_extension_renders_its_block_with_read_permission() {
        let cache = tempfile::tempdir().unwrap();
        let mut extensions = Extensions::new(Some(cache.path())).unwrap();
        let read = Permissions {
            read: true,
            ..Permissions::default()
        };
        extensions.load("slova", &example(), read).unwrap();
        assert_eq!(extensions.languages().collect::<Vec<_>>(), ["slova"]);
        let nodes = extensions
            .render("slova", "počet: 2", "a.md", Arc::new(TestVault::default()))
            .unwrap();
        assert!(matches!(&nodes[0], Node::Header { text, .. } if text.ends_with("a.md")));
        let Node::Table { rows, .. } = &nodes[1] else {
            panic!("{nodes:?}");
        };
        let cells: Vec<Vec<&str>> = rows
            .iter()
            .map(|r| r.iter().map(|c| c[0].label()).collect())
            .collect();
        assert_eq!(cells, [["slon", "3"], ["žirafa", "2"]]);
        assert!(matches!(&nodes[2], Node::Chart { .. }));
        assert!(
            extensions
                .render("jiný", "", "a.md", Arc::new(TestVault::default()))
                .is_err()
        );
        // Zkompilovaný kód je v cache.
        assert!(std::fs::read_dir(cache.path()).unwrap().next().is_some());
    }

    #[test]
    fn a_broken_file_is_reported_in_plain_words() {
        let mut extensions = Extensions::new(None).unwrap();
        for bytes in [&b"soubor"[..], b"", b"\0asm\x01\0\0\0"] {
            let problem = extensions
                .load_bytes("prehled", bytes, Permissions::default())
                .unwrap_err();
            assert_eq!(
                problem.message("prehled"),
                "Soubor prehled.wasm je poškozený nebo to není rozšíření."
            );
            // Ověření bez spuštění dopadne stejně jako načtení.
            assert_eq!(extensions.check_bytes("prehled", bytes), Err(problem));
        }
        let example = std::fs::read(example()).unwrap();
        assert_eq!(extensions.check_bytes("slova", &example), Ok(()));
        // Prázdná komponenta je platná, ale rozhraní rozšíření nemá.
        assert_eq!(
            extensions.load_bytes("prehled", b"\0asm\x0d\0\x01\0", Permissions::default()),
            Err(FileProblem::Incompatible)
        );
    }

    #[test]
    fn without_permission_reading_is_refused() {
        let mut extensions = Extensions::new(None).unwrap();
        extensions
            .load("slova", &example(), Permissions::default())
            .unwrap();
        let error = extensions
            .render("slova", "", "a.md", Arc::new(TestVault::default()))
            .unwrap_err();
        assert_eq!(
            error,
            "Rozšíření slova nesmí číst poznámky. Povolíš to v Nastavení → Bloky a skripty → Rozšíření."
        );
        // Povolené, ale soubor není ten schválený: hlásí se skutečná příčina.
        for (read, changed, expected) in [
            (true, true, "se od schválení změnil"),
            (true, false, "ještě není schválený"),
            (false, true, "nesmí číst poznámky"),
        ] {
            let permissions = Permissions {
                unapproved: Some(Unapproved {
                    read,
                    changed,
                    ..Unapproved::default()
                }),
                ..Permissions::default()
            };
            extensions.load("slova", &example(), permissions).unwrap();
            let error = extensions
                .render("slova", "", "a.md", Arc::new(TestVault::default()))
                .unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert!(
            extensions
                .load("x", Path::new("/neni.wasm"), Permissions::default())
                .is_err()
        );
    }
}
