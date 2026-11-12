//! Vestavěné vypínatelné moduly (ADR 0009).
//!
//! Každá funkce mimo jádro je modul: [`Manifest`] (id, název, popis, závislosti, výchozí stav)
//! a [`Module::register`], ve kterém modul přes [`ModuleCtx`] popíše, co přidává: příkazy
//! s výchozími zkratkami, panely, jazyky bloků, které vykresluje, a události, na které reaguje.
//! [`Registry`] inicializuje ([`Module::init`]) jen zapnuté moduly a jen jejich registrace
//! platí; aplikace se ho ptá, co je zapnuté (paleta,
//! zkratky, panely, vykreslení bloků). Moduly spolu komunikují jen přes registr a události.
//!
//! Zapnutí je v `config.toml` (`[modules] tasks = false`), jinak platí výchozí stav modulu.
//! Za běhu jde modul zapnout a vypnout bez restartu: zapnutí zapne i moduly, na kterých závisí,
//! vypnutí modulu, na kterém závisí jiné zapnuté, vyžaduje potvrzení a vypne i je.

use std::collections::{BTreeMap, BTreeSet};

/// Popis modulu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manifest {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Moduly, které musí být zapnuté, aby tento fungoval.
    pub depends: &'static [&'static str],
    pub default_enabled: bool,
}

/// Událost, na kterou modul může reagovat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModuleEvent {
    /// Otevření poznámky.
    NoteOpened,
    /// Uložení poznámky.
    NoteSaved,
    /// Změna indexu (synchronizace nebo změna souboru).
    IndexUpdated,
}

/// Příkaz modulu: akce (klíč v `[keys]`), popis v paletě a výchozí zkratka (prázdná = žádná).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub action: &'static str,
    pub label: &'static str,
    pub default_key: &'static str,
}

/// Co modul zaregistroval při inicializaci.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleCtx {
    commands: Vec<CommandSpec>,
    settings: Vec<crate::settings::Setting>,
    panels: Vec<&'static str>,
    blocks: Vec<&'static str>,
    events: Vec<ModuleEvent>,
}

impl ModuleCtx {
    /// Příkaz s akcí `action` (jméno v `[keys]`), popisem a výchozí zkratkou.
    pub fn command(
        &mut self,
        action: &'static str,
        label: &'static str,
        default_key: &'static str,
    ) {
        self.commands.push(CommandSpec {
            action,
            label,
            default_key,
        });
    }

    /// Volba modulu pro okno Nastavení (sekce = id modulu, ADR 0010).
    pub fn setting(&mut self, setting: crate::settings::Setting) {
        self.settings.push(setting);
    }

    /// Panel (např. záložka pravého panelu `outline`).
    pub fn panel(&mut self, id: &'static str) {
        self.panels.push(id);
    }

    /// Typ bloku, který modul vykresluje (jazyk ohrazeného bloku, např. `tasks`).
    pub fn block(&mut self, language: &'static str) {
        self.blocks.push(language);
    }

    /// Reakce na událost.
    pub fn on(&mut self, event: ModuleEvent) {
        self.events.push(event);
    }

    pub fn commands(&self) -> &[CommandSpec] {
        &self.commands
    }
}

/// Modul. Vypnutý se neinicializuje a jeho registrace neplatí.
pub trait Module: std::fmt::Debug + Send {
    fn manifest(&self) -> &Manifest;

    /// Co modul přidává (příkazy, panely, bloky, události). Čistá funkce: registr ji volá
    /// i u vypnutého modulu, aby věděl, komu příkaz nebo panel patří.
    fn register(&self, ctx: &mut ModuleCtx);

    /// Inicializace při zapnutí (volá se jen u zapnutého modulu).
    fn init(&mut self) {}

    /// Úklid při vypnutí za běhu.
    fn shutdown(&mut self) {}
}

/// Vestavěný modul popsaný daty: manifest a funkce, která registruje.
#[derive(Debug, Clone, Copy)]
pub struct Builtin {
    pub manifest: Manifest,
    pub register: fn(&mut ModuleCtx),
}

impl Module for Builtin {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn register(&self, ctx: &mut ModuleCtx) {
        (self.register)(ctx);
    }
}

/// Výsledek pokusu o změnu stavu modulu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Toggle {
    /// Provedeno; seznam všech modulů, které změnily stav (u zapnutí i závislosti).
    Done(Vec<&'static str>),
    /// Vypnutí by vypnulo i tyto zapnuté moduly, které na něm závisí; potvrdit `force`.
    NeedsConfirmation(Vec<&'static str>),
    /// Takový modul neexistuje.
    Unknown,
}

/// Registr modulů: které jsou zapnuté a co zaregistrovaly.
#[derive(Debug, Default)]
pub struct Registry {
    modules: Vec<Box<dyn Module>>,
    /// Registrace všech modulů (i vypnutých), podle id.
    declared: BTreeMap<&'static str, ModuleCtx>,
    /// Zapnuté (inicializované) moduly.
    active: BTreeSet<&'static str>,
}

impl Registry {
    pub fn new(modules: Vec<Box<dyn Module>>) -> Self {
        let declared = modules
            .iter()
            .map(|module| {
                let mut ctx = ModuleCtx::default();
                module.register(&mut ctx);
                (module.manifest().id, ctx)
            })
            .collect();
        Self {
            modules,
            declared,
            active: BTreeSet::new(),
        }
    }

    /// Registrace zapnutých modulů.
    fn active_ctx(&self) -> impl Iterator<Item = &ModuleCtx> {
        self.active.iter().filter_map(|id| self.declared.get(id))
    }

    pub fn manifests(&self) -> impl Iterator<Item = &Manifest> {
        self.modules.iter().map(|m| m.manifest())
    }

    pub fn manifest(&self, id: &str) -> Option<&Manifest> {
        self.manifests().find(|m| m.id == id)
    }

    fn static_id(&self, id: &str) -> Option<&'static str> {
        self.manifest(id).map(|m| m.id)
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.active.contains(id)
    }

    /// Zapne moduly podle konfigurace (`[modules]`), ostatní podle výchozího stavu. Modul
    /// s vypnutou závislostí zůstane vypnutý. Vrací varování (neznámý modul, chybějící
    /// závislost).
    pub fn configure(&mut self, config: &BTreeMap<String, bool>) -> Vec<String> {
        let mut warnings: Vec<String> = config
            .keys()
            .filter(|id| self.manifest(id).is_none())
            .map(|id| format!("Moduly: neznámý modul „{id}“."))
            .collect();
        let mut wanted: BTreeSet<&'static str> = self
            .manifests()
            .filter(|m| config.get(m.id).copied().unwrap_or(m.default_enabled))
            .map(|m| m.id)
            .collect();
        // Moduly bez zapnutých závislostí vypnout (opakovaně, závislosti se řetězí).
        loop {
            let broken: Vec<(&'static str, &'static str)> = wanted
                .iter()
                .filter_map(|id| {
                    let manifest = self.manifest(id)?;
                    manifest
                        .depends
                        .iter()
                        .find(|dep| !wanted.contains(**dep))
                        .map(|dep| (manifest.id, *dep))
                })
                .collect();
            if broken.is_empty() {
                break;
            }
            for (id, dep) in broken {
                wanted.remove(id);
                let name = |id: &str| {
                    self.manifest(id)
                        .map_or(id.to_owned(), |m| m.name.to_owned())
                };
                warnings.push(format!(
                    "Moduly: „{}“ je vypnutý, protože potřebuje vypnutý modul „{}“.",
                    name(id),
                    name(dep)
                ));
            }
        }
        self.apply(&wanted);
        warnings
    }

    /// Inicializuje nově zapnuté a ukončí nově vypnuté moduly.
    fn apply(&mut self, wanted: &BTreeSet<&'static str>) {
        for module in &mut self.modules {
            let id = module.manifest().id;
            match (wanted.contains(id), self.active.contains(id)) {
                (true, false) => {
                    module.init();
                    self.active.insert(id);
                }
                (false, true) => {
                    module.shutdown();
                    self.active.remove(id);
                }
                _ => {}
            }
        }
    }

    /// Zapnuté moduly, které (i nepřímo) závisí na `id`.
    pub fn dependents(&self, id: &str) -> Vec<&'static str> {
        let mut found: Vec<&'static str> = Vec::new();
        let mut queue = vec![id.to_owned()];
        while let Some(current) = queue.pop() {
            for manifest in self.manifests() {
                if manifest.depends.contains(&current.as_str())
                    && self.is_enabled(manifest.id)
                    && !found.contains(&manifest.id)
                {
                    found.push(manifest.id);
                    queue.push(manifest.id.to_owned());
                }
            }
        }
        found
    }

    /// Zapne (i se závislostmi) nebo vypne modul. Vypnutí modulu, na kterém závisí jiné
    /// zapnuté, bez `force` jen vrátí, které by se vyply.
    pub fn set_enabled(&mut self, id: &str, enabled: bool, force: bool) -> Toggle {
        let Some(id) = self.static_id(id) else {
            return Toggle::Unknown;
        };
        let mut wanted: BTreeSet<&'static str> = self.active.clone();
        let before = wanted.clone();
        if enabled {
            let mut queue = vec![id];
            while let Some(current) = queue.pop() {
                if wanted.insert(current)
                    && let Some(manifest) = self.manifest(current)
                {
                    queue.extend(manifest.depends.iter().filter_map(|d| self.static_id(d)));
                }
            }
        } else {
            let dependents = self.dependents(id);
            if !dependents.is_empty() && !force {
                return Toggle::NeedsConfirmation(dependents);
            }
            wanted.remove(id);
            for dependent in dependents {
                wanted.remove(dependent);
            }
        }
        let changed: Vec<&'static str> = before.symmetric_difference(&wanted).copied().collect();
        self.apply(&wanted);
        Toggle::Done(changed)
    }

    /// Modul, který registruje akci `action` (i vypnutý), je-li nějaký.
    pub fn owner_of_action(&self, action: &str) -> Option<&'static str> {
        self.declared
            .iter()
            .find(|(_, ctx)| ctx.commands.iter().any(|c| c.action == action))
            .map(|(id, _)| *id)
    }

    /// Je akce dostupná? Akce jádra (žádný modul ji neregistruje) vždy, akce modulu jen se
    /// zapnutým modulem.
    pub fn action_enabled(&self, action: &str) -> bool {
        self.owner_of_action(action)
            .is_none_or(|owner| self.is_enabled(owner))
    }

    /// Příkazy zapnutých modulů.
    pub fn commands(&self) -> impl Iterator<Item = &CommandSpec> {
        self.active_ctx().flat_map(|ctx| ctx.commands.iter())
    }

    /// Příkazy všech modulů (i vypnutých), např. pro výchozí zkratky.
    pub fn all_commands(&self) -> impl Iterator<Item = &CommandSpec> {
        self.declared.values().flat_map(|ctx| ctx.commands.iter())
    }

    /// Volby zapnutých modulů.
    pub fn settings(&self) -> impl Iterator<Item = &crate::settings::Setting> {
        self.active_ctx().flat_map(|ctx| ctx.settings.iter())
    }

    /// Volby všech modulů (i vypnutých), pro kontrolu hodnot v `config.toml`.
    pub fn all_settings(&self) -> impl Iterator<Item = &crate::settings::Setting> {
        self.declared.values().flat_map(|ctx| ctx.settings.iter())
    }

    /// Je panel zapnutý? Panel, který žádný modul neregistruje, patří jádru.
    pub fn panel_enabled(&self, panel: &str) -> bool {
        let owned = self
            .declared
            .values()
            .any(|ctx| ctx.panels.contains(&panel));
        !owned || self.active_ctx().any(|ctx| ctx.panels.contains(&panel))
    }

    /// Jazyky bloků, které vykreslují zapnuté moduly.
    pub fn blocks(&self) -> BTreeSet<&'static str> {
        self.active_ctx()
            .flat_map(|ctx| ctx.blocks.iter().copied())
            .collect()
    }

    /// Reaguje některý zapnutý modul na událost?
    pub fn wants(&self, id: &str, event: ModuleEvent) -> bool {
        self.is_enabled(id)
            && self
                .declared
                .get(id)
                .is_some_and(|ctx| ctx.events.contains(&event))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin(id: &'static str, depends: &'static [&'static str], on: bool) -> Box<dyn Module> {
        fn register_a(ctx: &mut ModuleCtx) {
            ctx.command("a-run", "A: spustit", "Ctrl+Shift+A");
            ctx.panel("a-panel");
            ctx.block("a");
            ctx.on(ModuleEvent::IndexUpdated);
        }
        fn nothing(_: &mut ModuleCtx) {}
        Box::new(Builtin {
            manifest: Manifest {
                id,
                name: id,
                description: "",
                depends,
                default_enabled: on,
            },
            register: if id == "a" { register_a } else { nothing },
        })
    }

    fn registry() -> Registry {
        Registry::new(vec![
            builtin("a", &[], true),
            builtin("b", &["a"], true),
            builtin("c", &["b"], false),
        ])
    }

    #[test]
    fn configure_uses_defaults_config_and_dependencies() {
        let mut reg = registry();
        assert!(reg.configure(&BTreeMap::new()).is_empty());
        assert!(reg.is_enabled("a") && reg.is_enabled("b") && !reg.is_enabled("c"));
        assert!(reg.blocks().contains("a"));
        assert!(reg.wants("a", ModuleEvent::IndexUpdated));
        assert!(!reg.wants("b", ModuleEvent::IndexUpdated));

        let config = BTreeMap::from([
            ("a".to_owned(), false),
            ("c".to_owned(), true),
            ("x".to_owned(), true),
        ]);
        let warnings = reg.configure(&config);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(!reg.is_enabled("a") && !reg.is_enabled("b") && !reg.is_enabled("c"));
        assert!(reg.blocks().is_empty());
        assert!(!reg.action_enabled("a-run"));
        assert!(reg.action_enabled("core-action"));
        assert!(!reg.panel_enabled("a-panel"));
        assert!(reg.panel_enabled("links"));
    }

    #[test]
    fn toggling_at_runtime_follows_dependencies() {
        let mut reg = registry();
        reg.configure(&BTreeMap::new());
        assert_eq!(reg.set_enabled("c", true, false), Toggle::Done(vec!["c"]));
        assert_eq!(reg.dependents("a"), ["b", "c"]);
        assert_eq!(
            reg.set_enabled("a", false, false),
            Toggle::NeedsConfirmation(vec!["b", "c"])
        );
        assert!(reg.is_enabled("a"));
        assert_eq!(
            reg.set_enabled("a", false, true),
            Toggle::Done(vec!["a", "b", "c"])
        );
        assert_eq!(reg.commands().count(), 0);
        // Zapnutí zapne i závislosti.
        assert_eq!(
            reg.set_enabled("c", true, false),
            Toggle::Done(vec!["a", "b", "c"])
        );
        assert_eq!(
            reg.commands().map(|c| c.action).collect::<Vec<_>>(),
            ["a-run"]
        );
        assert_eq!(reg.owner_of_action("a-run"), Some("a"));
        assert_eq!(reg.set_enabled("zzz", true, false), Toggle::Unknown);
    }
}
