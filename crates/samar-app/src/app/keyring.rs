//! Klíčenka na pozadí. `secret-tool` čeká na odpověď klíčenky, a je-li zamčená, i na uživatele;
//! okno mezitím nesmí stát. Každé čtení, zápis i mazání proto běží ve vlastním vlákně
//! ([`Background`]), výsledek převezme [`Samar::keyring_poll`] při tiku a do té doby aplikace
//! tiká častěji (`sync_tick`).
//!
//! Tady je kontrola, jestli jsou hesla uložená (stránka Vaulty), ukládání tajných voleb
//! z Nastavení (i dotaz, když je klíčenka nepřevezme) a čekání se zavřením aplikace. Ukládání
//! připojení a odpojení je v `sync_connections`, token Jiry v `integrations`, nedokončené mazání
//! v `keyring_cleanup`.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iced::Task;
use samar_core::settings::{Value, write_secret_value, write_value};

use super::keyring_cleanup::Leftovers;
use super::settings::{After, Scope, field_id};
use super::sync_connections::Disconnect;
use super::vaults::Hidden;
use super::{Message, Prompt, Samar};
use crate::secrets;

/// Jak často se kontroluje, jestli klíčenka odpověděla.
pub(super) const KEYRING_POLL: Duration = Duration::from_millis(100);

/// Aplikace se má zavřít, ale klíčenka ještě nedokončila zápis.
pub(super) const EXIT_WAITS: &str =
    "Čekám na klíčenku, pak se aplikace zavře. Dalším zavřením okna se čekání přeskočí.";

/// Práce ve vlastním vlákně a místo pro její výsledek.
pub(super) struct Background<T>(Arc<Mutex<Option<T>>>);

/// Výsledek může být heslo, do ladicího výstupu proto nepatří.
impl<T> std::fmt::Debug for Background<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Background")
    }
}

impl<T: Send + 'static> Background<T> {
    pub(super) fn start(
        name: &str,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Self, String> {
        let slot = Arc::new(Mutex::new(None));
        let done = Arc::clone(&slot);
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let result = work();
                *done.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            })
            .map_err(|error| format!("Práci s klíčenkou se nepodařilo spustit: {error}"))?;
        Ok(Self(slot))
    }

    /// Výsledek, pokud už je hotový (vydá se jen jednou).
    pub(super) fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Co klíčence je, srozumitelně podle technické chyby `error` (ta bývá anglicky od `secret-tool`).
fn trouble(error: &str) -> &'static str {
    let error = error.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| error.contains(word));
    if has(&["chybí secret-tool"]) {
        "chybí program secret-tool z balíčku libsecret."
    } else if has(&["locked", "dismissed", "cancel", "zamčen"]) {
        "systémová klíčenka je zamčená."
    } else if has(&[
        "d-bus",
        "dbus",
        "org.freedesktop",
        "autolaunch",
        "connect",
        "not provided",
        "no such file",
    ]) {
        "systémová klíčenka neběží."
    } else {
        "systémová klíčenka neodpověděla správně."
    }
}

/// Je heslo uložené? Samotné heslo tu nikdy není.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SecretState {
    /// Klíčenka ještě neodpověděla; nese klíč, na který se jí aplikace ptá.
    Checking(String),
    Saved,
    /// Čitelně v souboru nastavení (bez klíčenky).
    Plain,
    Missing,
    /// Klíčenka odpověděla chybou.
    Unknown(String),
}

impl SecretState {
    /// Zeptá se klíčenky (na vlákně pozadí).
    fn look(key: &str) -> Self {
        match secrets::lookup(key) {
            Ok(Some(_)) => Self::Saved,
            Ok(None) => Self::Missing,
            Err(error) => Self::Unknown(error),
        }
    }

    /// Nejde to zjistit, protože je klíčenka zamčená?
    pub(super) fn locked(&self) -> bool {
        matches!(self, Self::Unknown(error) if secrets::is_locked(error))
    }

    /// Popis stavu pro kartu vaultu.
    pub(super) fn text(&self) -> String {
        match self {
            Self::Checking(_) => "Zjišťuji…".to_owned(),
            Self::Saved => "uložené v klíčence".to_owned(),
            Self::Plain => "uložené čitelně v souboru nastavení aplikace".to_owned(),
            Self::Missing => "není uložené".to_owned(),
            Self::Unknown(error) => format!("nejde zjistit, {}", trouble(error)),
        }
    }

    /// Technický důvod z klíčenky, pro bublinu.
    pub(super) fn detail(&self) -> Option<&str> {
        match self {
            Self::Unknown(error) => Some(error),
            _ => None,
        }
    }

    /// Nápověda v prázdném poli formuláře.
    pub(super) fn placeholder(&self) -> &'static str {
        match self {
            Self::Checking(_) => "zjišťuji, jestli je uložené…",
            Self::Saved | Self::Plain => "uložené, ponech prázdné",
            Self::Unknown(_) if self.locked() => "nejde zjistit, klíčenka je zamčená",
            Self::Missing | Self::Unknown(_) => "",
        }
    }

    /// Doplní odpověď klíčenky.
    pub(super) fn resolve(&mut self, found: &HashMap<String, Self>) {
        if let Self::Checking(key) = self
            && let Some(state) = found.get(key)
        {
            *self = state.clone();
        }
    }
}

/// Tajná volba Nastavení, která se právě ukládá do klíčenky, nebo z ní maže.
#[derive(Debug)]
struct OptionSave {
    key: &'static str,
    /// `None` = heslo se maže.
    secret: Option<Hidden>,
    /// Nový pokus z dotazu: pole po něm dostane zpátky klávesnici.
    again: bool,
    run: Background<Result<(), String>>,
}

/// Tajná volba, kterou klíčenka nepřevzala. Bez rozhodnutí uživatele se nikam nezapíše.
#[derive(Debug)]
struct OptionQuestion {
    key: &'static str,
    secret: Hidden,
    locked: bool,
}

/// Odpověď na dotaz, co s tajnou volbou, kterou klíčenka nepřevzala.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlainAnswer {
    /// Zkusit klíčenku znovu.
    Retry,
    /// Uložit čitelně do globálního `config.toml`.
    Plain,
    /// Neukládat.
    Drop,
}

/// Rozdělaná práce s klíčenkou.
#[derive(Debug, Default)]
pub(crate) struct Keyring {
    check: Option<Background<HashMap<String, SecretState>>>,
    /// Během kontroly se něco změnilo: její výsledek neplatí a zkontroluje se to znovu.
    check_again: bool,
    /// Uživatel chce klíčenku odemknout: příští kontrola o to požádá.
    pub(super) unlock: bool,
    options: Vec<OptionSave>,
    /// Volby, které čekají na rozhodnutí uživatele; ptá se na ně po jedné.
    questions: Vec<OptionQuestion>,
    /// Klíčenka právě něco vydala nebo uložila, je tedy odemčená.
    pub(super) opened: bool,
    pub(super) leftovers: Leftovers,
    pub(super) disconnects: Vec<Disconnect>,
    /// Zavření aplikace čeká na dokončení zápisu.
    pub(super) exit_waits: bool,
    /// Aplikace se už zavírá.
    pub(super) exiting: bool,
}

impl Samar {
    /// Zapisuje se do klíčenky (nebo z ní maže) něco, co by zavření aplikace přerušilo?
    pub(super) fn keyring_writing(&self) -> bool {
        self.sync_saving()
            || !self.keyring.options.is_empty()
            || !self.keyring.disconnects.is_empty()
    }

    /// Čeká se na odpověď klíčenky?
    pub(super) fn keyring_busy(&self) -> bool {
        self.keyring_writing()
            || self.keyring.check.is_some()
            || self.leftovers_cleaning()
            || self.jira_token_pending()
    }

    /// Převezme, co klíčenka mezitím dokončila.
    pub(super) fn keyring_poll(&mut self) -> Task<Message> {
        self.check_poll();
        // Klíčenku mohla odemknout i práce s jiným heslem.
        if self.option_saves_poll() | self.jira_token_poll() {
            self.refresh_shown_vaults();
        }
        let mut task = Task::none();
        if let Some(done) = self.sync_save_poll() {
            task = self.vault_saved(done);
        }
        for (vault, failed) in self.sync_disconnect_poll() {
            self.vault_disconnected(&vault, failed);
        }
        self.leftovers_poll();
        if std::mem::take(&mut self.keyring.opened) {
            self.sweep_leftovers();
        }
        // Dotaz nesmí překrýt jiný dialog; ukáže se, až se ten zavře.
        if self.secret_option_waits() && !self.overlay_open() {
            self.show_secret_option();
            task = Task::batch([task, self.settings_effects()]);
        }
        if self.keyring.exit_waits && !self.keyring_writing() {
            self.keyring.exit_waits = false;
            task = Task::batch([task, self.close_requested()]);
        }
        task
    }

    /// Čeká zavření aplikace na klíčenku?
    pub(super) fn exit_pending(&self) -> bool {
        let after_form = self
            .settings
            .as_ref()
            .is_some_and(|window| window.vaults.after == Some(After::Exit));
        self.keyring_writing() && (self.keyring.exit_waits || after_form)
    }

    /// Něco se neuložilo: aplikace zůstane otevřená, ať je chyba vidět.
    pub(super) fn cancel_exit(&mut self) {
        self.keyring.exit_waits = false;
        if let Some(window) = &mut self.settings {
            window.vaults.after.take_if(|after| *after == After::Exit);
        }
    }

    /// Zjistí na pozadí, která hesla ukázaná na stránce Vaulty jsou uložená. O odemčení zamčené
    /// klíčenky žádá, jen když o to uživatel stojí ([`Keyring::unlock`]), a nejvýš jednou.
    pub(super) fn check_secrets(&mut self) {
        if self.keyring.check.is_some() {
            self.keyring.check_again = true;
            return;
        }
        let Some(window) = &mut self.settings else {
            return;
        };
        let keys: BTreeSet<String> = window
            .vaults
            .secrets()
            .filter_map(|state| match state {
                SecretState::Checking(key) => Some(key.clone()),
                _ => None,
            })
            .collect();
        if keys.is_empty() {
            return;
        }
        let asked = keys.clone();
        let unlock = std::mem::take(&mut self.keyring.unlock);
        let run = Background::start("samar-keyring-check", move || {
            let mut locked = if unlock {
                secrets::unlock().is_err_and(|error| secrets::is_locked(&error))
            } else {
                secrets::default_locked() == Some(true)
            };
            asked
                .into_iter()
                .map(|key| {
                    let state = if locked {
                        SecretState::Unknown(secrets::LOCKED.to_owned())
                    } else {
                        SecretState::look(&key)
                    };
                    locked |= state.locked();
                    (key, state)
                })
                .collect()
        });
        match run {
            Ok(run) => self.keyring.check = Some(run),
            Err(error) => {
                let failed = keys
                    .into_iter()
                    .map(|key| (key, SecretState::Unknown(error.clone())))
                    .collect();
                window.vaults.secrets_found(&failed);
            }
        }
    }

    fn check_poll(&mut self) {
        let Some(found) = self.keyring.check.as_ref().and_then(Background::take) else {
            return;
        };
        self.keyring.check = None;
        self.keyring.opened |= found
            .values()
            .any(|state| matches!(state, SecretState::Saved | SecretState::Missing));
        if std::mem::take(&mut self.keyring.check_again) {
            self.check_secrets();
        } else if let Some(window) = &mut self.settings {
            window.vaults.secrets_found(&found);
        }
    }

    /// Co se právě děje s tajnou volbou `key` (`None` = nic).
    pub(super) fn option_saving(&self, key: &str) -> Option<&'static str> {
        if self.keyring.questions.iter().any(|q| q.key == key) {
            return Some("Čeká na rozhodnutí, kam hodnotu uložit…");
        }
        let save = self.keyring.options.iter().find(|save| save.key == key)?;
        Some(if save.secret.is_some() {
            "Ukládám do klíčenky…"
        } else {
            "Mažu z klíčenky…"
        })
    }

    /// Uloží tajnou volbu do klíčenky, bez hodnoty ji z ní smaže. Do `config.toml` se sáhne až
    /// podle výsledku ([`Self::option_saves_poll`]).
    pub(super) fn save_secret_option(&mut self, key: &'static str, value: Option<&Value>) {
        if self.option_saving(key).is_some() {
            if let Some(window) = &mut self.settings {
                window.errors.insert(
                    key,
                    "Předchozí změna ještě není uložená, zkus to za chvíli.".to_owned(),
                );
            }
            return;
        }
        let secret = match value {
            Some(Value::Text(secret)) if !secret.is_empty() => Some(secret.clone()),
            _ => None,
        };
        let label = self.option_label(key);
        let sent = secret.clone();
        let run = Background::start("samar-keyring-option", move || match sent {
            Some(secret) => secrets::store(key, label, &secret),
            None => secrets::unlock().and_then(|()| secrets::clear(key)),
        });
        match run {
            Ok(run) => {
                if let Some(window) = &mut self.settings {
                    window.errors.remove(key);
                    window.drafts.remove(key);
                }
                self.keyring.options.push(OptionSave {
                    key,
                    secret: secret.map(Hidden),
                    again: false,
                    run,
                });
            }
            Err(error) => self.option_trouble(key, &error),
        }
    }

    /// Název volby v Nastavení.
    pub(crate) fn option_label(&self, key: &'static str) -> &'static str {
        self.schema()
            .iter()
            .find(|setting| setting.key == key)
            .map_or(key, |setting| setting.label)
    }

    /// Klíčenka odpověděla na tajnou volbu: uložené heslo zmizí z globálního `config.toml`, na
    /// nepřevzaté se zeptá ([`Self::show_secret_option`]). `true` = něco se dokončilo.
    fn option_saves_poll(&mut self) -> bool {
        let mut index = 0;
        let mut done = false;
        while index < self.keyring.options.len() {
            let Some(result) = self.keyring.options[index].run.take() else {
                index += 1;
                continue;
            };
            let save = self.keyring.options.remove(index);
            self.option_saved(save.key, save.secret, result);
            if save.again {
                self.focus_option(save.key);
            }
            done = true;
        }
        done
    }

    fn option_saved(
        &mut self,
        key: &'static str,
        secret: Option<Hidden>,
        result: Result<(), String>,
    ) {
        self.check_ring();
        match (secret, result) {
            (Some(_), Ok(())) => {
                self.keyring.opened = true;
                let note = "Uloženo do systémové klíčenky.".to_owned();
                self.write_secret_option(key, None, Some(note));
            }
            (Some(secret), Err(error)) => {
                self.cancel_exit();
                self.keyring.questions.push(OptionQuestion {
                    key,
                    secret,
                    locked: secrets::is_locked(&error),
                });
            }
            (None, result) => {
                self.write_secret_option(key, None, None);
                // Bez klíčenky v ní heslo není a stačí ho odebrat ze souboru; v zamčené zůstalo
                // a platilo by dál.
                if result.is_err_and(|error| secrets::is_locked(&error)) {
                    self.cancel_exit();
                    self.option_trouble(
                        key,
                        "Hodnota v klíčence zůstala, protože klíčenka je zamčená. Odemkni ji a zkus to znovu.",
                    );
                }
            }
        }
    }

    /// Dotaz na tajnou volbu skončil: pole, ze kterého vznikl, dostane zpátky klávesnici, pokud ji
    /// mezitím nemá jiný prvek.
    fn focus_option(&mut self, key: &'static str) {
        if let Some(window) = &mut self.settings
            && window.ring.at.is_none()
        {
            window.ring.next = Some(field_id(key));
        }
    }

    /// Chyba u tajné volby; bez otevřeného Nastavení ve stavovém řádku.
    fn option_trouble(&mut self, key: &'static str, text: &str) {
        match &mut self.settings {
            Some(window) => {
                window.errors.insert(key, text.to_owned());
            }
            None => self.notice = Some(format!("{}: {text}", self.option_label(key))),
        }
    }

    /// Zapíše tajnou volbu čitelně do globálního `config.toml`, bez hodnoty ji z něj odebere.
    fn write_secret_option(
        &mut self,
        key: &'static str,
        secret: Option<Hidden>,
        note: Option<String>,
    ) {
        let value = secret
            .as_ref()
            .map(|Hidden(secret)| Value::Text(secret.clone()));
        let written = self
            .settings_target(&Scope::Global)
            .and_then(|file| match &value {
                // Čitelně uložené tajemství smí číst jen uživatel.
                Some(value) => write_secret_value(&file, key, value),
                None => write_value(&file, key, None),
            });
        match written {
            Ok(()) => {
                self.reload_config();
                if note.is_some() {
                    self.notice = note;
                }
            }
            Err(error) => {
                self.cancel_exit();
                match &mut self.settings {
                    Some(window) => {
                        window.errors.insert(key, error);
                        // Heslo není nikde uložené, vrátí se do pole.
                        if let Some(Hidden(secret)) = secret {
                            window.drafts.insert(key, secret);
                        }
                    }
                    None => self.notice = Some(error),
                }
            }
        }
    }

    /// Čeká tajná volba na rozhodnutí a dotaz na ni není vidět?
    pub(super) fn secret_option_waits(&self) -> bool {
        !self.keyring.questions.is_empty()
            && !matches!(self.prompt, Some(Prompt::PlainOption { .. }))
    }

    /// Zeptá se, co s tajnou volbou, kterou klíčenka nepřevzala.
    pub(super) fn show_secret_option(&mut self) {
        if let Some(question) = self.keyring.questions.first() {
            let (key, locked) = (question.key, question.locked);
            self.ask_over_settings(Prompt::PlainOption { key, locked });
        }
    }

    /// Provede rozhodnutí uživatele o tajné volbě. Bez souhlasu s čitelným uložením se hodnota
    /// nikam nezapíše.
    pub(super) fn answer_secret_option(&mut self, key: &'static str, answer: PlainAnswer) {
        self.check_ring();
        if self.settings.is_none() {
            self.editor.request_focus();
        }
        let questions = &mut self.keyring.questions;
        let Some(index) = questions.iter().position(|q| q.key == key) else {
            return;
        };
        let OptionQuestion { secret, locked, .. } = questions.remove(index);
        if answer != PlainAnswer::Retry {
            self.focus_option(key);
        }
        match answer {
            PlainAnswer::Retry => {
                self.save_secret_option(key, Some(&Value::Text(secret.0)));
                if let Some(save) = self.keyring.options.iter_mut().find(|s| s.key == key) {
                    save.again = true;
                }
            }
            PlainAnswer::Plain => {
                let note = format!(
                    "Hodnota volby „{}“ je čitelně v globálním config.toml.",
                    self.option_label(key)
                );
                self.write_secret_option(key, Some(secret), Some(note));
            }
            PlainAnswer::Drop if locked => self.option_trouble(
                key,
                "Nová hodnota není uložená: systémová klíčenka je zamčená.",
            ),
            PlainAnswer::Drop => self.option_trouble(
                key,
                "Nová hodnota není uložená: nepodařilo se ji uložit do klíčenky.",
            ),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn keyring_trouble_is_told_in_czech_with_the_detail_aside() {
        for (error, expected) in [
            (
                "Klíčenka neodpověděla: Cannot autolaunch D-Bus without X11 $DISPLAY",
                "nejde zjistit, systémová klíčenka neběží.",
            ),
            (
                "Cannot create an item in a locked collection",
                "nejde zjistit, systémová klíčenka je zamčená.",
            ),
            (
                "exit status 3",
                "nejde zjistit, systémová klíčenka neodpověděla správně.",
            ),
        ] {
            let state = SecretState::Unknown(error.to_owned());
            assert_eq!(state.text(), expected);
            assert_eq!(state.detail(), Some(error));
        }
        assert_eq!(SecretState::Saved.detail(), None);
    }

    /// Dočká se, až klíčenka všechno dokončí.
    pub(crate) fn settle(app: &mut Samar) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.keyring_busy() && Instant::now() < deadline {
            assert!(app.sync_tick().is_some(), "aplikace se budí");
            std::thread::sleep(Duration::from_millis(5));
            let _ = app.update(Message::Tick(Instant::now()));
        }
        assert!(!app.keyring_busy(), "klíčenka neskončila");
    }
}
