//! Stránka „Vaulty“ v Nastavení: známé vaulty a jejich připojení k WebDAV.
//!
//! Každý vault má kartu (otevřený první, pak naposledy otevřené) s cestou, stavem připojení
//! a akcemi. Formulář připojení se rozbalí uvnitř karty, vždy nejvýš jeden. Vlastní práce
//! s připojením je v `sync_connections`.
//!
//! Stav připojení se čte ze souborů a z klíčenky, proto ho drží [`VaultsPage`] a načítá se jen
//! při otevření stránky a po změně ([`Samar::refresh_vaults`]), ne při kreslení. Hesla z formuláře
//! žijí jen v něm a zmizí s jeho zavřením.

use std::path::{Path, PathBuf};

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};
use samar_core::sync_connections::MAX_SYNC_INTERVAL;

use super::settings::{
    Scope, ScrollTarget, SettingsMessage, SettingsWindow, VAULTS, field_id, focus_id,
};
use super::settings_view::{NumberField, OPTION_CONTROL, step_of};
use super::sync_connections::{
    SyncConnectionInfo, SyncConnectionState, SyncForm, SyncTestOutcome, SyncTestState,
};
use super::{Message, Prompt, Samar, modules};
use crate::icons::{self, Icon};
use crate::motion::Switch;
use crate::style;

/// Šířka textových polí formuláře.
const FIELD_WIDTH: f32 = 280.0;
/// Klíče polí formuláře pro [`field_id`].
const URL_FIELD: &str = "vaults.url";
const USER_FIELD: &str = "vaults.user";
const PASSWORD_FIELD: &str = "vaults.password";
const PASSPHRASE_FIELD: &str = "vaults.passphrase";
const INTERVAL_FIELD: &str = "vaults.interval";

/// Slova, podle kterých stránku najde hledání v Nastavení (vedle jejího názvu).
pub(super) const KEYWORDS: &str = "WebDAV synchronizace připojení server cloud adresa uživatel heslo šifrování interval nedávné složka otevřít odebrat odpojit";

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
    /// Ukáže nastavení vaultu: „Platí pro“ se přepne na něj a otevře se daný oddíl.
    Show(PathBuf, &'static str),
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
    /// Výsledek poslední akce, který se má ukázat u vaultu (chyba, upozornění).
    note: Option<(PathBuf, String)>,
    /// Dát klávesnici prvnímu poli právě otevřeného formuláře.
    focus: bool,
}

/// Známý vault.
#[derive(Debug)]
struct VaultCard {
    path: PathBuf,
    open: bool,
    /// Složka na disku není.
    missing: bool,
    connection: SyncConnectionState,
}

/// Rozepsaný formulář připojení.
#[derive(Debug)]
pub(super) struct ConnectForm {
    vault: PathBuf,
    fields: SyncForm,
    /// Interval tak, jak je napsaný; na číslo se převede při uložení.
    interval: String,
    password_saved: bool,
    passphrase_saved: bool,
    error: Option<String>,
}

impl ConnectForm {
    fn new(vault: &Path, info: Option<&SyncConnectionInfo>) -> Self {
        let fields = info.map(SyncForm::from).unwrap_or_default();
        Self {
            vault: vault.to_owned(),
            interval: fields.interval.to_string(),
            fields,
            password_saved: info.is_some_and(|info| info.password_saved),
            passphrase_saved: info.is_some_and(|info| info.passphrase_saved),
            error: None,
        }
    }

    fn edit(&mut self, edit: FormEdit) {
        self.error = None;
        let fields = &mut self.fields;
        match edit {
            FormEdit::Url(url) => fields.url = url,
            FormEdit::User(user) => fields.user = user,
            FormEdit::Password(Hidden(password)) => fields.password = Some(password),
            FormEdit::AllowHttp(on) => fields.allow_http = on,
            FormEdit::Encrypt(on) => fields.encrypt = on,
            FormEdit::Passphrase(Hidden(passphrase)) => fields.passphrase = Some(passphrase),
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

impl Samar {
    /// Znovu načte seznam vaultů a jejich připojení. Čte soubory a ptá se klíčenky.
    pub(super) fn refresh_vaults(&mut self) {
        if self.settings.is_none() {
            return;
        }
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
            .map(|path| VaultCard {
                open: Some(&path) == open.as_ref(),
                missing: !path.is_dir(),
                connection: self.sync_connection_of(&path),
                path,
            })
            .collect();
        let shared = self.sync_legacy_available();
        if let Some(window) = &mut self.settings {
            let page = &mut window.vaults;
            page.form
                .take_if(|form| !cards.iter().any(|card| card.path == form.vault));
            page.cards = cards;
            page.shared = shared;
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
        self.vault_note(path, notice);
    }

    /// Je vidět rozepsaný formulář připojení? Pak mu patří Esc a šipky nepřepínají oddíly.
    pub(super) fn vault_form_shown(&self) -> bool {
        let compact = self.mobile.compact();
        self.settings.as_ref().is_some_and(|window| {
            window.section == VAULTS
                && window.vaults.form.is_some()
                && window.search.trim().is_empty()
                && !(compact && window.nav_open)
        })
    }

    /// Pole, kterému má po překreslení patřit klávesnice.
    pub(super) fn take_vault_focus(&mut self) -> Option<iced::widget::Id> {
        let page = &mut self.settings.as_mut()?.vaults;
        std::mem::take(&mut page.focus).then(|| field_id(URL_FIELD))
    }

    /// Ukáže zprávu u vaultu; bez otevřeného Nastavení ve stavovém řádku.
    fn vault_note(&mut self, vault: &Path, note: Option<String>) {
        match &mut self.settings {
            Some(window) => window.vaults.note = note.map(|note| (vault.to_owned(), note)),
            None if note.is_some() => self.notice = note,
            None => {}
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
        let Some(window) = &mut self.settings else {
            return;
        };
        let page = &mut window.vaults;
        page.note = None;
        match message {
            VaultsMessage::Connect(vault) => {
                let info = page
                    .cards
                    .iter()
                    .find(|card| card.path == vault)
                    .and_then(|card| match &card.connection {
                        SyncConnectionState::Own(info) | SyncConnectionState::Inherited(info) => {
                            Some(info)
                        }
                        SyncConnectionState::Disconnected | SyncConnectionState::Broken(_) => None,
                    });
                page.form = Some(ConnectForm::new(&vault, info));
                page.focus = true;
                self.sync_test_clear();
            }
            VaultsMessage::UseShared(vault) => {
                let Some(shared) = page.shared.clone() else {
                    return;
                };
                let fields = SyncForm::from(&shared);
                page.form = None;
                self.sync_test_clear();
                match self.with_warning(|app| app.sync_connect(&vault, &fields)) {
                    Ok(warning) => self.vault_note(&vault, warning),
                    // Chybí heslo nebo adresu používá jiný vault: údaje jde rovnou opravit.
                    Err(error) => {
                        if let Some(window) = &mut self.settings {
                            let mut form = ConnectForm::new(&vault, Some(&shared));
                            form.error = Some(error);
                            window.vaults.form = Some(form);
                            window.vaults.focus = true;
                            window.scroll = Some(ScrollTarget::Focus);
                        }
                    }
                }
                self.refresh_vaults();
            }
            VaultsMessage::Edit(edit) => {
                if let Some(form) = &mut page.form {
                    form.edit(edit);
                }
                // Výsledek ověření platil pro předchozí údaje.
                self.sync_test_clear();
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
                if let Err(error) = self.sync_test(&vault, Some(&fields)) {
                    self.vault_form_error(error);
                }
            }
            VaultsMessage::Save => self.save_vault_form(),
            VaultsMessage::Cancel => {
                page.form = None;
                self.sync_test_clear();
            }
            VaultsMessage::Disconnect(path) => {
                self.ask_about_vault(Prompt::ConfirmDisconnect { path });
            }
            VaultsMessage::Forget(path) => {
                self.ask_about_vault(Prompt::ConfirmForgetVault { path });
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
                self.vault_note(&root, result.unwrap_or_else(Some));
            }
            VaultsMessage::Show(path, section) => self.show_vault_settings(path, section),
        }
    }

    fn vault_form_error(&mut self, error: String) {
        if let Some(window) = &mut self.settings
            && let Some(form) = &mut window.vaults.form
        {
            form.error = Some(error);
            // Chyba je na konci formuláře, který může být pod okrajem okna.
            window.scroll = Some(ScrollTarget::Focus);
        }
    }

    fn save_vault_form(&mut self) {
        let Some(form) = self.settings.as_ref().and_then(|w| w.vaults.form.as_ref()) else {
            return;
        };
        let (vault, mut fields) = (form.vault.clone(), form.fields.clone());
        match form.interval.trim().parse() {
            Ok(minutes) => fields.interval = minutes,
            Err(_) => {
                self.vault_form_error(format!(
                    "Interval musí být celé číslo minut od 0 do {MAX_SYNC_INTERVAL}."
                ));
                return;
            }
        }
        match self.with_warning(|app| app.sync_connect(&vault, &fields)) {
            Ok(warning) => {
                if let Some(window) = &mut self.settings {
                    window.vaults.form = None;
                }
                self.sync_test_clear();
                self.vault_note(&vault, warning);
                self.refresh_vaults();
            }
            Err(error) => self.vault_form_error(error),
        }
    }

    /// Potvrzovací dialog nad Nastavením.
    fn ask_about_vault(&mut self, prompt: Prompt) {
        self.prompt = Some(prompt);
        // Stará stavová hláška do dialogu nepatří (stejně jako u ostatních dialogů).
        self.notice = None;
        self.editor.set_suspended(true);
    }

    /// Potvrzené odpojení vaultu od serveru.
    pub(super) fn confirm_disconnect(&mut self, vault: &Path) {
        let note = match self.with_warning(|app| app.sync_disconnect(vault)) {
            Ok(warning) => {
                if let Some(window) = &mut self.settings {
                    window.vaults.form.take_if(|form| form.vault == vault);
                }
                warning
            }
            Err(error) => Some(error),
        };
        self.vault_note(vault, note);
        self.refresh_vaults();
    }

    /// Potvrzené odebrání vaultu ze seznamu.
    pub(super) fn confirm_forget(&mut self, vault: &Path) {
        match self.forget_vault(vault) {
            Ok(()) => self.settings_vault_forgotten(vault),
            Err(error) => self.vault_note(vault, Some(error)),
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
        let mut body = column![self.vault_button(
            "Otevřít jinou složku…",
            "Vybrat složku s poznámkami a otevřít ji jako vault".to_owned(),
            false,
            Some(Message::PickVault),
        )]
        .spacing(14);
        // Vault, kterého se zpráva týká, v seznamu být nemusí (nešel otevřít).
        if let Some((path, note)) = &page.note
            && !page.cards.iter().any(|card| card.path == *path)
        {
            body = body.push(self.small(note.clone(), c.error));
        }
        if page.cards.is_empty() {
            body = body.push(self.small(
                "Zatím tu žádný vault není. Otevři složku s poznámkami.".to_owned(),
                c.muted,
            ));
        }
        for card in &page.cards {
            let mut rows = vec![self.card_line(self.vault_card(page, card), false, 12.0)];
            if let Some(form) = page.form.as_ref().filter(|form| form.vault == card.path) {
                rows.extend(self.vault_form(form, wide));
            }
            body = body.push(self.settings_card(None, rows));
        }
        body.into()
    }

    /// Hlavní řádek karty: název, cesta, stav připojení a akce.
    fn vault_card<'a>(&'a self, page: &'a VaultsPage, card: &'a VaultCard) -> Element<'a, Message> {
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
        info = info.push(self.long_text(state, color));
        let connected = matches!(
            card.connection,
            SyncConnectionState::Own(_) | SyncConnectionState::Inherited(_)
        );
        let module_on = self.module_on(modules::SYNC);
        if card.open && connected {
            if !module_on {
                info = info.push(
                    row![
                        self.small(
                            "Modul Synchronizace je vypnutý, vault se nesynchronizuje.".to_owned(),
                            c.warning,
                        ),
                        self.with_tip(
                            self.link_small(
                                "Ukázat modul",
                                true,
                                msg(VaultsMessage::Show(card.path.clone(), modules::SYNC)),
                            ),
                            "Otevřít modul Synchronizace v nastavení tohoto vaultu".to_owned(),
                        ),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .wrap(),
                );
            }
            if let Some((status, failed)) = self.sync_status() {
                info = info.push(self.long_text(status, if failed { c.error } else { c.muted }));
            }
        }
        if let Some((_, note)) = page.note.as_ref().filter(|(path, _)| *path == card.path) {
            info = info.push(self.long_text(note.clone(), c.error));
        }
        column![info]
            .push(self.vault_actions(page, card, connected, connected && module_on))
            .spacing(10)
            .width(Length::Fill)
            .into()
    }

    /// Tlačítka karty; co u vaultu nemá smysl, chybí.
    fn vault_actions<'a>(
        &'a self,
        page: &'a VaultsPage,
        card: &'a VaultCard,
        connected: bool,
        syncs: bool,
    ) -> Option<Element<'a, Message>> {
        let path = || card.path.clone();
        let form_open = page.form.as_ref().is_some_and(|f| f.vault == card.path);
        let mut buttons: Vec<Element<'a, Message>> = Vec::new();
        let mut add = |label: &str, tip: &str, message: Message| {
            buttons.push(self.vault_button(label, tip.to_owned(), false, Some(message)));
        };
        if !card.open && !card.missing {
            add(
                "Otevřít",
                "Otevřít tento vault místo současného",
                Message::OpenVault(path()),
            );
        }
        if card.open && syncs && !self.sync_running() {
            add(
                "Synchronizovat teď",
                "Synchronizovat vault se serverem; první běh nejdřív ukáže plán",
                msg(VaultsMessage::Sync),
            );
        }
        if !card.missing {
            add(
                "Nastavení vaultu",
                "Ukázat a měnit volby tohoto vaultu",
                msg(VaultsMessage::Show(path(), "general")),
            );
            // Při otevřeném formuláři je zavření a uložení v něm.
            if !form_open {
                match &card.connection {
                    SyncConnectionState::Disconnected => {
                        add(
                            "Připojit WebDAV…",
                            "Nastavit synchronizaci vaultu se složkou na serveru WebDAV",
                            msg(VaultsMessage::Connect(path())),
                        );
                        if let Some(shared) = &page.shared {
                            add(
                                &format!("Použít společné připojení ({})", shared.url),
                                "Převzít pro tento vault dosavadní připojení společné všem vaultům i s heslem",
                                msg(VaultsMessage::UseShared(path())),
                            );
                        }
                    }
                    SyncConnectionState::Own(_) | SyncConnectionState::Inherited(_) => add(
                        "Upravit připojení",
                        "Změnit adresu, přihlášení a další údaje připojení",
                        msg(VaultsMessage::Connect(path())),
                    ),
                    SyncConnectionState::Broken(_) => {}
                }
            }
        }
        if connected {
            add(
                "Odpojit",
                "Zrušit připojení vaultu k serveru; soubory zůstanou",
                msg(VaultsMessage::Disconnect(path())),
            );
        }
        if !card.open {
            add(
                "Odebrat ze seznamu",
                "Vault se přestane nabízet; soubory na disku zůstanou",
                msg(VaultsMessage::Forget(path())),
            );
        }
        (!buttons.is_empty()).then(|| {
            row(buttons)
                .spacing(8)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(8.0)
                .into()
        })
    }

    /// Řádky formuláře připojení.
    fn vault_form<'a>(&'a self, form: &'a ConnectForm, wide: bool) -> Vec<Element<'a, Message>> {
        let c = &self.theme.colors;
        let fields = &form.fields;
        let saved = |saved: bool| {
            if saved {
                "uložené, ponech prázdné"
            } else {
                ""
            }
        };
        let switch = |on: bool, label: &str, change: fn(bool) -> FormEdit| {
            self.with_tip(
                Switch::new(on, self.switch_style(), self.look.short())
                    .on_toggle(move |on| edit(change(on))),
                format!("{} „{label}“", if on { "Vypnout" } else { "Zapnout" }),
            )
        };
        let mut lines = vec![
            (
                "Adresa WebDAV",
                "Složka na serveru, každý vault má svou.",
                c.muted,
                self.vault_field(
                    URL_FIELD,
                    "https://dav.example.com/poznamky",
                    &fields.url,
                    false,
                    "Adresa složky na serveru WebDAV",
                    FormEdit::Url,
                ),
            ),
            (
                "Uživatel",
                "Jméno pro přihlášení k serveru.",
                c.muted,
                self.vault_field(
                    USER_FIELD,
                    "",
                    &fields.user,
                    false,
                    "Jméno pro přihlášení k serveru",
                    FormEdit::User,
                ),
            ),
            (
                "Heslo",
                "Uloží se do systémové klíčenky.",
                c.muted,
                self.vault_field(
                    PASSWORD_FIELD,
                    saved(form.password_saved),
                    fields.password.as_deref().unwrap_or_default(),
                    true,
                    "Heslo k serveru; prázdné pole ponechá uložené",
                    |text| FormEdit::Password(Hidden(text)),
                ),
            ),
            (
                "Povolit nešifrované http://",
                "Jen pro server v důvěryhodné síti: heslo i soubory jdou bez šifrování.",
                c.muted,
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
                switch(fields.encrypt, "Šifrovat obsah souborů", FormEdit::Encrypt),
            ),
        ];
        if fields.encrypt {
            lines.push((
                "Heslo k šifrování",
                "Aspoň 8 znaků. Při ztrátě hesla nejdou soubory na serveru přečíst.",
                c.warning,
                self.vault_field(
                    PASSPHRASE_FIELD,
                    saved(form.passphrase_saved),
                    fields.passphrase.as_deref().unwrap_or_default(),
                    true,
                    "Heslo, kterým se šifruje obsah souborů; prázdné pole ponechá uložené",
                    |text| FormEdit::Passphrase(Hidden(text)),
                ),
            ));
        }
        let max = i64::from(MAX_SYNC_INTERVAL);
        lines.push((
            "Automaticky po minutách",
            "0 = jen ručně.",
            c.muted,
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
            }),
        ));
        lines.push((
            "Přenášet i nastavení vaultu",
            "Volby, vzhled, záložky, nástěnky a šablony ze složky .samar; hesla ne.",
            c.muted,
            switch(
                fields.settings,
                "Přenášet i nastavení vaultu",
                FormEdit::Settings,
            ),
        ));
        let mut rows: Vec<Element<'a, Message>> = lines
            .into_iter()
            .map(|(label, hint, color, control)| {
                let line = self.vault_form_line(label, hint, color, control, wide);
                self.card_line(line, false, 10.0)
            })
            .collect();
        // Značka pro posun obsahu k výsledku ověření nebo chybě.
        let footer = container(self.vault_form_footer(form)).id(focus_id());
        rows.push(self.card_line(footer, false, 12.0));
        rows
    }

    /// Řádek formuláře: vlevo název a vysvětlení, vpravo (v úzkém sloupci pod nimi) prvek.
    fn vault_form_line<'a>(
        &'a self,
        label: &'static str,
        hint: &'static str,
        hint_color: samar_theme::Rgba,
        control: Element<'a, Message>,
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
        .spacing(3);
        // Značka pro kontrolu bublin, stejná jako u voleb.
        let control = container(control).id(iced::widget::Id::new(OPTION_CONTROL));
        if wide {
            row![info.width(Length::Fill), control]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![info, control].spacing(8).into()
        }
    }

    /// Textové pole formuláře; Enter formulář uloží.
    fn vault_field<'a>(
        &'a self,
        key: &'static str,
        placeholder: &str,
        value: &str,
        secret: bool,
        tip: &str,
        change: fn(String) -> FormEdit,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let field = text_input(placeholder, value)
            .id(field_id(key))
            .secure(secret)
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([5, 8])
            .width(Length::Fixed(FIELD_WIDTH))
            .on_input(move |text| edit(change(text)))
            .on_submit(msg(VaultsMessage::Save))
            .style(move |_, status| style::field(&theme, status));
        self.with_tip(field, tip.to_owned())
    }

    /// Konec formuláře: výsledek ověření, chyba a tlačítka.
    fn vault_form_footer<'a>(&'a self, form: &'a ConnectForm) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let test = self.sync_test_state(&form.vault);
        let testing = test == Some(&SyncTestState::Running);
        let result = test.map(|state| match state {
            SyncTestState::Running => self.small("Ověřuji…".to_owned(), c.muted),
            SyncTestState::Done(outcome) => {
                let good = matches!(
                    outcome,
                    SyncTestOutcome::Ok | SyncTestOutcome::MissingFolder
                );
                self.long_text(outcome.message(), if good { c.accent } else { c.error })
            }
        });
        let error = form
            .error
            .as_ref()
            .map(|error| self.long_text(error.clone(), c.error));
        let buttons = row![
            self.vault_button(
                "Uložit",
                "Uložit připojení vaultu (Enter)".to_owned(),
                true,
                Some(msg(VaultsMessage::Save)),
            ),
            self.vault_button(
                "Ověřit připojení",
                "Zkusit se přihlásit k serveru; nic se na něj nezapíše".to_owned(),
                false,
                (!testing).then(|| msg(VaultsMessage::Test)),
            ),
            self.vault_button(
                "Zrušit",
                "Zavřít formulář bez uložení (Esc)".to_owned(),
                false,
                Some(msg(VaultsMessage::Cancel)),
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

    /// Orámované tlačítko; `strong` = hlavní akce. Bez zprávy je zašedlé.
    fn vault_button<'a>(
        &'a self,
        label: &str,
        tip: String,
        strong: bool,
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
        .style(move |_, status| {
            if strong {
                return style::primary_button(&theme, status);
            }
            let mut look = style::flat_button(&theme, false, status);
            look.border = iced::Border {
                color: style::color(theme.colors.border),
                width: 1.0,
                radius: style::RADIUS_CONTROL.into(),
            };
            look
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
            self.with_tip(
                self.link_small(
                    "Otevřít Vaulty",
                    true,
                    Message::Settings(SettingsMessage::Section(VAULTS)),
                ),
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
            _ => None,
        }
    }
}
