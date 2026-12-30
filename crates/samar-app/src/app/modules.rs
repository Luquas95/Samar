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

use samar_core::{Builtin, Manifest, Module, ModuleCtx, ModuleEvent, Registry, Toggle};

use super::Samar;
use super::settings::Scope;

/// Volby modulů jsou ve sdíleném schématu (`samar-settings`), stejné na Androidu.
pub(crate) use samar_settings::{
    agent_settings, caldav_settings, canvas_settings, drawio_settings, excalidraw_settings,
    global_only, graph_settings, html_theme_setting, jira_settings, map_network_setting,
    media_settings, reader_settings, spell_languages_setting, sync_settings,
};

pub(crate) const WORD_COUNT: &str = samar_core::module_ids::WORD_COUNT;
pub(crate) const TASKS: &str = samar_core::module_ids::TASKS;
pub(crate) const TASK_VIEWS: &str = samar_core::module_ids::TASK_VIEWS;
pub(crate) const TIME: &str = samar_core::module_ids::TIME;
pub(crate) const KANBAN: &str = samar_core::module_ids::KANBAN;
pub(crate) const TOC: &str = samar_core::module_ids::TOC;
pub(crate) const MATH: &str = samar_core::module_ids::MATH;
pub(crate) const MERMAID: &str = samar_core::module_ids::MERMAID;
pub(crate) const COLUMNS: &str = samar_core::module_ids::COLUMNS;
pub(crate) const TIMELINE: &str = samar_core::module_ids::TIMELINE;
pub(crate) const STATBLOCK: &str = samar_core::module_ids::STATBLOCK;
pub(crate) const MAP: &str = samar_core::module_ids::MAP;
pub(crate) const GRAPH: &str = samar_core::module_ids::GRAPH;
pub(crate) const CANVAS: &str = samar_core::module_ids::CANVAS;
pub(crate) const EXCALIDRAW: &str = samar_core::module_ids::EXCALIDRAW;
pub(crate) const DRAWIO: &str = samar_core::module_ids::DRAWIO;
pub(crate) const READER: &str = samar_core::module_ids::READER;
pub(crate) const AGENT: &str = samar_core::module_ids::AGENT;
pub(crate) const JIRA: &str = samar_core::module_ids::JIRA;
pub(crate) const MEDIA_IMPORT: &str = samar_core::module_ids::MEDIA_IMPORT;
pub(crate) const SYNC: &str = samar_core::module_ids::SYNC;
pub(crate) const CALDAV: &str = samar_core::module_ids::CALDAV;
pub(crate) const OUTLINE: &str = samar_core::module_ids::OUTLINE;
pub(crate) const PROPERTIES: &str = samar_core::module_ids::PROPERTIES;
pub(crate) const TAGS: &str = samar_core::module_ids::TAGS;
pub(crate) const TABLES: &str = samar_core::module_ids::TABLES;
pub(crate) const HIGHLIGHTR: &str = samar_core::module_ids::HIGHLIGHTR;
pub(crate) const SELECTION_TOOLBAR: &str = samar_core::module_ids::SELECTION_TOOLBAR;
pub(crate) const TOOLBAR: &str = samar_core::module_ids::TOOLBAR;
pub(crate) const EDIT_TOOLBAR: &str = samar_core::module_ids::EDIT_TOOLBAR;
pub(crate) const NOTE_TOOLBAR: &str = samar_core::module_ids::NOTE_TOOLBAR;
pub(crate) const EMOJI: &str = samar_core::module_ids::EMOJI;
pub(crate) const LINK_PREVIEW: &str = samar_core::module_ids::LINK_PREVIEW;
pub(crate) const FOLDER_NOTES: &str = samar_core::module_ids::FOLDER_NOTES;
pub(crate) const TEMPLATES: &str = samar_core::module_ids::TEMPLATES;
pub(crate) const DAILY_NOTES: &str = samar_core::module_ids::DAILY_NOTES;
pub(crate) const CALENDAR: &str = samar_core::module_ids::CALENDAR;
pub(crate) const LINTER: &str = samar_core::module_ids::LINTER;
pub(crate) const HISTORY: &str = samar_core::module_ids::HISTORY;
pub(crate) const META_EDIT: &str = samar_core::module_ids::META_EDIT;
pub(crate) const NOTE_COMPOSER: &str = samar_core::module_ids::NOTE_COMPOSER;
pub(crate) const IMPORTER: &str = samar_core::module_ids::IMPORTER;
pub(crate) const SCRIPTS: &str = samar_core::module_ids::SCRIPTS;
pub(crate) const DECLARATIVE: &str = samar_core::module_ids::DECLARATIVE;
pub(crate) const EXTENSIONS: &str = samar_core::module_ids::EXTENSIONS;
pub(crate) const ZOOM: &str = samar_core::module_ids::ZOOM;
pub(crate) const FOLDING: &str = samar_core::module_ids::FOLDING;
pub(crate) const SPELLCHECK: &str = samar_core::module_ids::SPELLCHECK;
pub(crate) const EXPORT: &str = samar_core::module_ids::EXPORT;

/// Panely pravého panelu, které patří modulům.
pub(crate) const PANEL_OUTLINE: &str = "outline";
pub(crate) const PANEL_PROPERTIES: &str = "properties";
pub(crate) const PANEL_TAGS: &str = "tags";
pub(crate) const PANEL_CALENDAR: &str = "calendar";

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
}

fn task_views(ctx: &mut ModuleCtx) {
    ctx.command(
        "tasks-view",
        "Úkoly: seznam, kanban, měsíc a agenda",
        "Ctrl+Alt+U",
    );
}

fn time(ctx: &mut ModuleCtx) {
    ctx.command("time-view", "Čas: Pomodoro a měření času", "");
    ctx.command("task-track", "Úkol: měřit čas (spustit nebo zastavit)", "");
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

fn sync(ctx: &mut ModuleCtx) {
    ctx.command("sync-now", "Synchronizovat vault (WebDAV) teď", "");
}

fn caldav(ctx: &mut ModuleCtx) {
    ctx.command("caldav-now", "Synchronizovat úkoly s kalendářem teď", "");
}

fn agent(ctx: &mut ModuleCtx) {
    ctx.command("agent-view", "AI agent: panel", "");
    ctx.command("ai-rewrite", "AI: upravit výběr agentem…", "");
}

fn jira(ctx: &mut ModuleCtx) {
    ctx.block("jira");
    ctx.command("jira-refresh", "Jira: obnovit bloky", "");
}

fn media_import(ctx: &mut ModuleCtx) {
    ctx.command(
        "media-import",
        "Import médií: film, seriál, hudba, hra…",
        "",
    );
}

fn canvas(ctx: &mut ModuleCtx) {
    ctx.command("new-canvas", "Nové plátno", "");
}

fn excalidraw(ctx: &mut ModuleCtx) {
    ctx.command("new-excalidraw", "Nová kresba Excalidraw", "");
}

fn drawio(ctx: &mut ModuleCtx) {
    ctx.command("new-drawio", "Nový diagram draw.io", "");
}

fn reader(_: &mut ModuleCtx) {}

fn graph(ctx: &mut ModuleCtx) {
    ctx.command(
        "graph-view",
        "Graf: odkazy, lokální graf a radar",
        "Ctrl+Shift+G",
    );
}

fn map(ctx: &mut ModuleCtx) {
    ctx.block("map");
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
    ctx.command("highlight-1", "Zvýraznit barvou 1", "Ctrl+Alt+1");
    ctx.command("highlight-2", "Zvýraznit barvou 2", "Ctrl+Alt+2");
    ctx.command("highlight-3", "Zvýraznit barvou 3", "Ctrl+Alt+3");
    ctx.command("highlight-4", "Zvýraznit barvou 4", "Ctrl+Alt+4");
    ctx.command("highlight-remove", "Odebrat zvýraznění", "Ctrl+Alt+-");
    ctx.command("text-color-1", "Barva textu: růžová", "");
    ctx.command("text-color-2", "Barva textu: červená", "");
    ctx.command("text-color-3", "Barva textu: oranžová", "");
    ctx.command("text-color-4", "Barva textu: žlutá", "");
    ctx.command("text-color-5", "Barva textu: zelená", "");
    ctx.command("text-color-6", "Barva textu: azurová", "");
    ctx.command("text-color-7", "Barva textu: modrá", "");
    ctx.command("text-color-8", "Barva textu: fialová", "");
    ctx.command("text-color-9", "Barva textu: šedá", "");
    ctx.command("text-color-remove", "Odstranit barvu textu", "");
}

fn selection_toolbar(_: &mut ModuleCtx) {}

/// Modul bez vlastních voleb a příkazů.
fn no_settings(_: &mut ModuleCtx) {}

fn note_toolbar(_: &mut ModuleCtx) {}

fn emoji(ctx: &mut ModuleCtx) {
    ctx.command("insert-emoji", "Vložit emoji…", "Ctrl+Shift+J");
}

fn link_preview(_: &mut ModuleCtx) {}

fn folder_notes(_: &mut ModuleCtx) {}

fn templates(ctx: &mut ModuleCtx) {
    ctx.command("template-insert", "Šablona: vložit do poznámky…", "");
}

fn daily_notes(ctx: &mut ModuleCtx) {
    ctx.command("daily-note", "Denní poznámka: dnes", "");
    ctx.command("weekly-note", "Týdenní poznámka: tento týden", "");
    ctx.command("monthly-note", "Měsíční poznámka: tento měsíc", "");
}

fn linter(ctx: &mut ModuleCtx) {
    ctx.command("lint-note", "Linter: upravit poznámku", "");
}

fn history(ctx: &mut ModuleCtx) {
    ctx.command("history-restore", "Historie verzí: obnovit…", "");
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
        "Ctrl+Alt+F",
    );
    ctx.command("fold-all", "Sbalit všechny nadpisy", "");
    ctx.command("unfold-all", "Rozbalit vše", "");
}

fn spellcheck(_: &mut ModuleCtx) {}

/// Vestavěný modul počítače: registrace z tohoto souboru (příkazy, panely, bloky, události)
/// a volby modulu ze sdíleného schématu (`samar_settings::module_settings`), ze kterého je
/// dostává i Android.
#[derive(Debug)]
struct DesktopModule(Builtin);

impl Module for DesktopModule {
    fn manifest(&self) -> &Manifest {
        self.0.manifest()
    }

    fn register(&self, ctx: &mut ModuleCtx) {
        self.0.register(ctx);
        for setting in samar_settings::module_settings(self.0.manifest.id) {
            ctx.setting(setting);
        }
    }
}

/// Modul k registraci: zakompilovaný (Cargo feature), id a registrace.
type Compiled = (bool, &'static str, fn(&mut ModuleCtx));

/// Vestavěné moduly zakompilované do této binárky (podle Cargo features).
pub(crate) fn builtin() -> Vec<Box<dyn Module>> {
    // Manifesty (id, název, popis, závislosti) jsou sdílené v `samar_core::BUILTIN_MODULES`;
    // tady je k nim registrace a Cargo feature, kterou jde modul vynechat.
    let all: [Compiled; 49] = [
        (cfg!(feature = "word-count"), WORD_COUNT, word_count),
        (cfg!(feature = "tasks"), TASKS, tasks),
        (cfg!(feature = "task-views"), TASK_VIEWS, task_views),
        (cfg!(feature = "time"), TIME, time),
        (cfg!(feature = "kanban"), KANBAN, kanban),
        (cfg!(feature = "toc"), TOC, toc),
        (cfg!(feature = "math"), MATH, math),
        (cfg!(feature = "mermaid"), MERMAID, mermaid),
        (cfg!(feature = "columns"), COLUMNS, columns),
        (cfg!(feature = "timeline"), TIMELINE, timeline),
        (cfg!(feature = "statblock"), STATBLOCK, statblock),
        (cfg!(feature = "map"), MAP, map),
        (cfg!(feature = "sync"), SYNC, sync),
        (cfg!(feature = "caldav"), CALDAV, caldav),
        (cfg!(feature = "agent"), AGENT, agent),
        (cfg!(feature = "jira"), JIRA, jira),
        (cfg!(feature = "media-import"), MEDIA_IMPORT, media_import),
        (cfg!(feature = "canvas"), CANVAS, canvas),
        (cfg!(feature = "excalidraw"), EXCALIDRAW, excalidraw),
        (cfg!(feature = "drawio"), DRAWIO, drawio),
        (cfg!(feature = "reader"), READER, reader),
        (cfg!(feature = "graph"), GRAPH, graph),
        (cfg!(feature = "outline"), OUTLINE, outline),
        (cfg!(feature = "properties"), PROPERTIES, properties),
        (cfg!(feature = "tags"), TAGS, tags),
        (cfg!(feature = "tables"), TABLES, tables),
        (cfg!(feature = "highlightr"), HIGHLIGHTR, highlightr),
        (cfg!(feature = "toolbar"), TOOLBAR, no_settings),
        (cfg!(feature = "edit-toolbar"), EDIT_TOOLBAR, no_settings),
        (
            cfg!(feature = "selection-toolbar"),
            SELECTION_TOOLBAR,
            selection_toolbar,
        ),
        (cfg!(feature = "note-toolbar"), NOTE_TOOLBAR, note_toolbar),
        (cfg!(feature = "emoji"), EMOJI, emoji),
        (cfg!(feature = "link-preview"), LINK_PREVIEW, link_preview),
        (cfg!(feature = "folder-notes"), FOLDER_NOTES, folder_notes),
        (cfg!(feature = "templates"), TEMPLATES, templates),
        (cfg!(feature = "daily-notes"), DAILY_NOTES, daily_notes),
        (cfg!(feature = "calendar"), CALENDAR, calendar),
        (cfg!(feature = "linter"), LINTER, linter),
        (cfg!(feature = "history"), HISTORY, history),
        (cfg!(feature = "meta-edit"), META_EDIT, meta_edit),
        (
            cfg!(feature = "note-composer"),
            NOTE_COMPOSER,
            note_composer,
        ),
        (cfg!(feature = "importer"), IMPORTER, importer),
        (cfg!(feature = "scripts"), SCRIPTS, scripts),
        (cfg!(feature = "declarative"), DECLARATIVE, declarative),
        (cfg!(feature = "extensions"), EXTENSIONS, extensions),
        (cfg!(feature = "zoom"), ZOOM, zoom),
        (cfg!(feature = "folding"), FOLDING, folding),
        (cfg!(feature = "spellcheck"), SPELLCHECK, spellcheck),
        (cfg!(feature = "export"), EXPORT, export),
    ];
    all.into_iter()
        .filter(|(compiled, _, _)| *compiled)
        .filter_map(|(_, id, register)| {
            samar_core::builtin_manifest(id).map(|manifest| {
                Box::new(DesktopModule(Builtin {
                    manifest: *manifest,
                    register,
                })) as Box<dyn Module>
            })
        })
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
        // Jiný vault nebo změněné nastavení: platné připojení se zjistí znovu.
        let _ = self.sync_refresh();
        let _ = self.caldav_refresh();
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
                self.ask_module_off(toggle.id, dependents, Scope::Vault);
            }
            Toggle::Unknown => {}
        }
    }

    /// Zeptá se na vypnutí modulu `id` i se závislými `dependents` v nastavení `scope`.
    pub(super) fn ask_module_off(
        &mut self,
        id: &'static str,
        dependents: Vec<&'static str>,
        scope: Scope,
    ) {
        let name = |id: &str| {
            self.modules
                .manifest(id)
                .map_or_else(|| id.to_owned(), |m| m.name.to_owned())
        };
        let prompt = super::Prompt::ConfirmModuleOff {
            id,
            name: name(id),
            dependents: dependents.into_iter().map(name).collect(),
            scope,
        };
        self.prompt = Some(prompt);
        // Stará stavová hláška do dialogu nepatří (stejně jako u ostatních dialogů).
        self.notice = None;
        self.editor.set_suspended(true);
    }

    /// Potvrzené vypnutí modulu `id` i se zapnutými moduly, které na něm závisí.
    pub(super) fn confirm_module_off(&mut self, id: &str) {
        if let Toggle::Done(changed) = self.modules.set_enabled(id, false, true) {
            self.modules_changed(&changed);
        }
    }

    /// Zapíše změněné moduly do `config.toml` a promítne je do aplikace.
    fn modules_changed(&mut self, changed: &[&'static str]) {
        if let Some(workspace) = &mut self.workspace {
            let file = workspace.vault().config_file();
            for id in changed {
                let on = self.modules.is_enabled(id);
                let below = &workspace.layers().global;
                if let Err(error) = samar_core::write_module(&file, id, on, below) {
                    self.notice = Some(error);
                }
            }
            workspace.reload_config();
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
                .any(|l| l
                    == "Modul: vypnout Úkoly (vypne i: Pohledy na úkoly, Čas, Úkoly v kalendáři (CalDAV))"),
            "{labels:?}"
        );
        app.notice = Some("starší hláška".into());
        toggle(&mut app, TASKS, false);
        assert!(app.notice.is_none());
        let confirm = crate::app::Prompt::ConfirmModuleOff {
            id: TASKS,
            name: "Úkoly".into(),
            dependents: vec![
                "Pohledy na úkoly".into(),
                "Čas".into(),
                "Úkoly v kalendáři (CalDAV)".into(),
            ],
            scope: Scope::Vault,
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
