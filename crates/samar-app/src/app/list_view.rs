//! Vykreslení seznamových voleb Nastavení (`list_form`): položky, formulář rozbalené položky
//! a pod nimi úprava téhož seznamu jako TOML.

use iced::widget::{Space, button, column, container, row, text, text_editor, text_input};
use iced::{Alignment, Element, Length};
use samar_core::settings::list::{Entry, Place};

use super::focus_ring::{Arrows, neighbours, stop_id};
use super::list_form::{
    Approval, ApproveRequest, Field, FieldKind, HASH, ItemForm, ListMessage, ListState, TITLE,
    approve_label, fields, is_named, is_on, item_field_id, load, move_id, replaced_status, row_id,
    text_id, visible, written_rights,
};
use super::pickers::{PickItem, without_md};
use super::settings::{Block, Scope, SettingsMessage, SettingsWindow, field_id, open_item_id};
use super::settings_view::{OPTION_CONTROL, control_line, origin};
use super::{Message, Samar};
use crate::icons::{self, Icon};
use crate::motion::Switch;
use crate::style;

/// Šířka názvů polí vedle ovládacích prvků.
const LABEL_WIDTH: f32 = 160.0;
const TEXT_WIDTH: f32 = 260.0;
/// Proč ve vaultu nejde rozšíření zapnout.
const OFF_FOR_ALL: &str = "Rozšíření je vypnuté ve společném nastavení, zapnout ho jde jen s „Platí pro: Všechny vaulty“.";
/// Poznámka pod položkou s oprávněními zapsanými ve vaultu.
const VAULT_RIGHTS: &str = "Oprávnění zapsaná ve vaultu se nepoužijí.";
/// Řádek rozbalené položky vaultu, která žádná oprávnění zapsaná nemá.
const SHARED_RIGHTS: &str = "Oprávnění se nastavují ve společném nastavení";
/// Odkaz, který rozbalí stejné rozšíření ve společném nastavení.
const OPEN_SHARED: &str = "Otevřít ve společném nastavení";

fn msg(block: &'static str, message: ListMessage) -> Message {
    Message::Settings(SettingsMessage::List(block, message))
}

impl Samar {
    /// Seznamová volba: popis, odkud platí, položky, „Přidat“ a rozbalovací úprava jako TOML.
    pub(super) fn list_editor<'a>(
        &'a self,
        window: &'a SettingsWindow,
        block: &'static Block,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let key = block.key;
        let Some(list) = window.lists.get(key) else {
            return Space::new().into();
        };
        // Rozepsaný text TOML formulář zamkne, jinak by si navzájem přepsaly změny.
        let locked = self.block_changed(key);
        let shared_view = self.list_scope(window, key) == Scope::Global;
        // Poznámky mizí a přibývají, položky pod nimi proto mají stálé místo: jinak by pole
        // rozbalené položky po uložení přišlo o klávesnici.
        let mut top = column![
            self.block_name(block),
            self.small(block.description.to_owned(), c.muted),
            self.list_origin(key, list, shared_view, locked),
        ]
        .spacing(4);
        if list.inherited(key) {
            top = top.push(self.small(
                "Úprava tady založí vlastní seznam vaultu jako kopii společného; společný se nezmění.".to_owned(),
                c.muted,
            ));
        }
        if is_named(key) && !shared_view {
            top = top.push(self.small(
                "Vault smí rozšíření jen vypnout. Oprávnění se zapínají s „Platí pro: Všechny vaulty“."
                    .to_owned(),
                c.muted,
            ));
        }
        if locked {
            top = top.push(self.small(
                "Text TOML níž má neuložené změny. Ulož ho, nebo zahoď, pak půjdou položky upravit i tady.".to_owned(),
                c.warning,
            ));
        }
        let entries = list.shown(key);
        let open = list.open_index(key);
        let mut rows = column![].spacing(6);
        for (index, entry) in entries.iter().enumerate() {
            let form = list.form.as_ref().filter(|_| open == Some(index));
            rows = rows.push(self.item_row(
                window,
                key,
                (index, entries.len()),
                entry,
                form,
                (wide, shared_view, locked),
            ));
        }
        for entry in list.beside(key) {
            rows = rows.push(self.shared_item(key, entry, locked));
        }
        for problem in self.unlisted_problems(key) {
            rows = rows.push(self.small(problem, c.warning));
        }
        let adding = list.form.as_ref().filter(|form| form.entry.is_none());
        if entries.is_empty() && adding.is_none() && list.beside(key).is_empty() {
            rows = rows.push(self.small("Seznam je prázdný.".to_owned(), c.fg));
        }
        if let Some(form) = adding {
            let head = self.small("Nová položka".to_owned(), c.heading);
            let body = self.item_fields(window, key, form, (wide, shared_view, locked));
            // Stejná stavba jako u uložené položky ([`Self::item_row`]), kterou se stane.
            let framed = self.item_frame(column![head, body].spacing(8).into(), true);
            rows = rows.push(Arrows::with_alt(framed, None, None));
        }
        let mut item = column![top, container(rows).padding([4, 0])].spacing(4);
        if !locked {
            item = item.push(self.stop_link(
                field_id(key),
                "+ Přidat položku",
                true,
                msg(key, ListMessage::Add),
                format!("Přidat položku do seznamu {}", block.label),
            ));
        }
        if let Some(error) = window.errors.get(key) {
            item = item.push(self.status_text(error, true));
        }
        // Položka, které se odmítnutí týká, už v seznamu není.
        if let Some((name, error)) = &list.refused
            && !entries
                .iter()
                .chain(list.beside(key))
                .any(|entry| entry.place == Place::Name(name.clone()))
        {
            item = item.push(self.status_text(error, true));
        }
        item = item.push(self.list_text(block, list, locked));
        self.card_line(item, window.focus == Some(key), 12.0)
    }

    /// Odkud seznam platí a návrat o vrstvu níž.
    fn list_origin<'a>(
        &'a self,
        key: &'static str,
        list: &ListState,
        shared_view: bool,
        locked: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let inherited = !list.shared.is_empty();
        let origin = origin(list.own.is_some(), inherited, shared_view);
        let mut reset = None;
        if list.own.is_some() && !locked {
            let (label, tip) = if inherited {
                (
                    "Použít společné",
                    "Odebrat seznam z nastavení vaultu; pak platí společný. Nejdřív se zeptá",
                )
            } else {
                (
                    "Vrátit výchozí",
                    "Odebrat celý seznam z nastavení; výchozí je prázdný. Nejdřív se zeptá",
                )
            };
            reset = Some(self.stop_note(
                stop_id("reset", key),
                label,
                msg(key, ListMessage::Reset),
                tip.to_owned(),
            ));
        }
        let vault_has = shared_view
            && !is_named(key)
            && self
                .layers_for(&Scope::Global)
                .is_some_and(|layers| samar_core::settings::lookup(&layers.vault, key).is_some());
        let note =
            vault_has.then(|| self.small("Otevřený vault má vlastní seznam".to_owned(), c.muted));
        self.origin_line(origin, reset, note).wrap().into()
    }

    /// Rámeček položky.
    fn item_frame<'a>(&self, content: Element<'a, Message>, open: bool) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let border = style::color(if open { c.accent } else { c.border });
        let frame = container(content);
        let frame = if open {
            frame.id(open_item_id())
        } else {
            frame
        };
        frame
            .width(Length::Fill)
            .padding([6, 10])
            .style(move |_| container::Style {
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: style::RADIUS_ROW.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Položka: shrnutí, které ji rozbalí, pořadí, odebrání a u rozbalené pole.
    fn item_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        key: &'static str,
        (index, count): (usize, usize),
        entry: &Entry,
        form: Option<&'a ItemForm>,
        (wide, shared_view, locked): (bool, bool, bool),
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let loaded = load(key, entry);
        let summary = self.item_summary(key, entry);
        let by_hand = loaded.broken || !loaded.unknown.is_empty();
        let toggle = msg(key, ListMessage::Toggle(index));
        let arrow = icons::decor(
            if form.is_some() {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            style::color(c.muted),
            size.round(),
        );
        let face = row![
            arrow,
            text(summary.clone())
                .font(self.ui_font.font)
                .size(size)
                .color(style::color(if self.approval(key, entry).settled() {
                    c.fg
                } else {
                    c.warning
                }))
                .wrapping(text::Wrapping::WordOrGlyph)
                .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let head: Element<'a, Message> = if locked {
            face.into()
        } else {
            let pressable = button(face)
                .padding([3, 0])
                .width(Length::Fill)
                .on_press(toggle.clone())
                .style(|_, _| button::Style::default());
            let what = if loaded.broken {
                "Upravit jako TOML"
            } else if form.is_some() {
                "Sbalit položku"
            } else {
                "Upravit položku"
            };
            let order = if is_named(key) || count < 2 {
                ""
            } else {
                ". Alt+šipka nahoru nebo dolů ji posune"
            };
            let tipped = self.with_bubble(pressable, format!("{what}: {summary}{order}"), None);
            self.stop_text(row_id(key, index), tipped, Some(toggle))
        };
        let mut actions = row![].spacing(12).align_y(Alignment::Center);
        if by_hand {
            let tip = if loaded.broken {
                "Položka má zápis, který formulář ukázat neumí; upravit jde jako TOML".to_owned()
            } else {
                format!(
                    "Formulář nezná: {}. V položce to zůstane; upravit to jde jako TOML",
                    loaded.unknown.join(", ")
                )
            };
            actions = actions.push(self.with_bubble(self.badge("upraveno ručně"), tip, None));
        }
        actions = actions.push(self.approve_link(key, entry, locked));
        let moves = |up: bool| {
            let possible = if up { index > 0 } else { index + 1 < count };
            (possible && !locked && !is_named(key)).then(|| msg(key, ListMessage::Move(index, up)))
        };
        if !locked {
            if !is_named(key) && count > 1 {
                for (up, label, tip) in [
                    (true, "Nahoru", "Posunout položku výš, Alt+šipka nahoru"),
                    (false, "Dolů", "Posunout položku níž, Alt+šipka dolů"),
                ] {
                    actions = actions.push(match moves(up) {
                        Some(message) => self.stop_link(
                            move_id(key, index, up),
                            label,
                            false,
                            message,
                            tip.to_owned(),
                        ),
                        // Krajní položka nemá kam, místo po tlačítku ale zůstane.
                        None => text(label)
                            .font(self.ui_font.font)
                            .size(size)
                            .color(style::color(c.border))
                            .into(),
                    });
                }
            }
            actions = actions.push(self.stop_link(
                stop_id("remove", format!("{key}-{index}")),
                "Odebrat",
                false,
                msg(key, ListMessage::Remove(index)),
                format!("Odebrat položku {summary}; hláška dole ji umí vrátit"),
            ));
        }
        let line: Element<'a, Message> = if wide {
            row![container(head).width(Length::Fill), actions]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![head, actions.wrap()].spacing(4).into()
        };
        // Rozbalená položka říká totéž v řádku o oprávněních ([`Self::rights_line`]).
        let shared_link = if form.is_none() || locked {
            self.shared_link(key, entry, index, locked)
        } else {
            None
        };
        let mut content = column![line]
            .push(self.refusal(key, entry))
            .push(shared_link)
            .spacing(8);
        if let Some(form) = form {
            content =
                content.push(self.item_fields(window, key, form, (wide, shared_view, locked)));
        }
        let framed = self.item_frame(content.into(), form.is_some());
        Arrows::with_alt(framed, moves(true), moves(false)).into()
    }

    /// Společná položka, která platí i ve vaultu; přepíše ji jeho vlastní.
    fn shared_item<'a>(
        &'a self,
        key: &'static str,
        entry: &Entry,
        locked: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let summary = self.item_summary(key, entry);
        let color = if self.approval(key, entry).settled() {
            c.muted
        } else {
            c.warning
        };
        let mut line = row![
            self.small(summary.clone(), color),
            self.small("Ze společného nastavení".to_owned(), c.muted),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        line = line.push(self.approve_link(key, entry, locked));
        if let (Place::Name(name), false) = (&entry.place, locked) {
            line = line.push(self.stop_link(
                stop_id("override", name),
                "Změnit ve vaultu",
                true,
                msg(key, ListMessage::Override(name.clone())),
                format!("Založit ve vaultu vlastní položku pro {name}, třeba ji tu vypnout"),
            ));
        }
        let content = column![line.wrap()]
            .push(self.refusal(key, entry))
            .spacing(8);
        self.item_frame(content.into(), false)
    }

    /// Proč se soubor rozšíření naposled neschválil.
    fn refusal<'a>(&'a self, key: &str, entry: &Entry) -> Option<Element<'a, Message>> {
        let list = self.settings.as_ref()?.lists.get(key)?;
        let (name, error) = list.refused.as_ref()?;
        (entry.place == Place::Name(name.clone())).then(|| self.status_text(error, true))
    }

    /// „Schválit novou verzi“ u rozšíření, jehož soubor není ten schválený.
    fn approve_link<'a>(
        &'a self,
        key: &'static str,
        entry: &Entry,
        locked: bool,
    ) -> Option<Element<'a, Message>> {
        let Place::Name(name) = &entry.place else {
            return None;
        };
        let message = self.approve_message(key, entry).filter(|_| !locked)?;
        let label = approve_label(self.approval(key, entry) == Approval::Changed);
        Some(self.stop_link(
            stop_id("approve", name),
            label,
            true,
            msg(key, message),
            format!(
                "Povolit souboru {name}.wasm ze složky .samar/extensions oprávnění ze společného nastavení. Nejdřív ukáže, která to jsou"
            ),
        ))
    }

    /// Poznámka u oprávnění zapsaných ve vaultu, kde neplatí, s odkazem do společného nastavení.
    fn shared_link<'a>(
        &'a self,
        key: &'static str,
        entry: &Entry,
        index: usize,
        locked: bool,
    ) -> Option<Element<'a, Message>> {
        if !self.asks_in_vault(key, entry) {
            return None;
        }
        let Place::Name(name) = &entry.place else {
            return None;
        };
        let link = (!locked)
            .then(|| self.open_shared(stop_id("shared", format!("{key}-{index}")), key, name));
        Some(
            row![self.small(VAULT_RIGHTS.to_owned(), self.theme.colors.muted)]
                .push(link)
                .spacing(12)
                .align_y(Alignment::Center)
                .wrap()
                .into(),
        )
    }

    /// Oprávnění v rozbalené položce vaultu, kde neplatí: která v ní jsou zapsaná s odkazem na
    /// jejich odebrání, jinak kde se nastavují. Odkaz do společného nastavení chybí, když ho už
    /// má zamčený přepínač „Zapnuté“ (`linked`).
    fn rights_line<'a>(
        &'a self,
        block: &'static str,
        form: &ItemForm,
        linked: bool,
    ) -> Element<'a, Message> {
        let written = written_rights(&form.values);
        let name = form.values.get(TITLE).map_or("", |name| name.trim());
        let drop = (!written.is_empty()).then(|| {
            self.stop_link(
                stop_id("drop-rights", block),
                "Odebrat zapsaná oprávnění",
                true,
                msg(block, ListMessage::DropRights),
                "Odebrat zapsaná oprávnění a otisk z config.toml vaultu; hláška dole je umí vrátit"
                    .to_owned(),
            )
        });
        let shared = (!linked && !name.is_empty())
            .then(|| self.open_shared(stop_id("shared-rights", block), block, name));
        // Vedle odkazu do společného nastavení stačí říct, čeho se týká.
        let text = match (written.is_empty(), shared.is_some()) {
            (true, true) => "Oprávnění:".to_owned(),
            (true, false) => SHARED_RIGHTS.to_owned(),
            (false, _) => format!("Zapsáno ve vaultu, neplatí: {written}"),
        };
        row![self.small(text, self.theme.colors.muted)]
            .push(drop)
            .push(shared)
            .spacing(12)
            .align_y(Alignment::Center)
            .wrap()
            .into()
    }

    /// Odkaz, který přepne na společné nastavení a rozbalí v něm rozšíření `name`.
    fn open_shared<'a>(
        &'a self,
        id: iced::widget::Id,
        key: &'static str,
        name: &str,
    ) -> Element<'a, Message> {
        self.stop_link(
            id,
            OPEN_SHARED,
            true,
            msg(key, ListMessage::ShowShared(name.to_owned())),
            format!("Přepnout „Platí pro“ na Všechny vaulty a otevřít tam {name}"),
        )
    }

    /// Odkaz dotazu na schválení, který ukáže otisky celé.
    pub(crate) fn approve_hash_link(&self, request: &ApproveRequest) -> Element<'_, Message> {
        let (label, tip) = if request.full() {
            ("Zkrátit otisky", "Ukázat jen začátek a konec otisků")
        } else {
            ("Zobrazit celé otisky", "Ukázat všechny znaky obou otisků")
        };
        let message = msg("extensions", ListMessage::FullHash);
        let link = self.with_tip(
            self.link_small(label, true, message.clone()),
            tip.to_owned(),
        );
        self.prompt_stop(link, message)
    }

    /// Pole rozbalené položky a co s ní dál.
    fn item_fields<'a>(
        &'a self,
        window: &'a SettingsWindow,
        block: &'static str,
        form: &'a ItemForm,
        (wide, shared_view, locked): (bool, bool, bool),
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let mut body = column![].spacing(8);
        // Bez závorek a odkazů zamčený formulář jen ukazuje, co v položce je.
        if locked {
            return body.into();
        }
        for field in fields(block) {
            if !visible(field, form, shared_view) {
                continue;
            }
            let control = container(self.item_control(window, block, field, form))
                .id(iced::widget::Id::new(OPTION_CONTROL));
            let label = self.with_bubble(
                text(field.label)
                    .font(self.ui_font.font)
                    .size(self.theme.font.size)
                    .color(style::color(c.fg)),
                field.hint.to_owned(),
                None,
            );
            let error = form.error(field.key).map(|e| self.status_text(e, true));
            let fill = (field.key == HASH && shared_view)
                .then(|| self.fill_label(block, form))
                .flatten();
            let fill = fill.map(|label| {
                self.stop_link(
                    stop_id("hash", block),
                    label,
                    true,
                    msg(block, ListMessage::FillHash),
                    "Schválit soubor rozšíření ze složky .samar/extensions. Nejdřív ukáže, co tím začne platit".to_owned(),
                )
            });
            let off = field.key == "enabled" && self.off_for_all(block, form);
            let problem = (field.key == TITLE)
                .then(|| self.form_problem(block, form))
                .flatten();
            let note = match (problem, field.key) {
                (Some(problem), _) => Some(self.small(problem, c.warning)),
                (None, "enabled") if off => Some(self.small(OFF_FOR_ALL.to_owned(), c.muted)),
                (None, TITLE) => self
                    .form_file(block, form)
                    .map(|file| self.small(file, c.muted)),
                _ => None,
            };
            let shared = off.then(|| {
                let name = form.values.get(TITLE).map_or("", |name| name.trim());
                self.open_shared(stop_id("shared-on", block), block, name)
            });
            let replaced = (key_is_symbol(block, field) && error.is_none())
                .then(|| replaced_status(form.values.get(field.key).map_or("", String::as_str)))
                .flatten()
                .map(|name| self.small(format!("Přebíjí vestavěný stav {name}."), c.muted));
            let right = column![control]
                .push(note)
                .push(shared)
                .push(fill)
                .push(error)
                .push(replaced)
                .spacing(3);
            body = body.push(if wide {
                let label = container(label)
                    .width(Length::Fixed(LABEL_WIDTH))
                    .center_y(Length::Fixed(control_line(self.theme.font.size)));
                Element::from(row![label, right.width(Length::Fill)].spacing(12))
            } else {
                column![label, right].spacing(3).into()
            });
        }
        if is_named(block) && !shared_view {
            body = body.push(self.rights_line(block, form, self.off_for_all(block, form)));
        }
        let dirty = self.item_changed(block);
        let missing = form.missing(block);
        if dirty && !missing.is_empty() {
            body = body.push(self.small(
                format!("Uloží se, až bude vyplněné: {}.", missing.join(", ")),
                c.muted,
            ));
        } else if !dirty && form.entry.is_some() {
            body = body.push(self.small("Změny se ukládají samy.".to_owned(), c.muted));
        }
        let mut links = row![self.stop_link(
            stop_id("done", block),
            "Hotovo",
            true,
            msg(block, ListMessage::Done),
            "Sbalit položku; co je vyplněné správně, je uložené".to_owned(),
        )]
        .spacing(14)
        .align_y(Alignment::Center);
        if form.entry.is_none() || dirty {
            let (label, tip) = if form.entry.is_none() {
                ("Zahodit položku", "Zavřít novou položku bez uložení")
            } else {
                ("Zahodit změny", "Nechat položku, jak je uložená")
            };
            links = links.push(self.stop_link(
                stop_id("drop", block),
                label,
                false,
                msg(block, ListMessage::Discard),
                tip.to_owned(),
            ));
        }
        body.push(links.wrap()).into()
    }

    /// Ovládací prvek pole.
    fn item_control<'a>(
        &'a self,
        window: &'a SettingsWindow,
        block: &'static str,
        field: &'static Field,
        form: &'a ItemForm,
    ) -> Element<'a, Message> {
        let size = self.theme.font.size;
        let (key, label) = (field.key, field.label);
        let id = item_field_id(block, key);
        let shown = form.values.get(key).map_or("", String::as_str);
        let invalid = form.error(key).is_some();
        let pick = move |value: String| msg(block, ListMessage::Pick(key, value));
        let line = Length::Fixed(control_line(size));
        match field.kind {
            FieldKind::Switch(_) if key == "enabled" && self.off_for_all(block, form) => {
                let style = self
                    .switch_style()
                    .unavailable(style::color(self.theme.colors.muted));
                let switch = Switch::new(false, style, self.look.short());
                let switch = self.with_tip(switch, OFF_FOR_ALL.to_owned());
                container(self.stop(id, switch, None)).center_y(line).into()
            }
            FieldKind::Switch(_) => {
                let on = is_on(&form.values, key);
                let switch = Switch::new(on, self.switch_style(), self.look.short())
                    .on_toggle(move |on| pick(on.to_string()));
                let tip = format!("{label}: {}", if on { "vypnout" } else { "zapnout" });
                let switch = self.with_tip(switch, tip);
                container(self.stop(id, switch, Some(pick((!on).to_string()))))
                    .center_y(line)
                    .into()
            }
            FieldKind::Choice(choices, _) if choices.len() <= 3 => {
                let segments = choices
                    .iter()
                    .map(|(choice, name)| {
                        (
                            (*name).to_owned(),
                            *choice == shown,
                            pick((*choice).to_owned()),
                            Some(format!("{label}: {name}")),
                        )
                    })
                    .collect();
                let current = choices.iter().position(|(choice, _)| *choice == shown);
                let (left, right) =
                    neighbours(choices, current, |(choice, _)| pick((*choice).to_owned()));
                self.bare_stop(id, self.segmented(segments))
                    .on_sides(left, right)
                    .into()
            }
            FieldKind::Choice(choices, _) => {
                let mut items: Vec<PickItem> = choices
                    .iter()
                    .map(|(choice, name)| PickItem::new(*choice, *name))
                    .collect();
                if !items.iter().any(|item| item.value == shown) {
                    items.push(PickItem::new(shown, format!("{shown} (neplatné)")));
                }
                let current = items.iter().find(|item| item.value == shown).cloned();
                let name = current.as_ref().map(ToString::to_string);
                let list = self.select(id, window.menu_epoch, items, current, move |item| {
                    pick(item.value)
                });
                let tip = format!(
                    "{label}: {} (kliknutím vybrat jiný)",
                    name.unwrap_or_default()
                );
                self.with_bubble(list, tip, None)
            }
            FieldKind::Folder
            | FieldKind::Note
            | FieldKind::Template
            | FieldKind::Command
            | FieldKind::Extension => {
                let (head, more, current) = item_choices(window, block, field, shown);
                let name = current.to_string();
                let kind = field.kind;
                let list = self.search_select(
                    id,
                    window.menu_epoch,
                    head,
                    more,
                    Some(current),
                    move |query| {
                        let query = match kind {
                            FieldKind::Folder => query.trim_matches('/'),
                            _ => query,
                        };
                        // Jiný než známý příkaz spustit nejde.
                        (kind != FieldKind::Command)
                            .then(|| PickItem::new(query, format!("Použít „{query}“")))
                    },
                    move |item: PickItem| pick(item.value),
                    false,
                );
                let tip = format!("{label}: {name} (kliknutím vybrat, psaním hledat)");
                self.with_bubble(list, tip, None)
            }
            FieldKind::Long => {
                let editor = text_editor(&form.long)
                    .style(style::text_area(&self.theme))
                    .id(id)
                    .font(iced::Font::MONOSPACE)
                    .size(size)
                    .height(Length::Fixed(80.0))
                    .on_action(move |action| msg(block, ListMessage::Long(action)));
                self.with_bubble(editor, format!("{label}: {}", field.hint), None)
            }
            FieldKind::Text | FieldKind::Symbol => {
                let theme = self.theme.clone();
                let width = match (field.kind, key) {
                    (FieldKind::Symbol, _) => 56.0,
                    (_, HASH) => 2.0 * TEXT_WIDTH,
                    _ => TEXT_WIDTH,
                };
                let example = if key == "pattern" {
                    "Projekty/**/*.md"
                } else {
                    ""
                };
                let input = text_input(example, shown)
                    .id(id)
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([5, 8])
                    .width(Length::Fixed(width))
                    .on_input(move |value| msg(block, ListMessage::Type(key, value)))
                    .on_submit(msg(block, ListMessage::Commit))
                    .style(move |_, status| {
                        if invalid {
                            style::invalid_field(&theme, status)
                        } else {
                            style::field(&theme, status)
                        }
                    });
                self.with_bubble(input, format!("{label}: {}", field.hint), None)
            }
        }
    }

    /// „Pokročilé“: tentýž seznam jako text TOML.
    fn list_text<'a>(
        &'a self,
        block: &'static Block,
        list: &ListState,
        changed: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let key = block.key;
        // Rozepsaný text se schovat nesmí.
        let open = list.advanced || changed;
        let label = if open {
            "Pokročilé: upravit jako TOML (sbalit)"
        } else {
            "Pokročilé: upravit jako TOML"
        };
        let mut part = column![self.stop_link(
            stop_id("toml", key),
            label,
            false,
            msg(key, ListMessage::Advanced),
            if changed {
                "Text má neuložené změny, sbalí se až po uložení nebo zahození".to_owned()
            } else {
                format!("Úprava celého seznamu {key}, jak je v config.toml")
            },
        )]
        .spacing(4);
        let Some(content) = self.settings_blocks.get(key).filter(|_| open) else {
            return part.into();
        };
        let editor = text_editor(content)
            .style(style::text_area(&self.theme))
            .id(text_id(key))
            .font(iced::Font::MONOSPACE)
            .size(self.theme.font.size)
            .height(Length::Fixed(130.0))
            .on_action(move |action| Message::Settings(SettingsMessage::BlockEdit(key, action)));
        part = part.push(self.small(format!("Ukázka zápisu:\n{}", block.example), c.muted));
        if self.item_changed(key) {
            part = part.push(self.small(
                "Text jde psát, až bude rozepsaná položka nahoře uložená nebo zahozená.".to_owned(),
                c.warning,
            ));
        }
        part = part.push(editor);
        let mut links = row![self.stop_link(
            stop_id("save", key),
            "Uložit",
            true,
            Message::Settings(SettingsMessage::BlockSave(key)),
            format!("Zkontrolovat a uložit seznam {key}; chybnou položku nahlásí a vynechá"),
        )]
        .spacing(14);
        if changed {
            links = links.push(self.stop_link(
                stop_id("undo", key),
                "Zahodit změny textu",
                false,
                Message::Settings(SettingsMessage::BlockDiscard(key)),
                "Vrátit text, jak je uložený v souboru".to_owned(),
            ));
        }
        part.push(links).into()
    }
}

/// Je to znak vlastního stavu úkolu?
fn key_is_symbol(block: &str, field: &Field) -> bool {
    block == "tasks.status" && field.key == "symbol"
}

/// Zvláštní položky nabídky pole, ostatní položky a ta vybraná.
fn item_choices<'a>(
    window: &'a SettingsWindow,
    block: &str,
    field: &Field,
    value: &str,
) -> (Vec<PickItem>, &'a [PickItem], PickItem) {
    let catalog = &window.catalog;
    let more: &[PickItem] = match field.kind {
        FieldKind::Folder => &catalog.folders,
        FieldKind::Note => &catalog.notes,
        FieldKind::Template => &catalog.templates,
        FieldKind::Command => &catalog.commands,
        FieldKind::Extension => &catalog.extensions,
        _ => &[],
    };
    // Tlačítko lišty bez složky je vidět všude, ostatní pole bez hodnoty prostě vybraná nejsou.
    let nothing = match (block, field.key) {
        ("toolbar.item", "folder") => "V celém vaultu",
        _ => "Nevybráno",
    };
    let mut head = vec![PickItem::new("", nothing)];
    let plain = match field.kind {
        FieldKind::Note => without_md(value),
        _ => value,
    };
    let found = head.iter().chain(more).find(|item| item.value == plain);
    let selected = found.cloned().unwrap_or_else(|| {
        let known = match field.kind {
            // Odkaz může mít nadpis a poznámku stačí jmenovat bez složky.
            FieldKind::Note => {
                let note = without_md(plain.split('#').next().unwrap_or_default());
                catalog.notes.iter().any(|item| {
                    item.value == note
                        || item
                            .value
                            .rsplit('/')
                            .next()
                            .is_some_and(|name| name == note)
                })
            }
            _ => false,
        };
        // „Všechny vaulty“ nemají jeden vault, kde by se složka hledala.
        let anywhere = window.scope == Scope::Global && field.kind != FieldKind::Command;
        let item = if known || anywhere {
            PickItem::plain(plain.to_owned())
        } else {
            PickItem::new(plain, format!("{plain} (neexistuje)"))
        };
        head.insert(0, item.clone());
        item
    });
    (head, more, selected)
}
