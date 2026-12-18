//! Vestavěné moduly Samaru (ADR 0009): každá funkce mimo jádro (vault, index, editor,
//! navigace, nastavení) má manifest a registraci. Aplikace se registru ptá, co je zapnuté:
//! příkazy a zkratky vypnutého modulu nejsou v paletě ani nefungují, jeho panel se skryje,
//! jeho bloky (`tasks`, `toc`) jsou obyčejný kód a jeho prvky (stavový řádek, lišty, náhledy)
//! se neukazují.
//!
//! Modul jde vynechat i při kompilaci: každý má Cargo feature se stejným jménem (výchozí jsou
//! všechny), `--no-default-features --features tasks,toc` sestaví jen vybrané. Vynechaný modul
//! se v registru vůbec neobjeví.
//!
//! **Vzor pro nový modul** je `word-count`: manifest v [`builtin`], registrace (žádné příkazy,
//! jen prvek stavového řádku) a jediná kontrola `self.module_on(WORD_COUNT)` v místě, kde se
//! funkce ukazuje (`app/bars.rs`).

use samar_core::settings::{Kind, Setting, Value};
use samar_core::{Builtin, Manifest, Module, ModuleCtx, ModuleEvent, Period, Registry, Toggle};

use super::Samar;

pub(crate) const WORD_COUNT: &str = "word-count";
pub(crate) const TASKS: &str = "tasks";
pub(crate) const TASK_VIEWS: &str = "task-views";
pub(crate) const TIME: &str = "time";
pub(crate) const KANBAN: &str = "kanban";
pub(crate) const TOC: &str = "toc";
pub(crate) const MATH: &str = "math";
pub(crate) const MERMAID: &str = "mermaid";
pub(crate) const COLUMNS: &str = "columns";
pub(crate) const TIMELINE: &str = "timeline";
pub(crate) const STATBLOCK: &str = "statblock";
pub(crate) const MAP: &str = "map";
pub(crate) const GRAPH: &str = "graph";
pub(crate) const CANVAS: &str = "canvas";
pub(crate) const EXCALIDRAW: &str = "excalidraw";
pub(crate) const DRAWIO: &str = "drawio";
pub(crate) const READER: &str = "reader";
pub(crate) const AGENT: &str = "agent";
pub(crate) const JIRA: &str = "jira";
pub(crate) const MEDIA_IMPORT: &str = "media-import";
pub(crate) const SYNC: &str = "sync";
pub(crate) const OUTLINE: &str = "outline";
pub(crate) const PROPERTIES: &str = "properties";
pub(crate) const TAGS: &str = "tags";
pub(crate) const TABLES: &str = "tables";
pub(crate) const HIGHLIGHTR: &str = "highlightr";
pub(crate) const SELECTION_TOOLBAR: &str = "selection-toolbar";
pub(crate) const TOOLBAR: &str = "toolbar";
pub(crate) const EDIT_TOOLBAR: &str = "edit-toolbar";
pub(crate) const NOTE_TOOLBAR: &str = "note-toolbar";
pub(crate) const EMOJI: &str = "emoji";
pub(crate) const LINK_PREVIEW: &str = "link-preview";
pub(crate) const FOLDER_NOTES: &str = "folder-notes";
pub(crate) const TEMPLATES: &str = "templates";
pub(crate) const DAILY_NOTES: &str = "daily-notes";
pub(crate) const CALENDAR: &str = "calendar";
pub(crate) const LINTER: &str = "linter";
pub(crate) const HISTORY: &str = "history";
pub(crate) const META_EDIT: &str = "meta-edit";
pub(crate) const NOTE_COMPOSER: &str = "note-composer";
pub(crate) const IMPORTER: &str = "importer";
pub(crate) const SCRIPTS: &str = "scripts";
pub(crate) const DECLARATIVE: &str = "declarative";
pub(crate) const EXTENSIONS: &str = "extensions";
pub(crate) const ZOOM: &str = "zoom";
pub(crate) const FOLDING: &str = "folding";
pub(crate) const SPELLCHECK: &str = "spellcheck";
pub(crate) const EXPORT: &str = "export";

/// Panely pravého panelu, které patří modulům.
pub(crate) const PANEL_OUTLINE: &str = "outline";
pub(crate) const PANEL_PROPERTIES: &str = "properties";
pub(crate) const PANEL_TAGS: &str = "tags";
pub(crate) const PANEL_CALENDAR: &str = "calendar";

const fn manifest(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    depends: &'static [&'static str],
) -> Manifest {
    Manifest {
        id,
        name,
        description,
        depends,
        default_enabled: true,
    }
}

fn word_count(_: &mut ModuleCtx) {}

fn tasks(ctx: &mut ModuleCtx) {
    ctx.command("task-edit", "Úkol: vytvořit nebo upravit", "Ctrl+Shift+T");
    ctx.command("task-toggle", "Úkol: přepnout stav", "Ctrl+L");
    ctx.command("task-postpone-day", "Úkol: odložit o den", "");
    ctx.command("task-postpone-week", "Úkol: odložit o týden", "");
    ctx.command("task-priority-up", "Úkol: zvýšit prioritu", "");
    ctx.command("task-priority-down", "Úkol: snížit prioritu", "");
    ctx.block("tasks");
    ctx.on(ModuleEvent::IndexUpdated);
    ctx.setting(Setting {
        key: "tasks.done-date",
        section: TASKS,
        label: "Datum dokončení",
        description: "Při dokončení úkolu doplnit ✅ s dnešním datem.",
        kind: Kind::Bool,
        default: Value::Bool(true),
    });
    ctx.setting(Setting {
        key: "tasks.cancelled-date",
        section: TASKS,
        label: "Datum zrušení",
        description: "Při zrušení úkolu doplnit ❌ s dnešním datem.",
        kind: Kind::Bool,
        default: Value::Bool(true),
    });
    ctx.setting(Setting {
        key: "tasks.recurrence-position",
        section: TASKS,
        label: "Nová instance opakovaného úkolu",
        description: "Kam vložit novou instanci po dokončení opakovaného úkolu.",
        kind: Kind::Choice(&[("above", "Nad dokončený"), ("below", "Pod dokončený")]),
        default: Value::Text("above".to_owned()),
    });
}

fn task_views(ctx: &mut ModuleCtx) {
    ctx.command(
        "tasks-view",
        "Úkoly: seznam, kanban, kalendář a agenda",
        "Ctrl+Shift+U",
    );
}

fn time(ctx: &mut ModuleCtx) {
    ctx.command("time-view", "Čas: Pomodoro a měření času", "");
    ctx.command("task-track", "Úkol: měřit čas (spustit nebo zastavit)", "");
    for (key, label, description, max, default) in [
        (
            "pomodoro.work",
            "Práce (min)",
            "Délka pracovní fáze Pomodora.",
            240,
            25,
        ),
        (
            "pomodoro.short-break",
            "Krátká přestávka (min)",
            "Délka krátké přestávky.",
            240,
            5,
        ),
        (
            "pomodoro.long-break",
            "Dlouhá přestávka (min)",
            "Délka dlouhé přestávky.",
            240,
            15,
        ),
        (
            "pomodoro.long-break-every",
            "Dlouhá přestávka po",
            "Po kolika pomodorech přijde dlouhá přestávka.",
            20,
            4,
        ),
    ] {
        ctx.setting(Setting {
            key,
            section: TIME,
            label,
            description,
            kind: Kind::Int { min: 1, max },
            default: Value::Int(default),
        });
    }
}

fn kanban(_: &mut ModuleCtx) {}

fn toc(ctx: &mut ModuleCtx) {
    ctx.block("toc");
}

fn math(ctx: &mut ModuleCtx) {
    ctx.block("math");
}

fn mermaid(ctx: &mut ModuleCtx) {
    ctx.block("mermaid");
    ctx.command(
        "mermaid-export-svg",
        "Mermaid: exportovat diagram pod kurzorem do SVG…",
        "",
    );
    ctx.command(
        "mermaid-export-png",
        "Mermaid: exportovat diagram pod kurzorem do PNG…",
        "",
    );
}

fn columns(ctx: &mut ModuleCtx) {
    ctx.block("columns");
}

fn timeline(ctx: &mut ModuleCtx) {
    ctx.block("timeline");
}

fn statblock(ctx: &mut ModuleCtx) {
    ctx.block("statblock");
}

/// Volba stahování dlaždic OpenStreetMap (výchozí vypnuto, ADR 0035).
pub(crate) fn map_network_setting() -> Setting {
    Setting {
        key: "map.network",
        section: MAP,
        label: "Stahovat dlaždice z OpenStreetMap",
        description: "Povolí připojení k tile.openstreetmap.org; dlaždice se ukládají do cache. Platí jen v globálním nastavení, ne v config.toml vaultu. Vypnuto: ukazují se jen už stažené dlaždice.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

/// Volby grafu; pořadí odpovídá čtení v `graph::load_graph_options`.
pub(crate) fn graph_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "graph.group-by",
            section: GRAPH,
            label: "Barvy uzlů podle",
            description: "Podle čeho se barví uzly grafu: tag, složka, nebo nic.",
            kind: Kind::Choice(&[("tag", "Tag"), ("folder", "Složka"), ("none", "Nic")]),
            default: Value::Text("tag".to_owned()),
        },
        Setting {
            key: "graph.orphans",
            section: GRAPH,
            label: "Poznámky bez odkazů",
            description: "Ukázat v globálním grafu i poznámky, které nemají žádný odkaz.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: "graph.labels",
            section: GRAPH,
            label: "Popisky uzlů",
            description: "Psát názvy poznámek k uzlům (při přiblížení).",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "graph.local-depth",
            section: GRAPH,
            label: "Hloubka lokálního grafu",
            description: "Kolik kroků od otevřené poznámky se v lokálním grafu ukáže.",
            kind: Kind::Int { min: 1, max: 6 },
            default: Value::Int(2),
        },
        Setting {
            key: "graph.node-size",
            section: GRAPH,
            label: "Velikost uzlů",
            description: "Základní poloměr uzlu v bodech; uzly s víc odkazy jsou větší.",
            kind: Kind::Int { min: 2, max: 12 },
            default: Value::Int(5),
        },
        Setting {
            key: "graph.radar-topic",
            section: GRAPH,
            label: "Vlastnost s tématem (radar)",
            description: "Vlastnost frontmatteru, podle které se poznámky řadí do výsečí radaru; bez ní se vezme první tag.",
            kind: Kind::Text,
            default: Value::Text("topic".to_owned()),
        },
        Setting {
            key: "graph.radar-priority",
            section: GRAPH,
            label: "Vlastnost s prioritou (radar)",
            description: "Vlastnost s prioritou: 1 až 3, high/medium/low nebo vysoká/střední/nízká. Vyšší priorita je blíž středu.",
            kind: Kind::Text,
            default: Value::Text("priority".to_owned()),
        },
    ]
}

/// Mřížka přichytávání karet plátna.
pub(crate) fn canvas_settings() -> Vec<Setting> {
    vec![snap_setting(
        "canvas.snap",
        CANVAS,
        "Mřížka přichytávání karet",
        20,
    )]
}

pub(crate) fn excalidraw_settings() -> Vec<Setting> {
    vec![snap_setting(
        "excalidraw.snap",
        EXCALIDRAW,
        "Mřížka přichytávání prvků",
        0,
    )]
}

pub(crate) fn drawio_settings() -> Vec<Setting> {
    vec![snap_setting(
        "drawio.snap",
        DRAWIO,
        "Mřížka přichytávání tvarů",
        10,
    )]
}

fn snap_setting(
    key: &'static str,
    section: &'static str,
    label: &'static str,
    default: i64,
) -> Setting {
    Setting {
        key,
        section,
        label,
        description: "Po přesunu se levý horní roh prvku přichytí k mřížce této velikosti (v bodech); 0 přichytávání vypíná.",
        kind: Kind::Int { min: 0, max: 100 },
        default: Value::Int(default),
    }
}

/// Volby čtečky; pořadí odpovídá čtení v `docs::load_doc_options`.
pub(crate) fn reader_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "reader.font-size",
            section: READER,
            label: "Velikost písma EPUBu",
            description: "Velikost textu při čtení knihy EPUB v bodech.",
            kind: Kind::Int { min: 10, max: 40 },
            default: Value::Int(16),
        },
        Setting {
            key: "reader.pdf-invert",
            section: READER,
            label: "Obrátit barvy stránek PDF",
            description: "Světlé stránky PDF se zobrazí tmavě (noční čtení).",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
    ]
}

/// Volby AI agenta; pořadí odpovídá čtení v `integrations`. Příkaz platí jen z globálního nastavení.
pub(crate) fn agent_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "agent.provider",
            section: AGENT,
            label: "Výchozí agent",
            description: "Který program se spustí: Claude Code, Codex, nebo OpenCode. Musí být nainstalovaný a přihlášený.",
            kind: Kind::Choice(&[
                ("claude", "Claude Code"),
                ("codex", "Codex"),
                ("opencode", "OpenCode"),
            ]),
            default: Value::Text("claude".to_owned()),
        },
        Setting {
            key: "agent.command",
            section: AGENT,
            label: "Vlastní příkaz agenta",
            description: "Šablona příkazu s {prompt}, např. claude -p --permission-mode acceptEdits {prompt}. Prázdné = výchozí příkaz agenta. Platí jen v globálním nastavení, ne v config.toml vaultu (spouští program).",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "agent.trust-vault-config",
            section: AGENT,
            label: "Důvěřovat konfiguraci agentů ve vaultu",
            description: "Agent načte nastavení z vaultu (.claude, .codex, .opencode, opencode.json, .mcp.json) a může podle něj spouštět programy. Dokud je vypnuto, agent se ve vaultu s takovou konfigurací nespustí. Platí jen v globálním nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
    ]
}

/// Přihlášení k Jiře; platí jen v globálním nastavení.
pub(crate) fn jira_settings() -> Vec<Setting> {
    let text = |key: &'static str, label: &'static str, description: &'static str| Setting {
        key,
        section: JIRA,
        label,
        description,
        kind: Kind::Text,
        default: Value::Text(String::new()),
    };
    vec![
        text(
            "jira.url",
            "Adresa Jiry",
            "Např. https://firma.atlassian.net. Blok jira se připojí jen k této adrese. Platí jen v globálním nastavení.",
        ),
        text(
            "jira.email",
            "E-mail účtu Jiry",
            "E-mail, ke kterému patří API token. Platí jen v globálním nastavení.",
        ),
        text(
            "jira.token",
            "API token Jiry",
            "Token z id.atlassian.com. Ukládá se jen do globálního config.toml (nikdy do vaultu) a nevypisuje se.",
        ),
    ]
}

/// Povolení sítě pro import médií (výchozí vypnuto, jen globálně).
pub(crate) fn media_settings() -> Vec<Setting> {
    vec![Setting {
        key: "media-import.network",
        section: MEDIA_IMPORT,
        label: "Hledat v internetových službách",
        description: "Povolí dotazy na TVmaze, Wikidata, iTunes Search a Steam při importu médií. Platí jen v globálním nastavení, ne v config.toml vaultu.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }]
}

/// Volby synchronizace; pořadí odpovídá čtení v `sync`. Adresa, přihlášení a šifrování platí jen
/// z globálního nastavení.
pub(crate) fn sync_settings() -> Vec<Setting> {
    let text = |key: &'static str, label: &'static str, description: &'static str| Setting {
        key,
        section: SYNC,
        label,
        description,
        kind: Kind::Text,
        default: Value::Text(String::new()),
    };
    vec![
        text(
            "sync.url",
            "Adresa WebDAV",
            "Složka na serveru, např. https://cloud.example.com/remote.php/dav/files/jan/Vault. Platí jen v globálním nastavení, ne v config.toml vaultu.",
        ),
        text(
            "sync.user",
            "Uživatel",
            "Jméno pro přihlášení k WebDAV. Jen globální nastavení.",
        ),
        text(
            "sync.password",
            "Heslo (u Nextcloudu heslo aplikace)",
            "Uloží se do systémové klíčenky (Secret Service), bez ní do globálního config.toml. Pole se nevypisuje. Jen globální nastavení.",
        ),
        Setting {
            key: "sync.allow-http",
            section: SYNC,
            label: "Povolit nešifrované http://",
            description: "Jen pro server v důvěryhodné síti (např. Tailscale). Heslo i soubory pak jdou bez TLS. Jen globální nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: "sync.encrypt",
            section: SYNC,
            label: "Šifrovat obsah souborů",
            description: "Obsah se před nahráním zašifruje heslem níže (ChaCha20-Poly1305); názvy souborů zůstanou vidět. Všechna zařízení musí mít stejné heslo. Jen globální nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        text(
            "sync.passphrase",
            "Heslo k šifrování (aspoň 8 znaků)",
            "Uloží se do systémové klíčenky, bez ní do globálního config.toml. Při ztrátě hesla nejdou soubory na serveru přečíst. Jen globální nastavení.",
        ),
        Setting {
            key: "sync.interval",
            section: SYNC,
            label: "Automaticky po minutách",
            description: "Jak často se synchronizuje na pozadí; 0 = jen příkazem „Synchronizovat teď“.",
            kind: Kind::Int { min: 0, max: 1440 },
            default: Value::Int(0),
        },
    ]
}

fn sync(ctx: &mut ModuleCtx) {
    ctx.command("sync-now", "Synchronizovat vault (WebDAV) teď", "");
    for setting in sync_settings() {
        ctx.setting(setting);
    }
}

fn agent(ctx: &mut ModuleCtx) {
    ctx.command("agent-view", "AI agent: panel", "");
    ctx.command("ai-rewrite", "AI: upravit výběr agentem…", "");
    for setting in agent_settings() {
        ctx.setting(setting);
    }
}

fn jira(ctx: &mut ModuleCtx) {
    ctx.block("jira");
    ctx.command("jira-refresh", "Jira: obnovit bloky", "");
    for setting in jira_settings() {
        ctx.setting(setting);
    }
}

fn media_import(ctx: &mut ModuleCtx) {
    ctx.command(
        "media-import",
        "Import médií: film, seriál, hudba, hra…",
        "",
    );
    for setting in media_settings() {
        ctx.setting(setting);
    }
}

fn canvas(ctx: &mut ModuleCtx) {
    ctx.command("new-canvas", "Nové plátno", "");
    for setting in canvas_settings() {
        ctx.setting(setting);
    }
}

fn excalidraw(ctx: &mut ModuleCtx) {
    ctx.command("new-excalidraw", "Nová kresba Excalidraw", "");
    for setting in excalidraw_settings() {
        ctx.setting(setting);
    }
}

fn drawio(ctx: &mut ModuleCtx) {
    ctx.command("new-drawio", "Nový diagram draw.io", "");
    for setting in drawio_settings() {
        ctx.setting(setting);
    }
}

fn reader(ctx: &mut ModuleCtx) {
    for setting in reader_settings() {
        ctx.setting(setting);
    }
}

fn graph(ctx: &mut ModuleCtx) {
    ctx.command(
        "graph-view",
        "Graf: odkazy, lokální graf a radar",
        "Ctrl+Shift+G",
    );
    for setting in graph_settings() {
        ctx.setting(setting);
    }
}

/// Volby, které platí jen z globálního nastavení uživatele: spouštějí programy, povolují síť nebo
/// nesou přihlášení a šifrování. Hodnota v `config.toml` vaultu (který může být cizí nebo
/// synchronizovaný) se ignoruje, čtou se přes `Layers::global_value` a Nastavení je zapisuje
/// vždy do globálního souboru (#136, #143, #144).
pub(crate) fn global_only(key: &str) -> bool {
    key.starts_with("sync.")
        || key.starts_with("jira.")
        || matches!(
            key,
            "map.network"
                | "images.network"
                | "media-import.network"
                | "agent.command"
                | "agent.trust-vault-config"
        )
}

fn map(ctx: &mut ModuleCtx) {
    ctx.block("map");
    ctx.setting(map_network_setting());
}

fn outline(ctx: &mut ModuleCtx) {
    ctx.panel(PANEL_OUTLINE);
}

fn properties(ctx: &mut ModuleCtx) {
    ctx.panel(PANEL_PROPERTIES);
}

fn tags(ctx: &mut ModuleCtx) {
    ctx.panel(PANEL_TAGS);
}

fn tables(ctx: &mut ModuleCtx) {
    for (action, label) in [
        ("table-insert", "Tabulka: vložit novou"),
        ("table-format", "Tabulka: zarovnat"),
        ("table-row-above", "Tabulka: přidat řádek nad"),
        ("table-row-below", "Tabulka: přidat řádek pod"),
        ("table-row-delete", "Tabulka: smazat řádek"),
        ("table-row-up", "Tabulka: posunout řádek nahoru"),
        ("table-row-down", "Tabulka: posunout řádek dolů"),
        ("table-column-left", "Tabulka: přidat sloupec vlevo"),
        ("table-column-right", "Tabulka: přidat sloupec vpravo"),
        ("table-column-delete", "Tabulka: smazat sloupec"),
        ("table-column-move-left", "Tabulka: posunout sloupec vlevo"),
        (
            "table-column-move-right",
            "Tabulka: posunout sloupec vpravo",
        ),
        ("table-align-left", "Tabulka: zarovnat sloupec vlevo"),
        ("table-align-center", "Tabulka: zarovnat sloupec na střed"),
        ("table-align-right", "Tabulka: zarovnat sloupec vpravo"),
        ("table-align-none", "Tabulka: zrušit zarovnání sloupce"),
        ("table-formulas", "Tabulka: přepočítat vzorce"),
    ] {
        ctx.command(action, label, "");
    }
}

fn highlightr(ctx: &mut ModuleCtx) {
    ctx.command("highlight-1", "Zvýraznit barvou 1", "Alt+Shift+1");
    ctx.command("highlight-2", "Zvýraznit barvou 2", "Alt+Shift+2");
    ctx.command("highlight-3", "Zvýraznit barvou 3", "Alt+Shift+3");
    ctx.command("highlight-4", "Zvýraznit barvou 4", "Alt+Shift+4");
    ctx.command("highlight-remove", "Odebrat zvýraznění", "Alt+Shift+-");
}

fn selection_toolbar(_: &mut ModuleCtx) {}

/// Modul bez vlastních voleb a příkazů.
fn no_settings(_: &mut ModuleCtx) {}

fn note_toolbar(_: &mut ModuleCtx) {}

fn emoji(ctx: &mut ModuleCtx) {
    ctx.command("insert-emoji", "Vložit emoji…", "Ctrl+Shift+J");
    ctx.setting(Setting {
        key: "formatting.emoji-completion",
        section: EMOJI,
        label: "Doplňovat po dvojtečce",
        description: "Po napsání dvojtečky a části názvu nabídnout emoji (:smile → 😄).",
        kind: Kind::Bool,
        default: Value::Bool(true),
    });
}

fn link_preview(ctx: &mut ModuleCtx) {
    ctx.setting(Setting {
        key: "links.preview-delay",
        section: LINK_PREVIEW,
        label: "Prodleva náhledu (ms)",
        description: "Jak dlouho držet myš nad odkazem, než se ukáže náhled.",
        kind: Kind::Int {
            min: 100,
            max: 5000,
        },
        default: Value::Int(500),
    });
}

fn folder_notes(ctx: &mut ModuleCtx) {
    ctx.setting(Setting {
        key: "folder-notes.location",
        section: FOLDER_NOTES,
        label: "Umístění",
        description: "Poznámka složky uvnitř (Složka/Složka.md) nebo vedle (Složka.md).",
        kind: Kind::Choice(&[("inside", "Uvnitř složky"), ("outside", "Vedle složky")]),
        default: Value::Text("inside".to_owned()),
    });
    ctx.setting(Setting {
        key: "folder-notes.hide",
        section: FOLDER_NOTES,
        label: "Skrýt ve stromu",
        description: "Poznámku složky ve stromu souborů neukazovat.",
        kind: Kind::Bool,
        default: Value::Bool(true),
    });
}

fn templates(ctx: &mut ModuleCtx) {
    ctx.command("template-insert", "Šablona: vložit do poznámky…", "");
    ctx.setting(Setting {
        key: "templates.folder",
        section: TEMPLATES,
        label: "Složka šablon",
        description: "Složka se šablonami od kořene vaultu.",
        kind: Kind::Text,
        default: Value::Text(samar_core::TEMPLATES_FOLDER.to_owned()),
    });
    ctx.setting(Setting {
        key: "templates.default",
        section: TEMPLATES,
        label: "Výchozí šablona",
        description: "Šablona nové poznámky, na kterou neplatí žádné pravidlo [[templates.rule]] (prázdné = žádná).",
        kind: Kind::Text,
        default: Value::Text(String::new()),
    });
}

fn daily_notes(ctx: &mut ModuleCtx) {
    ctx.command("daily-note", "Denní poznámka: dnes", "");
    ctx.command("weekly-note", "Týdenní poznámka: tento týden", "");
    ctx.command("monthly-note", "Měsíční poznámka: tento měsíc", "");
    for (key, label, description) in [
        (
            "daily-notes.folder",
            "Denní: složka",
            "Složka denních poznámek od kořene vaultu (prázdné = kořen).",
        ),
        (
            "daily-notes.format",
            "Denní: formát názvu",
            "Datum ve formátu moment.js, např. YYYY-MM-DD nebo YYYY/MM/YYYY-MM-DD.",
        ),
        (
            "daily-notes.template",
            "Denní: šablona",
            "Šablona nové denní poznámky (prázdné = bez šablony).",
        ),
        (
            "weekly-notes.folder",
            "Týdenní: složka",
            "Složka týdenních poznámek od kořene vaultu (prázdné = kořen).",
        ),
        (
            "weekly-notes.format",
            "Týdenní: formát názvu",
            "Pondělí týdne ve formátu moment.js, např. GGGG-[W]WW.",
        ),
        (
            "weekly-notes.template",
            "Týdenní: šablona",
            "Šablona nové týdenní poznámky (prázdné = bez šablony).",
        ),
        (
            "monthly-notes.folder",
            "Měsíční: složka",
            "Složka měsíčních poznámek od kořene vaultu (prázdné = kořen).",
        ),
        (
            "monthly-notes.format",
            "Měsíční: formát názvu",
            "První den měsíce ve formátu moment.js, např. YYYY-MM.",
        ),
        (
            "monthly-notes.template",
            "Měsíční: šablona",
            "Šablona nové měsíční poznámky (prázdné = bez šablony).",
        ),
    ] {
        let default = match key {
            "daily-notes.format" => Period::Day.default_format(),
            "weekly-notes.format" => Period::Week.default_format(),
            "monthly-notes.format" => Period::Month.default_format(),
            _ => "",
        };
        ctx.setting(Setting {
            key,
            section: DAILY_NOTES,
            label,
            description,
            kind: Kind::Text,
            default: Value::Text(default.to_owned()),
        });
    }
}

fn linter(ctx: &mut ModuleCtx) {
    ctx.command("lint-note", "Linter: upravit poznámku", "");
    for (key, label, description, default) in [
        (
            "linter.on-save",
            "Upravit při uložení",
            "Upravit poznámku pravidly při uložení zkratkou Ctrl+S (automatické ukládání ne).",
            false,
        ),
        (
            "linter.trailing-spaces",
            "Mezery na konci řádků",
            "Odstranit mezery na konci řádků; dvě a víc mezer před dalším řádkem textu jsou zalomení a zkrátí se na dvě. Odsazený kód zůstane.",
            true,
        ),
        (
            "linter.heading-blank-lines",
            "Prázdné řádky u nadpisů",
            "Prázdný řádek před nadpisem a za ním.",
            true,
        ),
        (
            "linter.final-newline",
            "Konec souboru",
            "Soubor končí právě jedním koncem řádku.",
            true,
        ),
    ] {
        ctx.setting(Setting {
            key,
            section: LINTER,
            label,
            description,
            kind: Kind::Bool,
            default: Value::Bool(default),
        });
    }
    ctx.setting(Setting {
        key: "linter.max-blank-lines",
        section: LINTER,
        label: "Nejvíc prázdných řádků",
        description: "Kolik prázdných řádků smí být za sebou (0 = bez omezení).",
        kind: Kind::Int { min: 0, max: 10 },
        default: Value::Int(1),
    });
    ctx.setting(Setting {
        key: "linter.list-marker",
        section: LINTER,
        label: "Značka odrážek",
        description: "Sjednotit značky odrážek seznamu.",
        kind: Kind::Choice(&[("", "Neměnit"), ("-", "-"), ("*", "*"), ("+", "+")]),
        default: Value::Text(String::new()),
    });
    ctx.setting(Setting {
        key: "linter.modified-property",
        section: LINTER,
        label: "Vlastnost s časem úpravy",
        description: "Klíč frontmatteru, do kterého linter zapíše čas úpravy (prázdné = nezapisovat).",
        kind: Kind::Text,
        default: Value::Text(String::new()),
    });
}

fn history(ctx: &mut ModuleCtx) {
    ctx.command("history-restore", "Historie verzí: obnovit…", "");
    ctx.setting(Setting {
        key: "history.interval",
        section: HISTORY,
        label: "Odstup verzí (min)",
        description: "Nejkratší odstup dvou uložených verzí jedné poznámky.",
        kind: Kind::Int { min: 1, max: 1440 },
        default: Value::Int(5),
    });
    ctx.setting(Setting {
        key: "history.keep-days",
        section: HISTORY,
        label: "Držet dní",
        description: "Starší verze se smažou (u existující poznámky zůstane poslední verze vždy, historie smazané poznámky zmizí celá).",
        kind: Kind::Int { min: 1, max: 365 },
        default: Value::Int(7),
    });
    ctx.setting(Setting {
        key: "history.max-mb",
        section: HISTORY,
        label: "Strop velikosti (MiB)",
        description: "Nad ním se mažou nejstarší verze (poslední verze existující poznámky zůstává). 0 = bez stropu. Historie smazaných poznámek zmizí po uplynutí „Držet dní“.",
        kind: Kind::Int { min: 0, max: 100_000 },
        default: Value::Int(200),
    });
}

fn meta_edit(ctx: &mut ModuleCtx) {
    ctx.command("meta-edit", "Vlastnosti: rychlá a hromadná úprava…", "");
}

fn note_composer(ctx: &mut ModuleCtx) {
    ctx.command("note-merge", "Poznámka: sloučit do jiné…", "");
    ctx.command("note-extract", "Poznámka: extrahovat výběr do nové…", "");
    ctx.command(
        "note-split",
        "Poznámka: rozdělit podle nadpisů nebo v místě kurzoru…",
        "",
    );
}

fn importer(ctx: &mut ModuleCtx) {
    ctx.command("import-data", "Import: JSON/CSV do poznámek…", "");
}

fn scripts(ctx: &mut ModuleCtx) {
    ctx.block("samar-js");
    ctx.on(ModuleEvent::IndexUpdated);
}

fn declarative(ctx: &mut ModuleCtx) {
    for language in samar_script::DECLARATIVE {
        ctx.block(language);
    }
}

fn extensions(_: &mut ModuleCtx) {}

fn calendar(ctx: &mut ModuleCtx) {
    ctx.panel(PANEL_CALENDAR);
}

fn zoom(ctx: &mut ModuleCtx) {
    ctx.command("zoom-in", "Zoom: zvětšit text", "Ctrl+=");
    ctx.command("zoom-out", "Zoom: zmenšit text", "Ctrl+-");
    ctx.command("zoom-reset", "Zoom: výchozí velikost", "Ctrl+0");
}

fn export(ctx: &mut ModuleCtx) {
    ctx.command("export-pdf", "Export: poznámka do PDF…", "");
    ctx.command("export-html", "Export: poznámka do HTML…", "");
    ctx.command("copy-html", "Export: kopírovat poznámku jako HTML", "");
    ctx.command("print-note", "Tisk: vytisknout poznámku…", "");
}

fn folding(ctx: &mut ModuleCtx) {
    ctx.command(
        "fold-toggle",
        "Sbalit nebo rozbalit nadpis či položku",
        "Alt+F",
    );
    ctx.command("fold-all", "Sbalit všechny nadpisy", "");
    ctx.command("unfold-all", "Rozbalit vše", "");
}

/// Jazyky kontroly pravopisu.
pub(crate) fn spell_languages_setting() -> Setting {
    Setting {
        key: "spellcheck.languages",
        section: SPELLCHECK,
        label: "Jazyky",
        description: "Slovníky Hunspellu oddělené čárkou (např. cs_CZ, en_US). Slovo je správně, \
                      když ho zná kterýkoli z nich.",
        kind: Kind::Text,
        default: Value::Text("cs_CZ, en_US".to_owned()),
    }
}

fn spellcheck(ctx: &mut ModuleCtx) {
    ctx.setting(spell_languages_setting());
}

/// Vestavěné moduly zakompilované do této binárky (podle Cargo features).
pub(crate) fn builtin() -> Vec<Box<dyn Module>> {
    let all: [(bool, Builtin); 48] = [
        (
            cfg!(feature = "word-count"),
            Builtin {
                manifest: manifest(
                    WORD_COUNT,
                    "Počet slov",
                    "Počet slov a znaků poznámky (nebo výběru) ve stavovém řádku.",
                    &[],
                ),
                register: word_count,
            },
        ),
        (
            cfg!(feature = "tasks"),
            Builtin {
                manifest: manifest(
                    TASKS,
                    "Úkoly",
                    "Stavy, opakování, dialog úkolu, odložení, priorita a blok tasks s dotazem. Vlastní stavy: [[tasks.status]] v config.toml.",
                    &[],
                ),
                register: tasks,
            },
        ),
        (
            cfg!(feature = "task-views"),
            Builtin {
                manifest: manifest(
                    TASK_VIEWS,
                    "Pohledy na úkoly",
                    "Tab Úkoly: seznam, kanban, kalendář a agenda úkolů celého vaultu.",
                    &[TASKS],
                ),
                register: task_views,
            },
        ),
        (
            cfg!(feature = "time"),
            Builtin {
                manifest: manifest(
                    TIME,
                    "Čas",
                    "Pomodoro a měření času u úkolů se souhrny za den a týden.",
                    &[TASKS, TASK_VIEWS],
                ),
                register: time,
            },
        ),
        (
            cfg!(feature = "kanban"),
            Builtin {
                manifest: manifest(
                    KANBAN,
                    "Nástěnka Kanban",
                    "Poznámka s kanban-plugin ve frontmatteru se ukáže jako nástěnka.",
                    &[],
                ),
                register: kanban,
            },
        ),
        (
            cfg!(feature = "toc"),
            Builtin {
                manifest: manifest(TOC, "Obsah", "Blok toc s obsahem poznámky.", &[]),
                register: toc,
            },
        ),
        (
            cfg!(feature = "math"),
            Builtin {
                manifest: manifest(
                    MATH,
                    "Matematika",
                    "Vzorce `$…$` a `$$…$$` se vysází (LaTeX přes typst) a vykreslí na místě.",
                    &[],
                ),
                register: math,
            },
        ),
        (
            cfg!(feature = "mermaid"),
            Builtin {
                manifest: manifest(
                    MERMAID,
                    "Mermaid",
                    "Diagramy ` ```mermaid ` se vykreslí nativně (flowchart, sequence, class, ER, C4, architecture, state, pie, gantt, timeline, mindmap).",
                    &[],
                ),
                register: mermaid,
            },
        ),
        (
            cfg!(feature = "columns"),
            Builtin {
                manifest: manifest(
                    COLUMNS,
                    "Sloupce",
                    "Blok ` ```columns ` rozloží obsah do sloupců vedle sebe (oddělovač `---`).",
                    &[],
                ),
                register: columns,
            },
        ),
        (
            cfg!(feature = "timeline"),
            Builtin {
                manifest: manifest(
                    TIMELINE,
                    "Časová osa",
                    "Blok ` ```timeline ` vykreslí osu událostí (`- [2004-02-04] Událost`).",
                    &[],
                ),
                register: timeline,
            },
        ),
        (
            cfg!(feature = "statblock"),
            Builtin {
                manifest: manifest(
                    STATBLOCK,
                    "Statblock",
                    "Blok ` ```statblock ` vykreslí kartu příšery z YAML (D&D 5e a další systémy).",
                    &[],
                ),
                register: statblock,
            },
        ),
        (
            cfg!(feature = "map"),
            Builtin {
                manifest: manifest(
                    MAP,
                    "Mapa",
                    "Blok ` ```map `: mapa poznámek se souřadnicemi (OpenStreetMap) a mapy s vlastním obrázkem jako podkladem.",
                    &[SCRIPTS],
                ),
                register: map,
            },
        ),
        (
            cfg!(feature = "sync"),
            Builtin {
                manifest: manifest(
                    SYNC,
                    "Synchronizace",
                    "Synchronizace vaultu přes WebDAV (Nextcloud): podle hashů a časů, slučování změn, kopie při konfliktu, běh na pozadí a volitelné šifrování. Vyžaduje nastavení v globálním konfiguračním souboru.",
                    &[],
                ),
                register: sync,
            },
        ),
        (
            cfg!(feature = "agent"),
            Builtin {
                manifest: manifest(
                    AGENT,
                    "AI agent",
                    "Panel s AI agentem (Claude Code, Codex, OpenCode) s vaultem jako pracovním adresářem a úprava výběru agentem. Spouští program z globálního nastavení.",
                    &[],
                ),
                register: agent,
            },
        ),
        (
            cfg!(feature = "jira"),
            Builtin {
                manifest: manifest(
                    JIRA,
                    "Jira",
                    "Blok ` ```jira `: stav úkolu (key) nebo výsledek dotazu JQL z Jira Cloud. Vyžaduje přihlášení v globálním nastavení.",
                    &[SCRIPTS],
                ),
                register: jira,
            },
        ),
        (
            cfg!(feature = "media-import"),
            Builtin {
                manifest: manifest(
                    MEDIA_IMPORT,
                    "Import médií",
                    "Tab Média: hledání filmů, seriálů, hudby a her ve veřejných službách a vytvoření poznámky. Vyžaduje povolení sítě v globálním nastavení.",
                    &[],
                ),
                register: media_import,
            },
        ),
        (
            cfg!(feature = "canvas"),
            Builtin {
                manifest: manifest(
                    CANVAS,
                    "Plátno",
                    "Soubory .canvas (JSON Canvas, formát Obsidianu): nekonečné plátno s kartami poznámek, textu a odkazů, šipkami a skupinami.",
                    &[],
                ),
                register: canvas,
            },
        ),
        (
            cfg!(feature = "excalidraw"),
            Builtin {
                manifest: manifest(
                    EXCALIDRAW,
                    "Excalidraw",
                    "Čtení a kreslení souborů .excalidraw a .excalidraw.md (včetně stlačených kreseb pluginu Excalidraw).",
                    &[],
                ),
                register: excalidraw,
            },
        ),
        (
            cfg!(feature = "drawio"),
            Builtin {
                manifest: manifest(
                    DRAWIO,
                    "draw.io",
                    "Zobrazení a úprava diagramů .drawio a .drawio.svg.",
                    &[],
                ),
                register: drawio,
            },
        ),
        (
            cfg!(feature = "reader"),
            Builtin {
                manifest: manifest(
                    READER,
                    "Čtečka",
                    "Čtení PDF a EPUB s anotacemi uloženými v Markdownu vedle dokumentu.",
                    &[],
                ),
                register: reader,
            },
        ),
        (
            cfg!(feature = "graph"),
            Builtin {
                manifest: manifest(
                    GRAPH,
                    "Graf",
                    "Tab Graf: globální a lokální graf odkazů (filtry, barvy podle tagu nebo složky, rozbalování sousedů) a radar poznámek podle témat a priority.",
                    &[],
                ),
                register: graph,
            },
        ),
        (
            cfg!(feature = "outline"),
            Builtin {
                manifest: manifest(
                    OUTLINE,
                    "Osnova",
                    "Záložka Osnova v pravém panelu: nadpisy poznámky.",
                    &[],
                ),
                register: outline,
            },
        ),
        (
            cfg!(feature = "properties"),
            Builtin {
                manifest: manifest(
                    PROPERTIES,
                    "Vlastnosti",
                    "Záložka Vlastnosti: editor frontmatteru s typy.",
                    &[],
                ),
                register: properties,
            },
        ),
        (
            cfg!(feature = "tags"),
            Builtin {
                manifest: manifest(
                    TAGS,
                    "Tagy",
                    "Záložka Tagy: strom tagů, poznámky tagu, přejmenování a sloučení tagů.",
                    &[],
                ),
                register: tags,
            },
        ),
        (
            cfg!(feature = "tables"),
            Builtin {
                manifest: manifest(
                    TABLES,
                    "Tabulky",
                    "Příkazy tabulek (Advanced Tables): řádky, sloupce, zarovnání, vzorce.",
                    &[],
                ),
                register: tables,
            },
        ),
        (
            cfg!(feature = "highlightr"),
            Builtin {
                manifest: manifest(
                    HIGHLIGHTR,
                    "Barevné zvýraznění",
                    "Zvýraznění a barva textu výběru (Highlightr), Alt+Shift+1–4.",
                    &[],
                ),
                register: highlightr,
            },
        ),
        (
            cfg!(feature = "toolbar"),
            Builtin {
                manifest: manifest(
                    TOOLBAR,
                    "Lišta nástrojů",
                    "Horní lišta: panely, historie, nová poznámka, hledání, příkazy, režim \
                     editoru, rozdělení a nastavení.",
                    &[],
                ),
                register: no_settings,
            },
        ),
        (
            cfg!(feature = "edit-toolbar"),
            Builtin {
                manifest: manifest(
                    EDIT_TOOLBAR,
                    "Editační lišta",
                    "Lišta pod editorem: vrátit, znovu, tučně, kurzíva, nadpis, odrážka, úkol, \
                     odkaz, kód a tabulka (na dotykovém zařízení i schránka).",
                    &[],
                ),
                register: no_settings,
            },
        ),
        (
            cfg!(feature = "selection-toolbar"),
            Builtin {
                manifest: manifest(
                    SELECTION_TOOLBAR,
                    "Lišta nad výběrem",
                    "Plovoucí formátovací lišta nad vybraným textem.",
                    &[],
                ),
                register: selection_toolbar,
            },
        ),
        (
            cfg!(feature = "note-toolbar"),
            Builtin {
                manifest: manifest(
                    NOTE_TOOLBAR,
                    "Lišta poznámky",
                    "Lišta nad editorem z [[toolbar.item]] v config.toml.",
                    &[],
                ),
                register: note_toolbar,
            },
        ),
        (
            cfg!(feature = "emoji"),
            Builtin {
                manifest: manifest(
                    EMOJI,
                    "Emoji",
                    "Doplňování emoji po dvojtečce a výběr emoji.",
                    &[],
                ),
                register: emoji,
            },
        ),
        (
            cfg!(feature = "link-preview"),
            Builtin {
                manifest: manifest(
                    LINK_PREVIEW,
                    "Náhled odkazu",
                    "Náhled obsahu odkazu po najetí myší.",
                    &[],
                ),
                register: link_preview,
            },
        ),
        (
            cfg!(feature = "folder-notes"),
            Builtin {
                manifest: manifest(
                    FOLDER_NOTES,
                    "Poznámky složek",
                    "Klik na složku otevře její poznámku (Folder Note).",
                    &[],
                ),
                register: folder_notes,
            },
        ),
        (
            cfg!(feature = "templates"),
            Builtin {
                manifest: manifest(
                    TEMPLATES,
                    "Šablony",
                    "Šablony v .samar/templates: proměnné, otázky, JS. Šablona podle složky: [[templates.rule]] v config.toml.",
                    &[],
                ),
                register: templates,
            },
        ),
        (
            cfg!(feature = "daily-notes"),
            Builtin {
                manifest: manifest(
                    DAILY_NOTES,
                    "Denní poznámky",
                    "Denní, týdenní a měsíční poznámky: cesta s datem a šablona.",
                    &[],
                ),
                register: daily_notes,
            },
        ),
        (
            cfg!(feature = "calendar"),
            Builtin {
                manifest: manifest(
                    CALENDAR,
                    "Kalendář",
                    "Záložka Kalendář v pravém panelu: denní, týdenní a měsíční poznámky.",
                    &[DAILY_NOTES],
                ),
                register: calendar,
            },
        ),
        (
            cfg!(feature = "linter"),
            Builtin {
                manifest: manifest(
                    LINTER,
                    "Linter",
                    "Pravidla formátování z [linter], úprava při uložení (Ctrl+S).",
                    &[],
                ),
                register: linter,
            },
        ),
        (
            cfg!(feature = "history"),
            Builtin {
                manifest: manifest(
                    HISTORY,
                    "Historie verzí",
                    "Lokální verze poznámek v .samar/history a jejich obnovení (File recovery).",
                    &[],
                ),
                register: history,
            },
        ),
        (
            cfg!(feature = "meta-edit"),
            Builtin {
                manifest: manifest(
                    META_EDIT,
                    "Úprava vlastností",
                    "Rychlá a hromadná změna frontmatteru (MetaEdit).",
                    &[],
                ),
                register: meta_edit,
            },
        ),
        (
            cfg!(feature = "note-composer"),
            Builtin {
                manifest: manifest(
                    NOTE_COMPOSER,
                    "Skládání poznámek",
                    "Sloučit poznámky, extrahovat výběr, rozdělit poznámku (Note composer).",
                    &[],
                ),
                register: note_composer,
            },
        ),
        (
            cfg!(feature = "importer"),
            Builtin {
                manifest: manifest(
                    IMPORTER,
                    "Import JSON/CSV",
                    "Záznamy z JSON nebo CSV jako poznámky podle šablony.",
                    &[],
                ),
                register: importer,
            },
        ),
        (
            cfg!(feature = "scripts"),
            Builtin {
                manifest: manifest(
                    SCRIPTS,
                    "Skripty",
                    "Bloky samar-js: JavaScript (QuickJS) nad poznámkami a úkoly vaultu.",
                    &[],
                ),
                register: scripts,
            },
        ),
        (
            cfg!(feature = "declarative"),
            Builtin {
                manifest: manifest(
                    DECLARATIVE,
                    "Deklarativní bloky",
                    "Bloky query, base, progress, heatmap a button bez psaní JS; čte i bloky dataview a dataviewjs z Obsidianu.",
                    &[SCRIPTS],
                ),
                register: declarative,
            },
        ),
        (
            cfg!(feature = "extensions"),
            Builtin {
                manifest: manifest(
                    EXTENSIONS,
                    "Rozšíření",
                    "Wasm rozšíření z .samar/extensions: vlastní bloky, oprávnění v [extensions].",
                    &[SCRIPTS],
                ),
                register: extensions,
            },
        ),
        (
            cfg!(feature = "zoom"),
            Builtin {
                manifest: manifest(
                    ZOOM,
                    "Zoom textu",
                    "Velikost písma editoru: Ctrl+kolečko, Ctrl+=, Ctrl+- a Ctrl+0.",
                    &[],
                ),
                register: zoom,
            },
        ),
        (
            cfg!(feature = "folding"),
            Builtin {
                manifest: manifest(
                    FOLDING,
                    "Skládání",
                    "Sbalení nadpisu s jeho sekcí a položky seznamu s vnořenými položkami.",
                    &[],
                ),
                register: folding,
            },
        ),
        (
            cfg!(feature = "spellcheck"),
            Builtin {
                manifest: manifest(
                    SPELLCHECK,
                    "Kontrola pravopisu",
                    "Podtržení neznámých slov a návrhy v kontextovém menu (Hunspell v systému).",
                    &[],
                ),
                register: spellcheck,
            },
        ),
        (
            cfg!(feature = "export"),
            Builtin {
                manifest: manifest(
                    EXPORT,
                    "Export a tisk",
                    "Export poznámky do PDF a HTML, kopírování jako HTML a tisk přes PDF.",
                    &[],
                ),
                register: export,
            },
        ),
    ];
    all.into_iter()
        .filter(|(compiled, _)| *compiled)
        .map(|(_, module)| Box::new(module) as Box<dyn Module>)
        .collect()
}

/// Registr se všemi zakompilovanými moduly ve výchozím stavu.
pub(crate) fn registry() -> Registry {
    let mut registry = Registry::new(builtin());
    registry.configure(&std::collections::BTreeMap::new());
    registry
}

/// Příkaz palety pro zapnutí nebo vypnutí modulu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModuleToggle {
    pub id: &'static str,
    pub enable: bool,
}

impl Samar {
    /// Je modul zapnutý (a zakompilovaný)?
    pub(crate) fn module_on(&self, id: &str) -> bool {
        self.modules.is_enabled(id)
    }

    /// Zapne moduly podle `[modules]` otevřeného vaultu.
    pub(super) fn load_modules(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let (config, mut warnings) = workspace.modules();
        warnings.extend(self.modules.configure(&config));
        if !warnings.is_empty() && self.notice.is_none() {
            self.notice = Some(warnings.join(" "));
        }
        self.apply_modules();
    }

    /// Promítne zapnuté moduly do editorů (vykreslované bloky) a pravého panelu.
    fn apply_modules(&mut self) {
        let blocks = self.modules.blocks();
        let folding = self.module_on(FOLDING);
        let zoom = self.module_on(ZOOM);
        let tables = self.module_on(TABLES);
        self.editor.set_blocks(blocks.clone());
        self.editor.set_folding(folding);
        self.editor.set_wheel_zoom(zoom);
        self.editor.set_tables(tables);
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(crate::workspace::Workspace::parked_editor_mut)
        {
            editor.set_blocks(blocks);
            editor.set_folding(folding);
            editor.set_wheel_zoom(zoom);
            editor.set_tables(tables);
        }
        if !zoom && (self.zoom - 1.0).abs() > f32::EPSILON {
            self.set_zoom(1.0);
        }
        let history = self.module_on(HISTORY);
        if let Some(workspace) = &mut self.workspace {
            workspace.set_history(history);
        }
        // Zapnuté skripty potřebují stránky z indexu, rozšíření se (znovu) načtou.
        self.refresh_pages();
        self.load_extensions();
        if !self.panel_tab_enabled(self.panel_tab) {
            self.panel_tab = super::bars::PanelTab::Links;
        }
    }

    /// Zapne nebo vypne modul za běhu a zapíše to do `[modules]` v `config.toml`. Vypnutí modulu,
    /// na kterém závisí jiné zapnuté moduly, nejdřív potvrdí dialog; po potvrzení vypne i je
    /// ([`Self::confirm_module_off`]).
    pub(super) fn toggle_module(&mut self, toggle: &ModuleToggle) {
        match self.modules.set_enabled(toggle.id, toggle.enable, false) {
            Toggle::Done(changed) => self.modules_changed(&changed),
            Toggle::NeedsConfirmation(dependents) => {
                let name = |id: &str| {
                    self.modules
                        .manifest(id)
                        .map_or_else(|| id.to_owned(), |m| m.name.to_owned())
                };
                let prompt = super::Prompt::ConfirmModuleOff {
                    id: toggle.id,
                    name: name(toggle.id),
                    dependents: dependents.into_iter().map(name).collect(),
                };
                self.prompt = Some(prompt);
                // Stará stavová hláška do dialogu nepatří (stejně jako u ostatních dialogů).
                self.notice = None;
                self.editor.set_suspended(true);
            }
            Toggle::Unknown => {}
        }
    }

    /// Potvrzené vypnutí modulu `id` i se zapnutými moduly, které na něm závisí.
    pub(super) fn confirm_module_off(&mut self, id: &str) {
        if let Toggle::Done(changed) = self.modules.set_enabled(id, false, true) {
            self.modules_changed(&changed);
        }
    }

    /// Zapíše změněné moduly do `config.toml` a promítne je do aplikace.
    fn modules_changed(&mut self, changed: &[&'static str]) {
        if let Some(workspace) = &self.workspace {
            for id in changed {
                let on = self.modules.is_enabled(id);
                if let Err(error) = samar_core::write_module(workspace.vault(), id, on) {
                    self.notice = Some(error);
                }
            }
        }
        self.apply_modules();
        // Zapnuté úkoly potřebují data z indexu.
        if changed.contains(&TASKS) && self.module_on(TASKS) {
            self.refresh_tasks();
        }
    }

    /// Položky palety „Modul: zapnout/vypnout …“ (vypnutí s výčtem závislých modulů).
    pub(super) fn module_commands(&self) -> Vec<(String, ModuleToggle)> {
        self.modules
            .manifests()
            .map(|manifest| {
                let on = self.modules.is_enabled(manifest.id);
                let label = if on {
                    let dependents: Vec<&str> = self
                        .modules
                        .dependents(manifest.id)
                        .iter()
                        .filter_map(|id| self.modules.manifest(id).map(|m| m.name))
                        .collect();
                    if dependents.is_empty() {
                        format!("Modul: vypnout {}", manifest.name)
                    } else {
                        format!(
                            "Modul: vypnout {} (vypne i: {})",
                            manifest.name,
                            dependents.join(", ")
                        )
                    }
                } else {
                    format!("Modul: zapnout {}", manifest.name)
                };
                (
                    label,
                    ModuleToggle {
                        id: manifest.id,
                        enable: !on,
                    },
                )
            })
            .collect()
    }

    /// Je akce (z `[keys]` nebo palety) dostupná se zapnutými moduly?
    pub(crate) fn action_enabled(&self, action: &str) -> bool {
        self.modules.action_enabled(action)
    }

    /// Je záložka pravého panelu dostupná?
    pub(crate) fn panel_tab_enabled(&self, tab: super::bars::PanelTab) -> bool {
        use super::bars::PanelTab;
        match tab {
            PanelTab::Links => true,
            PanelTab::Outline => self.modules.panel_enabled(PANEL_OUTLINE),
            PanelTab::Properties => self.modules.panel_enabled(PANEL_PROPERTIES),
            PanelTab::Tags => self.modules.panel_enabled(PANEL_TAGS),
            PanelTab::Calendar => self.modules.panel_enabled(PANEL_CALENDAR),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Message;
    use crate::app::bars::PanelTab;
    use crate::app::tests::{app, vault_dir};

    fn toggle(app: &mut Samar, id: &'static str, enable: bool) {
        let _ = app.update(Message::ToggleModule(ModuleToggle { id, enable }));
    }

    #[test]
    fn disabling_modules_hides_their_features_and_is_saved() {
        let dir = vault_dir(&[(
            "a.md",
            "úvod\n```toc\n```\n- [ ] Úkol\n```tasks\nnot done\n```\n",
        )]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        for id in [TASKS, TASK_VIEWS, TIME, TOC, WORD_COUNT, TAGS] {
            assert!(app.module_on(id), "{id}");
        }
        assert!(app.word_count_text().is_some());
        assert!(app.action_enabled("task-edit") && app.action_enabled("quick-switcher"));

        // Vypnutí úkolů vypne i moduly, které na nich závisí, a zapíše se do config.toml.
        let labels: Vec<String> = app.module_commands().into_iter().map(|(l, _)| l).collect();
        assert!(
            labels
                .iter()
                .any(|l| l == "Modul: vypnout Úkoly (vypne i: Pohledy na úkoly, Čas)"),
            "{labels:?}"
        );
        app.notice = Some("starší hláška".into());
        toggle(&mut app, TASKS, false);
        assert!(app.notice.is_none());
        let confirm = crate::app::Prompt::ConfirmModuleOff {
            id: TASKS,
            name: "Úkoly".into(),
            dependents: vec!["Pohledy na úkoly".into(), "Čas".into()],
        };
        assert_eq!(app.prompt.as_ref(), Some(&confirm));
        assert!(app.module_on(TASKS) && app.module_on(TASK_VIEWS) && app.module_on(TIME));
        let config_file = dir.path().join(".samar/config.toml");
        let config = std::fs::read_to_string(&config_file).unwrap_or_default();
        assert!(!config.contains("tasks = false"), "{config}");
        // Zrušení nechá vše zapnuté, potvrzení vypne i závislé moduly.
        let _ = app.update(Message::PromptCancel);
        assert!(app.prompt.is_none());
        assert!(app.module_on(TASKS) && app.module_on(TASK_VIEWS) && app.module_on(TIME));
        toggle(&mut app, TASKS, false);
        assert_eq!(app.prompt.as_ref(), Some(&confirm));
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none());
        assert!(!app.module_on(TASKS) && !app.module_on(TASK_VIEWS) && !app.module_on(TIME));
        assert!(!app.action_enabled("task-edit") && !app.action_enabled("tasks-view"));
        let config = std::fs::read_to_string(&config_file).unwrap();
        assert!(
            config.contains("tasks = false") && config.contains("time = false"),
            "{config}"
        );

        // Modul, na kterém nic nezávisí, se vypne hned, bez dotazu.
        toggle(&mut app, WORD_COUNT, false);
        assert!(app.prompt.is_none());
        assert_eq!(app.word_count_text(), None);
        app.panel_tab = PanelTab::Tags;
        toggle(&mut app, TAGS, false);
        assert!(!app.panel_tab_enabled(PanelTab::Tags));
        assert_eq!(app.panel_tab, PanelTab::Links);

        // Po znovuotevření vaultu platí uložené [modules]; zapnutí Času zapne i závislosti.
        let mut again = crate::app::tests::app();
        let _ = again.open_vault(dir.path());
        assert!(!again.module_on(TASKS) && !again.module_on(WORD_COUNT));
        toggle(&mut again, TIME, true);
        assert!(again.module_on(TASKS) && again.module_on(TASK_VIEWS) && again.module_on(TIME));
    }

    #[test]
    fn disabling_tables_leaves_tables_as_text() {
        let dir = vault_dir(&[("a.md", "| a | b |\n| --- | --- |\n| 1 | 2 |\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        assert!(app.editor.in_table());
        toggle(&mut app, TABLES, false);
        assert!(app.prompt.is_none());
        assert!(!app.editor.in_table());
        // Ani tlačítko lišty „Vložit tabulku“ nic nevloží.
        let text = app.editor.editor().text();
        let _ = app.update(Message::Table(crate::app::table::TableAction::Insert));
        assert_eq!(app.editor.editor().text(), text);
        toggle(&mut app, TABLES, true);
        assert!(app.editor.in_table());
    }

    #[test]
    fn sensitive_settings_are_global_only() {
        for setting in sync_settings()
            .into_iter()
            .chain(jira_settings())
            .chain(media_settings())
            .chain([
                map_network_setting(),
                crate::app::settings::images_network_setting(),
            ])
        {
            assert!(global_only(setting.key), "{}", setting.key);
        }
        let agent = agent_settings();
        assert!(!global_only(agent[0].key));
        assert!(global_only(agent[1].key) && global_only(agent[2].key));
        assert!(!global_only("graph.labels"));
    }
}
