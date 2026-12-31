//! Klíčenka na pozadí. `secret-tool` čeká na odpověď klíčenky, a je-li zamčená, i na uživatele;
//! okno mezitím nesmí stát. Každé čtení, zápis i mazání proto běží ve vlastním vlákně
//! ([`Background`]), výsledek převezme [`Samar::keyring_poll`] při tiku a do té doby aplikace
//! tiká častěji (`sync_tick`).
//!
//! Tady je kontrola, jestli jsou hesla uložená (stránka Vaulty a tajné volby), ukládání a mazání
//! tajných voleb z Nastavení (i dotaz, když je klíčenka nepřevezme) a čekání se zavřením aplikace. Ukládání
//! připojení a odpojení je v `sync_connections`, token Jiry v `integrations`, nedokončené mazání
//! v `keyring_cleanup`.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iced::Task;
use samar_core::settings::{Value, lookup, write_secret_value, write_value};

use super::keyring_cleanup::Leftovers;
use super::settings::{After, Scope, SettingsWindow, field_id};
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

    /// Popis stavu u tajné volby v Nastavení.
    pub(super) fn option_text(&self) -> String {
        match self {
            Self::Checking(_) => "Zjišťuji…".to_owned(),
            Self::Saved => "Uložené v klíčence. Ponech prázdné, pokud ho nechceš měnit.".to_owned(),
            Self::Plain => {
                "Uložené čitelně v globálním config.toml. Ponech prázdné, pokud ho nechceš měnit."
                    .to_owned()
            }
            Self::Missing => "Není uložené.".to_owned(),
            Self::Unknown(error) => format!("Nejde zjistit, {}", trouble(error)),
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

/// Proč hodnota tajné volby v klíčence mohla zůstat; `plain` = ze souboru se smazala.
fn not_deleted(error: &str, plain: bool) -> String {
    if plain {
        format!(
            "Ze souboru je hodnota smazaná. V klíčence ale mohla zůstat: {}",
            trouble(error)
        )
    } else if secrets::is_locked(error) {
        "Hodnota v klíčence zůstala, protože klíčenka je zamčená. Odemkni ji a zkus to znovu."
            .to_owned()
    } else {
        format!(
            "Hodnotu se nepodařilo smazat, v klíčence mohla zůstat: {}",
            trouble(error)
        )
    }
}

impl SettingsWindow {
    /// Stavy všech hesel, která okno ukazuje: na stránce Vaulty i u tajných voleb.
    fn secret_states(&mut self) -> impl Iterator<Item = &mut SecretState> {
        self.vaults.secrets().chain(self.secrets.values_mut())
    }

    /// Klíčenka odpověděla, která hesla v ní jsou.
    fn secrets_found(&mut self, found: &HashMap<String, SecretState>) {
        for state in self.secret_states() {
            state.resolve(found);
        }
    }
}

/// Tajná volba Nastavení, která se právě ukládá do klíčenky, nebo z ní maže.
#[derive(Debug)]
struct OptionSave {
    key: &'static str,
    /// `None` = heslo se maže.
    secret: Option<Hidden>,
    /// Práce z dotazu (nový pokus, smazání): pole po ní dostane zpátky klávesnici.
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
            || self.caldav_keyring_writing()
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

    /// Zjistí na pozadí, která hesla ukázaná v Nastavení jsou uložená. O odemčení zamčené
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
            .secret_states()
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
                window.secrets_found(&failed);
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
            window.secrets_found(&found);
        }
    }

    /// Zeptá se klíčenky na tajné volby, které okno ukazuje a jejichž stav ještě nezná.
    pub(super) fn check_secret_options(&mut self) {
        let missing = self.unknown_secret_options();
        let Some(window) = self.settings.as_mut().filter(|_| !missing.is_empty()) else {
            return;
        };
        for key in missing {
            let state = SecretState::Checking(key.to_owned());
            window.secrets.insert(key, state);
        }
        self.check_secrets();
    }

    /// Zjistí stav tajných voleb znovu, na přání uživatele i s výzvou k odemčení klíčenky.
    pub(super) fn recheck_secret_options(&mut self, key: &'static str) {
        if let Some(window) = &mut self.settings {
            window.errors.remove(key);
            window.secrets.clear();
            window
                .secrets
                .insert(key, SecretState::Checking(key.to_owned()));
            // Odkaz po dobu zjišťování zmizí.
            window.ring.follow(field_id(key));
            self.keyring.unlock = true;
            self.check_secrets();
        }
    }

    /// Kde je tajná volba uložená. Čitelná hodnota v globálním `config.toml` má přednost, protože
    /// ji aplikace použije.
    pub(super) fn option_secret(&self, key: &str) -> SecretState {
        let plain = self
            .layers_for(&Scope::Global)
            .and_then(|layers| lookup(&layers.global, key))
            .and_then(toml::Value::as_str)
            .is_some_and(|text| !text.trim().is_empty());
        if plain {
            return SecretState::Plain;
        }
        self.settings
            .as_ref()
            .and_then(|window| window.secrets.get(key).cloned())
            .unwrap_or_else(|| SecretState::Checking(key.to_owned()))
    }

    /// Zapamatuje si, co o tajné volbě řekla klíčenka.
    fn set_secret(&mut self, key: &'static str, state: SecretState) {
        if let Some(window) = &mut self.settings {
            window.secrets.insert(key, state);
        }
    }

    /// Potvrdí výsledek u tajné volby. Její řádek ho ukazuje sám; když není vidět, řekne to
    /// informační hláška.
    fn option_done(&mut self, key: &'static str, text: &str) {
        if !self.option_shown(key) {
            self.inform(format!("{}: {text}", self.option_label(key)));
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

    /// Potvrzené smazání tajné volby. Odkaz, který se o něj postaral, zmizí, klávesnici pak
    /// dostane pole.
    pub(super) fn delete_secret_option(&mut self, key: &'static str) {
        self.check_ring();
        if let Some(window) = &mut self.settings {
            window.ring.at = None;
        }
        self.save_secret_option(key, None);
        if let Some(save) = self.keyring.options.iter_mut().find(|s| s.key == key) {
            save.again = true;
        }
    }

    /// Uloží tajnou volbu do klíčenky, bez hodnoty (`None`) ji z ní smaže; prázdný text nic
    /// nemění. Do `config.toml` se sáhne až podle výsledku ([`Self::option_saves_poll`]).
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
            None => None,
            Some(Value::Text(secret)) if !secret.is_empty() => Some(secret.clone()),
            Some(_) => return,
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
                self.set_secret(key, SecretState::Saved);
                if self.write_secret_option(key, None) {
                    self.option_done(key, "uloženo do systémové klíčenky.");
                }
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
                let plain = self.option_secret(key) == SecretState::Plain;
                let written = self.write_secret_option(key, None);
                match result {
                    Ok(()) => {
                        self.set_secret(key, SecretState::Missing);
                        if written {
                            self.option_done(key, "uložená hodnota je smazaná.");
                        }
                    }
                    // Hodnota v klíčence mohla zůstat a platila by dál.
                    Err(error) => {
                        self.cancel_exit();
                        let text = not_deleted(&error, plain);
                        self.set_secret(key, SecretState::Unknown(error));
                        if written {
                            self.option_trouble(key, &text);
                        }
                    }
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

    /// Chyba u tajné volby; když její řádek není vidět, i ve stavovém řádku.
    fn option_trouble(&mut self, key: &'static str, text: &str) {
        if let Some(window) = &mut self.settings {
            window.errors.insert(key, text.to_owned());
        }
        if !self.option_shown(key) {
            self.notice = Some(format!("{}: {text}", self.option_label(key)));
        }
    }

    /// Zapíše tajnou volbu čitelně do globálního `config.toml`, bez hodnoty ji z něj odebere.
    /// `false` = nejde to a chyba je u volby.
    fn write_secret_option(&mut self, key: &'static str, secret: Option<Hidden>) -> bool {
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
                true
            }
            Err(error) => {
                self.cancel_exit();
                self.option_trouble(key, &error);
                // Heslo není nikde uložené, vrátí se do pole.
                if let (Some(window), Some(Hidden(secret))) = (&mut self.settings, secret) {
                    window.drafts.insert(key, secret);
                }
                false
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
                if self.write_secret_option(key, Some(secret)) {
                    self.option_done(key, "uloženo čitelně v globálním config.toml.");
                }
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

    /// Souhlas s čitelným uložením: soubor pak přečte jen uživatel, i když předtím existoval
    /// s právy pro všechny.
    #[cfg(unix)]
    #[test]
    fn a_readable_secret_makes_an_existing_config_private() {
        use crate::app::settings::SettingsMessage;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let _tool = secrets::tests::fake_tool(dir.path());
        std::fs::write(dir.path().join("fail"), "jira.token").unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(&config, "[jira]\nurl = \"https://jira.example.com\"\n").unwrap();
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o644)).unwrap();
        let mode = || std::fs::metadata(&config).unwrap().permissions().mode() & 0o777;
        let mut app = crate::app::tests::app();
        app.global_config = Some(config.clone());
        let _ = app.update(Message::OpenSettings);
        for message in [
            SettingsMessage::Draft("jira.token", "tajny-token".into()),
            SettingsMessage::Commit("jira.token"),
        ] {
            let _ = app.update(Message::Settings(message));
        }
        settle(&mut app);
        assert!(matches!(app.prompt, Some(Prompt::PlainOption { .. })));
        assert_eq!(mode(), 0o644, "bez souhlasu se souboru nic nestane");
        let _ = app.update(Message::PromptSubmit);
        let written = std::fs::read_to_string(&config).unwrap();
        assert!(written.contains("tajny-token") && written.contains("jira.example.com"));
        assert_eq!(mode(), 0o600);
        assert_eq!(app.option_secret("jira.token"), SecretState::Plain);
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
