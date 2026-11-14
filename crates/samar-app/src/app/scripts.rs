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
use samar_script::{BlockOutput, Hit, Host, Limits, Node, Page, ScriptInput, TaskInfo};

use super::Samar;
use super::links::Pending;
use crate::editor_view::{ScriptResults, ScriptRow, ScriptView};

/// Složka sdílených modulů skriptů.
const SCRIPTS_FOLDER: &str = ".samar/scripts";

/// Stránky vaultu z indexu a spočítané výsledky bloků.
#[derive(Debug, Default)]
pub(super) struct Scripts {
    request: u64,
    pages: Arc<Vec<PageInfo>>,
    /// Výsledky podle (poznámka, zdroj bloku).
    results: HashMap<(String, String), ScriptView>,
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
        let root = std::fs::canonicalize(self.vault.root()).map_err(|e| e.to_string())?;
        let real = std::fs::canonicalize(&path).map_err(|_| missing())?;
        let link = std::fs::symlink_metadata(&path).map_err(|_| missing())?;
        if link.file_type().is_symlink() || !real.starts_with(root) {
            return Err(format!("modul {name} vede mimo vault"));
        }
        std::fs::read_to_string(real).map_err(|_| missing())
    }
}

/// Stránka z indexu, jak ji vidí skript.
fn page_of(info: &PageInfo) -> Page {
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
    let mtime = chrono::DateTime::from_timestamp_nanos(info.mtime_ns)
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%dT%H:%M:%S")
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

/// Výstup skriptu jako řádky bloku; `open` je řádek úvodní ohrady v poznámce.
fn view_of(output: BlockOutput, open: Option<usize>) -> ScriptView {
    let mut rows: Vec<ScriptRow> = output
        .nodes
        .into_iter()
        .flat_map(|node| match node {
            Node::Text { text } => text
                .lines()
                .map(|line| ScriptRow::Text(line.to_owned()))
                .collect::<Vec<_>>(),
        })
        .collect();
    if let Some(error) = output.error {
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
        rows.push(ScriptRow::Error(format!("{place}{}", error.message)));
    }
    if rows.is_empty() {
        rows.push(ScriptRow::Note("Skript nic nevypsal.".to_owned()));
    }
    ScriptView { rows }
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
                    let view = self.run_script(&note, &source);
                    self.scripts.results.insert(key, view.clone());
                    view
                }
            };
            map.insert(source, view);
        }
        self.editor.set_scripts(Arc::new(map));
    }

    fn run_script(&self, note: &str, source: &str) -> ScriptView {
        let Some(workspace) = &self.workspace else {
            return ScriptView::pending();
        };
        let input = ScriptInput {
            pages: self.scripts.pages.iter().map(page_of).collect(),
            tasks: self.tasks.all.iter().map(task_of).collect(),
            here: Some(note.to_owned()),
            state: BTreeMap::new(),
        };
        let host = Rc::new(VaultHost {
            vault: workspace.vault().clone(),
        });
        let output = samar_script::run_block(source, &input, host, Limits::default());
        view_of(output, self.editor.script_line(source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use samar_index::Index;

    fn rows(app: &Samar) -> Vec<String> {
        let sources = app.editor.script_sources();
        sources
            .first()
            .and_then(|source| app.editor.scripts().get(source))
            .map(|view| view.rows.iter().map(|r| r.text().to_owned()).collect())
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
        let _ = app.update(crate::app::Message::Noop);
        assert_eq!(rows(&app), ["1/2 hotovo"]);

        app.open_note("Chyba.md");
        let _ = app.update(crate::app::Message::Noop);
        let out = rows(&app);
        assert_eq!(out[0], "a");
        assert!(
            out[1].starts_with("Chyba na řádku 2 bloku (4. řádek poznámky): ReferenceError"),
            "{out:?}"
        );

        app.open_note("Modul.md");
        let _ = app.update(crate::app::Message::Noop);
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
        let _ = app.update(crate::app::Message::Noop);
        assert_eq!(rows(&app), ["1"]);
        // Nová poznámka s tagem: po nových stránkách z indexu se blok spočítá znovu.
        std::fs::write(dir.path().join("B.md"), "#x\n").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut index = Index::open(&vault).unwrap();
        index.sync(&vault, &|_| {}).unwrap();
        app.scripts.pages = Arc::new(index.pages().unwrap());
        app.rerun_scripts();
        assert_eq!(rows(&app), ["2"]);

        let _ = app.update(crate::app::Message::ToggleModule(
            crate::app::modules::ModuleToggle {
                id: crate::app::modules::SCRIPTS,
                enable: false,
            },
        ));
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
