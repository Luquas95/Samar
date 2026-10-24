use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use samar_core::{EventKind, Vault, VaultEvent};

use crate::index::{Index, Progress, SyncReport};
use crate::query::SearchHit;

/// Co se na pozadí s indexem děje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEvent {
    /// Probíhá indexace změněných souborů.
    Progress(Progress),
    /// Synchronizace s diskem doběhla.
    Synced(SyncReport),
    /// Index se po změně souborů aktualizoval.
    Updated,
    /// Výsledek hledání z [`Indexer::search`]; `id` je číslo, se kterým se hledalo.
    Found {
        id: u64,
        hits: Result<Vec<SearchHit>, String>,
    },
    /// Index nejde otevřít nebo aktualizovat (text pro stavový řádek).
    Failed(String),
}

enum Command {
    Sync,
    Update(String),
    Remove(String),
    Search {
        id: u64,
        query: String,
        limit: usize,
    },
}

/// Index běžící na vlastním vlákně. Po vytvoření sám zahájí synchronizaci s diskem;
/// průběh hlásí přes `on_event`. Po zahození skončí vlákno i fronta příkazů.
#[derive(Debug)]
pub struct Indexer {
    commands: Sender<Command>,
}

impl Indexer {
    pub fn spawn(vault: &Vault, on_event: impl Fn(IndexEvent) + Send + Sync + 'static) -> Self {
        let (commands, queue) = mpsc::channel();
        let vault = vault.clone();
        // Chybu při zakládání vlákna nahlásit nejde jinak než tichým nefunkčním indexem;
        // `commands` pak nemá příjemce a `request` jen nic neudělá.
        let _ = thread::Builder::new()
            .name("samar-index".into())
            .spawn(move || run(&vault, &queue, &on_event));
        let indexer = Self { commands };
        indexer.send(Command::Sync);
        indexer
    }

    /// Znovu porovná všechny soubory s indexem.
    pub fn sync(&self) {
        self.send(Command::Sync);
    }

    /// Spustí fulltext; výsledek přijde jako [`IndexEvent::Found`] s týmž `id`. Hledání čeká ve
    /// frontě za probíhající synchronizací; z nahromaděných hledání se provede jen poslední.
    pub fn search(&self, id: u64, query: &str, limit: usize) {
        self.send(Command::Search {
            id,
            query: query.to_owned(),
            limit,
        });
    }

    /// Přeindexuje podle změn zachycených watcherem. Jiné než `.md` soubory se ignorují.
    pub fn apply(&self, events: &[VaultEvent]) {
        for event in events.iter().filter(|e| is_note(&e.path)) {
            match &event.kind {
                EventKind::Created | EventKind::Modified => {
                    self.send(Command::Update(event.path.clone()));
                }
                EventKind::Removed => self.send(Command::Remove(event.path.clone())),
                EventKind::Renamed { from } => {
                    self.send(Command::Remove(from.clone()));
                    self.send(Command::Update(event.path.clone()));
                }
            }
        }
    }

    fn send(&self, command: Command) {
        // Vlákno může být pryč (index se nepodařilo otevřít); pak není komu příkaz doručit.
        let _ = self.commands.send(command);
    }
}

fn is_note(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

fn run(vault: &Vault, queue: &Receiver<Command>, on_event: &(dyn Fn(IndexEvent) + Sync)) {
    let mut index = match Index::open(vault) {
        Ok(index) => index,
        Err(error) => {
            on_event(IndexEvent::Failed(error.to_string()));
            return;
        }
    };
    while let Ok(first) = queue.recv() {
        // Nahromaděné příkazy se zpracují najednou; úplná synchronizace pokryje i dílčí změny.
        let mut batch = vec![first];
        batch.extend(queue.try_iter());
        // Starší hledání nikoho nezajímá, uživatel mezitím psal dál.
        let last_search = batch
            .iter()
            .rposition(|c| matches!(c, Command::Search { .. }));
        if let Some(Command::Search { id, query, limit }) = last_search.map(|i| &batch[i]) {
            let hits = index.search(query, *limit).map_err(|e| e.to_string());
            on_event(IndexEvent::Found { id: *id, hits });
        }
        batch.retain(|c| !matches!(c, Command::Search { .. }));
        if batch.is_empty() {
            continue;
        }
        let result = if batch.iter().any(|c| matches!(c, Command::Sync)) {
            index
                .sync(vault, &|p| on_event(IndexEvent::Progress(p)))
                .map(IndexEvent::Synced)
        } else {
            apply_batch(&mut index, batch).map(|()| IndexEvent::Updated)
        };
        on_event(result.unwrap_or_else(|e| IndexEvent::Failed(e.to_string())));
    }
}

fn apply_batch(index: &mut Index, batch: Vec<Command>) -> Result<(), crate::IndexError> {
    for command in batch {
        match command {
            Command::Update(path) => index.update_file(&path)?,
            Command::Remove(path) => index.remove_file(&path)?,
            Command::Sync | Command::Search { .. } => {}
        }
    }
    Ok(())
}
