//! Stránka „Vaulty“ v Nastavení: známé vaulty a jejich připojení k WebDAV.
//!
//! Každý vault má kartu (otevřený první, pak naposledy otevřené) s cestou, stavem připojení
//! a akcemi. Formulář připojení se rozbalí uvnitř karty, vždy nejvýš jeden. Vlastní práce
//! s připojením je v `sync_connections`.
//!
//! Stav připojení se čte ze souborů, proto ho drží [`VaultsPage`] a načítá se jen při otevření
//! stránky a po změně ([`Samar::refresh_vaults`]), ne při kreslení. Jestli jsou uložená hesla, se
//! klíčenky ptá vlákno na pozadí a karta to doplní (`keyring`). Hesla z formuláře žijí jen v něm a zmizí s jeho zavřením.

use std::path::{Path, PathBuf};

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Task};
use samar_core::sync_connections::MAX_SYNC_INTERVAL;

mod calendar;

use super::caldav::ProbeKind;
use super::caldav::{CalendarForm, CalendarInfo};
use super::focus_ring::{Inert, stop_id};
use super::keyring::SecretState;
use super::keyring_cleanup::leftover_text;
use super::settings::{
    After, Scope, ScrollTarget, SettingsMessage, SettingsWindow, VAULTS, field_id, focus_id,
};
use super::settings_view::{NumberField, OPTION_CONTROL, control_line, step_of};
use super::sync::Consent;
use super::sync_connections::{
    FormError, FormField, SaveDone, SaveError, SyncConnectionInfo, SyncConnectionState, SyncForm,
    SyncTestState,
};
use super::{Message, Prompt, Samar, modules};
use crate::icons::{self, Icon};
use crate::motion::Switch;
use crate::{secrets, style};

/// Šířka textových polí formuláře.
const FIELD_WIDTH: f32 = 280.0;
/// Klíče polí formuláře pro [`field_id`].
const URL_FIELD: &str = "vaults.url";
const USER_FIELD: &str = "vaults.user";
const PASSWORD_FIELD: &str = "vaults.password";
const PASSPHRASE_FIELD: &str = "vaults.passphrase";
const INTERVAL_FIELD: &str = "vaults.interval";

/// Klíč pole, kterého se týká chyba.
fn field_key(field: FormField) -> &'static str {
    match field {
        FormField::Url => URL_FIELD,
        FormField::User => USER_FIELD,
        FormField::Password => PASSWORD_FIELD,
        FormField::Passphrase => PASSPHRASE_FIELD,
        FormField::Interval => INTERVAL_FIELD,
    }
}

/// Slova, podle kterých stránku najde hledání v Nastavení (vedle jejího názvu).
pub(super) const KEYWORDS: &str = "WebDAV synchronizace připojení server cloud adresa uživatel heslo šifrování interval nedávné složka otevřít odebrat odpojit CalDAV kalendář úkoly";

/// Text, který se nevypíše ani v ladicím výstupu zprávy (heslo).
#[derive(Clone)]
pub(crate) struct Hidden(pub(crate) String);

impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hidden")
    }
}

/// Zpráva stránky Vaulty.
#[derive(Debug, Clone)]
pub(crate) enum VaultsMessage {
    /// Otevře formulář připojení vaultu (nový, nebo s dosavadními údaji).
    Connect(PathBuf),
    /// Převezme pro vault dosavadní společné připojení.
    UseShared(PathBuf),
    Edit(FormEdit),
    /// Ověří připojení z formuláře.
    Test,
    Save,
    /// Zavře formulář bez uložení.
    Cancel,
    /// Zeptá se na odpojení vaultu od serveru.
    Disconnect(PathBuf),
    /// Zeptá se na odebrání vaultu ze seznamu.
    Forget(PathBuf),
    /// Synchronizuje otevřený vault.
    Sync,
    /// Požádá o odemčení klíčenky a zjistí znovu, která hesla jsou uložená.
    Unlock,
    /// Smaže z klíčenky heslo, které tam po odpojeném vaultu zůstalo.
    CleanKeyring(PathBuf),
    /// Ukáže nastavení vaultu: „Platí pro“ se přepne na něj a otevře se daný oddíl.
    Show(PathBuf, &'static str),
    /// Otevře formulář připojení kalendáře pro úkoly (nový, nebo s dosavadními údaji). Jeho pole
    /// se upravují, ověřují a ukládají stejnými zprávami jako formulář WebDAV.
    ConnectCalendar(PathBuf),
    /// Najde na serveru kalendáře pro úkoly podle údajů ve formuláři.
    FindCalendars,
    /// Vyplní adresu vybraného kalendáře.
    PickCalendar(String),
    /// Zeptá se na odpojení kalendáře od vaultu.
    DisconnectCalendar(PathBuf),
    /// Synchronizuje úkoly otevřeného vaultu s kalendářem.
    SyncTasks,
}

/// Úprava pole formuláře.
#[derive(Debug, Clone)]
pub(crate) enum FormEdit {
    Url(String),
    User(String),
    Password(Hidden),
    AllowHttp(bool),
    Encrypt(bool),
    Passphrase(Hidden),
    Interval(String),
    /// Krok intervalu tlačítky − a +.
    IntervalStep(i64),
    Settings(bool),
}

/// Stav stránky.
#[derive(Debug, Default)]
pub(super) struct VaultsPage {
    cards: Vec<VaultCard>,
    /// Dosavadní společné připojení, které jde převzít.
    shared: Option<SyncConnectionInfo>,
    pub(super) form: Option<ConnectForm>,
    /// Rozepsané připojení kalendáře pro úkoly; otevřený je vždy nejvýš jeden z obou formulářů.
    pub(super) calendar: Option<CalendarDraft>,
    /// Výsledek poslední akce, který se má ukázat u vaultu.
    note: Option<Note>,
    /// Pole nebo tlačítko, kterému dát klávesnici.
    focus: Option<iced::widget::Id>,
    /// Co udělat, až se připojení uloží.
    pub(super) after: Option<After>,
}

/// Zpráva u karty vaultu.
#[derive(Debug)]
struct Note {
    vault: PathBuf,
    text: String,
    /// Chyba nebo upozornění, jinak potvrzení.
    bad: bool,
    /// Týká se kalendáře pro úkoly: ukáže se v části „Úkoly v kalendáři“.
    calendar: bool,
}

impl VaultsPage {
    /// Prvek, kterému má po překreslení patřit klávesnice.
    pub(super) fn take_focus(&mut self) -> Option<iced::widget::Id> {
        self.focus.take()
    }

    /// Stavy hesel na stránce, na které se jde zeptat klíčenky.
    pub(super) fn secrets(&mut self) -> impl Iterator<Item = &mut SecretState> {
        let mut states: Vec<&mut SecretState> = Vec::new();
        for card in &mut self.cards {
            match &mut card.connection {
                SyncConnectionState::Own(info) | SyncConnectionState::Inherited(info) => {
                    states.push(&mut info.password);
                    states.push(&mut info.passphrase);
                }
                SyncConnectionState::Disconnected | SyncConnectionState::Broken(_) => {}
            }
            if let Some(calendar) = &mut card.calendar {
                states.push(&mut calendar.password);
            }
        }
        if let Some(form) = &mut self.form {
            states.push(&mut form.password);
            states.push(&mut form.passphrase);
        }
        if let Some(form) = &mut self.calendar {
            states.push(&mut form.password);
        }
        states.into_iter()
    }

    /// Je text `notice` vidět jako zpráva u vaultu?
    pub(super) fn says(&self, notice: &str) -> bool {
        self.note.as_ref().is_some_and(|note| note.text == notice)
    }

    /// Formulář vaultu se zavřel: klávesnice se vrátí na tlačítko, které ho otevírá.
    fn focus_card(&mut self, vault: &Path) {
        self.focus = Some(vault_stop("connect", vault));
    }
}

/// Id tlačítka na kartě vaultu.
fn vault_stop(action: &str, vault: &Path) -> iced::widget::Id {
    stop_id(&format!("vault-{action}"), vault.display())
}

/// Známý vault.
#[derive(Debug)]
struct VaultCard {
    path: PathBuf,
    /// Skutečná cesta, podle které se pamatují zbylá hesla.
    real: PathBuf,
    open: bool,
    /// Složka na disku není.
    missing: bool,
    connection: SyncConnectionState,
    /// S připojeným úložištěm se vault ještě nesynchronizoval.
    first: bool,
    /// Připojený kalendář pro úkoly.
    calendar: Option<CalendarInfo>,
}

impl VaultCard {
    /// Připojení, které pro vault platí.
    fn info(&self) -> Option<&SyncConnectionInfo> {
        match &self.connection {
            SyncConnectionState::Own(info) | SyncConnectionState::Inherited(info) => Some(info),
            SyncConnectionState::Disconnected | SyncConnectionState::Broken(_) => None,
        }
    }
}

/// Rozepsaný formulář připojení.
#[derive(Debug)]
pub(super) struct ConnectForm {
    vault: PathBuf,
    fields: SyncForm,
    /// Interval tak, jak je napsaný; na číslo se převede při uložení.
    interval: String,
    password: SecretState,
    passphrase: SecretState,
    /// Předvyplněný ze společného připojení: stavy hesel jsou jeho.
    shared: bool,
    error: Option<FormError>,
    /// Údaje, se kterými se formulář otevřel.
    start: (SyncForm, String),
}

impl ConnectForm {
    fn new(vault: &Path, info: Option<&SyncConnectionInfo>) -> Self {
        let fields = info.map(SyncForm::from).unwrap_or_default();
        let interval = fields.interval.to_string();
        Self {
            vault: vault.to_owned(),
            start: (fields.clone(), interval.clone()),
            interval,
            fields,
            password: info.map_or(SecretState::Missing, |info| info.password.clone()),
            passphrase: info.map_or(SecretState::Missing, |info| info.passphrase.clone()),
            shared: false,
            error: None,
        }
    }

    /// Napsal uživatel něco, co není uložené?
    fn changed(&self) -> bool {
        self.fields != self.start.0 || self.interval.trim() != self.start.1
    }

    fn edit(&mut self, edit: FormEdit) {
        self.error = None;
        let fields = &mut self.fields;
        match edit {
            FormEdit::Url(url) => fields.url = url,
            FormEdit::User(user) => fields.user = user,
            FormEdit::Password(Hidden(password)) => {
                fields.password = Some(password).filter(|text| !text.is_empty());
            }
            FormEdit::AllowHttp(on) => fields.allow_http = on,
            FormEdit::Encrypt(on) => fields.encrypt = on,
            FormEdit::Passphrase(Hidden(passphrase)) => {
                fields.passphrase = Some(passphrase).filter(|text| !text.is_empty());
            }
            FormEdit::Interval(text) => self.interval = text,
            FormEdit::IntervalStep(delta) => {
                let value = self.minutes().saturating_add(delta);
                self.interval = value.clamp(0, i64::from(MAX_SYNC_INTERVAL)).to_string();
            }
            FormEdit::Settings(on) => fields.settings = on,
        }
    }

    /// Interval pro krokování; nečitelný text se počítá jako nula.
    fn minutes(&self) -> i64 {
        self.interval.trim().parse().unwrap_or(0)
    }
}

/// Rozepsaný formulář připojení kalendáře pro úkoly.
#[derive(Debug)]
pub(super) struct CalendarDraft {
    vault: PathBuf,
    fields: CalendarForm,
    /// Interval tak, jak je napsaný; na číslo se převede při uložení.
    interval: String,
    password: SecretState,
    error: Option<FormError>,
    /// Údaje, se kterými se formulář otevřel.
    start: (CalendarForm, String),
}

impl CalendarDraft {
    fn new(vault: &Path, info: Option<&CalendarInfo>) -> Self {
        let fields = info.map(CalendarForm::from).unwrap_or_default();
        let interval = fields.interval.to_string();
        Self {
            vault: vault.to_owned(),
            start: (fields.clone(), interval.clone()),
            interval,
            fields,
            password: info.map_or(SecretState::Missing, |info| info.password.clone()),
            error: None,
        }
    }

    /// Napsal uživatel něco, co není uložené?
    fn changed(&self) -> bool {
        self.fields != self.start.0 || self.interval.trim() != self.start.1
    }

    /// Úprava pole; pole, která formulář kalendáře nemá, se ho netýkají.
    fn edit(&mut self, edit: FormEdit) {
        self.error = None;
        let fields = &mut self.fields;
        match edit {
            FormEdit::Url(url) => fields.url = url,
            FormEdit::User(user) => fields.user = user,
            FormEdit::Password(Hidden(password)) => {
                fields.password = Some(password).filter(|text| !text.is_empty());
            }
            FormEdit::AllowHttp(on) => fields.allow_http = on,
            FormEdit::Interval(text) => self.interval = text,
            FormEdit::IntervalStep(delta) => {
                let value = self.minutes().saturating_add(delta);
                self.interval = value.clamp(0, i64::from(MAX_SYNC_INTERVAL)).to_string();
            }
            FormEdit::Encrypt(_) | FormEdit::Passphrase(_) | FormEdit::Settings(_) => {}
        }
    }

    /// Interval pro krokování; nečitelný text se počítá jako nula.
    fn minutes(&self) -> i64 {
        self.interval.trim().parse().unwrap_or(0)
    }
}

/// Stav, dokud klíčenka nesmaže hesla odpojovaného vaultu.
const DISCONNECTING: &str = "Odpojuji…";
/// Stav, dokud klíčenka nesmaže heslo, které v ní po vaultu zůstalo.
const CLEANING: &str = "Mažu heslo z klíčenky…";
/// Stav, dokud klíčenka nepřevezme heslo (může čekat na odemčení).
const WAITING: &str = "Čekám na klíčenku…";

/// Chyba po odmítnutí čitelného hesla; `detail` je technický důvod z klíčenky.
fn not_stored(detail: String) -> FormError {
    let text = if secrets::is_locked(&detail) {
        "Připojení není uložené: systémová klíčenka je zamčená."
    } else {
        "Připojení není uložené: heslo se nepodařilo uložit do klíčenky."
    };
    FormError {
        field: None,
        text: text.to_owned(),
        detail: Some(detail),
    }
}

/// Název vaultu: jméno složky.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn msg(message: VaultsMessage) -> Message {
    Message::Settings(SettingsMessage::Vaults(message))
}

fn edit(edit: FormEdit) -> Message {
    msg(VaultsMessage::Edit(edit))
}

/// Vzhled tlačítka s okrajem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Face {
    Plain,
    /// Hlavní akce.
    Strong,
    /// Nevratné smazání: barva chyby.
    Danger,
}

impl Samar {
    /// Znovu načte seznam vaultů a jejich připojení ze souborů a na pozadí zjistí, která hesla jsou
    /// uložená.
    pub(super) fn refresh_vaults(&mut self) {
        if self.settings.is_none() {
            return;
        }
        self.leftovers_load();
        let open = self
            .workspace
            .as_ref()
            .map(|ws| ws.vault().root().to_owned());
        let others = self
            .recent
            .paths()
            .iter()
            .filter(|path| Some(*path) != open.as_ref())
            .cloned();
        let cards: Vec<VaultCard> = open
            .iter()
            .cloned()
            .chain(others)
            .map(|path| (self.sync_connection_of(&path), path))
            .map(|(connection, path)| VaultCard {
                open: Some(&path) == open.as_ref(),
                missing: !path.is_dir(),
                first: match &connection {
                    SyncConnectionState::Own(info) | SyncConnectionState::Inherited(info) => {
                        samar_sync::engine::is_first_run(
                            &path,
                            &samar_sync::engine::remote_id(&info.url),
                        )
                    }
                    SyncConnectionState::Disconnected | SyncConnectionState::Broken(_) => false,
                },
                connection,
                calendar: self.caldav_connection_of(&path),
                real: samar_core::sync_connections::real_vault_path(&path),
                path,
            })
            .collect();
        self.sync_contacts_refresh(cards.iter().filter_map(|card| match &card.connection {
            SyncConnectionState::Own(info) | SyncConnectionState::Inherited(info) => {
                Some((card.path.as_path(), info))
            }
            SyncConnectionState::Disconnected | SyncConnectionState::Broken(_) => None,
        }));
        let shared = self.sync_legacy_available();
        if let Some(window) = &mut self.settings {
            let page = &mut window.vaults;
            page.form
                .take_if(|form| !cards.iter().any(|card| card.path == form.vault));
            // Stav hesel v otevřeném formuláři se zjistí znovu spolu s kartou.
            if let Some(form) = &mut page.form {
                let known = cards
                    .iter()
                    .find(|card| card.path == form.vault)
                    .and_then(VaultCard::info)
                    .or(shared.as_ref().filter(|_| form.shared));
                if let Some(info) = known {
                    form.password = info.password.clone();
                    form.passphrase = info.passphrase.clone();
                }
            }
            page.calendar
                .take_if(|form| !cards.iter().any(|card| card.path == form.vault));
            if let Some(form) = &mut page.calendar
                && let Some(info) = cards
                    .iter()
                    .find(|card| card.path == form.vault)
                    .and_then(|card| card.calendar.as_ref())
            {
                form.password = info.password.clone();
            }
            page.cards = cards;
            page.shared = shared;
        }
        self.check_secrets();
    }

    /// [`Self::refresh_vaults`] po práci na pozadí, která mohla změnit, kde a jestli jsou hesla
    /// uložená. Jiná stránka nic nepotřebuje, Vaulty se načtou při otevření.
    pub(super) fn refresh_shown_vaults(&mut self) {
        if self.settings.as_ref().is_some_and(|w| w.section == VAULTS) {
            self.check_ring();
            self.refresh_vaults();
        }
    }

    /// Po pokusu otevřít vault z otevřeného Nastavení: když se nepovedl, stránka řekne proč.
    /// Povedený převezme [`Self::settings_vault_opened`].
    pub(super) fn vaults_open_result(&mut self, path: &Path) {
        let real = samar_core::sync_connections::real_vault_path(path);
        let opened = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.vault().root() == real);
        if opened || self.settings.as_ref().is_none_or(|w| w.section != VAULTS) {
            return;
        }
        // Vault, který nejde otevřít, ze seznamu zmizel.
        self.refresh_vaults();
        let notice = self.notice.clone();
        self.vault_note(path, notice, true);
    }

    /// Je vidět rozepsaný formulář připojení? Pak mu patří Esc a šipky nepřepínají oddíly.
    pub(super) fn vault_form_shown(&self) -> bool {
        let compact = self.mobile.compact();
        self.settings.as_ref().is_some_and(|window| {
            window.section == VAULTS
                && (window.vaults.form.is_some() || window.vaults.calendar.is_some())
                && window.search.trim().is_empty()
                && !(compact && window.nav_open)
        })
    }

    /// Má otevřený formulář připojení neuložené změny? Ukládaný je považovaný za uložený.
    pub(super) fn vault_form_changed(&self) -> bool {
        self.open_form()
            .is_some_and(|form| form.changed() && !self.sync_saving_for(&form.vault))
            || self
                .open_calendar()
                .is_some_and(|form| form.changed() && !self.caldav_saving_for(&form.vault))
    }

    /// Ukládá se právě otevřený formulář (WebDAV nebo kalendáře)?
    fn open_form_saving(&self) -> bool {
        self.open_form()
            .is_some_and(|form| self.sync_saving_for(&form.vault))
            || self
                .open_calendar()
                .is_some_and(|form| self.caldav_saving_for(&form.vault))
    }

    fn open_form(&self) -> Option<&ConnectForm> {
        self.settings.as_ref()?.vaults.form.as_ref()
    }

    /// Otevře stránku Vaulty u rozepsaného formuláře.
    pub(super) fn show_vault_form(&mut self) {
        self.settings_message(SettingsMessage::Section(VAULTS));
        // Oba formuláře mají pole adresy pod stejným klíčem.
        if let Some(window) = &mut self.settings {
            window.scroll = Some(ScrollTarget::Focus);
            window.vaults.focus = Some(field_id(URL_FIELD));
        }
    }

    /// Zavře formulář bez uložení.
    pub(super) fn drop_vault_form(&mut self) {
        if let Some(window) = &mut self.settings {
            if let Some(form) = window.vaults.form.take() {
                window.vaults.focus_card(&form.vault);
            }
            if let Some(form) = window.vaults.calendar.take() {
                window.vaults.focus = Some(vault_stop("calendar-connect", &form.vault));
            }
        }
        self.sync_test_clear();
        self.caldav_probe_clear();
    }

    /// Zavírá se Nastavení, když se připojení teprve ukládá: poprvé počká na klíčenku a zavře se
    /// samo (`true`), podruhé už nečeká a uložení doběhne na pozadí.
    pub(super) fn close_after_saving(&mut self) -> bool {
        let saving = self.open_form_saving();
        let Some(window) = &mut self.settings else {
            return false;
        };
        // Celá aplikace se už zavírá, Nastavení na to počká.
        if saving && window.vaults.after == Some(After::Exit) {
            return true;
        }
        if !saving || window.vaults.after.replace(After::Close) == Some(After::Close) {
            return false;
        }
        self.show_vault_form();
        true
    }

    /// Ukáže zprávu u vaultu; bez otevřeného Nastavení ve stavovém řádku.
    fn vault_note(&mut self, vault: &Path, note: Option<String>, bad: bool) {
        self.note_at(vault, note, bad, false);
    }

    /// Zpráva o kalendáři pro úkoly: na kartě vaultu se ukáže v části „Úkoly v kalendáři“.
    fn calendar_note(&mut self, vault: &Path, note: Option<String>, bad: bool) {
        self.note_at(vault, note, bad, true);
    }

    fn note_at(&mut self, vault: &Path, note: Option<String>, bad: bool, calendar: bool) {
        match (&mut self.settings, note) {
            (Some(window), note) => {
                window.vaults.note = note.map(|text| Note {
                    vault: vault.to_owned(),
                    text,
                    bad,
                    calendar,
                });
            }
            (None, Some(note)) if bad => self.notice = Some(note),
            (None, Some(note)) => self.inform(note),
            (None, None) => {}
        }
    }

    /// Provede akci a vrátí i upozornění, které by jinak bylo jen ve stavovém řádku pod oknem.
    fn with_warning(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<Option<String>, String> {
        let before = self.notice.take();
        let result = action(self);
        let warning = self.notice.clone();
        if warning.is_none() {
            self.notice = before;
        }
        result.map(|()| warning)
    }

    pub(super) fn vaults_message(&mut self, message: VaultsMessage) {
        // Ukládané údaje se do odpovědi klíčenky nemění.
        if self.open_form_saving()
            && matches!(
                message,
                VaultsMessage::Edit(_)
                    | VaultsMessage::Test
                    | VaultsMessage::Save
                    | VaultsMessage::Cancel
                    | VaultsMessage::Connect(_)
                    | VaultsMessage::ConnectCalendar(_)
                    | VaultsMessage::FindCalendars
                    | VaultsMessage::PickCalendar(_)
            )
        {
            return;
        }
        if let VaultsMessage::Connect(vault) = &message
            && self.ask_unsaved(After::Connect(vault.clone()))
        {
            return;
        }
        if let VaultsMessage::ConnectCalendar(vault) = &message
            && self.ask_unsaved(After::ConnectCalendar(vault.clone()))
        {
            return;
        }
        // Stejný dotaz jako u Esc: rozepsané údaje se nezahodí mlčky.
        if matches!(message, VaultsMessage::Cancel) && self.ask_unsaved(After::CloseForm) {
            return;
        }
        let Some(window) = &mut self.settings else {
            return;
        };
        let page = &mut window.vaults;
        // Hláška, kterou stránka ukazovala, zmizí s ní i ze stavového řádku.
        if let Some(note) = page.note.take() {
            self.notice.take_if(|notice| *notice == note.text);
        }
        match message {
            VaultsMessage::Connect(vault) => {
                let info = page
                    .cards
                    .iter()
                    .find(|card| card.path == vault)
                    .and_then(VaultCard::info);
                page.form = Some(ConnectForm::new(&vault, info));
                page.calendar = None;
                page.focus = Some(field_id(URL_FIELD));
                self.sync_test_clear();
                self.caldav_probe_clear();
            }
            VaultsMessage::ConnectCalendar(vault) => {
                let info = page
                    .cards
                    .iter()
                    .find(|card| card.path == vault)
                    .and_then(|card| card.calendar.as_ref());
                page.calendar = Some(CalendarDraft::new(&vault, info));
                page.form = None;
                page.focus = Some(field_id(URL_FIELD));
                self.sync_test_clear();
                self.caldav_probe_clear();
            }
            VaultsMessage::FindCalendars => self.calendar_probe(ProbeKind::Find),
            VaultsMessage::PickCalendar(url) => self.calendar_pick(url),
            VaultsMessage::DisconnectCalendar(path) => {
                self.ask_over_settings(Prompt::ConfirmDisconnectCalendar { path });
            }
            VaultsMessage::SyncTasks => {
                let Some(root) = self
                    .workspace
                    .as_ref()
                    .map(|ws| ws.vault().root().to_owned())
                else {
                    return;
                };
                let result = self.with_warning(|app| {
                    app.caldav_start(true);
                    Ok(())
                });
                self.vault_note(&root, result.unwrap_or_else(Some), true);
            }
            VaultsMessage::UseShared(vault) => {
                let Some(shared) = page.shared.clone() else {
                    return;
                };
                // Chybí heslo nebo adresu používá jiný vault: údaje jde rovnou opravit.
                if let Err(error) = self.sync_save(&vault, &SyncForm::from(&shared), false) {
                    self.vault_save_failed(&vault, error);
                }
            }
            VaultsMessage::Edit(edit) if page.calendar.is_some() => self.calendar_edit(edit),
            VaultsMessage::Test if page.calendar.is_some() => {
                self.calendar_probe(ProbeKind::Test);
            }
            VaultsMessage::Edit(edit) => {
                // Výsledek ověření platil pro předchozí údaje; intervalu a přenosu nastavení se netýká.
                let login = !matches!(
                    edit,
                    FormEdit::Interval(_) | FormEdit::IntervalStep(_) | FormEdit::Settings(_)
                );
                if let Some(form) = &mut page.form {
                    form.edit(edit);
                }
                if login {
                    self.sync_test_clear();
                }
            }
            VaultsMessage::Test => {
                let Some(form) = &mut page.form else {
                    return;
                };
                form.error = None;
                window.scroll = Some(ScrollTarget::Focus);
                let (vault, mut fields) = (form.vault.clone(), form.fields.clone());
                // Interval se ověření netýká, kontroluje se až při uložení.
                fields.interval = 0;
                match self.sync_test(&vault, Some(&fields)) {
                    // Zjevná chyba je známá hned.
                    Ok(()) => self.vault_tested(),
                    Err(error) => self.vault_form_error(error, "test"),
                }
            }
            VaultsMessage::Save => self.save_vault_form(None),
            VaultsMessage::Cancel => self.drop_vault_form(),
            VaultsMessage::Disconnect(path) => {
                self.ask_over_settings(Prompt::ConfirmDisconnect { path });
            }
            VaultsMessage::Forget(path) => {
                self.ask_over_settings(Prompt::ConfirmForgetVault { path });
            }
            VaultsMessage::Sync => {
                let Some(root) = self
                    .workspace
                    .as_ref()
                    .map(|ws| ws.vault().root().to_owned())
                else {
                    return;
                };
                let result = self.with_warning(|app| {
                    app.sync_start(true);
                    Ok(())
                });
                self.vault_note(&root, result.unwrap_or_else(Some), true);
            }
            VaultsMessage::Unlock => {
                self.keyring.unlock = true;
                self.refresh_vaults();
            }
            VaultsMessage::CleanKeyring(path) => {
                self.vault_note(&path, None, false);
                if let Err(error) = self.leftover_clean(&path, true) {
                    self.vault_note(&path, Some(error), true);
                }
            }
            VaultsMessage::Show(path, section) => self.show_vault_settings(path, section),
        }
    }

    /// Ukáže chybu ve formuláři: u jejího pole, které dostane klávesnici, nebo na konci; pak ji má
    /// tlačítko `button`, které akci spustilo.
    fn vault_form_error(&mut self, error: FormError, button: &str) {
        if let Some(window) = &mut self.settings
            && let Some(form) = &mut window.vaults.form
        {
            window.vaults.focus = Some(error.field.map_or_else(
                || stop_id("form", button),
                |field| field_id(field_key(field)),
            ));
            form.error = Some(error);
            // Chyba může být mimo viditelnou část okna.
            window.scroll = Some(ScrollTarget::Focus);
        }
    }

    /// Chyba, kterou má formulář ukázat: poslední akce, jinak ověření.
    fn form_error(&self, form: &ConnectForm) -> Option<FormError> {
        form.error
            .clone()
            .or_else(|| match self.sync_test_state(&form.vault)? {
                SyncTestState::Done(outcome) => outcome.verdict().err(),
                SyncTestState::Running => None,
            })
    }

    /// Ověření připojení skončilo: posune se k výsledku a chybné pole dostane klávesnici. Bez
    /// chybného pole zůstane, kde byla (tlačítko ověření je po dobu běhu jen zašedlé).
    pub(super) fn vault_tested(&mut self) {
        self.check_ring();
        let Some(field) = self
            .open_form()
            .map(|form| self.form_error(form).and_then(|error| error.field))
        else {
            return;
        };
        if let Some(window) = &mut self.settings
            && window.section == VAULTS
        {
            window.scroll = Some(ScrollTarget::Focus);
            window.vaults.focus = field.map(|field| field_id(field_key(field)));
        }
    }

    /// Uloží formulář na pozadí; po úspěchu se udělá `next`.
    pub(super) fn save_vault_form(&mut self, next: Option<After>) {
        if self.open_calendar().is_some() {
            return self.save_calendar_form(next);
        }
        let Some(form) = self.open_form() else {
            return;
        };
        let (vault, mut fields) = (form.vault.clone(), form.fields.clone());
        let result = match form.interval.trim().parse() {
            Ok(minutes) => {
                fields.interval = minutes;
                self.sync_save(&vault, &fields, false)
            }
            Err(_) => Err(FormError::at(
                FormField::Interval,
                format!("Interval musí být celé číslo minut od 0 do {MAX_SYNC_INTERVAL}."),
            )),
        };
        if let Some(window) = &mut self.settings {
            window.vaults.after = next.filter(|_| result.is_ok());
            if let Some(form) = &mut window.vaults.form {
                form.error = None;
            }
        }
        if let Err(error) = result {
            self.vault_form_error(error, "save");
        }
    }

    /// Klíčenka odpověděla a ukládání skončilo.
    pub(super) fn vault_saved(&mut self, done: SaveDone) -> Task<Message> {
        let mut task = Task::none();
        self.check_ring();
        let SaveDone {
            vault,
            form,
            result,
        } = done;
        match result {
            Ok(text) => {
                let mut after = None;
                if let Some(window) = &mut self.settings {
                    let page = &mut window.vaults;
                    if page.form.take_if(|form| form.vault == vault).is_some()
                        && window.section == VAULTS
                    {
                        page.focus_card(&vault);
                    }
                    after = page.after.take();
                }
                if self.open_form().is_none() {
                    self.sync_test_clear();
                }
                self.refresh_vaults();
                let closing = after == Some(After::Close);
                // Uložení, po kterém se jde jinam (jiný vault, konec aplikace), plán neukazuje.
                let stays = after.is_none();
                if let Some(next) = after {
                    task = self.continue_after(next);
                }
                // Nové připojení otevřeného vaultu: plán první synchronizace hned, uživatel
                // nemusí hledat tlačítko. Plán zároveň připojení ověří.
                let plan = stays
                    && !self.sync.quiet_save
                    && self.module_on(modules::SYNC)
                    && self.settings.as_ref().is_some_and(|window| {
                        window.vaults.cards.iter().any(|card| {
                            card.open
                                && card.first
                                && (card.path == vault || card.real == vault)
                                && matches!(card.connection, SyncConnectionState::Own(_))
                        })
                    });
                if !closing || self.settings.is_none() {
                    // Neověřené připojení je upozornění, ne potvrzení.
                    let unverified = !plan && text.starts_with(crate::app::caldav::UNVERIFIED);
                    let text = if plan {
                        "Připojení uloženo.".to_owned()
                    } else {
                        text
                    };
                    self.vault_note(&vault, Some(text), unverified);
                }
                if plan {
                    self.sync_start(true);
                }
            }
            // Dotaz nesmí překrýt jiný dialog ani se ztratit pod ním.
            Err(SaveError::NoKeyring(detail)) if !self.overlay_open() => {
                // Zavření aplikace počká na odpověď; pokračuje jen to, které uložení vyvolalo.
                self.keyring.exit_waits = false;
                let locked = secrets::is_locked(&detail);
                self.sync.consent = Some(Consent { form, detail });
                self.ask_over_settings(Prompt::PlainPassword {
                    path: vault,
                    locked,
                });
            }
            Err(SaveError::NoKeyring(detail)) => self.vault_save_failed(&vault, not_stored(detail)),
            Err(SaveError::Form(error)) => self.vault_save_failed(&vault, error),
        }
        task
    }

    /// Připojení se neuložilo: chyba patří do formuláře, u převzetí společného připojení se
    /// k ní formulář otevře.
    fn vault_save_failed(&mut self, vault: &Path, error: FormError) {
        self.cancel_exit();
        if let Some(window) = &mut self.settings {
            let page = &mut window.vaults;
            page.after = None;
            if page.form.is_none()
                && let Some(shared) = &page.shared
            {
                page.form = Some(ConnectForm {
                    shared: true,
                    ..ConnectForm::new(vault, Some(shared))
                });
                self.check_secrets();
            }
            if self
                .open_form()
                .as_ref()
                .is_some_and(|form| form.vault == vault)
            {
                self.vault_form_error(error, "save");
                return;
            }
        }
        self.vault_note(vault, Some(error.text), true);
    }

    /// Uloží odložené připojení znovu: `plain` = uživatel souhlasí s čitelným heslem
    /// v `sync.toml`, jinak se zkusí klíčenka.
    pub(super) fn save_consented(&mut self, vault: &Path, plain: bool) {
        if let Some(consent) = self.caldav.consent.take() {
            if let Err(error) = self.caldav_save(vault, &consent.form, plain) {
                self.calendar_save_failed(vault, error);
            }
            return;
        }
        if let Some(consent) = self.sync.consent.take()
            && let Err(error) = self.sync_save(vault, &consent.form, plain)
        {
            self.vault_save_failed(vault, error);
        }
    }

    /// Uživatel čitelné heslo odmítl: nic se neuloží, formulář zůstane.
    pub(super) fn decline_plain_password(&mut self, vault: &Path) {
        if let Some(consent) = self.caldav.consent.take() {
            return self.calendar_save_failed(vault, not_stored(consent.detail));
        }
        if let Some(consent) = self.sync.consent.take() {
            self.vault_save_failed(vault, not_stored(consent.detail));
        }
    }

    /// Potvrzené odpojení vaultu od serveru; hesla se mažou na pozadí.
    pub(super) fn confirm_disconnect(&mut self, vault: &Path) {
        self.check_ring();
        match self.sync_disconnect(vault) {
            Ok(()) => {
                if let Some(window) = &mut self.settings {
                    window.vaults.form.take_if(|form| form.vault == vault);
                    // „Připojit WebDAV…“ téhož vaultu; do konce odpojování je zašedlé.
                    window.vaults.focus_card(vault);
                }
                self.vault_note(vault, None, false);
            }
            Err(error) => {
                self.vault_note(vault, Some(error), true);
                self.refresh_vaults();
            }
        }
    }

    /// Odpojení skončilo; `failed` = heslo v klíčence zůstalo. Řekne to karta vaultu i s tlačítkem
    /// na nový pokus, bez otevřeného Nastavení stavový řádek.
    pub(super) fn vault_disconnected(&mut self, vault: &Path, failed: bool) {
        self.check_ring();
        if failed {
            self.cancel_exit();
            if self.settings.is_none()
                && let Some(left) = self.leftover_of(vault)
            {
                self.notice = Some(format!(
                    "{} Smazat ho jde v Nastavení → Vaulty.",
                    leftover_text(left, true)
                ));
            }
        }
        self.refresh_vaults();
    }

    /// Skončilo mazání zbylého hesla, které spustil uživatel. O neúspěchu dál mluví karta.
    pub(super) fn vault_leftover_cleaned(&mut self, vault: &Path, error: Option<String>) {
        self.check_ring();
        if error.is_none() {
            self.vault_note(
                vault,
                Some("Heslo je z klíčenky smazané.".to_owned()),
                false,
            );
            if let Some(window) = &mut self.settings
                && window.section == VAULTS
            {
                window.vaults.focus_card(vault);
            }
        }
        // Klíčenka mohla být odemčená: karty ukážou, která hesla v ní jsou.
        self.refresh_shown_vaults();
    }

    /// Potvrzené odebrání vaultu ze seznamu.
    pub(super) fn confirm_forget(&mut self, vault: &Path) {
        match self.forget_vault(vault) {
            Ok(()) => self.settings_vault_forgotten(vault),
            Err(error) => self.vault_note(vault, Some(error), true),
        }
        self.refresh_vaults();
    }

    /// Přepne „Platí pro“ na vault a otevře oddíl `section`. Nejde-li nastavení vaultu načíst,
    /// stránka zůstane a chybu ukáže hlavička.
    fn show_vault_settings(&mut self, path: PathBuf, section: &'static str) {
        let open = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.vault().root() == path);
        let scope = if open {
            Scope::Vault
        } else {
            Scope::Other(path)
        };
        self.settings_message(SettingsMessage::Scope(scope.clone()));
        if self.settings.as_ref().is_some_and(|w| w.scope == scope) {
            self.settings_message(SettingsMessage::Section(section));
        }
    }

    /// Stránka Vaulty: otevření jiné složky a karta každého známého vaultu.
    pub(super) fn vaults_page<'a>(
        &'a self,
        window: &'a SettingsWindow,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let page = &window.vaults;
        let mut body = column![self.stop_button(
            stop_id("vaults", "pick"),
            "Otevřít jinou složku…",
            "Vybrat složku s poznámkami a otevřít ji jako vault".to_owned(),
            false,
            Some(Message::PickVault),
        )]
        .spacing(14);
        // Vault, kterého se zpráva týká, v seznamu být nemusí (nešel otevřít).
        if let Some(note) = &page.note
            && !page.cards.iter().any(|card| card.path == note.vault)
        {
            body = body.push(self.outcome_line(note.text.clone(), note.bad));
        }
        // Vault, po kterém zůstalo heslo, mohl mezitím ze seznamu zmizet.
        for vault in self.leftover_vaults() {
            if !page.cards.iter().any(|card| card.real == vault) {
                body = body.push(
                    column![self.small(format!("Vault „{}“", name_of(&vault)), c.fg)]
                        .push(self.leftover_line(&vault, true))
                        .spacing(4),
                );
            }
        }
        if page.cards.is_empty() {
            body = body.push(self.small(
                "Zatím tu žádný vault není. Otevři složku s poznámkami.".to_owned(),
                c.muted,
            ));
        }
        for card in &page.cards {
            let mut rows = vec![self.card_line(self.vault_card(page, card, wide), false, 12.0)];
            if let Some(form) = page.form.as_ref().filter(|form| form.vault == card.path) {
                rows.extend(self.vault_form(form, wide));
            }
            if let Some(section) = self.calendar_section(page, card, wide) {
                rows.push(self.card_line(section, false, 12.0));
            }
            if let Some(form) = page
                .calendar
                .as_ref()
                .filter(|form| form.vault == card.path)
            {
                rows.extend(self.calendar_form(form, wide));
            }
            body = body.push(self.settings_card(None, rows));
        }
        body.into()
    }

    /// Hlavní řádek karty: název, cesta, stav připojení a akce.
    fn vault_card<'a>(
        &'a self,
        page: &'a VaultsPage,
        card: &'a VaultCard,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Semibold;
        let mut title = row![
            icons::themed_decor(
                Icon::FolderOpen,
                self.theme.skin.icons,
                style::color(if card.open { c.accent } else { c.muted }),
                size.round(),
            ),
            text(name_of(&card.path))
                .font(font)
                .size(size)
                .color(style::color(c.heading)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if card.open {
            title = title.push(self.badge("otevřený"));
        }
        // Volby vaultu patří k vaultu, ne k jeho připojení: odkaz je u názvu.
        if !card.missing {
            title = title.push(self.stop_link(
                vault_stop("settings", &card.path),
                "Nastavení vaultu",
                true,
                msg(VaultsMessage::Show(card.path.clone(), "general")),
                "Ukázat a měnit volby tohoto vaultu".to_owned(),
            ));
        }
        let mut heading = self.ui_font.font;
        heading.weight = iced::font::Weight::Semibold;
        let heading = text("Synchronizace souborů (WebDAV)")
            .font(heading)
            .size(style::small_size(size))
            .color(style::color(c.heading));
        let (state, color) = match &card.connection {
            SyncConnectionState::Own(info) => (
                format!("WebDAV: {} · uživatel {}", info.url, info.user),
                c.fg,
            ),
            SyncConnectionState::Inherited(info) => {
                (format!("Společné připojení: {}", info.url), c.fg)
            }
            SyncConnectionState::Disconnected => ("Nepřipojeno".to_owned(), c.muted),
            SyncConnectionState::Broken(error) => (error.clone(), c.error),
        };
        let mut info = column![
            title.wrap(),
            self.long_text(crate::view::tilde(&card.path), c.muted)
        ]
        .spacing(4);
        if card.missing {
            info = info.push(self.small("složka nenalezena".to_owned(), c.warning));
        }
        // Stav připojení je pod nadpisem své části, stejně jako u kalendáře.
        info = info.push(container(heading).padding(iced::Padding::ZERO.top(6.0)));
        let disconnecting = self.sync_disconnecting(&card.path);
        info = info.push(if disconnecting {
            self.long_text(DISCONNECTING.to_owned(), c.muted)
        } else if matches!(card.connection, SyncConnectionState::Broken(_)) {
            self.outcome_line(state, true)
        } else {
            self.long_text(state, color)
        });
        if let SyncConnectionState::Own(own) | SyncConnectionState::Inherited(own) =
            &card.connection
            && !disconnecting
        {
            info = info.push(self.secret_line("Heslo", &own.password));
            if own.encrypt {
                info = info.push(self.secret_line("Heslo k šifrování", &own.passphrase));
            }
            if own.password.locked() || (own.encrypt && own.passphrase.locked()) {
                info = info.push(self.small(secrets::UNLOCK_HINT.to_owned(), c.muted));
                info = info.push(self.stop_link(
                    vault_stop("unlock", &card.path),
                    "Zkusit znovu",
                    true,
                    msg(VaultsMessage::Unlock),
                    "Odemknout klíčenku a zjistit, jestli je heslo uložené".to_owned(),
                ));
            }
        }
        let connected = !disconnecting
            && matches!(
                card.connection,
                SyncConnectionState::Own(_) | SyncConnectionState::Inherited(_)
            );
        let module_on = self.module_on(modules::SYNC);
        // Poslední synchronizace otevřeného vaultu; povedená připojení zároveň ověřila.
        let last = self.sync_state().filter(|_| card.open && connected);
        if let SyncConnectionState::Own(own) | SyncConnectionState::Inherited(own) =
            &card.connection
            && connected
        {
            // Výsledek právě uloženého připojení říká zpráva níže; dvakrát to nezazní.
            let noted = page
                .note
                .as_ref()
                .is_some_and(|note| note.vault == card.path && !note.calendar);
            let verified = match self.sync_verified(&card.path, own) {
                _ if last.as_ref().is_some_and(|state| !state.bad) => None,
                Some(verified) => Some(verified),
                None if noted => None,
                None => Some(crate::app::caldav::UNVERIFIED.to_owned()),
            };
            info = info.push(verified.map(|verified| self.small(verified, c.muted)));
            let automatic = if own.interval == 0 {
                "Synchronizuje se jen ručně.".to_owned()
            } else if card.first {
                "Automaticky začne až po první synchronizaci.".to_owned()
            } else {
                format!(
                    "Synchronizuje se samo po {}.",
                    samar_core::plural(
                        usize::try_from(own.interval).unwrap_or(usize::MAX),
                        "minutě",
                        "minutách",
                        "minutách"
                    )
                )
            };
            info = info.push(self.small(automatic, c.muted));
        }
        if card.open && connected {
            if !module_on {
                info = info.push(
                    row![
                        self.small(
                            "Modul Synchronizace je vypnutý, vault se nesynchronizuje.".to_owned(),
                            c.warning,
                        ),
                        self.stop_link(
                            vault_stop("module", &card.path),
                            "Ukázat modul",
                            true,
                            msg(VaultsMessage::Show(card.path.clone(), modules::SYNC)),
                            "Otevřít modul Synchronizace v nastavení tohoto vaultu".to_owned(),
                        ),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .wrap(),
                );
            }
            let held = self.sync_held().0.len();
            let waiting = crate::app::sync::waiting_deletes(held);
            if let Some(state) = last {
                let failed = state.bad;
                let silent = failed && held > 0 && !state.full.contains(&waiting);
                info = info.push(if failed {
                    let line = self.outcome_line(state.full, true);
                    // Technický důvod jen v bublině.
                    match state.detail {
                        Some(detail) => {
                            self.with_bubble(line, format!("Podrobnosti: {detail}"), None)
                        }
                        None => line,
                    }
                } else {
                    // Čekající mazání je výzva, ne běžný stav.
                    self.long_text(
                        crate::app::sync::sentence_end(state.full),
                        if state.asks { c.warning } else { c.muted },
                    )
                });
                // Chyba běhu čekající mazání neschová: zůstává vedle ní.
                if silent {
                    info = info.push(self.long_text(format!("{waiting}."), c.warning));
                }
            }
            // Mazání, které čeká na potvrzení: automatický běh se sám neptá.
            if held > 0 {
                info = info.push(self.stop_link(
                    vault_stop("sync-ask", &card.path),
                    "Potvrdit mazání…",
                    true,
                    Message::SyncAsk,
                    "Ukázat, co by synchronizace smazala, a rozhodnout o tom".to_owned(),
                ));
            }
        }
        if let Some(note) = page
            .note
            .as_ref()
            .filter(|note| note.vault == card.path && !note.calendar)
        {
            info = info.push(self.outcome_line(note.text.clone(), note.bad));
        }
        if !disconnecting {
            let disconnected = matches!(card.connection, SyncConnectionState::Disconnected);
            info = info.push(self.leftover_line(&card.real, disconnected));
        }
        // Formulář svůj stav ukazuje sám; převzetí společného připojení ho nemá.
        let form_open = page.form.as_ref().is_some_and(|f| f.vault == card.path);
        if !form_open && self.sync_saving_for(&card.path) {
            info = info.push(self.small(WAITING.to_owned(), c.muted));
        }
        column![info]
            .push(self.vault_actions(page, card, module_on, wide))
            .spacing(10)
            .width(Length::Fill)
            .into()
    }

    /// Heslo, které po vaultu zůstalo v klíčence, a tlačítko na nový pokus ho smazat.
    fn leftover_line<'a>(
        &'a self,
        vault: &Path,
        disconnected: bool,
    ) -> Option<Element<'a, Message>> {
        let left = self.leftover_of(vault)?;
        let cleaning = self.leftover_cleaning(vault);
        let mut lines = column![self.outcome_line(leftover_text(left, disconnected), true)];
        if left.locked {
            let hint = secrets::UNLOCK_HINT.to_owned();
            lines = lines.push(self.small(hint, self.theme.colors.muted));
        }
        let button = self.stop_button(
            vault_stop("clean", vault),
            if cleaning { CLEANING } else { "Smazat heslo" },
            "Odemknout klíčenku a smazat z ní heslo tohoto vaultu".to_owned(),
            false,
            (!cleaning).then(|| msg(VaultsMessage::CleanKeyring(vault.to_owned()))),
        );
        Some(lines.push(button).spacing(6).into())
    }

    /// Řádek karty: jestli je heslo uložené.
    fn secret_line<'a>(&'a self, label: &str, state: &SecretState) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let color = match state {
            SecretState::Checking(_) | SecretState::Saved => c.muted,
            SecretState::Plain | SecretState::Missing | SecretState::Unknown(_) => c.warning,
        };
        let line = self.long_text(format!("{label}: {}", state.text()), color);
        match state.detail() {
            Some(detail) => self.with_bubble(line, format!("Podrobnosti: {detail}"), None),
            None => line,
        }
    }

    /// Akce karty: jedna hlavní zvýrazněná, běžná tlačítka a stranou tlumené odkazy, které něco
    /// ruší. Co u vaultu nemá smysl, chybí. Dokud se vault odpojuje, jsou všechny zašedlé.
    fn vault_actions<'a>(
        &'a self,
        page: &'a VaultsPage,
        card: &'a VaultCard,
        module_on: bool,
        wide: bool,
    ) -> Option<Element<'a, Message>> {
        let path = || card.path.clone();
        let form_open = page.form.as_ref().is_some_and(|f| f.vault == card.path);
        let connected = matches!(
            card.connection,
            SyncConnectionState::Own(_) | SyncConnectionState::Inherited(_)
        );
        let idle = !self.sync_disconnecting(&card.path);
        let mut buttons: Vec<Element<'a, Message>> = Vec::new();
        let mut add =
            |action: &str, label: &str, tip: String, main: bool, message: Option<Message>| {
                let message = message.filter(|_| idle);
                let id = vault_stop(action, &card.path);
                buttons.push(self.stop_button(id, label, tip, main, message));
            };
        if !card.open && !card.missing {
            add(
                "open",
                "Otevřít",
                "Otevřít tento vault místo současného".to_owned(),
                true,
                Some(Message::OpenVault(path())),
            );
        }
        if card.open && connected && module_on {
            add(
                "sync",
                "Synchronizovat teď",
                "Synchronizovat vault se serverem; první běh nejdřív ukáže plán".to_owned(),
                // Dokud první synchronizace neproběhla, je to další krok.
                card.first,
                (!self.sync_running()).then(|| msg(VaultsMessage::Sync)),
            );
        }
        // Při otevřeném formuláři je zavření a uložení v něm.
        let connectable = !card.missing && !form_open && !self.sync_saving_for(&card.path);
        let disconnected = matches!(card.connection, SyncConnectionState::Disconnected);
        if connectable && disconnected {
            add(
                "connect",
                "Připojit WebDAV…",
                "Nastavit synchronizaci vaultu se složkou na serveru WebDAV".to_owned(),
                card.open,
                Some(msg(VaultsMessage::Connect(path()))),
            );
            if let Some(shared) = &page.shared {
                add(
                    "shared",
                    "Použít společné připojení",
                    format!(
                        "Převzít pro tento vault i s heslem dosavadní připojení společné všem vaultům: {}",
                        shared.url
                    ),
                    false,
                    Some(msg(VaultsMessage::UseShared(path()))),
                );
            }
        }
        if connectable && connected {
            add(
                "connect",
                "Upravit připojení",
                "Změnit adresu, přihlášení a další údaje připojení".to_owned(),
                false,
                Some(msg(VaultsMessage::Connect(path()))),
            );
        }
        let mut links: Vec<Element<'a, Message>> = Vec::new();
        if connected {
            links.push(self.quiet_link(
                vault_stop("disconnect", &card.path),
                "Odpojit",
                "Zrušit připojení vaultu k serveru; soubory zůstanou",
                idle.then(|| msg(VaultsMessage::Disconnect(path()))),
            ));
        }
        if !card.open {
            links.push(self.quiet_link(
                vault_stop("forget", &card.path),
                "Odebrat ze seznamu",
                "Vault se přestane nabízet; soubory na disku zůstanou",
                idle.then(|| msg(VaultsMessage::Forget(path()))),
            ));
        }
        if buttons.is_empty() && links.is_empty() {
            return None;
        }
        let buttons = container(
            row(buttons)
                .spacing(8)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(8.0),
        )
        .width(Length::Fill);
        let links = row(links).spacing(14).align_y(Alignment::Center);
        Some(if wide {
            row![buttons, links]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![buttons, container(links).align_right(Length::Fill)]
                .spacing(8)
                .into()
        })
    }

    /// Tlumený odkaz pro akci, která něco ruší; rozsvítí se až pod ukazatelem.
    fn quiet_link<'a>(
        &'a self,
        id: iced::widget::Id,
        label: &str,
        tip: &str,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let link = button(
            text(label.to_owned())
                .font(self.ui_font.font)
                .size(style::small_size(self.theme.font.size)),
        )
        .padding([4, 0])
        .on_press_maybe(message.clone())
        .style(move |_, status| {
            let mut look = style::flat_button(&theme, false, status);
            match status {
                button::Status::Active => look.text_color = style::color(theme.colors.muted),
                button::Status::Disabled => look.text_color = style::color(theme.colors.border),
                button::Status::Hovered | button::Status::Pressed => {}
            }
            look
        });
        self.stop_text(id, self.with_tip(link, tip.to_owned()), message)
    }

    /// Řádky formuláře připojení.
    fn vault_form<'a>(&'a self, form: &'a ConnectForm, wide: bool) -> Vec<Element<'a, Message>> {
        let c = &self.theme.colors;
        let fields = &form.fields;
        let busy = self.sync_saving_for(&form.vault);
        let error = self.form_error(form);
        let invalid = |field: FormField| error.as_ref().is_some_and(|e| e.field == Some(field));
        let switch = |on: bool, label: &'static str, change: fn(bool) -> FormEdit| {
            self.form_switch(on, label, change, busy)
        };
        let mut lines = vec![
            (
                "Adresa WebDAV",
                "Složka na serveru, každý vault má svou.",
                c.muted,
                Some(FormField::Url),
                self.vault_field(
                    FormField::Url,
                    "https://dav.example.com/poznamky",
                    &fields.url,
                    false,
                    "Adresa složky na serveru WebDAV",
                    FormEdit::Url,
                    (busy, invalid(FormField::Url)),
                ),
            ),
            (
                "Uživatel",
                "Jméno pro přihlášení k serveru.",
                c.muted,
                Some(FormField::User),
                self.vault_field(
                    FormField::User,
                    "",
                    &fields.user,
                    false,
                    "Jméno pro přihlášení k serveru",
                    FormEdit::User,
                    (busy, invalid(FormField::User)),
                ),
            ),
            (
                "Heslo",
                "Uloží se do systémové klíčenky.",
                c.muted,
                Some(FormField::Password),
                self.vault_field(
                    FormField::Password,
                    form.password.placeholder(),
                    fields.password.as_deref().unwrap_or_default(),
                    true,
                    "Heslo k serveru; prázdné pole ponechá uložené",
                    |text| FormEdit::Password(Hidden(text)),
                    (busy, invalid(FormField::Password)),
                ),
            ),
            (
                "Povolit nešifrované http://",
                "Jen pro server v důvěryhodné síti: heslo i soubory jdou bez šifrování.",
                c.muted,
                None,
                switch(
                    fields.allow_http,
                    "Povolit nešifrované http://",
                    FormEdit::AllowHttp,
                ),
            ),
            (
                "Šifrovat obsah souborů",
                "Zašifruje se před nahráním, názvy souborů zůstanou vidět. Všechna zařízení musí mít stejné heslo.",
                c.muted,
                None,
                switch(fields.encrypt, "Šifrovat obsah souborů", FormEdit::Encrypt),
            ),
        ];
        if fields.encrypt {
            lines.push((
                "Heslo k šifrování",
                "Aspoň 8 znaků. Při ztrátě hesla nejdou soubory na serveru přečíst.",
                c.warning,
                Some(FormField::Passphrase),
                self.vault_field(
                    FormField::Passphrase,
                    form.passphrase.placeholder(),
                    fields.passphrase.as_deref().unwrap_or_default(),
                    true,
                    "Heslo, kterým se šifruje obsah souborů; prázdné pole ponechá uložené",
                    |text| FormEdit::Passphrase(Hidden(text)),
                    (busy, invalid(FormField::Passphrase)),
                ),
            ));
        }
        let max = i64::from(MAX_SYNC_INTERVAL);
        lines.push((
            "Synchronizovat každých",
            "0 = jen ručně",
            c.muted,
            Some(FormField::Interval),
            self.number_field(NumberField {
                id: field_id(INTERVAL_FIELD),
                shown: &form.interval,
                current: form.minutes(),
                step: step_of(0, max),
                min: 0,
                max,
                on_input: |text| edit(FormEdit::Interval(text)),
                on_submit: msg(VaultsMessage::Save),
                on_step: |delta| edit(FormEdit::IntervalStep(delta)),
                enabled: !busy,
                invalid: invalid(FormField::Interval),
                unit: samar_settings::display_unit("sync.interval"),
                zero: Some("jen ručně"),
                auto: false,
                typing: false,
            }),
        ));
        lines.push((
            "Přenášet i nastavení vaultu",
            "Volby, vzhled, záložky, nástěnky a šablony ze složky .samar; hesla ne.",
            c.muted,
            None,
            switch(
                fields.settings,
                "Přenášet i nastavení vaultu",
                FormEdit::Settings,
            ),
        ));
        let mut rows: Vec<Element<'a, Message>> = lines
            .into_iter()
            .map(|(label, hint, color, field, control)| {
                // Chyba je pod svým polem; značka je pro posun obsahu k ní.
                let error = error
                    .as_ref()
                    .filter(|error| field.is_some() && error.field == field)
                    .map(|error| {
                        container(self.form_error_text(error))
                            .id(focus_id())
                            .max_width(FIELD_WIDTH)
                    });
                let line = self.vault_form_line((label, hint, color), control, error, wide);
                self.card_line(line, false, 6.0)
            })
            .collect();
        // Značka pro posun obsahu k výsledku ověření nebo obecné chybě.
        let general = error.as_ref().filter(|error| error.field.is_none());
        let mut footer = container(self.vault_form_footer(form, general, busy));
        if error.is_none() || general.is_some() {
            footer = footer.id(focus_id());
        }
        rows.push(self.card_line(footer, false, 12.0));
        rows
    }

    /// Přepínač ve formuláři připojení; během ukládání (`busy`) je zašedlý.
    fn form_switch<'a>(
        &'a self,
        on: bool,
        label: &'static str,
        change: fn(bool) -> FormEdit,
        busy: bool,
    ) -> Element<'a, Message> {
        let look = self.switch_style();
        let look = if busy {
            look.unavailable(style::color(self.theme.colors.border))
        } else {
            look
        };
        let mut switch = Switch::new(on, look, self.look.short());
        if !busy {
            switch = switch.on_toggle(move |on| edit(change(on)));
        }
        let switch = self.with_tip(
            switch,
            format!("{} „{label}“", if on { "Vypnout" } else { "Zapnout" }),
        );
        let switch = self.stop(
            stop_id("form", label),
            switch,
            (!busy).then(|| edit(change(!on))),
        );
        let line = Length::Fixed(control_line(self.theme.font.size));
        container(switch).center_y(line).into()
    }

    /// Řádek formuláře: vlevo název a vysvětlení, vpravo (v úzkém sloupci pod nimi) prvek.
    fn vault_form_line<'a>(
        &'a self,
        (label, hint, hint_color): (&'static str, &'static str, samar_theme::Rgba),
        control: Element<'a, Message>,
        error: Option<container::Container<'a, Message>>,
        wide: bool,
    ) -> Element<'a, Message> {
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Medium;
        let info = column![
            text(label)
                .font(font)
                .size(self.theme.font.size)
                .color(style::color(self.theme.colors.heading)),
            self.small(hint.to_owned(), hint_color),
        ]
        .spacing(3)
        // Název je na střed výšky prvku; chyba pod prvkem řádkem nepohne.
        .padding([
            ((control_line(self.theme.font.size) - self.theme.font.size * 1.3) / 2.0).max(0.0),
            0.0,
        ]);
        // Značka pro kontrolu bublin, stejná jako u voleb.
        let control = container(control).id(iced::widget::Id::new(OPTION_CONTROL));
        let control = column![control].push(error).spacing(4);
        if wide {
            row![info.width(Length::Fill), control].spacing(16).into()
        } else {
            column![info, control].spacing(8).into()
        }
    }

    /// Text chyby a pod ním tlumeně technický detail.
    fn form_error_text<'a>(&'a self, error: &FormError) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let detail = error
            .detail
            .as_ref()
            .map(|detail| self.long_text(format!("Podrobnosti: {detail}"), c.muted));
        column![self.outcome_line(error.text.clone(), true)]
            .push(detail)
            .spacing(3)
            .into()
    }

    /// Textové pole formuláře; Enter formulář uloží. Během ukládání (`busy`) se do něj nepíše,
    /// chybné (`invalid`) má rámeček chyby.
    #[allow(clippy::too_many_arguments)]
    fn vault_field<'a>(
        &'a self,
        field: FormField,
        placeholder: &str,
        value: &str,
        secret: bool,
        tip: &str,
        change: fn(String) -> FormEdit,
        (busy, invalid): (bool, bool),
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let field = text_input(placeholder, value)
            .id(field_id(field_key(field)))
            .secure(secret)
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([5, 8])
            .width(Length::Fixed(FIELD_WIDTH))
            .on_input_maybe((!busy).then_some(move |text| edit(change(text))))
            .on_submit_maybe((!busy).then(|| msg(VaultsMessage::Save)))
            .style(move |_, status| {
                if invalid {
                    style::invalid_field(&theme, status)
                } else {
                    style::field(&theme, status)
                }
            });
        self.with_tip(Inert::new(field, busy), tip.to_owned())
    }

    /// Konec formuláře: výsledek ověření, obecná chyba a tlačítka.
    fn vault_form_footer<'a>(
        &'a self,
        form: &'a ConnectForm,
        error: Option<&FormError>,
        busy: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let test = self.sync_test_state(&form.vault);
        let testing = test == Some(&SyncTestState::Running);
        let result = match test {
            _ if busy => Some(self.small(WAITING.to_owned(), c.muted)),
            Some(SyncTestState::Running) => Some(self.small("Ověřuji…".to_owned(), c.muted)),
            Some(SyncTestState::Done(outcome)) => outcome
                .verdict()
                .ok()
                .map(|text| self.outcome_line(text.to_owned(), false)),
            None => None,
        };
        let error = error.map(|error| self.form_error_text(error));
        let buttons = row![
            self.stop_button(
                stop_id("form", "save"),
                "Uložit",
                "Uložit připojení vaultu (Enter)".to_owned(),
                true,
                (!busy).then(|| msg(VaultsMessage::Save)),
            ),
            self.stop_button(
                stop_id("form", "test"),
                "Ověřit připojení",
                "Zkusit se přihlásit k serveru; nic se na něj nezapíše".to_owned(),
                false,
                (!testing && !busy).then(|| msg(VaultsMessage::Test)),
            ),
            self.stop_button(
                stop_id("form", "cancel"),
                "Zrušit",
                "Zavřít formulář bez uložení (Esc)".to_owned(),
                false,
                (!busy).then(|| msg(VaultsMessage::Cancel)),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(8.0);
        column![]
            .push(result)
            .push(error)
            .push(buttons)
            .spacing(8)
            .width(Length::Fill)
            .into()
    }

    /// Drobný text, který se zalomí i uvnitř dlouhého slova (cesta, adresa).
    fn long_text<'a>(&self, content: String, color: samar_theme::Rgba) -> Element<'a, Message> {
        text(content)
            .font(self.ui_font.font)
            .size(style::small_size(self.theme.font.size))
            .color(style::color(color))
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }

    /// Tlačítko [`Self::vault_button`] v kruhu fokusu.
    fn stop_button<'a>(
        &'a self,
        id: iced::widget::Id,
        label: &str,
        tip: String,
        strong: bool,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        let face = self.vault_button(label, tip, strong, message.clone());
        self.stop(id, face, message)
    }

    /// Orámované tlačítko; `strong` = hlavní akce. Bez zprávy je zašedlé.
    pub(crate) fn vault_button<'a>(
        &'a self,
        label: &str,
        tip: String,
        strong: bool,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        let face = if strong { Face::Strong } else { Face::Plain };
        self.face_button(label, tip, face, message)
    }

    /// Tlačítko s okrajem v daném vzhledu.
    pub(crate) fn face_button<'a>(
        &'a self,
        label: &str,
        tip: String,
        look: Face,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let face = button(
            text(label.to_owned())
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([4, 10])
        .on_press_maybe(message)
        .style(move |_, status| match look {
            Face::Strong => style::primary_button(&theme, status),
            Face::Danger => style::danger_button(&theme, status),
            Face::Plain => {
                let mut look = style::flat_button(&theme, false, status);
                look.border = iced::Border {
                    color: style::color(theme.colors.border),
                    width: 1.0,
                    radius: style::RADIUS_CONTROL.into(),
                };
                look
            }
        });
        self.with_tip(face, tip)
    }

    /// Karta modulu Synchronizace místo voleb připojení: kde se připojení nastavuje.
    pub(super) fn sync_moved_line<'a>(&'a self) -> Element<'a, Message> {
        let line = row![
            self.small(
                "Připojení se nastavuje pro každý vault zvlášť.".to_owned(),
                self.theme.colors.fg,
            ),
            Space::new().width(Length::Fill),
            self.stop_link(
                stop_id("goto", VAULTS),
                "Otevřít Vaulty",
                true,
                Message::Settings(SettingsMessage::Section(VAULTS)),
                "Otevřít oddíl Vaulty, kde se vault připojuje k WebDAV".to_owned(),
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.card_line(line, false, 10.0)
    }

    /// Text potvrzovacího dialogu: otázka, vysvětlení a popisek hlavního tlačítka.
    pub(crate) fn vault_question(prompt: &Prompt) -> Option<(String, &'static str, &'static str)> {
        match prompt {
            Prompt::ConfirmForgetVault { path } => Some((
                format!("Odebrat vault „{}“ ze seznamu?", name_of(path)),
                "Soubory na disku zůstanou a připojení WebDAV se neruší. Vault jde kdykoli znovu otevřít.",
                "Odebrat",
            )),
            Prompt::ConfirmDisconnect { path } => Some((
                format!("Odpojit vault „{}“ od WebDAV?", name_of(path)),
                "Na serveru ani ve vaultu se nic nesmaže, přestane se jen synchronizovat. Uložené heslo vaultu se odstraní.",
                "Odpojit",
            )),
            Prompt::ConfirmDisconnectCalendar { path } => Some((
                format!("Odpojit kalendář od vaultu „{}“?", name_of(path)),
                "V kalendáři ani v poznámkách se nic nesmaže, úkoly se jen přestanou synchronizovat. Uložené heslo kalendáře se odstraní.",
                "Odpojit",
            )),
            _ => None,
        }
    }
}
