//! Úkoly v aplikaci: volby z `[tasks]` v `config.toml` (stavy, dokončování) a ID otevřených
//! úkolů vaultu z indexu, podle kterých editor pozná blokované úkoly (`⛔`).

use std::collections::HashSet;
use std::sync::Arc;

use samar_index::{Answer, IndexedTask, Lookup};
use samar_md::{NewInstance, StatusKind, TaskStatus, TaskStatuses};

use super::Samar;
use super::links::Pending;
use crate::editor_view::{Action, TaskRequest, TaskSettings};
use crate::workspace::Workspace;

/// Úkoly vaultu z indexu a číslo dotazu, na jehož odpověď se čeká.
#[derive(Debug, Default)]
pub(super) struct Tasks {
    pub request: u64,
    pub all: Arc<Vec<IndexedTask>>,
}

/// Volby úkolů z konfigurace vaultu a varování k chybným stavům.
fn settings_of(workspace: &Workspace) -> (TaskSettings, Vec<String>) {
    let (options, mut warnings) = workspace.task_options();
    let custom = options.statuses.into_iter().filter_map(|def| {
        let Some(kind) = StatusKind::parse(&def.kind) else {
            warnings.push(format!("Úkoly: neznámý druh stavu „{}“.", def.kind));
            return None;
        };
        let next = def.next.unwrap_or(if kind.is_closed() { ' ' } else { 'x' });
        Some(TaskStatus::new(def.symbol, &def.name, kind, next))
    });
    let statuses = TaskStatuses::with(custom.collect::<Vec<_>>());
    let settings = TaskSettings {
        statuses,
        done_date: options.done_date,
        cancelled_date: options.cancelled_date,
        new_instance: if options.recurrence_above {
            NewInstance::Above
        } else {
            NewInstance::Below
        },
        open_ids: HashSet::new(),
        all: Arc::default(),
        today: chrono::Local::now().date_naive(),
    };
    (settings, warnings)
}

/// ID otevřených úkolů (podle druhu jejich stavu).
fn open_ids(tasks: &[IndexedTask], statuses: &TaskStatuses) -> HashSet<String> {
    tasks
        .iter()
        .filter(|task| statuses.kind(task.status).is_open())
        .filter_map(|task| task.id.clone())
        .collect()
}

impl Samar {
    /// Načte volby úkolů z vaultu; chybné stavy ohlásí upozorněním.
    pub(super) fn load_tasks(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let (mut settings, warnings) = settings_of(workspace);
        settings.open_ids = open_ids(&self.tasks.all, &settings.statuses);
        settings.all = self.tasks.all.clone();
        self.set_task_settings(settings);
        if !warnings.is_empty() && self.notice.is_none() {
            self.notice = Some(warnings.join(" "));
        }
    }

    /// Předá volby úkolů oběma editorům (aktivnímu i odloženému v druhém panelu).
    fn set_task_settings(&mut self, settings: TaskSettings) {
        if **self.editor.tasks() == settings {
            return;
        }
        let settings = Arc::new(settings);
        self.editor.set_tasks(settings.clone());
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(Workspace::parked_editor_mut)
        {
            editor.set_tasks(settings);
        }
    }

    /// Vyřídí klik na úkol ve výsledku bloku `tasks`.
    pub(super) fn task_request(&mut self, request: TaskRequest) {
        match request {
            TaskRequest::Open { path, line } => {
                self.open_note(&path);
                let opened = self
                    .workspace
                    .as_ref()
                    .and_then(Workspace::note)
                    .is_some_and(|note| note.relative() == path);
                if opened {
                    self.editor.apply(Action::GotoLine(line));
                }
            }
            TaskRequest::Toggle { path, line, text } => {
                let settings = self.editor.tasks().clone();
                let Some(workspace) = &mut self.workspace else {
                    return;
                };
                if let Err(error) =
                    workspace.toggle_task_in_file(&path, line, &text, &settings, &mut self.editor)
                {
                    self.notice = Some(error);
                }
            }
        }
    }

    /// Zeptá se indexu na úkoly vaultu (po synchronizaci a každé změně).
    pub(super) fn refresh_tasks(&mut self) {
        if let Some(id) = self.ask_index(Lookup::Tasks, Pending::Tasks) {
            self.tasks.request = id;
        }
    }

    pub(super) fn tasks_answered(&mut self, id: u64, answer: Answer) {
        let Answer::Tasks(tasks) = answer else {
            return;
        };
        if id != self.tasks.request {
            return;
        }
        self.tasks.all = Arc::new(tasks);
        let mut settings = (**self.editor.tasks()).clone();
        settings.open_ids = open_ids(&self.tasks.all, &settings.statuses);
        settings.all = self.tasks.all.clone();
        settings.today = chrono::Local::now().date_naive();
        self.set_task_settings(settings);
    }
}
