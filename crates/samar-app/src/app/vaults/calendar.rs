//! Část „Úkoly v kalendáři“ na kartě vaultu a formulář připojení kalendáře (modul `caldav`).
//!
//! Formulář sdílí s formulářem WebDAV pole, zprávy úprav i patičku; otevřený je vždy nejvýš jeden
//! z nich. Vlastní práce s připojením je v `caldav`.

use std::path::Path;

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Task};
use samar_core::plural;
use samar_core::sync_connections::MAX_SYNC_INTERVAL;
use samar_sync::caldav::client::Collection;

use super::{
    CalendarDraft, DISCONNECTING, FIELD_WIDTH, FormEdit, Hidden, INTERVAL_FIELD, VaultCard,
    VaultsMessage, VaultsPage, WAITING, edit, field_key, msg, not_stored, vault_stop,
};
use crate::app::caldav::{
    Consent, ProbeKind, ProbeResult, ProbeState, SaveDone, UNVERIFIED, keeps_password,
};
use crate::app::focus_ring::stop_id;
use crate::app::settings::{After, ScrollTarget, SettingsMessage, VAULTS, field_id, focus_id};
use crate::app::settings_view::{NumberField, step_of};
use crate::app::sync_connections::{FormError, FormField, SaveError};
use crate::app::{Message, Prompt, Samar, modules};
use crate::{secrets, style};

/// Chyba u adresy, která není kalendář, když je na serveru z čeho vybírat.
const PICK_ONE: &str = "Tohle není kalendář pro úkoly. Vyber jeden ze seznamu níže.";

/// Je to tatáž adresa kalendáře? Lomítko na konci ani mezery kolem nerozhodují.
fn same_address(left: &str, right: &str) -> bool {
    let bare = |url: &str| url.trim().trim_end_matches('/').to_owned();
    bare(left) == bare(right)
}

impl Samar {
    pub(super) fn open_calendar(&self) -> Option<&CalendarDraft> {
        self.settings.as_ref()?.vaults.calendar.as_ref()
    }

    /// Úprava pole formuláře kalendáře.
    pub(super) fn calendar_edit(&mut self, edit: FormEdit) {
        // Výsledek ověření i nalezené kalendáře platily pro předchozí údaje; intervalu se netýkají.
        let login = !matches!(edit, FormEdit::Interval(_) | FormEdit::IntervalStep(_));
        if let Some(window) = &mut self.settings
            && let Some(form) = &mut window.vaults.calendar
        {
            form.edit(edit);
        }
        if login {
            self.caldav_probe_clear();
        }
    }

    /// Uživatel vybral nalezený kalendář: jeho adresa se vyplní do formuláře. Seznam zůstane
    /// vidět s označenou položkou, výběr jde změnit.
    pub(super) fn calendar_pick(&mut self, url: String) {
        if let Some(window) = &mut self.settings
            && let Some(form) = &mut window.vaults.calendar
        {
            form.error = None;
            form.fields.url = url;
        }
    }

    /// Plán první synchronizace se zavřel bez potvrzení: klávesnici dostane tlačítko, které ho
    /// otevře znovu.
    pub(in crate::app) fn calendar_plan_closed(&mut self) {
        if let Some(window) = &mut self.settings
            && window.section == VAULTS
        {
            let page = &mut window.vaults;
            if let Some(card) = page.cards.iter().find(|card| card.open) {
                page.focus = Some(vault_stop("calendar-sync", &card.path));
            }
        }
    }

    /// Ověří připojení z formuláře, nebo podle něj najde kalendáře.
    pub(super) fn calendar_probe(&mut self, kind: ProbeKind) {
        let Some(window) = &mut self.settings else {
            return;
        };
        let Some(form) = &mut window.vaults.calendar else {
            return;
        };
        form.error = None;
        window.scroll = Some(ScrollTarget::Focus);
        let (vault, fields) = (form.vault.clone(), form.fields.clone());
        match self.caldav_probe(&vault, &fields, kind) {
            // Zjevná chyba je známá hned.
            Ok(()) => self.calendar_probed(),
            Err(error) => self.calendar_form_error(
                error,
                match kind {
                    ProbeKind::Test => "test",
                    ProbeKind::Find => "find",
                },
            ),
        }
    }

    /// Ukáže chybu ve formuláři kalendáře: u jejího pole, které dostane klávesnici, nebo na konci;
    /// pak ji má tlačítko `button`, které akci spustilo.
    fn calendar_form_error(&mut self, error: FormError, button: &str) {
        if let Some(window) = &mut self.settings
            && let Some(form) = &mut window.vaults.calendar
        {
            window.vaults.focus = Some(error.field.map_or_else(
                || stop_id("form", button),
                |field| field_id(field_key(field)),
            ));
            form.error = Some(error);
            window.scroll = Some(ScrollTarget::Focus);
        }
    }

    /// Chyba, kterou má formulář ukázat: poslední akce, jinak ověření nebo hledání.
    fn calendar_error(&self, form: &CalendarDraft) -> Option<FormError> {
        form.error
            .clone()
            .or_else(|| match self.caldav_probe_state(&form.vault)? {
                ProbeState::Done(result) => result.clone().err(),
                ProbeState::Running(_) => None,
            })
    }

    /// Ověření nebo hledání skončilo: posune se k výsledku a chybné pole dostane klávesnici.
    pub(in crate::app) fn calendar_probed(&mut self) {
        self.check_ring();
        let outcome = self
            .open_calendar()
            .and_then(|form| self.caldav_probe_state(&form.vault))
            .and_then(|state| match state {
                ProbeState::Done(result) => Some(result.clone()),
                ProbeState::Running(_) => None,
            });
        if let Some(window) = &mut self.settings
            && let Some(form) = &mut window.vaults.calendar
        {
            match outcome {
                // Jediný nalezený kalendář není z čeho vybírat.
                Some(Ok(ProbeResult::Found(found))) if found.len() == 1 => {
                    form.error = None;
                    form.fields.url.clone_from(&found[0].url);
                }
                // Odmítnutá adresa zůstane označená, dokud si uživatel nevybere ze seznamu;
                // hledání z vlastní vůle žádnou chybu nemá.
                Some(Ok(ProbeResult::Found(_))) => {
                    form.error = form
                        .error
                        .take()
                        .filter(|error| error.field == Some(FormField::Url))
                        .map(|_| FormError::at(FormField::Url, PICK_ONE));
                }
                // Chybu zkoušky ukáže formulář místo té dosavadní.
                Some(Err(_)) => form.error = None,
                Some(Ok(ProbeResult::Tested(_))) | None => {}
            }
        }
        let Some(field) = self
            .open_calendar()
            .map(|form| self.calendar_error(form).and_then(|error| error.field))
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

    /// Uloží formulář kalendáře na pozadí; po úspěchu se udělá `next`.
    pub(super) fn save_calendar_form(&mut self, next: Option<After>) {
        let Some(form) = self.open_calendar() else {
            return;
        };
        let (vault, mut fields) = (form.vault.clone(), form.fields.clone());
        let result = match form.interval.trim().parse() {
            Ok(minutes) => {
                fields.interval = minutes;
                self.caldav_save(&vault, &fields, false)
            }
            Err(_) => Err(FormError::at(
                FormField::Interval,
                format!("Interval musí být celé číslo minut od 0 do {MAX_SYNC_INTERVAL}."),
            )),
        };
        if let Some(window) = &mut self.settings {
            window.vaults.after = next.filter(|_| result.is_ok());
            if let Some(form) = &mut window.vaults.calendar {
                form.error = None;
            }
        }
        if let Err(error) = result {
            self.calendar_form_error(error, "save");
        }
    }

    /// Klíčenka odpověděla a ukládání připojení kalendáře skončilo.
    pub(in crate::app) fn calendar_saved(&mut self, done: SaveDone) -> Task<Message> {
        let mut task = Task::none();
        self.check_ring();
        let SaveDone {
            vault,
            form,
            result,
            find,
            plan,
        } = done;
        match result {
            Ok(text) => {
                let mut after = None;
                if let Some(window) = &mut self.settings {
                    let page = &mut window.vaults;
                    if page.calendar.take_if(|form| form.vault == vault).is_some()
                        && window.section == VAULTS
                    {
                        page.focus = Some(vault_stop("calendar-connect", &vault));
                    }
                    after = page.after.take();
                }
                if self.open_calendar().is_none() {
                    self.caldav_probe_clear();
                }
                self.refresh_vaults();
                let closing = after == Some(After::Close);
                // Uložení, po kterém se jde jinam (jiný vault, konec aplikace), plán neukazuje.
                let stays = after.is_none();
                if let Some(next) = after {
                    task = self.continue_after(next);
                }
                if !closing || self.settings.is_none() {
                    // Neověřené připojení je upozornění, ne potvrzení.
                    let unverified = text.starts_with(UNVERIFIED);
                    self.calendar_note(&vault, Some(text), unverified);
                }
                // Nové připojení: plán první synchronizace hned, uživatel nemusí hledat tlačítko.
                if plan && stays {
                    self.caldav_start(true);
                }
            }
            // Adresa není kalendář: chyba je u adresy a rovnou se hledá, co na serveru je.
            Err(SaveError::Form(error)) if find => {
                self.calendar_save_failed(&vault, error);
                if let Some(fields) = self
                    .open_calendar()
                    .filter(|form| form.vault == vault)
                    .map(|form| form.fields.clone())
                {
                    // Chyba zůstane u adresy, dokud hledání neskončí; co se nenajde, řekne ono.
                    let _ = self.caldav_probe(&vault, &fields, ProbeKind::Find);
                }
            }
            // Dotaz nesmí překrýt jiný dialog ani se ztratit pod ním.
            Err(SaveError::NoKeyring(detail)) if !self.overlay_open() => {
                // Zavření aplikace počká na odpověď; pokračuje jen to, které uložení vyvolalo.
                self.keyring.exit_waits = false;
                let locked = secrets::is_locked(&detail);
                self.caldav.consent = Some(Consent { form, detail });
                self.ask_over_settings(Prompt::PlainPassword {
                    path: vault,
                    locked,
                });
            }
            Err(SaveError::NoKeyring(detail)) => {
                self.calendar_save_failed(&vault, not_stored(detail));
            }
            Err(SaveError::Form(error)) => self.calendar_save_failed(&vault, error),
        }
        task
    }

    /// Připojení kalendáře se neuložilo: chyba patří do formuláře.
    pub(super) fn calendar_save_failed(&mut self, vault: &Path, error: FormError) {
        self.cancel_exit();
        if let Some(window) = &mut self.settings {
            window.vaults.after = None;
        }
        if self.open_calendar().is_some_and(|form| form.vault == vault) {
            self.calendar_form_error(error, "save");
        } else {
            self.calendar_note(vault, Some(error.text), true);
        }
    }

    /// Potvrzené odpojení kalendáře; heslo se z klíčenky maže na pozadí.
    pub(in crate::app) fn confirm_calendar_disconnect(&mut self, vault: &Path) {
        self.check_ring();
        match self.caldav_disconnect(vault) {
            Ok(()) => {
                if let Some(window) = &mut self.settings {
                    window.vaults.calendar.take_if(|form| form.vault == vault);
                    // „Připojit kalendář…“ téhož vaultu; do konce odpojování je zašedlé.
                    window.vaults.focus = Some(vault_stop("calendar-connect", vault));
                }
                self.calendar_note(vault, None, false);
            }
            Err(error) => self.calendar_note(vault, Some(error), true),
        }
        self.refresh_vaults();
    }

    /// Část karty vaultu „Úkoly v kalendáři“: stav připojení a akce. Jen se zapnutým modulem.
    pub(super) fn calendar_section<'a>(
        &'a self,
        page: &'a VaultsPage,
        card: &'a VaultCard,
        wide: bool,
    ) -> Option<Element<'a, Message>> {
        if !self.module_on(modules::CALDAV) {
            return None;
        }
        let c = &self.theme.colors;
        let path = || card.path.clone();
        let disconnecting = self.caldav_disconnecting(&card.path);
        let saving = self.caldav_saving_for(&card.path);
        let form_open = page
            .calendar
            .as_ref()
            .is_some_and(|form| form.vault == card.path);
        let connected = card.calendar.is_some() && !disconnecting;
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Semibold;
        let mut info = column![
            text("Úkoly v kalendáři")
                .font(font)
                .size(style::small_size(self.theme.font.size))
                .color(style::color(c.heading)),
        ]
        .spacing(4);
        match &card.calendar {
            _ if disconnecting => {
                info = info.push(self.long_text(DISCONNECTING.to_owned(), c.muted));
            }
            Some(calendar) => {
                info = info.push(self.long_text(
                    format!("CalDAV: {} · uživatel {}", calendar.url, calendar.user),
                    c.fg,
                ));
                info = info.push(self.secret_line("Heslo", &calendar.password));
                if calendar.password.locked() {
                    info = info.push(self.small(secrets::UNLOCK_HINT.to_owned(), c.muted));
                    info = info.push(
                        self.stop_link(
                            vault_stop("calendar-unlock", &card.path),
                            "Zkusit znovu",
                            true,
                            msg(VaultsMessage::Unlock),
                            "Odemknout klíčenku a zjistit, jestli je heslo kalendáře uložené"
                                .to_owned(),
                        ),
                    );
                }
                let automatic = if calendar.interval == 0 {
                    "Synchronizuje se jen ručně.".to_owned()
                } else if calendar.first {
                    "Automaticky začne až po první synchronizaci.".to_owned()
                } else {
                    format!(
                        "Synchronizuje se samo po {}.",
                        plural(
                            usize::try_from(calendar.interval).unwrap_or(usize::MAX),
                            "minutě",
                            "minutách",
                            "minutách"
                        )
                    )
                };
                info = info.push(self.small(automatic, c.muted));
                if card.open {
                    let held = self.caldav_deletes_waiting();
                    let waiting = self.caldav_waiting_text();
                    match self.caldav_state() {
                        Some(state) if state.bad => {
                            // Chyba běhu čekající mazání neschová: zůstává vedle ní.
                            let silent = held > 0 && !state.full.contains(&waiting);
                            let line = self.outcome_line(state.full, true);
                            // Technický důvod jen v bublině.
                            info = info.push(match state.detail {
                                Some(detail) => {
                                    self.with_bubble(line, format!("Podrobnosti: {detail}"), None)
                                }
                                None => line,
                            });
                            if silent {
                                info = info.push(self.long_text(format!("{waiting}."), c.warning));
                            }
                        }
                        // Čekající mazání je výzva, ne běžný stav.
                        Some(state) => {
                            let color = if held > 0 { c.warning } else { c.muted };
                            let full = crate::app::sync::sentence_end(state.full);
                            info = info.push(self.long_text(full, color));
                        }
                        None => {
                            let text = match self.caldav_earlier() {
                                Some(at) => format!("Poslední synchronizace {at}."),
                                None => "Zatím nesynchronizováno.".to_owned(),
                            };
                            info = info.push(self.small(text, c.muted));
                        }
                    }
                    // Mazání, které čeká na potvrzení: automatický běh se sám neptá. Plán první
                    // synchronizace otevírá jen zvýrazněné tlačítko níže.
                    if held > 0 {
                        info = info.push(
                            self.stop_link(
                                vault_stop("calendar-ask", &card.path),
                                self.caldav_ask_label(),
                                true,
                                Message::CalDavAsk,
                                "Ukázat, které úkoly by synchronizace smazala nebo zrušila, a \
                             rozhodnout o tom"
                                    .to_owned(),
                            ),
                        );
                    }
                    for error in self.caldav_errors().iter().take(3) {
                        info = info.push(self.long_text(error.clone(), c.error));
                    }
                    // Co se při konfliktu zahodilo, jmenovitě a s časem běhu.
                    for line in self.caldav_conflicts() {
                        info = info.push(self.long_text(line, c.muted));
                    }
                }
            }
            None => info = info.push(self.long_text("Nepřipojeno".to_owned(), c.muted)),
        }
        // Zprávy o kalendáři (připojení, odpojení) patří sem, ne k synchronizaci souborů.
        if let Some(note) = page
            .note
            .as_ref()
            .filter(|note| note.vault == card.path && note.calendar)
        {
            info = info.push(self.outcome_line(note.text.clone(), note.bad));
        }
        if !form_open && saving {
            info = info.push(self.small(WAITING.to_owned(), c.muted));
        }
        let idle = !disconnecting;
        let mut buttons: Vec<Element<'a, Message>> = Vec::new();
        let mut add =
            |action: &str, label: &str, tip: &str, main: bool, message: Option<Message>| {
                let message = message.filter(|_| idle);
                let id = vault_stop(action, &card.path);
                buttons.push(self.stop_button(id, label, tip.to_owned(), main, message));
            };
        // Při otevřeném formuláři je zavření a uložení v něm.
        let connectable = !card.missing && !form_open && !saving;
        if card.open && connected {
            add(
                "calendar-sync",
                "Synchronizovat úkoly teď",
                "Synchronizovat úkoly s kalendářem; první běh nejdřív ukáže plán",
                // Dokud první synchronizace neproběhla, je to další krok.
                card.calendar
                    .as_ref()
                    .is_some_and(|calendar| calendar.first),
                (!self.caldav_running()).then(|| msg(VaultsMessage::SyncTasks)),
            );
        }
        if connectable && card.calendar.is_none() {
            add(
                "calendar-connect",
                "Připojit kalendář…",
                "Nastavit synchronizaci úkolů s kalendářem přes CalDAV",
                false,
                Some(msg(VaultsMessage::ConnectCalendar(path()))),
            );
        }
        if connectable && connected {
            add(
                "calendar-connect",
                "Upravit připojení",
                "Změnit adresu, přihlášení a interval připojení kalendáře",
                false,
                Some(msg(VaultsMessage::ConnectCalendar(path()))),
            );
        }
        let link = connected.then(|| {
            self.quiet_link(
                vault_stop("calendar-disconnect", &card.path),
                "Odpojit",
                "Zrušit připojení kalendáře; úkoly v poznámkách i v kalendáři zůstanou",
                Some(msg(VaultsMessage::DisconnectCalendar(path()))),
            )
        });
        let buttons = container(
            row(buttons)
                .spacing(8)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(8.0),
        )
        .width(Length::Fill);
        let actions: Element<'a, Message> = if wide {
            row![buttons]
                .push(link)
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![buttons]
                .push(link.map(|link| container(link).align_right(Length::Fill)))
                .spacing(8)
                .into()
        };
        Some(
            column![info, actions]
                .spacing(10)
                .width(Length::Fill)
                .into(),
        )
    }

    /// Řádky formuláře připojení kalendáře.
    pub(super) fn calendar_form<'a>(
        &'a self,
        form: &'a CalendarDraft,
        wide: bool,
    ) -> Vec<Element<'a, Message>> {
        let c = &self.theme.colors;
        let fields = &form.fields;
        let busy = self.caldav_saving_for(&form.vault);
        let error = self.calendar_error(form);
        let invalid = |field: FormField| error.as_ref().is_some_and(|e| e.field == Some(field));
        let max = i64::from(MAX_SYNC_INTERVAL);
        let lines = vec![
            (
                "Adresa kalendáře",
                "Adresa kalendáře pro úkoly. Stačí i adresa účtu nebo serveru, kalendáře pak najde tlačítko níže.",
                Some(FormField::Url),
                self.vault_field(
                    FormField::Url,
                    "https://server.example/dav/",
                    &fields.url,
                    false,
                    "Adresa kalendáře pro úkoly, účtu nebo serveru CalDAV",
                    FormEdit::Url,
                    (busy, invalid(FormField::Url)),
                ),
            ),
            (
                "Uživatel",
                "Jméno pro přihlášení ke službě.",
                Some(FormField::User),
                self.vault_field(
                    FormField::User,
                    "",
                    &fields.user,
                    false,
                    "Jméno pro přihlášení ke kalendářové službě",
                    FormEdit::User,
                    (busy, invalid(FormField::User)),
                ),
            ),
            (
                "Heslo",
                "Uloží se do systémové klíčenky. Kde to služba nabízí, použij heslo aplikace.",
                Some(FormField::Password),
                self.vault_field(
                    FormField::Password,
                    // Uložené heslo patří jen ke stejnému serveru a uživateli.
                    if keeps_password(&form.start.0.url, &form.start.0.user, fields) {
                        form.password.placeholder()
                    } else {
                        ""
                    },
                    fields.password.as_deref().unwrap_or_default(),
                    true,
                    "Heslo ke kalendářové službě; prázdné pole ponechá uložené",
                    |text| FormEdit::Password(Hidden(text)),
                    (busy, invalid(FormField::Password)),
                ),
            ),
            (
                "Kalendáře na serveru",
                "Vyhledá kalendáře pro úkoly; výběr vyplní adresu.",
                None,
                self.calendar_finder(form, busy),
            ),
            (
                "Synchronizovat každých",
                "0 = jen ručně",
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
            ),
            (
                "Povolit nešifrované http://",
                "Jen pro server v důvěryhodné síti: heslo i úkoly jdou bez šifrování.",
                None,
                self.form_switch(
                    fields.allow_http,
                    "Povolit nešifrované http://",
                    FormEdit::AllowHttp,
                    busy,
                ),
            ),
        ];
        let mut rows: Vec<Element<'a, Message>> = lines
            .into_iter()
            .map(|(label, hint, field, control)| {
                // Chyba je pod svým polem; značka je pro posun obsahu k ní.
                let error = error
                    .as_ref()
                    .filter(|error| field.is_some() && error.field == field)
                    .map(|error| {
                        container(self.form_error_text(error))
                            .id(focus_id())
                            .max_width(FIELD_WIDTH)
                    });
                let line = self.vault_form_line((label, hint, c.muted), control, error, wide);
                self.card_line(line, false, 6.0)
            })
            .collect();
        // Značka pro posun obsahu k výsledku ověření nebo obecné chybě.
        let general = error.as_ref().filter(|error| error.field.is_none());
        let mut footer = container(self.calendar_form_footer(form, general, busy));
        if error.is_none() || general.is_some() {
            footer = footer.id(focus_id());
        }
        rows.push(self.card_line(footer, false, 12.0));
        rows
    }

    /// Tlačítko „Najít kalendáře“ a pod ním nalezené kalendáře k výběru.
    fn calendar_finder<'a>(&'a self, form: &'a CalendarDraft, busy: bool) -> Element<'a, Message> {
        let state = self.caldav_probe_state(&form.vault);
        let working = matches!(state, Some(ProbeState::Running(_)));
        let mut list =
            column![
                self.stop_button(
                    stop_id("form", "find"),
                    "Najít kalendáře",
                    "Přihlásit se ke službě a vypsat kalendáře, do kterých jdou ukládat úkoly"
                        .to_owned(),
                    false,
                    (!working && !busy).then(|| msg(VaultsMessage::FindCalendars)),
                )
            ]
            .spacing(6);
        if let Some(ProbeState::Done(Ok(ProbeResult::Found(found)))) = state {
            let c = &self.theme.colors;
            let size = self.theme.font.size;
            let side = style::small_size(size).round() + 1.0;
            let name_of = |calendar: &'a Collection| {
                if calendar.name.trim().is_empty() {
                    calendar.url.as_str()
                } else {
                    calendar.name.trim()
                }
            };
            // Pokyn je přímo nad seznamem, ne až na konci formuláře.
            list = list.push(self.small("Vyber kalendář:".to_owned(), c.fg));
            for calendar in found {
                let name = name_of(calendar);
                let selected = same_address(&calendar.url, &form.fields.url);
                // Výběr jednoho z několika: kolečko, u vybraného plné.
                let (ring, dot) = (style::color(c.muted), style::color(c.accent));
                let inner = (side / 2.0).round();
                let mark = container(container(Space::new().width(inner).height(inner)).style(
                    move |_| container::Style {
                        background: selected.then(|| dot.into()),
                        border: iced::Border {
                            radius: (inner / 2.0).into(),
                            ..iced::Border::default()
                        },
                        ..container::Style::default()
                    },
                ))
                .center(side)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: if selected { dot } else { ring },
                        width: 1.0,
                        radius: (side / 2.0).into(),
                    },
                    ..container::Style::default()
                });
                let mut label = column![
                    text(name.to_owned())
                        .font(self.ui_font.font)
                        .size(size)
                        .color(style::color(if selected { c.heading } else { c.fg }))
                ];
                // Adresa jen tam, kde názvy samy kalendáře nerozliší.
                let twin = found
                    .iter()
                    .filter(|other| name_of(other) == name)
                    .nth(1)
                    .is_some();
                if twin && name != calendar.url {
                    label = label.push(self.small(calendar.url.clone(), c.muted));
                }
                let message =
                    (!busy).then(|| msg(VaultsMessage::PickCalendar(calendar.url.clone())));
                let theme = self.theme.clone();
                let choice = button(row![mark, label].spacing(8).align_y(Alignment::Center))
                    .padding([3, 6])
                    .width(Length::Fill)
                    .on_press_maybe(message.clone())
                    .style(move |_, status| style::flat_button(&theme, selected, status));
                list = list.push(self.stop_text(
                    stop_id("calendar-pick", &calendar.url),
                    choice,
                    message,
                ));
            }
        }
        container(list).width(Length::Fixed(FIELD_WIDTH)).into()
    }

    /// Konec formuláře kalendáře: výsledek ověření nebo hledání, obecná chyba a tlačítka.
    fn calendar_form_footer<'a>(
        &'a self,
        form: &'a CalendarDraft,
        error: Option<&FormError>,
        busy: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let state = self.caldav_probe_state(&form.vault);
        let working = matches!(state, Some(ProbeState::Running(_)));
        let result = match state {
            _ if busy => Some(self.small(WAITING.to_owned(), c.muted)),
            Some(ProbeState::Running(ProbeKind::Test)) => {
                Some(self.small("Ověřuji…".to_owned(), c.muted))
            }
            Some(ProbeState::Running(ProbeKind::Find)) => {
                Some(self.small("Hledám kalendáře…".to_owned(), c.muted))
            }
            Some(ProbeState::Done(Ok(ProbeResult::Tested(text)))) => {
                Some(self.outcome_line((*text).to_owned(), false))
            }
            // Jediné potvrzení výběru: značka úspěchu až u vybraného kalendáře.
            Some(ProbeState::Done(Ok(ProbeResult::Found(found)))) => {
                let picked = found
                    .iter()
                    .find(|calendar| same_address(&calendar.url, &form.fields.url));
                Some(match picked {
                    Some(calendar) => {
                        let name = match calendar.name.trim() {
                            "" => calendar.url.as_str(),
                            name => name,
                        };
                        self.outcome_line(
                            format!("Vybráno: {name}. Potvrď tlačítkem Uložit."),
                            false,
                        )
                    }
                    None => self.small(
                        format!(
                            "Nalezeno: {}. Vyber jeden.",
                            plural(found.len(), "kalendář", "kalendáře", "kalendářů")
                        ),
                        c.fg,
                    ),
                })
            }
            Some(ProbeState::Done(Err(_))) | None => None,
        };
        let error = error.map(|error| self.form_error_text(error));
        let buttons = row![
            self.stop_button(
                stop_id("form", "save"),
                "Uložit",
                "Uložit připojení kalendáře (Enter)".to_owned(),
                true,
                (!busy).then(|| msg(VaultsMessage::Save)),
            ),
            self.stop_button(
                stop_id("form", "test"),
                "Ověřit připojení",
                "Zkusit se přihlásit a zjistit, jestli kalendář přijímá úkoly; nic se nezapíše"
                    .to_owned(),
                false,
                (!working && !busy).then(|| msg(VaultsMessage::Test)),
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

    /// Karta modulu Úkoly v kalendáři: kde se kalendář připojuje.
    pub(in crate::app) fn calendar_moved_line<'a>(&'a self) -> Element<'a, Message> {
        let line = row![
            self.small(
                "Kalendář se připojuje pro každý vault zvlášť.".to_owned(),
                self.theme.colors.fg,
            ),
            Space::new().width(Length::Fill),
            self.stop_link(
                stop_id("goto", "vaults-calendar"),
                "Otevřít Vaulty",
                true,
                Message::Settings(SettingsMessage::Section(VAULTS)),
                "Otevřít oddíl Vaulty, kde se k vaultu připojuje kalendář pro úkoly".to_owned(),
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.card_line(line, false, 10.0)
    }
}
