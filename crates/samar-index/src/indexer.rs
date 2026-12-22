use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use samar_core::{EventKind, Vault, VaultEvent};

use crate::index::{Index, Progress, SyncReport};
use crate::links::{Excerpt, Mention, NoteSuggestion, OutgoingLink, Outline};
use crate::query::{Backlink, IndexedTask, PageInfo, SearchHit, TagCount};

/// Co se na pozadí s indexem děje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEvent {
    /// Probíhá indexace změněných souborů.
    Progress(Progress),
    /// Synchronizace s diskem doběhla.
    Synced(SyncReport),
    /// Index se po změně souborů aktualizoval; nese nový počet souborů v indexu.
    Updated(usize),
    /// Výsledek hledání z [`Indexer::search`]; `id` je číslo, se kterým se hledalo.
    Found {
        id: u64,
        hits: Result<Vec<SearchHit>, String>,
    },
    /// Odpověď na [`Indexer::lookup`]; `id` je číslo, se kterým se ptalo.
    Answered {
        id: u64,
        answer: Result<Answer, String>,
    },
    /// Index nejde otevřít nebo aktualizovat (text pro stavový řádek).
    Failed(String),
}

/// Dotaz na odkazy a obsah poznámek pro [`Indexer::lookup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// Odkazy z poznámky.
    Outgoing(String),
    /// Odkazy na poznámku z jiných.
    Backlinks(String),
    /// Zmínky názvu poznámky bez odkazu.
    Mentions { path: String, limit: usize },
    /// Návrhy cíle pro `[[dotaz`.
    Suggest { query: String, limit: usize },
    /// Nadpisy a bloky poznámky.
    Outline(String),
    /// Nadpisy a bloky poznámky, na kterou míří cíl odkazu psaného v poznámce `from`
    /// (prázdný cíl je `from`). Odpověď je [`Answer::Outline`].
    Fragments { from: String, target: String },
    /// Obsah, na který míří odkaz (embed, náhled).
    Excerpt {
        from: String,
        target: String,
        heading: Option<String>,
        block: Option<String>,
    },
    /// Cesta poznámky, na kterou míří cíl odkazu z poznámky `from` (relativní cesty od její složky).
    Resolve { from: String, target: String },
    /// Všechny tagy s počtem poznámek (panel tagů).
    Tags,
    /// Poznámky s tagem nebo jeho podtagem.
    TaggedFiles(String),
    /// Všechny úkoly vaultu (i hotové).
    Tasks,
    /// Všechny poznámky s tagy a vlastnostmi.
    Pages,
    /// Odkazy mezi poznámkami (graf).
    LinkPairs,
    /// Nejvýš tolik poznámek podle data poslední úpravy (widget Nedávné poznámky, ADR 0058).
    Recent(usize),
}

/// Odpověď na [`Lookup`] stejného druhu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Outgoing(Vec<OutgoingLink>),
    Backlinks(Vec<Backlink>),
    Mentions(Vec<Mention>),
    Suggestions(Vec<NoteSuggestion>),
    Outline(Outline),
    Excerpt(Option<Excerpt>),
    Resolved(Option<String>),
    Tags(Vec<TagCount>),
    Files(Vec<String>),
    Tasks(Vec<IndexedTask>),
    Pages(Vec<PageInfo>),
    LinkPairs(Vec<(String, String)>),
    Recent(Vec<crate::RecentNote>),
}

enum Command {
    Lookup {
        id: u64,
        lookup: Lookup,
    },
    Sync,
    /// Nové volby (vynechané složky) a následná synchronizace.
    Configure(crate::IndexOptions),
    /// Zahodit index a sestavit ho znovu.
    Rebuild,
    /// Změnila se cesta, která není poznámka (složka): má-li v ní index poznámky, nebo je to
    /// teď složka, proběhne úplná synchronizace.
    Folder(String),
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
        Self::spawn_with(vault, crate::IndexOptions::default(), on_event)
    }

    /// Jako [`Self::spawn`], s volbami (vynechané složky) platnými už od první synchronizace.
    pub fn spawn_with(
        vault: &Vault,
        options: crate::IndexOptions,
        on_event: impl Fn(IndexEvent) + Send + Sync + 'static,
    ) -> Self {
        let (commands, queue) = mpsc::channel();
        let vault = vault.clone();
        // Chybu při zakládání vlákna nahlásit nejde jinak než tichým nefunkčním indexem;
        // `commands` pak nemá příjemce a `request` jen nic neudělá.
        let _ = thread::Builder::new()
            .name("samar-index".into())
            .spawn(move || run(&vault, &queue, &on_event));
        let indexer = Self { commands };
        indexer.send(Command::Configure(options));
        indexer
    }

    /// Změní volby a znovu porovná vault (vynechané poznámky z indexu zmizí, ostatní přibudou).
    pub fn configure(&self, options: crate::IndexOptions) {
        self.send(Command::Configure(options));
    }

    /// Zahodí index a sestaví ho znovu od začátku.
    pub fn rebuild(&self) {
        self.send(Command::Rebuild);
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

    /// Zeptá se indexu na odkazy nebo obsah; odpověď přijde jako [`IndexEvent::Answered`] s týmž
    /// `id`. Dotazy se vyřizují v pořadí, před případnou synchronizací, která čeká ve frontě.
    pub fn lookup(&self, id: u64, lookup: Lookup) {
        self.send(Command::Lookup { id, lookup });
    }

    /// Přeindexuje podle změn zachycených watcherem. Jiné než `.md` soubory se ignorují.
    pub fn apply(&self, events: &[VaultEvent]) {
        for event in events {
            if !is_note(&event.path) {
                // Přejmenovaná, přesunutá nebo smazaná složka: poznámky v ní událost nemají.
                if may_be_folder(&event.path) {
                    self.send(Command::Folder(event.path.clone()));
                }
                if let EventKind::Renamed { from } = &event.kind
                    && may_be_folder(from)
                {
                    self.send(Command::Folder(from.clone()));
                }
                continue;
            }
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

/// Může cesta být složka? Soubor s jinou příponou (obrázek, PDF) poznámky neobsahuje.
fn may_be_folder(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        None => true,
        // Složka s tečkou v názvu („v1.2“) se pozná podle toho, co index ví (`Index::has_folder`).
        Some((_, ext)) => !matches!(
            ext.to_ascii_lowercase().as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "svg"
                | "pdf"
                | "canvas"
                | "json"
                | "toml"
                | "txt"
                | "csv"
                | "epub"
                | "mp3"
                | "mp4"
                | "excalidraw"
        ),
    }
}

/// Poznámka je `.md`; kresba Excalidraw (`.excalidraw.md`) nese JSON, ne text k hledání.
fn is_note(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        && !path.to_lowercase().ends_with(".excalidraw.md")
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
        for command in &batch {
            if let Command::Lookup { id, lookup } = command {
                let answer = answer(&index, lookup).map_err(|e| e.to_string());
                on_event(IndexEvent::Answered { id: *id, answer });
            }
        }
        batch.retain(|c| !matches!(c, Command::Lookup { .. }));
        if batch.is_empty() {
            continue;
        }
        let mut full = false;
        for command in &batch {
            match command {
                Command::Configure(options) => {
                    index.set_options(options.clone());
                    full = true;
                }
                Command::Folder(path) => {
                    full |=
                        vault.root().join(path).is_dir() || index.has_folder(path).unwrap_or(true);
                }
                Command::Sync => full = true,
                _ => {}
            }
        }
        if batch.iter().any(|c| matches!(c, Command::Rebuild)) {
            index = match index.rebuild(vault) {
                Ok(index) => index,
                Err(error) => {
                    on_event(IndexEvent::Failed(error.to_string()));
                    return;
                }
            };
            full = true;
        }
        batch.retain(|c| matches!(c, Command::Update(_) | Command::Remove(_)));
        if !full && batch.is_empty() {
            continue;
        }
        let result = if full {
            index
                .sync(vault, &|p| on_event(IndexEvent::Progress(p)))
                .map(IndexEvent::Synced)
        } else {
            apply_batch(&mut index, batch)
                .and_then(|()| index.file_count())
                .map(IndexEvent::Updated)
        };
        on_event(result.unwrap_or_else(|e| IndexEvent::Failed(e.to_string())));
    }
}

fn apply_batch(index: &mut Index, batch: Vec<Command>) -> Result<(), crate::IndexError> {
    for command in batch {
        match command {
            Command::Update(path) => index.update_file(&path)?,
            Command::Remove(path) => index.remove_file(&path)?,
            Command::Sync
            | Command::Configure(_)
            | Command::Rebuild
            | Command::Folder(_)
            | Command::Search { .. }
            | Command::Lookup { .. } => {}
        }
    }
    Ok(())
}

fn answer(index: &Index, lookup: &Lookup) -> Result<Answer, crate::IndexError> {
    Ok(match lookup {
        Lookup::Outgoing(path) => Answer::Outgoing(index.outgoing(path)?),
        Lookup::Backlinks(path) => Answer::Backlinks(index.backlinks(path)?),
        Lookup::Mentions { path, limit } => {
            Answer::Mentions(index.unlinked_mentions(path, *limit)?)
        }
        Lookup::Suggest { query, limit } => {
            Answer::Suggestions(index.suggest_notes(query, *limit)?)
        }
        Lookup::Outline(path) => Answer::Outline(index.outline(path)?),
        Lookup::Fragments { from, target } => Answer::Outline(index.outline_of(from, target)?),
        Lookup::Excerpt {
            from,
            target,
            heading,
            block,
        } => Answer::Excerpt(index.excerpt(from, target, heading.as_deref(), block.as_deref())?),
        Lookup::Resolve { from, target } => {
            Answer::Resolved(index.resolve_link_from(from, target)?)
        }
        Lookup::Tags => Answer::Tags(index.tags()?),
        Lookup::TaggedFiles(tag) => Answer::Files(index.files_with_tag_tree(tag)?),
        Lookup::Tasks => Answer::Tasks(index.tasks(false)?),
        Lookup::Pages => Answer::Pages(index.pages()?),
        Lookup::LinkPairs => Answer::LinkPairs(index.link_pairs()?),
        Lookup::Recent(limit) => Answer::Recent(index.recent_notes(*limit)?),
    })
}
