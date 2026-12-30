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

/// Skupina modulů: stránka v Nastavení, na které se modul zapíná a nastavuje. Každý modul patří
/// právě do jedné.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModuleGroup {
    Tasks,
    Notes,
    Writing,
    Panels,
    Blocks,
    Documents,
    Connections,
}

impl ModuleGroup {
    /// Všechny skupiny v pořadí zobrazení.
    pub const ALL: [Self; 7] = [
        Self::Tasks,
        Self::Notes,
        Self::Writing,
        Self::Panels,
        Self::Blocks,
        Self::Documents,
        Self::Connections,
    ];

    /// Id skupiny; předpona ho odlišuje od id modulů a oddílů Nastavení.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Tasks => "group-tasks",
            Self::Notes => "group-notes",
            Self::Writing => "group-writing",
            Self::Panels => "group-panels",
            Self::Blocks => "group-blocks",
            Self::Documents => "group-documents",
            Self::Connections => "group-connections",
        }
    }

    /// Název skupiny pro uživatele.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tasks => "Úkoly a čas",
            Self::Notes => "Poznámky a šablony",
            Self::Writing => "Psaní a úpravy",
            Self::Panels => "Lišty a panely",
            Self::Blocks => "Bloky a skripty",
            Self::Documents => "Kresby a dokumenty",
            Self::Connections => "Propojení a přenos",
        }
    }

    /// Skupina podle id.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.id() == id)
    }
}

/// Popis modulu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manifest {
    pub id: &'static str,
    /// Skupina v Nastavení.
    pub group: ModuleGroup,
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

/// Id vestavěných modulů: klíče v `[modules]` v `config.toml` (ADR 0009). Sdílí je desktop
/// (`samar-app`) i Android (`samar-ffi`).
pub mod ids {
    pub const WORD_COUNT: &str = "word-count";
    pub const TASKS: &str = "tasks";
    pub const TASK_VIEWS: &str = "task-views";
    pub const TIME: &str = "time";
    pub const KANBAN: &str = "kanban";
    pub const TOC: &str = "toc";
    pub const MATH: &str = "math";
    pub const MERMAID: &str = "mermaid";
    pub const COLUMNS: &str = "columns";
    pub const TIMELINE: &str = "timeline";
    pub const STATBLOCK: &str = "statblock";
    pub const MAP: &str = "map";
    pub const SYNC: &str = "sync";
    pub const CALDAV: &str = "caldav";
    pub const AGENT: &str = "agent";
    pub const JIRA: &str = "jira";
    pub const MEDIA_IMPORT: &str = "media-import";
    pub const CANVAS: &str = "canvas";
    pub const EXCALIDRAW: &str = "excalidraw";
    pub const DRAWIO: &str = "drawio";
    pub const READER: &str = "reader";
    pub const GRAPH: &str = "graph";
    pub const OUTLINE: &str = "outline";
    pub const PROPERTIES: &str = "properties";
    pub const TAGS: &str = "tags";
    pub const TABLES: &str = "tables";
    pub const HIGHLIGHTR: &str = "highlightr";
    pub const TOOLBAR: &str = "toolbar";
    pub const EDIT_TOOLBAR: &str = "edit-toolbar";
    pub const SELECTION_TOOLBAR: &str = "selection-toolbar";
    pub const NOTE_TOOLBAR: &str = "note-toolbar";
    pub const EMOJI: &str = "emoji";
    pub const LINK_PREVIEW: &str = "link-preview";
    pub const FOLDER_NOTES: &str = "folder-notes";
    pub const TEMPLATES: &str = "templates";
    pub const DAILY_NOTES: &str = "daily-notes";
    pub const CALENDAR: &str = "calendar";
    pub const LINTER: &str = "linter";
    pub const HISTORY: &str = "history";
    pub const META_EDIT: &str = "meta-edit";
    pub const NOTE_COMPOSER: &str = "note-composer";
    pub const IMPORTER: &str = "importer";
    pub const SCRIPTS: &str = "scripts";
    pub const DECLARATIVE: &str = "declarative";
    pub const EXTENSIONS: &str = "extensions";
    pub const ZOOM: &str = "zoom";
    pub const FOLDING: &str = "folding";
    pub const SPELLCHECK: &str = "spellcheck";
    pub const EXPORT: &str = "export";
}

/// Manifest vestavěného modulu (ve výchozím stavu zapnutý).
const fn builtin(
    id: &'static str,
    group: ModuleGroup,
    name: &'static str,
    description: &'static str,
    depends: &'static [&'static str],
) -> Manifest {
    Manifest {
        id,
        group,
        name,
        description,
        depends,
        default_enabled: true,
    }
}

/// Všechny vestavěné moduly v pořadí, v jakém je ukazuje Nastavení: id, název, popis
/// a závislosti. Desktop k manifestům přidává registraci (příkazy, panely, bloky, Cargo feature
/// pro vynechání při kompilaci), Android je jen zapíná a vypíná (`samar-ffi`).
pub const BUILTIN: [Manifest; 49] = [
    builtin(
        ids::WORD_COUNT,
        ModuleGroup::Panels,
        "Počet slov",
        "Počet slov a znaků poznámky (nebo výběru) ve stavovém řádku.",
        &[],
    ),
    builtin(
        ids::TASKS,
        ModuleGroup::Tasks,
        "Úkoly",
        "Stavy, opakování, dialog úkolu, odložení, priorita a blok tasks s dotazem. Vlastní stavy se zakládají mezi volbami modulu.",
        &[],
    ),
    builtin(
        ids::TASK_VIEWS,
        ModuleGroup::Tasks,
        "Pohledy na úkoly",
        "Tab Úkoly: seznam, kanban, měsíc a agenda úkolů celého vaultu.",
        &[ids::TASKS],
    ),
    builtin(
        ids::TIME,
        ModuleGroup::Tasks,
        "Čas",
        "Pomodoro a měření času u úkolů se souhrny za den a týden.",
        &[ids::TASKS, ids::TASK_VIEWS],
    ),
    builtin(
        ids::KANBAN,
        ModuleGroup::Tasks,
        "Nástěnka Kanban",
        "Poznámka s kanban-plugin ve frontmatteru se ukáže jako nástěnka.",
        &[],
    ),
    builtin(
        ids::TOC,
        ModuleGroup::Blocks,
        "Obsah",
        "Blok toc s obsahem poznámky.",
        &[],
    ),
    builtin(
        ids::MATH,
        ModuleGroup::Blocks,
        "Matematika",
        "Vzorce `$…$` a `$$…$$` se vysází (LaTeX přes RaTeX) a vykreslí na místě.",
        &[],
    ),
    builtin(
        ids::MERMAID,
        ModuleGroup::Blocks,
        "Mermaid",
        "Diagramy ` ```mermaid ` se vykreslí nativně (flowchart, sequence, class, ER, C4, architecture, state, pie, gantt, timeline, mindmap).",
        &[],
    ),
    builtin(
        ids::COLUMNS,
        ModuleGroup::Blocks,
        "Sloupce",
        "Blok ` ```columns ` rozloží obsah do sloupců vedle sebe (oddělovač `---`).",
        &[],
    ),
    builtin(
        ids::TIMELINE,
        ModuleGroup::Blocks,
        "Časová osa",
        "Blok ` ```timeline ` vykreslí osu událostí (`- [2004-02-04] Událost`).",
        &[],
    ),
    builtin(
        ids::STATBLOCK,
        ModuleGroup::Blocks,
        "Statblock",
        "Blok ` ```statblock ` vykreslí kartu příšery z YAML (D&D 5e a další systémy).",
        &[],
    ),
    builtin(
        ids::MAP,
        ModuleGroup::Blocks,
        "Mapa",
        "Blok ` ```map `: mapa poznámek se souřadnicemi (OpenStreetMap) a mapy s vlastním obrázkem jako podkladem.",
        &[ids::SCRIPTS],
    ),
    builtin(
        ids::SYNC,
        ModuleGroup::Connections,
        "Synchronizace",
        "Synchronizace vaultu přes WebDAV: podle hashů a časů, slučování změn, kopie při konfliktu, běh na pozadí a volitelné šifrování. Připojení k serveru se ukládá mimo vault.",
        &[],
    ),
    builtin(
        ids::CALDAV,
        ModuleGroup::Connections,
        "Úkoly v kalendáři (CalDAV)",
        "Úkoly s termínem se posílají do kalendářové služby přes CalDAV a změny z ní se vracejí do poznámek.",
        &[ids::TASKS],
    ),
    builtin(
        ids::AGENT,
        ModuleGroup::Connections,
        "AI agent",
        "Panel s AI agentem (Claude Code, Codex, OpenCode) s vaultem jako pracovním adresářem a úprava výběru agentem. Spouští program z globálního nastavení.",
        &[],
    ),
    builtin(
        ids::JIRA,
        ModuleGroup::Connections,
        "Jira",
        "Blok ` ```jira `: stav úkolu (key) nebo výsledek dotazu JQL z Jira Cloud. Vyžaduje přihlášení v globálním nastavení.",
        &[ids::SCRIPTS],
    ),
    builtin(
        ids::MEDIA_IMPORT,
        ModuleGroup::Connections,
        "Import médií",
        "Tab Média: hledání filmů, seriálů, hudby a her ve veřejných službách a vytvoření poznámky. Vyžaduje povolení sítě v globálním nastavení.",
        &[],
    ),
    builtin(
        ids::CANVAS,
        ModuleGroup::Documents,
        "Plátno",
        "Soubory .canvas (JSON Canvas, formát Obsidianu): nekonečné plátno s kartami poznámek, textu a odkazů, šipkami a skupinami.",
        &[],
    ),
    builtin(
        ids::EXCALIDRAW,
        ModuleGroup::Documents,
        "Excalidraw",
        "Čtení a kreslení souborů .excalidraw a .excalidraw.md (včetně stlačených kreseb pluginu Excalidraw).",
        &[],
    ),
    builtin(
        ids::DRAWIO,
        ModuleGroup::Documents,
        "draw.io",
        "Zobrazení a úprava diagramů .drawio a .drawio.svg.",
        &[],
    ),
    builtin(
        ids::READER,
        ModuleGroup::Documents,
        "Čtečka",
        "Čtení PDF a EPUB s anotacemi uloženými v Markdownu vedle dokumentu.",
        &[],
    ),
    builtin(
        ids::GRAPH,
        ModuleGroup::Documents,
        "Graf",
        "Tab Graf: globální a lokální graf odkazů (filtry, barvy podle tagu nebo složky, rozbalování sousedů) a radar poznámek podle témat a priority.",
        &[],
    ),
    builtin(
        ids::OUTLINE,
        ModuleGroup::Panels,
        "Osnova",
        "Záložka Osnova v pravém panelu: nadpisy poznámky.",
        &[],
    ),
    builtin(
        ids::PROPERTIES,
        ModuleGroup::Panels,
        "Vlastnosti",
        "Záložka Vlastnosti: editor frontmatteru s typy.",
        &[],
    ),
    builtin(
        ids::TAGS,
        ModuleGroup::Panels,
        "Tagy",
        "Záložka Tagy: strom tagů, poznámky tagu, přejmenování a sloučení tagů.",
        &[],
    ),
    builtin(
        ids::TABLES,
        ModuleGroup::Writing,
        "Tabulky",
        "Příkazy tabulek (Advanced Tables): řádky, sloupce, zarovnání, vzorce.",
        &[],
    ),
    builtin(
        ids::HIGHLIGHTR,
        ModuleGroup::Writing,
        "Barevné zvýraznění",
        "Zvýraznění a barva textu výběru (Highlightr), Ctrl+Alt+1–4.",
        &[],
    ),
    builtin(
        ids::TOOLBAR,
        ModuleGroup::Panels,
        "Lišta nástrojů",
        "Ovládání na konci lišty tabů: režim editoru, rozdělení a pravý panel.",
        &[],
    ),
    builtin(
        ids::EDIT_TOOLBAR,
        ModuleGroup::Panels,
        "Editační lišta",
        "Lišta pod taby (na dotykovém zařízení dole): vrátit, znovu, tučně, kurzíva, \
                     nadpis, odrážka, úkol, odkaz, kód a tabulka (na dotyku i schránka).",
        &[],
    ),
    builtin(
        ids::SELECTION_TOOLBAR,
        ModuleGroup::Panels,
        "Lišta nad výběrem",
        "Plovoucí formátovací lišta nad vybraným textem.",
        &[],
    ),
    builtin(
        ids::NOTE_TOOLBAR,
        ModuleGroup::Panels,
        "Lišta poznámky",
        "Lišta tlačítek nad editorem. Tlačítka se zakládají mezi volbami modulu.",
        &[],
    ),
    builtin(
        ids::EMOJI,
        ModuleGroup::Writing,
        "Emoji",
        "Doplňování emoji po dvojtečce a výběr emoji.",
        &[],
    ),
    builtin(
        ids::LINK_PREVIEW,
        ModuleGroup::Panels,
        "Náhled odkazu",
        "Náhled obsahu odkazu po najetí myší.",
        &[],
    ),
    builtin(
        ids::FOLDER_NOTES,
        ModuleGroup::Notes,
        "Poznámky složek",
        "Klik na složku otevře její poznámku (Folder Note).",
        &[],
    ),
    builtin(
        ids::TEMPLATES,
        ModuleGroup::Notes,
        "Šablony",
        "Šablony v .samar/templates: proměnné, otázky, JS. Šablona podle složky se nastavuje mezi volbami modulu.",
        &[],
    ),
    builtin(
        ids::DAILY_NOTES,
        ModuleGroup::Notes,
        "Denní poznámky",
        "Denní, týdenní a měsíční poznámky: cesta s datem a šablona.",
        &[],
    ),
    builtin(
        ids::CALENDAR,
        ModuleGroup::Notes,
        "Kalendář",
        "Záložka Kalendář v pravém panelu: denní, týdenní a měsíční poznámky.",
        &[ids::DAILY_NOTES],
    ),
    builtin(
        ids::LINTER,
        ModuleGroup::Writing,
        "Linter",
        "Pravidla formátování podle markdownlint, úprava při uložení (Ctrl+S).",
        &[],
    ),
    builtin(
        ids::HISTORY,
        ModuleGroup::Notes,
        "Historie verzí",
        "Lokální verze poznámek v .samar/history a jejich obnovení (File recovery).",
        &[],
    ),
    builtin(
        ids::META_EDIT,
        ModuleGroup::Writing,
        "Úprava vlastností",
        "Rychlá a hromadná změna frontmatteru (MetaEdit).",
        &[],
    ),
    builtin(
        ids::NOTE_COMPOSER,
        ModuleGroup::Notes,
        "Slučování a rozdělení poznámek",
        "Sloučit poznámky, extrahovat výběr, rozdělit poznámku (Note composer).",
        &[],
    ),
    builtin(
        ids::IMPORTER,
        ModuleGroup::Connections,
        "Import JSON/CSV",
        "Záznamy z JSON nebo CSV jako poznámky podle šablony.",
        &[],
    ),
    builtin(
        ids::SCRIPTS,
        ModuleGroup::Blocks,
        "Skripty",
        "Bloky samar-js: JavaScript (QuickJS) nad poznámkami a úkoly vaultu.",
        &[],
    ),
    builtin(
        ids::DECLARATIVE,
        ModuleGroup::Blocks,
        "Deklarativní bloky",
        "Bloky query, base, progress, heatmap a button bez psaní JS; čte i bloky dataview a dataviewjs z Obsidianu.",
        &[ids::SCRIPTS],
    ),
    builtin(
        ids::EXTENSIONS,
        ModuleGroup::Blocks,
        "Rozšíření",
        "Wasm rozšíření z .samar/extensions: vlastní bloky. Oprávnění se nastavují mezi volbami modulu.",
        &[ids::SCRIPTS],
    ),
    builtin(
        ids::ZOOM,
        ModuleGroup::Writing,
        "Zoom textu",
        "Velikost písma editoru: Ctrl+kolečko, Ctrl+=, Ctrl+- a Ctrl+0.",
        &[],
    ),
    builtin(
        ids::FOLDING,
        ModuleGroup::Writing,
        "Skládání",
        "Sbalení nadpisu s jeho sekcí a položky seznamu s vnořenými položkami.",
        &[],
    ),
    builtin(
        ids::SPELLCHECK,
        ModuleGroup::Writing,
        "Kontrola pravopisu",
        "Podtržení neznámých slov a návrhy v kontextovém menu (přibalená čeština a angličtina).",
        &[],
    ),
    builtin(
        ids::EXPORT,
        ModuleGroup::Connections,
        "Export a tisk",
        "Export poznámky do PDF a HTML, kopírování jako HTML a tisk přes PDF.",
        &[],
    ),
];

/// Manifest vestavěného modulu podle id.
pub fn builtin_manifest(id: &str) -> Option<&'static Manifest> {
    BUILTIN.iter().find(|manifest| manifest.id == id)
}

/// Registr všech vestavěných modulů bez registrací (jen manifesty), pro zapínání a vypínání
/// mimo desktop (Android). Stav podle konfigurace nastaví [`Registry::configure`].
pub fn manifest_registry() -> Registry {
    Registry::new(
        BUILTIN
            .iter()
            .map(|manifest| {
                Box::new(Builtin {
                    manifest: *manifest,
                    register: |_| {},
                }) as Box<dyn Module>
            })
            .collect(),
    )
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
                group: ModuleGroup::Tasks,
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

    #[test]
    fn builtin_manifests_have_unique_ids_and_known_dependencies() {
        let ids: BTreeSet<&str> = BUILTIN.iter().map(|m| m.id).collect();
        assert_eq!(ids.len(), BUILTIN.len());
        for manifest in &BUILTIN {
            for dependency in manifest.depends {
                assert!(ids.contains(dependency), "{} → {dependency}", manifest.id);
            }
            assert!(!manifest.name.is_empty() && !manifest.description.is_empty());
        }
        assert_eq!(
            builtin_manifest(ids::CALENDAR).map(|m| m.depends),
            Some(&[ids::DAILY_NOTES][..])
        );
        assert!(builtin_manifest("neznámý").is_none());
    }

    #[test]
    fn every_module_is_in_one_group_and_no_group_is_empty() {
        // Pole `group` je povinné, takže modul bez skupiny se nepřeloží; tady se hlídá, že
        // skupiny pokrývají všechny moduly a žádná nezůstala prázdná.
        let mut total = 0;
        let mut ids = BTreeSet::new();
        for group in ModuleGroup::ALL {
            let members = BUILTIN.iter().filter(|m| m.group == group).count();
            assert!(members > 0, "skupina {} je prázdná", group.name());
            total += members;
            assert!(ids.insert(group.id()), "id {} je dvakrát", group.id());
            assert_eq!(ModuleGroup::from_id(group.id()), Some(group));
            assert!(
                builtin_manifest(group.id()).is_none(),
                "id skupiny se plete s modulem"
            );
        }
        assert_eq!(total, BUILTIN.len());
        assert_eq!(ModuleGroup::from_id("neznámá"), None);
    }

    #[test]
    fn the_manifest_registry_follows_the_configuration_and_dependencies() {
        let mut registry = manifest_registry();
        let config = BTreeMap::from([(ids::DAILY_NOTES.to_owned(), false)]);
        registry.configure(&config);
        assert!(!registry.is_enabled(ids::DAILY_NOTES));
        // Kalendář závisí na denních poznámkách: s vypnutou závislostí zůstane vypnutý.
        assert!(!registry.is_enabled(ids::CALENDAR));
        assert!(registry.is_enabled(ids::TASKS));
        assert_eq!(
            registry.set_enabled(ids::CALENDAR, true, false),
            Toggle::Done(vec![ids::CALENDAR, ids::DAILY_NOTES])
        );
    }
}
