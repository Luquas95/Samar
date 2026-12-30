//! Bloky ` ```samar-js ` (modul `scripts`, ADR 0029): aplikace spouští skripty bloků otevřené
//! poznámky v QuickJS (`samar_script::run_block`) nad stránkami a úkoly z indexu a výsledky
//! předává editoru. Výsledky se drží v paměti podle poznámky a zdroje bloku a po změně dat
//! (nové stránky nebo úkoly z indexu) se spočítají znovu.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use samar_core::Vault;
use samar_index::{Answer, IndexedTask, Lookup, PageInfo};
use samar_script::{BlockOutput, Hit, Host, Limits, Page, ScriptInput, TaskInfo};

use super::links::Pending;
use super::{Message, Samar};
use iced::Task;
use iced::widget::{column, text_input};
use samar_script::Action;

use crate::editor_view::{ScriptHit, ScriptResults, ScriptView};

/// Složka sdílených modulů skriptů.
const SCRIPTS_FOLDER: &str = ".samar/scripts";

/// Stránky vaultu z indexu a spočítané výsledky bloků.
#[derive(Debug, Default)]
pub(super) struct Scripts {
    request: u64,
    pages: Arc<Vec<PageInfo>>,
    /// Výsledky podle (poznámka, zdroj bloku).
    results: HashMap<(String, String), ScriptView>,
    /// Hodnoty polí a `setState` podle (poznámka, zdroj bloku); platí, dokud běží aplikace.
    state: HashMap<(String, String), BTreeMap<String, String>>,
    /// Kolikrát se spustil blok (jen v testech: ověří, že export vypnutý modul nespustí).
    #[cfg(test)]
    pub(super) runs: std::cell::Cell<usize>,
}

impl Scripts {
    /// Zahodí výsledky bloků daného jazyka; spočítají se znovu při dalším `sync_scripts`.
    pub(super) fn forget_language(&mut self, language: &str) {
        let prefix = format!("{language}\n");
        self.results
            .retain(|(_, source), _| !source.starts_with(&prefix));
    }
}

/// Co skript smí: číst poznámky vaultu, hledat v indexu a načíst modul z `.samar/scripts`.
struct VaultHost {
    vault: Vault,
}

impl Host for VaultHost {
    fn read(&self, path: &str) -> Option<String> {
        let file = self.vault.resolve_note(path).ok()?;
        std::fs::read_to_string(file).ok()
    }

    fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        samar_index::Index::open_read_only(&self.vault)
            .and_then(|index| index.search(query, limit))
            .map(|hits| {
                hits.into_iter()
                    .map(|hit| Hit {
                        path: hit.path,
                        title: hit.title,
                        snippet: hit.snippet,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn module(&self, name: &str) -> Result<String, String> {
        let missing = || format!("modul {name} neexistuje v {SCRIPTS_FOLDER}");
        let path: PathBuf = self
            .vault
            .resolve(&format!("{SCRIPTS_FOLDER}/{name}"))
            .map_err(|e| e.to_string())?;
        // Symbolický odkaz by mohl vést mimo vault.
        let root = std::fs::canonicalize(self.vault.root()).map_err(samar_core::io_text)?;
        let real = std::fs::canonicalize(&path).map_err(|_| missing())?;
        let link = std::fs::symlink_metadata(&path).map_err(|_| missing())?;
        if link.file_type().is_symlink() || !real.starts_with(root) {
            return Err(format!("modul {name} vede mimo vault"));
        }
        std::fs::read_to_string(real).map_err(|_| missing())
    }
}

/// Stránka z indexu, jak ji vidí skript.
pub(super) fn page_of(info: &PageInfo) -> Page {
    let file = info.path.rsplit('/').next().unwrap_or(&info.path);
    let name = file
        .strip_suffix(".md")
        .or_else(|| file.strip_suffix(".MD"))
        .unwrap_or(file);
    let mut props: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for (key, value) in &info.props {
        let value = serde_json::Value::String(value.clone());
        match props.get_mut(key) {
            Some(serde_json::Value::Array(items)) => items.push(value),
            Some(first) => *first = serde_json::Value::Array(vec![first.take(), value]),
            None => {
                props.insert(key.clone(), value);
            }
        }
    }
    let mtime = crate::clock::local_from_nanos(info.mtime_ns)
        .strftime("%Y-%m-%dT%H:%M:%S")
        .to_string();
    Page {
        path: info.path.clone(),
        name: name.to_owned(),
        folder: info
            .path
            .rsplit_once('/')
            .map_or("", |(folder, _)| folder)
            .to_owned(),
        title: info.title.clone(),
        tags: info.tags.clone(),
        props,
        mtime,
        size: info.size,
    }
}

fn task_of(task: &IndexedTask) -> TaskInfo {
    TaskInfo {
        text: task.title.clone(),
        status: task.status.to_string(),
        done: matches!(task.status, 'x' | 'X'),
        cancelled: task.status == '-',
        path: task.path.clone(),
        line: task.line,
        heading: task.heading.clone(),
        due: task.due.clone(),
        scheduled: task.scheduled.clone(),
        start: task.start.clone(),
        completed: task.done.clone(),
        priority: task.priority,
    }
}

/// Výstup skriptu pro editor; `open` je řádek úvodní ohrady v poznámce.
fn view_of(output: BlockOutput, open: Option<usize>) -> ScriptView {
    let error = output.error.map(|error| {
        let place = match (error.line, open) {
            (Some(line), Some(open)) => {
                format!(
                    "Chyba na řádku {line} bloku ({}. řádek poznámky): ",
                    open + 1 + line
                )
            }
            (Some(line), None) => format!("Chyba na řádku {line} bloku: "),
            (None, _) => "Chyba skriptu: ".to_owned(),
        };
        // Český popis druhu chyby; text interpretu na dalším řádku v uvozovkách (UX-59), aby se
        // dlouhá hláška neořízla.
        match error.kind_cs() {
            Some(kind) => format!("{place}{kind}.\nInterpret hlásí: „{}“", error.message),
            None => format!("{place}{}", error.message),
        }
    });
    let note =
        (output.nodes.is_empty() && error.is_none()).then(|| "Skript nic nevypsal.".to_owned());
    ScriptView {
        nodes: output.nodes,
        error,
        note,
    }
}

/// Výstup bloku rozšíření pro editor. Chyba je celá věta od rozšíření nebo o něm, ne chyba skriptu.
fn extension_view(output: Result<Vec<samar_script::Node>, String>) -> ScriptView {
    let (nodes, error) = match output {
        Ok(nodes) => (nodes, None),
        Err(message) => (Vec::new(), Some(message)),
    };
    let note = (nodes.is_empty() && error.is_none()).then(|| "Rozšíření nic nevypsalo.".to_owned());
    ScriptView { nodes, error, note }
}

/// Dialog pro hodnotu pole `ui.input` v bloku.
#[derive(Debug, Clone)]
pub(crate) struct ScriptInputDialog {
    note: String,
    source: String,
    key: String,
    label: String,
    pub(crate) value: String,
}

#[derive(Debug, Clone)]
pub(crate) enum ScriptMessage {
    Input(String),
    Submit,
    Cancel,
}

pub(crate) fn input_id() -> iced::widget::Id {
    iced::widget::Id::new("script-input")
}

impl Samar {
    /// Požádá index o stránky vaultu (po synchronizaci a po změně souborů).
    pub(super) fn refresh_pages(&mut self) {
        if !self.module_on(super::modules::SCRIPTS) {
            return;
        }
        if let Some(id) = self.ask_index(Lookup::Pages, Pending::Pages) {
            self.scripts.request = id;
        }
    }

    pub(super) fn pages_answered(&mut self, id: u64, answer: Answer) {
        let Answer::Pages(pages) = answer else {
            return;
        };
        if id != self.scripts.request {
            return;
        }
        self.scripts.pages = Arc::new(pages);
        self.rerun_scripts();
    }

    /// Data se změnila: výsledky se zahodí a bloky otevřené poznámky spočítají znovu.
    pub(super) fn rerun_scripts(&mut self) {
        self.scripts.results.clear();
        self.sync_scripts();
        self.rerun_home_blocks();
    }

    /// Spočítá bloky `samar-js` otevřené poznámky, které ještě nemají výsledek, a předá výsledky
    /// editoru. Výsledky bloků, které v poznámce už nejsou, zahodí.
    pub(super) fn sync_scripts(&mut self) {
        if !self.module_on(super::modules::SCRIPTS) {
            return;
        }
        let Some(note) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|n| n.relative().to_owned())
        else {
            return;
        };
        let sources = self.editor.script_sources();
        self.scripts
            .results
            .retain(|(path, source), _| *path != note || sources.contains(source));
        if sources.is_empty() {
            return;
        }
        let mut map = ScriptResults::new();
        for source in sources {
            let key = (note.clone(), source.clone());
            let view = match self.scripts.results.get(&key) {
                Some(view) => view.clone(),
                None => {
                    let (view, _) = self.run_script(&note, &source, None);
                    self.scripts.results.insert(key, view.clone());
                    view
                }
            };
            map.insert(source, view);
        }
        self.editor.set_scripts(Arc::new(map));
    }

    /// Spustí blok; `event` = pořadí kliknutého tlačítka. Vrací výstup a akce skriptu.
    fn run_script(
        &self,
        note: &str,
        source: &str,
        event: Option<usize>,
    ) -> (ScriptView, Vec<Action>) {
        #[cfg(test)]
        self.scripts.runs.set(self.scripts.runs.get() + 1);
        let Some(workspace) = &self.workspace else {
            return (ScriptView::pending(), Vec::new());
        };
        let key = (note.to_owned(), source.to_owned());
        let input = ScriptInput {
            pages: self.scripts.pages.iter().map(page_of).collect(),
            tasks: self.tasks.all.iter().map(task_of).collect(),
            here: Some(note.to_owned()),
            state: self.scripts.state.get(&key).cloned().unwrap_or_default(),
            event,
        };
        let host = Rc::new(VaultHost {
            vault: workspace.vault().clone(),
        });
        let open = self.editor.script_line(source);
        // Klíč bloku je „jazyk\nzdroj“; deklarativní bloky se nejdřív přeloží na JS.
        let (language, code) = source.split_once('\n').unwrap_or(("samar-js", source));
        // Blok Jira: výsledek z Jira Cloud (stahuje se na pozadí).
        if language == "jira" {
            return (self.jira_view(code), Vec::new());
        }
        // Blok rozšíření, jehož soubor nejde načíst.
        if let Some(message) = self.extensions.failed.get(language) {
            return (extension_view(Err(message.clone())), Vec::new());
        }
        // Blok Wasm rozšíření.
        if let Some(host) = self
            .extensions
            .host
            .as_ref()
            .filter(|_| self.extensions.languages.contains(language))
        {
            let vault = super::extensions::VaultExtensionHost {
                vault: workspace.vault().clone(),
                pages: self.scripts.pages.clone(),
            };
            let output = host.render(language, code, note, Arc::new(vault));
            return (extension_view(output), Vec::new());
        }
        let script = if language == "samar-js" {
            code.to_owned()
        } else {
            match samar_script::compile(language, code) {
                Ok(script) => script,
                Err(error) => {
                    let output = BlockOutput {
                        error: Some(samar_script::ScriptError {
                            line: error.line,
                            message: error.message,
                        }),
                        ..BlockOutput::default()
                    };
                    return (view_of(output, open), Vec::new());
                }
            }
        };
        let mut output = samar_script::run_block(&script, &input, host, Limits::default());
        if language != "samar-js"
            && let Some(error) = &mut output.error
        {
            // Řádek přeloženého JS by v bloku nic neříkal.
            error.line = None;
        }
        let actions = output.actions.clone();
        (view_of(output, open), actions)
    }

    /// Klik ve výstupu bloku: odkaz otevře poznámku, tlačítko spustí obsluhu, pole otevře
    /// dialog pro hodnotu.
    pub(super) fn script_hit(&mut self, hit: ScriptHit) -> Task<Message> {
        let Some(note) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|n| n.relative().to_owned())
        else {
            return Task::none();
        };
        match hit {
            ScriptHit::Link(target) => {
                self.open_script_target(&target);
                Task::none()
            }
            ScriptHit::Button { line, index } => {
                let Some(source) = self.editor.script_source(line) else {
                    return Task::none();
                };
                let (view, actions) = self.run_script(&note, &source, Some(index));
                if view.error.is_some() {
                    self.scripts
                        .results
                        .insert((note.clone(), source.clone()), view);
                    self.sync_scripts();
                    return Task::none();
                }
                self.apply_script_actions(&note, &source, actions)
            }
            ScriptHit::Input {
                line,
                key,
                label,
                value,
            } => {
                let Some(source) = self.editor.script_source(line) else {
                    return Task::none();
                };
                self.script_input = Some(ScriptInputDialog {
                    note,
                    source,
                    key,
                    label,
                    value,
                });
                self.editor.set_suspended(true);
                Task::done(Message::Focus(input_id()))
            }
        }
    }

    /// Provede akce obsluhy tlačítka: otevření poznámky, změnu stavu bloku a příkaz.
    fn apply_script_actions(
        &mut self,
        note: &str,
        source: &str,
        actions: Vec<Action>,
    ) -> Task<Message> {
        let key = (note.to_owned(), source.to_owned());
        let mut tasks = Vec::new();
        let mut changed = false;
        for action in actions {
            match action {
                Action::Set { key: name, value } => {
                    self.scripts
                        .state
                        .entry(key.clone())
                        .or_default()
                        .insert(name, value);
                    changed = true;
                }
                Action::Open { target } => self.open_script_target(&target),
                Action::Template { name } => {
                    if self.module_on(super::modules::TEMPLATES) {
                        tasks.push(self.start_template(
                            &name,
                            super::templates::TemplateTarget::Insert,
                            crate::clock::now(),
                        ));
                    } else {
                        self.inform("Šablony jsou vypnuté (modul Šablony).");
                    }
                }
                Action::Command { id } => match super::keys::message(&id) {
                    Some(message) if self.action_enabled(&id) => tasks.push(self.update(message)),
                    _ => self.notice = Some(format!("Skript: neznámý příkaz „{id}“.")),
                },
            }
        }
        if changed {
            self.scripts.results.remove(&key);
            self.sync_scripts();
        }
        Task::batch(tasks)
    }

    /// Otevře poznámku podle cesty (i bez `.md`) nebo názvu.
    fn open_script_target(&mut self, target: &str) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let target = target
            .trim()
            .trim_start_matches("[[")
            .trim_end_matches("]]");
        let by_path = [target.to_owned(), format!("{target}.md")]
            .into_iter()
            .find(|path| workspace.note_exists(path));
        let by_name = || {
            self.scripts
                .pages
                .iter()
                .find(|p| page_of(p).name == target)
                .map(|p| p.path.clone())
        };
        match by_path.or_else(by_name) {
            Some(path) => self.open_note(&path),
            None => self.notice = Some(format!("Poznámka „{target}“ neexistuje.")),
        }
    }

    pub(super) fn script_message(&mut self, message: ScriptMessage) {
        let Some(dialog) = &mut self.script_input else {
            return;
        };
        match message {
            ScriptMessage::Input(value) => dialog.value = value,
            ScriptMessage::Cancel => {
                self.script_input = None;
                self.editor.request_focus();
            }
            ScriptMessage::Submit => {
                let Some(dialog) = self.script_input.take() else {
                    return;
                };
                let key = (dialog.note.clone(), dialog.source.clone());
                self.scripts
                    .state
                    .entry(key.clone())
                    .or_default()
                    .insert(dialog.key, dialog.value);
                self.scripts.results.remove(&key);
                self.editor.request_focus();
                self.sync_scripts();
            }
        }
    }

    pub(crate) fn script_input_view<'a>(
        &'a self,
        dialog: &'a ScriptInputDialog,
    ) -> iced::Element<'a, Message> {
        let colors = &self.theme.colors;
        let msg = Message::Script;
        let body = column![
            self.label(dialog.label.clone(), colors.accent),
            text_input("", &dialog.value)
                .style(crate::style::input(&self.theme))
                .id(input_id())
                .font(self.ui_font.font)
                .size(self.theme.font.size)
                .padding([3, 6])
                .on_input(move |v| msg(ScriptMessage::Input(v)))
                .on_submit(msg(ScriptMessage::Submit)),
            self.prompt_buttons([
                (
                    "Uložit",
                    "Předat hodnotu skriptu",
                    msg(ScriptMessage::Submit)
                ),
                (
                    "Zrušit",
                    "Zavřít bez uložení (Esc)",
                    msg(ScriptMessage::Cancel)
                ),
            ]),
        ]
        .spacing(8);
        self.modal(body, 460.0, msg(ScriptMessage::Cancel))
    }

    /// Výstup bloku (klíč „jazyk\nzdroj“) pro export: uložený výsledek, jinak blok spustí
    /// znovu (bez uložení a bez akcí) se stejnými limity jako editor (`Limits::default()`,
    /// rozšíření se svým palivem, pamětí a oprávněními). Volající ověří, že blok vykresluje
    /// zapnutý modul (`expand_for_export`). S vypnutým modulem Skripty nic nespustí, stejně
    /// jako `sync_scripts`. Blok `jira` bez staženého výsledku nespustí stahování: export nesmí
    /// sahat na síť kvůli bloku, který editor nezobrazil.
    pub(super) fn script_output(&self, note: &str, key: &str) -> ScriptView {
        if !self.module_on(super::modules::SCRIPTS) {
            return ScriptView::pending();
        }
        match self.scripts.results.get(&(note.to_owned(), key.to_owned())) {
            Some(view) => view.clone(),
            None if key.starts_with("jira\n") => ScriptView::pending(),
            None => self.run_script(note, key, None).0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use samar_index::Index;
    use samar_script::Node;

    fn rows(app: &Samar) -> Vec<String> {
        let sources = app.editor.script_sources();
        sources
            .first()
            .and_then(|source| app.editor.scripts().get(source))
            .map(|view| {
                view.nodes
                    .iter()
                    .filter_map(|node| match node {
                        Node::Text { parts } => {
                            Some(parts.iter().map(samar_script::Inline::label).collect())
                        }
                        _ => None,
                    })
                    .chain(view.error.clone())
                    .chain(view.note.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Otevře vault s indexem sestaveným předem (indexer v testu neběží).
    fn open_indexed(files: &[(&str, &str)]) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(files);
        let vault = Vault::open(dir.path()).unwrap();
        let mut index = Index::open(&vault).unwrap();
        index.sync(&vault, &|_| {}).unwrap();
        let pages = index.pages().unwrap();
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.scripts.pages = Arc::new(pages);
        (dir, app)
    }

    #[test]
    fn blocks_run_over_the_vault_and_report_errors_with_lines() {
        let (_dir, mut app) = open_indexed(&[
            ("Projekty/A.md", "---\nstav: hotovo\n---\n#projekt\n"),
            ("Projekty/B.md", "---\nstav: běží\n---\n#projekt\n"),
            (
                "Dashboard.md",
                "# Přehled\n```samar-js\nconst p = vault.pages({ tag: 'projekt' });\nui.text(`${p.filter(x => x.props.stav === 'hotovo').length}/${p.length} hotovo`);\n```\n",
            ),
            ("Chyba.md", "úvod\n```samar-js\nui.text('a')\nnic()\n```\n"),
            (".samar/scripts/util.js", "export const hi = () => 'ahoj';"),
            (
                "Modul.md",
                "```samar-js\nimport { hi } from 'util';\nui.text(hi());\n```\n",
            ),
        ]);
        app.open_note("Dashboard.md");
        let _ = app.update(Message::Noop);
        assert_eq!(rows(&app), ["1/2 hotovo"]);

        app.open_note("Chyba.md");
        let _ = app.update(Message::Noop);
        let out = rows(&app);
        assert_eq!(out[0], "a");
        assert!(
            out[1].starts_with(
                "Chyba na řádku 2 bloku (4. řádek poznámky): neznámý název (proměnná nebo \
                 funkce neexistuje).\nInterpret hlásí: „ReferenceError"
            ),
            "{out:?}"
        );

        app.open_note("Modul.md");
        let _ = app.update(Message::Noop);
        assert_eq!(rows(&app), ["ahoj"]);
    }

    #[test]
    fn new_data_recomputes_and_a_disabled_module_renders_code() {
        let (dir, mut app) = open_indexed(&[
            ("A.md", "#x\n"),
            (
                "D.md",
                "```samar-js\nui.text(vault.pages({ tag: 'x' }).length)\n```\n",
            ),
        ]);
        app.open_note("D.md");
        let _ = app.update(Message::Noop);
        assert_eq!(rows(&app), ["1"]);
        // Nová poznámka s tagem: po nových stránkách z indexu se blok spočítá znovu.
        std::fs::write(dir.path().join("B.md"), "#x\n").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut index = Index::open(&vault).unwrap();
        index.sync(&vault, &|_| {}).unwrap();
        app.scripts.pages = Arc::new(index.pages().unwrap());
        app.rerun_scripts();
        assert_eq!(rows(&app), ["2"]);

        let _ = app.update(Message::ToggleModule(crate::app::modules::ModuleToggle {
            id: crate::app::modules::SCRIPTS,
            enable: false,
        }));
        // Na skriptech závisí další moduly: vypnutí se potvrzuje.
        let _ = app.update(Message::PromptSubmit);
        assert!(app.editor.script_sources().is_empty());
    }

    #[test]
    fn links_buttons_and_inputs_drive_the_block() {
        let (dir, mut app) = open_indexed(&[
            ("Cíl.md", "cíl\n"),
            (
                "Panel.md",
                "```samar-js\nconst n = Number(state.n || 0);\nconst who = ui.input('kdo', { label: 'Kdo' });\nui.text(`n = ${n}, kdo = ${who}`, ui.link('Cíl'));\nui.button('+1', () => setState('n', n + 1));\nui.button('Otevřít', { open: 'Cíl' });\nui.button('Rozbité', () => nic());\n```\n",
            ),
        ]);
        let send = |app: &mut Samar, hit: ScriptHit| {
            let _ = app.update(Message::Editor(crate::editor_view::Action::Script(hit)));
        };
        app.open_note("Panel.md");
        let _ = app.update(Message::Noop);
        assert_eq!(rows(&app), ["n = 0, kdo =  Cíl"]);
        let line = 0;
        send(&mut app, ScriptHit::Button { line, index: 0 });
        send(&mut app, ScriptHit::Button { line, index: 0 });
        assert_eq!(rows(&app), ["n = 2, kdo =  Cíl"]);

        send(
            &mut app,
            ScriptHit::Input {
                line,
                key: "kdo".into(),
                label: "Kdo".into(),
                value: String::new(),
            },
        );
        assert!(app.script_input.is_some());
        let _ = app.update(Message::Script(ScriptMessage::Input("Eva".into())));
        let _ = app.update(Message::Script(ScriptMessage::Submit));
        assert!(app.script_input.is_none());
        assert_eq!(rows(&app), ["n = 2, kdo = Eva Cíl"]);

        // Chyba v obsluze se ukáže v bloku.
        send(&mut app, ScriptHit::Button { line, index: 2 });
        assert!(
            rows(&app).iter().any(|r| r.contains("ReferenceError")),
            "{:?}",
            rows(&app)
        );

        send(&mut app, ScriptHit::Button { line, index: 1 });
        assert_eq!(
            app.workspace.as_ref().unwrap().note().unwrap().relative(),
            "Cíl.md"
        );
        app.open_note("Panel.md");
        send(&mut app, ScriptHit::Link("Cíl.md".into()));
        assert_eq!(
            app.workspace.as_ref().unwrap().note().unwrap().relative(),
            "Cíl.md"
        );
        send(&mut app, ScriptHit::Link("Nic".into()));
        assert!(app.notice.as_deref().unwrap().contains("neexistuje"));
        drop(dir);
    }

    /// Výstupy všech bloků poznámky v pořadí ohrad (popisky textů, buněk a položek).
    fn outputs(app: &Samar) -> Vec<String> {
        let mut sources: Vec<(usize, String)> = app
            .editor
            .script_sources()
            .into_iter()
            .filter_map(|s| Some((app.editor.script_line(&s)?, s)))
            .collect();
        sources.sort();
        sources
            .into_iter()
            .filter_map(|(_, source)| app.editor.scripts().get(&source).cloned())
            .map(|view| {
                let mut words: Vec<String> = Vec::new();
                for node in &view.nodes {
                    match node {
                        Node::Table { rows, .. } => {
                            for cell in rows.iter().flatten() {
                                words.push(cell.iter().map(samar_script::Inline::label).collect());
                            }
                        }
                        Node::Progress { label, .. } | Node::Button { label, .. } => {
                            words.push(label.clone());
                        }
                        Node::Text { parts } => {
                            words.push(parts.iter().map(samar_script::Inline::label).collect());
                        }
                        _ => {}
                    }
                }
                words.extend(view.error.clone());
                words.join(" | ")
            })
            .collect()
    }

    #[test]
    fn declarative_blocks_render_and_buttons_insert_templates() {
        let (_dir, mut app) = open_indexed(&[
            (
                "Projekty/A.md",
                "---\nstav: hotovo\n---\n#projekt\n- [x] a ✅ 2026-11-01\n",
            ),
            ("Projekty/B.md", "---\nstav: běží\n---\n#projekt\n- [ ] b\n"),
            (".samar/templates/den.md", "VLOŽENO"),
            (
                "Přehled.md",
                "```query\ntable stav\nfrom #projekt\nsort stav desc\n```\n\n```progress\nvalue: 1\nmax: 4\nlabel: Čtvrtina\n```\n\n```button\nlabel: Šablona\naction: template\ntemplate: den\n```\n\n```query\ntable a\nfrom Projekty\n```\n",
            ),
        ]);
        app.open_note("Přehled.md");
        let _ = app.update(Message::Noop);
        let out = outputs(&app);
        assert_eq!(out[0], "A | hotovo | B | běží");
        assert_eq!(out[1], "Čtvrtina");
        assert_eq!(out[2], "Šablona");
        assert!(
            out[3].starts_with("Chyba na řádku 2 bloku (21. řádek poznámky): FROM"),
            "{out:?}"
        );

        // Tlačítko vloží šablonu na místo kurzoru.
        app.editor.select_range(0..0);
        let line = app
            .editor
            .script_sources()
            .iter()
            .find(|s| s.starts_with("button"))
            .and_then(|s| app.editor.script_line(s))
            .unwrap();
        let _ = app.update(Message::Editor(crate::editor_view::Action::Script(
            ScriptHit::Button { line, index: 0 },
        )));
        assert!(
            app.editor.editor().text().starts_with("VLOŽENO```query"),
            "{}",
            app.editor.editor().text()
        );

        // Vypnutý modul ukáže deklarativní bloky jako kód, samar-js zůstane.
        let _ = app.update(Message::ToggleModule(crate::app::modules::ModuleToggle {
            id: crate::app::modules::DECLARATIVE,
            enable: false,
        }));
        assert!(app.editor.script_sources().is_empty());
    }

    #[test]
    fn modules_outside_the_scripts_folder_are_refused() {
        let dir = vault_dir(&[(".samar/scripts/ok.js", "export const x = 1;")]);
        let host = VaultHost {
            vault: Vault::open(dir.path()).unwrap(),
        };
        assert!(host.module("ok.js").is_ok());
        assert!(host.module("chybí.js").unwrap_err().contains("neexistuje"));
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::fs::write(outside.path().join("t.js"), "x").unwrap();
            std::os::unix::fs::symlink(
                outside.path().join("t.js"),
                dir.path().join(".samar/scripts/ven.js"),
            )
            .unwrap();
            assert!(host.module("ven.js").unwrap_err().contains("mimo vault"));
        }
        assert!(host.read(".samar/scripts/ok.js").is_none());
    }
}
