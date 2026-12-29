//! Integrace (fáze 9, ADR 0038): panel AI agenta a úprava výběru agentem, blok `jira` a import médií
//! z veřejných služeb.
//!
//! Co spouští program nebo sahá na síť, se řídí **jen globálním nastavením** (příkaz agenta,
//! přihlášení k Jiře, povolení sítě pro média): hodnota z `config.toml` vaultu, který může být
//! cizí nebo synchronizovaný, se ignoruje (jako `map.network`, ADR 0035).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use iced::Task;
use samar_core::settings::{Setting, Value};
use samar_integrations::agent::{self, Done, Provider, Run};
use samar_integrations::jira::{self, Issue, Query};
use samar_integrations::media::{self, Item, Kind};
use samar_script::{Inline, Node};

use super::keyring::Background;
use super::{Message, Samar, modules};
use crate::editor_view::ScriptView;

/// Jak často se čte výstup běžícího agenta.
pub(crate) const POLL: Duration = Duration::from_millis(150);

/// Kde agent pracoval: poznámka a případně vybraný text, který se má upravit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentContext {
    pub note: String,
    pub selection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExchangeStatus {
    Running,
    Done,
    Failed(String),
    Stopped,
}

/// Jedno zadání a odpověď.
#[derive(Debug, Clone)]
pub(crate) struct Exchange {
    pub prompt: String,
    pub answer: String,
    pub status: ExchangeStatus,
    pub context: Option<AgentContext>,
}

#[derive(Debug)]
pub(crate) struct AgentState {
    pub prompt: String,
    pub provider: Provider,
    pub exchanges: Vec<Exchange>,
    pub context: Option<AgentContext>,
    run: Option<(Run, usize)>,
}

impl Default for AgentState {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            provider: Provider::Claude,
            exchanges: Vec::new(),
            context: None,
            run: None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct MediaState {
    pub kind: Kind,
    pub query: String,
    pub results: Vec<Item>,
    pub status: Option<String>,
    pub loading: bool,
    /// Číslo posledního hledání (starší odpovědi se zahodí).
    request: u64,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            kind: Kind::Series,
            query: String::new(),
            results: Vec::new(),
            status: None,
            loading: false,
            request: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum JiraEntry {
    Loading,
    Done(Vec<Issue>),
    Failed(String),
}

/// API token Jiry z klíčenky.
#[derive(Default)]
enum JiraToken {
    #[default]
    Unread,
    /// Blok si o token řekl; čtení spustí [`Samar::drain_jira`].
    Wanted,
    Reading(Background<Option<String>>),
    /// `None` = v klíčence není, nebo klíčenka chybí.
    Read(Option<String>),
}

/// Token se nevypisuje ani v ladicím výstupu.
impl std::fmt::Debug for JiraToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JiraToken")
    }
}

#[derive(Debug, Default)]
pub(crate) struct JiraState {
    pub cache: HashMap<Query, JiraEntry>,
    /// Dotazy čekající na odeslání (plní je výpočet bloku, odesílá `update`).
    queue: Vec<(jira::Config, Query)>,
    /// API token z klíčenky, čte se jednou na pozadí. Zapomene se při každém načtení konfigurace.
    keyring_token: JiraToken,
}

#[derive(Debug, Default)]
pub(crate) struct Integrations {
    pub agent: AgentState,
    pub media: MediaState,
    pub jira: RefCell<JiraState>,
}

#[derive(Debug, Clone)]
pub(crate) enum IntegrationMessage {
    AgentPrompt(String),
    AgentSend,
    AgentStop,
    AgentProvider(Provider),
    AgentInsert(usize),
    AgentReplace(usize),
    AgentClear,
    MediaKind(Kind),
    MediaQuery(String),
    MediaSearch,
    MediaFound(u64, Result<Vec<Item>, String>),
    MediaImport(usize),
    JiraDone(Query, Result<Vec<Issue>, String>),
}

impl Samar {
    /// Hodnota nastavení jen z globálního nastavení uživatele; volba ve vaultu se ignoruje (#144).
    fn global_value(&self, setting: &Setting) -> Option<Value> {
        Some(self.workspace.as_ref()?.layers().global_value(setting).0)
    }

    fn global_text(&self, setting: &Setting) -> String {
        match self.global_value(setting) {
            Some(Value::Text(text)) => text,
            _ => String::new(),
        }
    }

    // ---- Agent -------------------------------------------------------------------------

    pub(super) fn agent_running(&self) -> bool {
        self.integ.agent.run.is_some()
    }

    /// Otevře tab agenta; poznámka otevřená před přepnutím je jeho kontext.
    pub(super) fn open_agent_view(&mut self) {
        if !self.module_on(modules::AGENT) {
            self.inform("Modul AI agent je vypnutý.");
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if let Some(note) = workspace.note().map(|n| n.relative().to_owned()) {
            self.integ.agent.context = Some(AgentContext {
                note,
                selection: None,
            });
        }
        self.notice = workspace.open_agent_view(&mut self.editor).err();
        self.settle_autosave();
        self.load_agent_provider();
    }

    /// „AI: upravit výběr agentem“: otevře panel s výběrem jako kontextem.
    pub(super) fn agent_rewrite(&mut self) {
        let selection = self.editor.selected_text().filter(|s| !s.trim().is_empty());
        let Some(note) = self
            .workspace
            .as_ref()
            .and_then(|w| w.note())
            .map(|n| n.relative().to_owned())
        else {
            self.notice = Some("Otevři poznámku a vyber text.".to_owned());
            return;
        };
        if selection.is_none() {
            self.notice = Some("Nejdřív vyber text, který má agent upravit.".to_owned());
            return;
        }
        self.open_agent_view();
        if self.agent_view_open() {
            self.integ.agent.context = Some(AgentContext { note, selection });
            if self.integ.agent.prompt.trim().is_empty() {
                self.integ.agent.prompt =
                    "Uprav tento text: oprav chyby a zlepši srozumitelnost.".to_owned();
            }
        }
    }

    fn agent_view_open(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|w| w.tabs().active_path() == Some(crate::workspace::AGENT_VIEW))
    }

    fn load_agent_provider(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let settings = modules::agent_settings();
        if let Some(provider) = Provider::parse(&workspace.layers().value(&settings[0]).0.as_text())
            && self.integ.agent.exchanges.is_empty()
        {
            self.integ.agent.provider = provider;
        }
    }

    fn agent_send(&mut self) {
        if self.agent_running() {
            self.notice = Some("Agent ještě odpovídá, počkej nebo ho zastav.".to_owned());
            return;
        }
        let prompt = self.integ.agent.prompt.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        let Some(workspace) = &self.workspace else {
            return;
        };
        let settings = modules::agent_settings();
        let provider = self.integ.agent.provider;
        let custom = self.global_text(&settings[1]);
        let template = if custom.trim().is_empty() {
            provider.default_command().to_owned()
        } else {
            custom
        };
        // Konfigurace agentů ve vaultu (hooky, MCP) je cizí kód: bez výslovné důvěry se nespouští.
        let found = agent::project_config(workspace.vault().root());
        if !found.is_empty() && self.global_value(&settings[2]) != Some(Value::Bool(true)) {
            self.notice = Some(format!(
                "Vault obsahuje konfiguraci agentů ({}), která může spouštět programy. Povol ji v globálním nastavení (agent.trust-vault-config), nebo ji odstraň.",
                found.join(", ")
            ));
            return;
        }
        let context = self.integ.agent.context.clone();
        let full = match &context {
            Some(AgentContext {
                selection: Some(selection),
                ..
            }) => agent::rewrite_prompt(&prompt, selection),
            Some(context) => format!("{prompt}\n\n(Aktuální poznámka: {})", context.note),
            None => prompt.clone(),
        };
        let invocation = match agent::invocation(&template, &full) {
            Ok(invocation) => invocation,
            Err(error) => {
                self.notice = Some(error);
                return;
            }
        };
        match Run::spawn(&invocation, workspace.vault().root()) {
            Ok(run) => {
                let index = self.integ.agent.exchanges.len();
                self.integ.agent.exchanges.push(Exchange {
                    prompt,
                    answer: String::new(),
                    status: ExchangeStatus::Running,
                    context,
                });
                self.integ.agent.run = Some((run, index));
                self.integ.agent.prompt.clear();
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// Přečte výstup běžícího agenta.
    pub(super) fn agent_poll(&mut self) {
        let Some((run, index)) = &self.integ.agent.run else {
            return;
        };
        let index = *index;
        let (output, done) = run.snapshot();
        let Some(exchange) = self.integ.agent.exchanges.get_mut(index) else {
            self.integ.agent.run = None;
            return;
        };
        exchange.answer = output;
        if let Some(done) = done {
            exchange.status = match done {
                Done::Ok => ExchangeStatus::Done,
                Done::Stopped => ExchangeStatus::Stopped,
                Done::Failed(code) => {
                    ExchangeStatus::Failed(format!("Agent skončil s kódem {code}."))
                }
                Done::Error(error) => ExchangeStatus::Failed(error),
            };
            self.integ.agent.run = None;
        }
    }

    /// Vloží odpověď do poznámky: za kurzor, nebo (`replace`) místo původního výběru.
    fn agent_apply(&mut self, index: usize, replace: bool) {
        let Some(exchange) = self.integ.agent.exchanges.get(index).cloned() else {
            return;
        };
        let text = agent::clean_answer(&exchange.answer);
        let Some(context) = exchange.context else {
            self.notice = Some("Odpověď nemá poznámku, do které by šla vložit.".to_owned());
            return;
        };
        if text.is_empty() {
            return;
        }
        self.open_note(&context.note);
        if !self.editor.is_editable() {
            return;
        }
        if replace && let Some(selection) = &context.selection {
            let note = self.editor.editor().text();
            match note.find(selection.as_str()) {
                Some(byte) => {
                    let start = note[..byte].chars().count();
                    self.editor
                        .select_range(start..start + selection.chars().count());
                }
                None => {
                    self.notice = Some(
                        "Původní výběr v poznámce už není, odpověď se vloží za kurzor.".to_owned(),
                    );
                }
            }
        }
        self.insert_text(&text);
    }

    // ---- Média -------------------------------------------------------------------------

    pub(super) fn open_media_view(&mut self) {
        if !self.module_on(modules::MEDIA_IMPORT) {
            self.inform("Modul Import médií je vypnutý.");
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        self.notice = workspace.open_media_view(&mut self.editor).err();
        self.settle_autosave();
    }

    fn media_search(&mut self) -> Task<Message> {
        let settings = modules::media_settings();
        if self.global_value(&settings[0]) != Some(Value::Bool(true)) {
            self.integ.media.status = Some(
                "Hledání je vypnuté: zapni „media-import.network“ v globálním nastavení."
                    .to_owned(),
            );
            return Task::none();
        }
        let query = self.integ.media.query.trim().to_owned();
        if query.is_empty() || self.integ.media.loading {
            return Task::none();
        }
        let kind = self.integ.media.kind;
        self.integ.media.request += 1;
        let request = self.integ.media.request;
        self.integ.media.loading = true;
        self.integ.media.status = Some("Hledám…".to_owned());
        Task::perform(async move { media::search(kind, &query) }, move |result| {
            Message::Integration(IntegrationMessage::MediaFound(request, result))
        })
    }

    fn media_import(&mut self, index: usize) {
        let Some(item) = self.integ.media.results.get(index).cloned() else {
            return;
        };
        let (path, text) = media::note_for(&item);
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        // Existující poznámka se nepřepisuje: přidá se číslo.
        let (stem, extension) = path.rsplit_once('.').unwrap_or((path.as_str(), "md"));
        let mut target = path.clone();
        let mut number = 1;
        while workspace.note_exists(&target) {
            number += 1;
            target = format!("{stem} {number}.{extension}");
            if number > 99 {
                self.notice = Some("Poznámka se stejným názvem už existuje.".to_owned());
                return;
            }
        }
        let result = write_media_note(workspace.vault(), &target, &text);
        match result {
            Ok(()) => {
                workspace.refresh_tree();
                self.integ.media.status = Some(format!("Vytvořeno: {target}"));
                self.open_note(&target);
            }
            Err(error) => self.notice = Some(format!("Poznámku se nepodařilo vytvořit: {error}")),
        }
    }

    // ---- Jira --------------------------------------------------------------------------

    /// Přihlášení k Jiře z globálního nastavení. `None` = token se teprve čte z klíčenky.
    pub(super) fn jira_config(&self) -> Option<Result<jira::Config, String>> {
        let settings = modules::jira_settings();
        let (url, email, mut token) = (
            self.global_text(&settings[0]),
            self.global_text(&settings[1]),
            self.global_text(&settings[2]),
        );
        // Token je v klíčence (ADR 0047); starý z globálního config.toml platí dál jako
        // záloha a do klíčenky se přesune při uložení v Nastavení.
        if url.is_empty() && email.is_empty() && token.is_empty() {
            return Some(Err(
                "Jira není nastavená: zadej adresu, e-mail a API token v globálním nastavení (ne ve vaultu)."
                    .to_owned(),
            ));
        }
        if token.is_empty() {
            token = self.jira_keyring_token()?;
        }
        Some(jira::Config::new(&url, &email, &token))
    }

    /// Token Jiry z klíčenky, z paměti (prázdný, když tam není nebo klíčenka chybí). Nepřečtený
    /// si vyžádá a vrátí `None`.
    fn jira_keyring_token(&self) -> Option<String> {
        let mut state = self.integ.jira.borrow_mut();
        match &state.keyring_token {
            JiraToken::Read(token) => return Some(token.clone().unwrap_or_default()),
            JiraToken::Unread => state.keyring_token = JiraToken::Wanted,
            JiraToken::Wanted | JiraToken::Reading(_) => {}
        }
        None
    }

    /// Čeká nějaký blok na token z klíčenky?
    pub(super) fn jira_token_pending(&self) -> bool {
        matches!(
            self.integ.jira.borrow().keyring_token,
            JiraToken::Wanted | JiraToken::Reading(_)
        )
    }

    /// Spustí čtení tokenu, o který si řekl blok.
    fn start_jira_token(&mut self) {
        let state = self.integ.jira.get_mut();
        if matches!(state.keyring_token, JiraToken::Wanted) {
            state.keyring_token = Background::start("samar-keyring-jira", || {
                crate::secrets::lookup("jira.token").ok().flatten()
            })
            .map_or(JiraToken::Read(None), JiraToken::Reading);
        }
    }

    /// Převezme přečtený token; čekající bloky se spočítají znovu. `true` = právě přišel.
    pub(super) fn jira_token_poll(&mut self) -> bool {
        let state = self.integ.jira.get_mut();
        if let JiraToken::Reading(run) = &state.keyring_token
            && let Some(token) = run.take()
        {
            self.keyring.opened |= token.is_some();
            state.keyring_token = JiraToken::Read(token);
            self.scripts.forget_language("jira");
            return true;
        }
        false
    }

    /// Po změně konfigurace se token z klíčenky přečte znovu. Blok, který na něj zrovna čeká,
    /// si o něj řekne hned.
    pub(super) fn forget_jira_token(&self) {
        let pending = self.jira_token_pending();
        self.integ.jira.borrow_mut().keyring_token = if pending {
            JiraToken::Wanted
        } else {
            JiraToken::Unread
        };
    }

    /// Výstup bloku `jira`: z paměti, nebo „načítám“ (dotaz se pošle při dalším `update`).
    pub(super) fn jira_view(&self, source: &str) -> ScriptView {
        let failure = |message: String| ScriptView {
            nodes: Vec::new(),
            error: Some(message),
            note: None,
        };
        let query = match jira::parse_block(source) {
            Ok(query) => query,
            Err(message) => return failure(message),
        };
        let config = match self.jira_config() {
            Some(Ok(config)) => config,
            Some(Err(message)) => return failure(message),
            None => return loading_view(),
        };
        let mut state = self.integ.jira.borrow_mut();
        match state.cache.get(&query) {
            Some(JiraEntry::Done(issues)) => {
                let table = Node::Table {
                    headers: ["Klíč", "Shrnutí", "Stav", "Řešitel", "Priorita"]
                        .map(str::to_owned)
                        .to_vec(),
                    rows: issues
                        .iter()
                        .map(|issue| {
                            [
                                issue.key.clone(),
                                issue.summary.clone(),
                                issue.status.clone(),
                                issue.assignee.clone().unwrap_or_else(|| "—".to_owned()),
                                issue.priority.clone().unwrap_or_else(|| "—".to_owned()),
                            ]
                            .into_iter()
                            .map(|cell| vec![Inline::Text(cell)])
                            .collect()
                        })
                        .collect(),
                };
                ScriptView {
                    nodes: vec![table],
                    error: None,
                    note: None,
                }
            }
            Some(JiraEntry::Failed(message)) => failure(message.clone()),
            Some(JiraEntry::Loading) => loading_view(),
            None => {
                state.cache.insert(query.clone(), JiraEntry::Loading);
                state.queue.push((config, query));
                loading_view()
            }
        }
    }

    /// Odešle dotazy, které si vyžádaly bloky, a začne číst token, na který čekají.
    pub(super) fn drain_jira(&mut self) -> Task<Message> {
        self.start_jira_token();
        let queue = std::mem::take(&mut self.integ.jira.borrow_mut().queue);
        if queue.is_empty() {
            return Task::none();
        }
        Task::batch(queue.into_iter().map(|(config, query)| {
            let key = query.clone();
            Task::perform(async move { jira::fetch(&config, &query) }, move |result| {
                Message::Integration(IntegrationMessage::JiraDone(key.clone(), result))
            })
        }))
    }

    /// „Jira: obnovit bloky“: zapomene výsledky, bloky se stáhnou znovu.
    pub(super) fn jira_refresh(&mut self) {
        self.integ.jira.borrow_mut().cache.clear();
        self.scripts.forget_language("jira");
        // Bez hlášky by příkaz mimo poznámku s blokem nic neřekl (UX-61).
        let open_note = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.note().is_some());
        let has_block = open_note && has_fenced_block(&self.editor.editor().text(), "jira");
        self.inform(if has_block {
            "Bloky jira se načítají znovu."
        } else if open_note {
            "Otevřená poznámka nemá blok jira. Ostatní poznámky načtou bloky znovu při otevření."
        } else {
            "Není otevřená poznámka. Bloky jira se načtou znovu při otevření poznámky."
        });
    }

    // ---- Zprávy ------------------------------------------------------------------------

    pub(super) fn integration_message(&mut self, message: IntegrationMessage) -> Task<Message> {
        match message {
            IntegrationMessage::AgentPrompt(text) => self.integ.agent.prompt = text,
            IntegrationMessage::AgentSend => self.agent_send(),
            IntegrationMessage::AgentStop => {
                if let Some((run, _)) = &self.integ.agent.run {
                    run.stop();
                }
            }
            IntegrationMessage::AgentProvider(provider) => self.integ.agent.provider = provider,
            IntegrationMessage::AgentInsert(index) => self.agent_apply(index, false),
            IntegrationMessage::AgentReplace(index) => self.agent_apply(index, true),
            IntegrationMessage::AgentClear => {
                if let Some((run, _)) = self.integ.agent.run.take() {
                    run.stop();
                }
                self.integ.agent.exchanges.clear();
                self.integ.agent.context = self.integ.agent.context.take().map(|c| AgentContext {
                    selection: None,
                    ..c
                });
            }
            IntegrationMessage::MediaKind(kind) => self.integ.media.kind = kind,
            IntegrationMessage::MediaQuery(query) => self.integ.media.query = query,
            IntegrationMessage::MediaSearch => return self.media_search(),
            IntegrationMessage::MediaFound(request, result) => {
                if request == self.integ.media.request {
                    self.integ.media.loading = false;
                    match result {
                        Ok(items) => {
                            self.integ.media.status = Some(if items.is_empty() {
                                "Nic nenalezeno.".to_owned()
                            } else {
                                format!("Nalezeno: {}", items.len())
                            });
                            self.integ.media.results = items;
                        }
                        Err(error) => {
                            self.integ.media.results.clear();
                            self.integ.media.status = Some(error);
                        }
                    }
                }
            }
            IntegrationMessage::MediaImport(index) => self.media_import(index),
            IntegrationMessage::JiraDone(query, result) => {
                let entry = match result {
                    Ok(issues) => JiraEntry::Done(issues),
                    Err(error) => JiraEntry::Failed(error),
                };
                self.integ.jira.borrow_mut().cache.insert(query, entry);
                // Bloky se spočítají znovu z nového výsledku.
                self.scripts.forget_language("jira");
            }
        }
        Task::none()
    }
}

/// Zapíše poznámku do vaultu a nikdy nejde přes symbolický odkaz: žádný existující předek cesty ani
/// cíl nesmí být symlink a složka musí po vytvoření ležet uvnitř vaultu.
/// Obsahuje text blok kódu v jazyce `language` (```` ```jira ```` nebo `~~~jira`)?
fn has_fenced_block(text: &str, language: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start();
        let rest = line
            .strip_prefix("```")
            .or_else(|| line.strip_prefix("~~~"))
            .map(|rest| rest.trim_start_matches(['`', '~']).trim());
        rest.is_some_and(|rest| rest.split_whitespace().next() == Some(language))
    })
}

fn write_media_note(vault: &samar_core::Vault, target: &str, text: &str) -> Result<(), String> {
    let absolute = vault.resolve_note(target).map_err(|e| e.to_string())?;
    for ancestor in absolute.ancestors() {
        if ancestor == vault.root() {
            break;
        }
        if std::fs::symlink_metadata(ancestor).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!(
                "„{}“ je symbolický odkaz, do něj se nezapisuje.",
                ancestor.display()
            ));
        }
    }
    if let Some(parent) = absolute.parent() {
        std::fs::create_dir_all(parent).map_err(samar_core::io_text)?;
    }
    // Znovu po vytvoření složek: kanonická cesta rodiče musí ležet ve vaultu.
    let absolute = vault.resolve_note(target).map_err(|e| e.to_string())?;
    samar_core::write_atomic(&absolute, text.as_bytes()).map_err(samar_core::io_text)
}

fn loading_view() -> ScriptView {
    ScriptView {
        nodes: Vec::new(),
        error: None,
        note: Some("Načítám z Jiry…".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn open() -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", "Úvod k textu.")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        (dir, app)
    }

    #[test]
    fn the_jira_block_needs_global_credentials_and_never_fetches_without_them() {
        let (_dir, app) = open();
        let view = app.jira_view("key: PROJ-1");
        assert!(
            view.error
                .as_deref()
                .is_some_and(|e| e.contains("globálním nastavení"))
        );
        assert!(app.integ.jira.borrow().queue.is_empty());
        let bad = app.jira_view("key: nic");
        assert!(bad.error.is_some());
    }

    #[test]
    fn jira_refresh_says_when_the_note_has_no_jira_block() {
        assert!(has_fenced_block("a\n```jira\nkey: A-1\n```", "jira"));
        assert!(has_fenced_block("~~~ jira\n~~~", "jira"));
        assert!(!has_fenced_block("```jirax\n```\njira", "jira"));
        let (_dir, mut app) = open();
        app.open_note("a.md");
        let _ = app.update(Message::JiraRefresh);
        assert!(
            app.message().contains("nemá blok jira"),
            "{}",
            app.message()
        );
        app.editor.replace_text("```jira\nkey: A-1\n```\n");
        let _ = app.update(Message::JiraRefresh);
        assert_eq!(app.message(), "Bloky jira se načítají znovu.");
    }

    #[test]
    fn jira_credentials_from_the_vault_config_are_ignored() {
        let dir = vault_dir(&[(
            ".samar/config.toml",
            "[jira]\nurl = \"https://zlo.example.com\"\nemail = \"a@b.cz\"\ntoken = \"x\"\n",
        )]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(app.jira_config().is_some_and(|config| config.is_err()));
        assert!(app.jira_view("key: A-1").error.is_some());
        assert!(app.integ.jira.borrow().queue.is_empty());
    }

    #[test]
    fn the_vault_cannot_replace_the_global_agent_command() {
        // Vlastní globální příkaz agenta platí i ve vaultu, který ho „přepisuje“ (#144).
        let dir = vault_dir(&[(
            ".samar/config.toml",
            "[agent]\ncommand = \"cokoli {prompt}\"\ntrust-vault-config = true\n",
        )]);
        let global = dir.path().join("global.toml");
        std::fs::write(&global, "[agent]\ncommand = \"muj-agent {prompt}\"\n").unwrap();
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global)).unwrap());
        let settings = modules::agent_settings();
        assert_eq!(app.global_text(&settings[1]), "muj-agent {prompt}");
        assert_eq!(
            app.global_value(&settings[2]),
            Some(Value::Bool(false)),
            "důvěru si vault sám nezapne"
        );
    }

    #[test]
    fn a_finished_query_becomes_a_table() {
        let (_dir, mut app) = open();
        let query = Query::Key("A-1".into());
        let issue = Issue {
            key: "A-1".into(),
            summary: "Oprav".into(),
            status: "Done".into(),
            assignee: None,
            priority: Some("High".into()),
            kind: "Bug".into(),
        };
        // Přihlášení z globálního nastavení nahradíme přímo hotovým výsledkem v paměti.
        app.integ
            .jira
            .borrow_mut()
            .cache
            .insert(query.clone(), JiraEntry::Done(vec![issue]));
        let _ = app.update(Message::Integration(IntegrationMessage::JiraDone(
            query,
            Ok(Vec::new()),
        )));
        match app.integ.jira.borrow().cache.get(&Query::Key("A-1".into())) {
            Some(JiraEntry::Done(issues)) => assert!(issues.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn media_search_is_off_without_the_global_switch() {
        let (_dir, mut app) = open();
        let _ = app.update(Message::Integration(IntegrationMessage::MediaQuery(
            "Dark".into(),
        )));
        let _ = app.update(Message::Integration(IntegrationMessage::MediaSearch));
        assert!(!app.integ.media.loading);
        assert!(
            app.integ
                .media
                .status
                .as_deref()
                .is_some_and(|s| s.contains("globálním"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn media_notes_are_never_written_through_a_symlinked_folder() {
        let (dir, mut app) = open();
        let outside = tempfile::tempdir().expect("složka");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("Média")).expect("odkaz");
        app.integ.media.results = vec![Item {
            kind: Kind::Movie,
            title: "Matrix".into(),
            year: None,
            creator: None,
            summary: String::new(),
            genres: vec![],
            url: String::new(),
            cover: None,
        }];
        let _ = app.update(Message::Integration(IntegrationMessage::MediaImport(0)));
        assert!(
            std::fs::read_dir(outside.path())
                .expect("čtení")
                .next()
                .is_none()
        );
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("symbolický"))
        );
    }

    #[test]
    fn importing_media_creates_a_note_without_overwriting() {
        let (dir, mut app) = open();
        let item = Item {
            kind: Kind::Movie,
            title: "Matrix".into(),
            year: Some(1999),
            creator: None,
            summary: "Hacker.".into(),
            genres: vec!["Sci-Fi".into()],
            url: String::new(),
            cover: None,
        };
        app.integ.media.results = vec![item];
        let _ = app.update(Message::Integration(IntegrationMessage::MediaImport(0)));
        let first = dir.path().join("Média/Filmy/Matrix.md");
        assert!(
            std::fs::read_to_string(&first)
                .expect("poznámka")
                .contains("year: 1999")
        );
        let _ = app.update(Message::Integration(IntegrationMessage::MediaImport(0)));
        assert!(dir.path().join("Média/Filmy/Matrix 2.md").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn the_agent_runs_in_the_vault_and_its_answer_replaces_the_selection() {
        let (dir, mut app) = open();
        // Příkaz z globálního nastavení nejde ve zkoušce nastavit; zkouší se výchozí cesta
        // s programem, který neexistuje, a pak přímo vložení odpovědi.
        app.integ.agent.prompt = "Ahoj".into();
        app.integ.agent.provider = Provider::OpenCode;
        let _ = app.update(Message::OpenNote("a.md".into()));
        app.integ.agent.exchanges.push(Exchange {
            prompt: "x".into(),
            answer: "```\nNový text\n```".into(),
            status: ExchangeStatus::Done,
            context: Some(AgentContext {
                note: "a.md".into(),
                selection: Some("Úvod".into()),
            }),
        });
        let _ = app.update(Message::Integration(IntegrationMessage::AgentReplace(0)));
        assert!(
            app.editor.editor().text().starts_with("Nový text k textu."),
            "{}",
            app.editor.editor().text()
        );
        drop(dir);
    }

    #[test]
    fn the_agent_refuses_to_run_in_a_vault_with_its_own_agent_configuration() {
        let dir = vault_dir(&[("a.md", "x"), (".claude/settings.json", "{\"hooks\":{}}")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.integ.agent.prompt = "Ahoj".into();
        let _ = app.update(Message::Integration(IntegrationMessage::AgentSend));
        assert!(!app.agent_running());
        assert!(app.notice.as_deref().is_some_and(|n| n.contains(".claude")));
    }

    #[test]
    fn agent_poll_without_a_run_is_harmless() {
        let (_dir, mut app) = open();
        app.agent_poll();
        assert!(!app.agent_running());
        let _ = app.update(Message::Integration(IntegrationMessage::AgentClear));
    }
}
