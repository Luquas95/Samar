//! Vykreslení Nastavení (issue #306, #352): dialog nad ztmavenou aplikací, v malém okně a na
//! telefonu přes celou plochu. Vlevo navigace, vpravo stránka s kartami voleb vygenerovanými ze
//! schématu (ADR 0010) a živý náhled ukázkové poznámky.
//!
//! - **Navigace:** nadpis, pole „Hledat v nastavení…“, oddíly aplikace, skupiny modulů a dole
//!   „O aplikaci“.
//! - **Hlavička** stojí nad posuvnou částí: název, jedna věta, nabídka „Platí pro“ (otevřený
//!   vault, jiný známý vault, všechny vaulty) a křížek. Klik mimo dialog Nastavení nezavírá.
//! - **Karta** ([`Samar::settings_card`]): malý nadpis a pod ním řádky oddělené linkou. Rozdělení
//!   voleb do karet je v `settings::CARDS`.
//! - **Řádek volby:** vlevo název a první věta popisu (celý je v bublině), vpravo ovládací prvek
//!   podle typu volby (přepínač, segmenty, výběr, krokování čísla, barevné tečky, pole). V úzkém
//!   sloupci jde prvek pod název, nic se neořízne.
//! - **Skupina modulů:** každý modul má kartu s hlavičkou a vypínačem; klik na hlavičku rozbalí
//!   volby modulu uvnitř karty. Vypnutý modul má kartu zašedlou a bez voleb.
//! - **Živý náhled:** ukázková poznámka v editoru aplikace (`editor_view`), u oddílů Vzhled
//!   a Editor. V úzkém okně zmizí dřív, než by se volby smáčkly; u jiného vaultu než otevřeného
//!   není, protože ukazuje běžící aplikaci.

use iced::widget::{
    Space, button, column, container, keyed_column, mouse_area, responsive, row, scrollable, stack,
    text, text_input,
};
use iced::{Alignment, Color, Element, Length, Size, mouse};
use samar_core::ModuleGroup;
use samar_core::settings::{Kind, Setting, Value};
use samar_settings::Unit;

use super::focus_ring::{Arrows, Inert, neighbours, stop_id};
use super::keyring::EXIT_WAITS;
use super::keyring::SecretState;
use super::notice::{UNDO_ITEM_TIP, shorten};
use super::settings::{
    ABOUT, BLOCKS, Block, CARDS, ChoiceItem, Hit, PREVIEW_SECTIONS, ResetKind, SAMAR_SECTIONS,
    SCOPE_ERROR, Scope, ScopeItem, SettingsMessage, SettingsWindow, THEME_PREFIX, UNSCOPED, VAULTS,
    covers, dialog_id, field_id, focus_id, scoped, search_id, settings_body_id, settings_nav_id,
};
use super::unit_field::UnitField;
use super::{Message, Samar, modules, sidebar};
use crate::editor_view;
use crate::icons::{self, Icon};
use crate::motion::{Appear, AppearStyle, Highlight, HighlightStyle, Switch};
use crate::style;

/// Šířka panelu živého náhledu.
pub(super) const PREVIEW_WIDTH: f32 = 312.0;
/// Nejmenší šířka sloupce voleb, při které se vedle něj ještě ukáže náhled.
pub(super) const CENTER_MIN: f32 = 480.0;
/// Největší velikost dialogu a jeho nejmenší odstup od hran okna.
const DIALOG_MAX: Size = Size::new(1120.0, 800.0);
const DIALOG_MARGIN: f32 = 24.0;
/// V menším okně aplikace je Nastavení přes celou plochu.
const DIALOG_WINDOW_MIN: Size = Size::new(900.0, 600.0);
/// Nejvýš tolik znaků hlášky ukáže stavový řádek dialogu; zbytek je v bublině.
const STATUS_CHARS: usize = 240;
/// Šířka navigace.
const NAV_WIDTH: f32 = 240.0;
/// Mezera mezi ikonou, názvem a počtem v položce navigace.
const NAV_GAP: f32 = 8.0;
/// Okraj navigace; vpravo je v něm i posuvník seznamu oddílů.
const NAV_PAD: f32 = 12.0;
const NAV_SCROLL: f32 = 10.0;
/// Vodorovné okraje navigace a položky dohromady, s malou rezervou.
const NAV_EDGES: f32 = 2.0 * NAV_PAD + 2.0 * 8.0 + 2.0;
/// Vodorovný okraj stránky.
const PAD_X: f32 = 28.0;
/// Výška patky pro hlášku pod stránkou (bez oddělovače): okraje a řádek s křížkem.
const STATUS_ROOM: f32 = 48.0;
/// Vodorovný okraj řádku v kartě.
const CARD_PAD: f32 = 16.0;
/// Část vodorovného okraje, kterou má řádek karty sám ([`Samar::card_line`]): zvýraznění řádku
/// ji vyplní a obsah se při něm neposune.
const LINE_PAD: f32 = 10.0;
/// Vzdálenost pravého okraje ovládacích prvků od pravého okraje stránky (i s rámečkem karty).
#[cfg(test)]
pub(super) const CONTROL_INSET: f32 = PAD_X + CARD_PAD + 1.0;
/// Od této šířky řádku je ovládací prvek vedle názvu volby, jinak pod ním.
const SIDE_BY_SIDE: f32 = 440.0;
/// Od této šířky stránky je nabídka „Platí pro“ vedle nadpisu, jinak pod ním.
const SCOPE_BESIDE: f32 = 520.0;
/// Nejširší nabídka „Platí pro“.
const SCOPE_MAX: f32 = 280.0;
/// Čtvereček s ikonou v hlavičce karty modulu a mezera za ním.
const BADGE: f32 = 32.0;
const BADGE_GAP: f32 = 12.0;
/// Odsazení voleb modulu: pod jeho název, ne pod ikonu.
const OPTION_INDENT: f32 = BADGE + BADGE_GAP;
/// Nejdelší hodnota vypsaná ve štítku volby (počet znaků).
const SHOWN_LIMIT: usize = 60;
/// Výška karty s ukázkovou poznámkou.
const PREVIEW_HEIGHT: f32 = 380.0;
/// Id obalu ovládacího prvku volby: kontrola bublin (`tip_audit`) ověří, že má bublinu.
pub(crate) const OPTION_CONTROL: &str = "samar-option-control";

/// Proč nejde odejít od neplatné hodnoty.
pub(super) const LEAVE_BLOCKED: &str = "Oprav hodnotu, nebo ji zahoď, pak půjde Nastavení zavřít.";

/// Výška prvního řádku volby: název i ovládací prvek jsou v něm na střed, takže se prvek nehne,
/// když pod popisem přibude nebo zmizí řádek.
pub(super) fn control_line(size: f32) -> f32 {
    (size * 2.0).max(26.0)
}

/// Číselné pole s krokováním ([`Samar::number_field`]).
pub(super) struct NumberField<'s, I, S> {
    pub(super) id: iced::widget::Id,
    /// Text v poli (i rozepsaný).
    pub(super) shown: &'s str,
    /// Hodnota, od které se krokuje.
    pub(super) current: i64,
    pub(super) step: i64,
    pub(super) min: i64,
    pub(super) max: i64,
    pub(super) on_input: I,
    pub(super) on_submit: Message,
    pub(super) on_step: S,
    /// Jde hodnotu měnit?
    pub(super) enabled: bool,
    /// Hodnota je chybná, pole má rámeček chyby.
    pub(super) invalid: bool,
    /// V čem se hodnota ukazuje; bez jednotky holé číslo.
    pub(super) unit: Option<Unit>,
    /// Co znamená nula („automaticky“), ukazuje-li se místo čísla.
    pub(super) zero: Option<&'static str>,
    /// Nula leží mimo rozsah `min`–`max`.
    pub(super) auto: bool,
    /// V poli je rozepsaný text, nulu v něm slovo nenahradí.
    pub(super) typing: bool,
}

fn msg(message: SettingsMessage) -> Message {
    Message::Settings(message)
}

/// Velikost dialogu Nastavení v okně aplikace; `None` = okno je malé, Nastavení ho zakryje celé.
pub(super) fn dialog_size(window: Size) -> Option<Size> {
    (window.width >= DIALOG_WINDOW_MIN.width && window.height >= DIALOG_WINDOW_MIN.height).then(
        || {
            Size::new(
                (window.width - 2.0 * DIALOG_MARGIN).min(DIALOG_MAX.width),
                (window.height - 2.0 * DIALOG_MARGIN).min(DIALOG_MAX.height),
            )
        },
    )
}

/// Krok tlačítek − a + podle rozsahu číselné volby (0–8 po 1, 0–4000 po 10, 200–60000 po 100).
pub(super) fn step_of(min: i64, max: i64) -> i64 {
    let span = max.saturating_sub(min).max(1);
    let digits = span.ilog10();
    10_i64.pow(digits.saturating_sub(2))
}

/// Ikona skupiny modulů v navigaci.
fn group_icon(group: ModuleGroup) -> Icon {
    match group {
        ModuleGroup::Tasks => Icon::Tasks,
        ModuleGroup::Notes => Icon::LayoutTemplate,
        ModuleGroup::Writing => Icon::Table,
        ModuleGroup::Panels => Icon::PanelRight,
        ModuleGroup::Blocks => Icon::Code,
        ModuleGroup::Documents => Icon::Graph,
        ModuleGroup::Connections => Icon::Refresh,
    }
}

/// Věta pod nadpisem stránky.
fn page_sentence(page: &str) -> &'static str {
    if let Some(group) = ModuleGroup::from_id(page) {
        return match group {
            ModuleGroup::Tasks => "Úkoly, jejich pohledy, měření času a nástěnky.",
            ModuleGroup::Notes => "Pravidelné poznámky, šablony, slučování a starší verze.",
            ModuleGroup::Writing => "Nástroje pro psaní a úpravu textu.",
            ModuleGroup::Panels => "Co je kolem textu: lišty, záložky pravého panelu a náhledy.",
            ModuleGroup::Blocks => "Bloky, které se v poznámce vykreslí nebo spustí.",
            ModuleGroup::Documents => "Plátna, kresby, čtení PDF a EPUB a graf odkazů.",
            ModuleGroup::Connections => "Výměna dat se službami, programy a soubory.",
        };
    }
    match page {
        "general" => "Co se stane po spuštění aplikace.",
        "appearance" => "Motiv, písma, barvy a pohyb rozhraní.",
        "editor" => "Jak se poznámky zobrazují a píšou.",
        "files" => "Kam se ukládají poznámky a přílohy a co se indexuje.",
        VAULTS => "Známé vaulty a jejich synchronizace se serverem WebDAV.",
        "keys" => "Klávesové zkratky akcí.",
        "about" => "Verze, licence a umístění souborů nastavení.",
        _ => "",
    }
}

/// Popis bez značek kódu: `` ` ```map ` `` se vypíše jako `map`.
fn plain(description: &str) -> String {
    description
        .replace("```", "")
        .split('`')
        .enumerate()
        // Liché části jsou uvnitř apostrofů; mezery u nich patří k zápisu kódu.
        .map(|(index, part)| if index % 2 == 1 { part.trim() } else { part })
        .collect()
}

/// Zkratky, jejichž tečka větu nekončí.
const ABBREVIATIONS: [&str; 14] = [
    "např", "tj", "tzv", "tzn", "atd", "atp", "apod", "aj", "mj", "resp", "popř", "příp", "č",
    "str",
];

/// Končí `text` (bez tečky) zkratkou?
fn ends_with_abbreviation(text: &str) -> bool {
    let word = text
        .rsplit(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or_default()
        .to_lowercase();
    ABBREVIATIONS.contains(&word.as_str())
}

/// Je na konci `text` otevřená závorka nebo uvozovka?
fn is_enclosed(text: &str) -> bool {
    let count = |c: char| text.matches(c).count();
    count('(') > count(')') || count('„') > count('“') || count('"') % 2 == 1
}

/// První věta popisu a zbytek. Tečka zkratky, v závorce ani v uvozovkách větu nekončí.
fn first_sentence(description: &str) -> (&str, &str) {
    description
        .match_indices(". ")
        .find(|(index, _)| {
            let before = &description[..*index];
            description[index + 2..]
                .chars()
                .next()
                .is_some_and(char::is_uppercase)
                && !ends_with_abbreviation(before)
                && !is_enclosed(before)
        })
        .map_or((description, ""), |(index, _)| {
            (&description[..=index], &description[index + 2..])
        })
}

/// Odkud hodnota je: vlastní zápis zvolené vrstvy (`shared` = společné), zděděná ze společného,
/// nebo výchozí (`None`, u nezměněných voleb se nic nepíše).
pub(super) fn origin(own: bool, inherited: bool, shared: bool) -> Option<&'static str> {
    match (own, inherited, shared) {
        (true, _, false) => Some("Nastaveno pro tento vault"),
        (true, _, true) => Some("Nastaveno pro všechny vaulty"),
        (false, true, false) => Some("Ze společného nastavení"),
        (false, ..) => None,
    }
}

/// Má volba výběr barvy?
fn is_color(key: &str) -> bool {
    key.starts_with("theme.colors.") || key.starts_with("theme.highlight.")
}

/// Barva motivu pro volbu `theme.colors.*` nebo `theme.highlight.*`.
fn theme_color(theme: &samar_theme::Theme, key: &str) -> Option<samar_theme::Rgba> {
    if let Some(name) = key.strip_prefix("theme.highlight.") {
        return theme.highlight.by_name(name);
    }
    theme.colors.by_name(key.strip_prefix("theme.colors.")?)
}

impl Samar {
    /// Nastavení: dialog nad ztmavenou aplikací, v malém okně přes celou plochu, na telefonu
    /// seznam oddílů, nebo volby oddílu s odkazem zpět.
    pub(crate) fn settings_view<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let compact = self.mobile.compact();
        let body = responsive(move |size| {
            let dialog = dialog_size(size).filter(|_| !compact);
            let content: Element<'a, Message> = if compact {
                if window.nav_open {
                    self.with_status(window, self.settings_nav(window))
                } else {
                    self.with_status(window, self.settings_page(window))
                }
            } else {
                let theme = self.theme.clone();
                let rounded = dialog.is_some();
                row![
                    container(self.settings_nav(window))
                        .width(Length::Fixed(NAV_WIDTH))
                        .height(Length::Fill)
                        .style(move |_| {
                            let mut style = style::side_panel(&theme);
                            style.border = iced::Border::default();
                            if rounded {
                                // Uvnitř rámečku dialogu, proto o jeho tloušťku menší.
                                style.border.radius = iced::border::left(style::RADIUS_TILE - 1.0);
                            }
                            style
                        }),
                    self.divider(),
                    self.with_status(window, self.settings_page(window)),
                ]
                .into()
            };
            let theme = self.theme.clone();
            match dialog {
                Some(size) => container(
                    container(content)
                        .padding(1)
                        .width(Length::Fixed(size.width))
                        .height(Length::Fixed(size.height))
                        .style(move |_| style::dialog(&theme)),
                )
                .center(Length::Fill)
                .style(|_| style::scrim())
                .into(),
                None => container(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(style::color(theme.colors.bg).into()),
                        ..container::Style::default()
                    })
                    .into(),
            }
        });
        // Podle značky zůstane klávesnice (Tab) jen v dialogu.
        let body = container(body).id(dialog_id());
        // Vrstva přes celé okno: kliky ani ukazatel neprojdou k aplikaci pod ní a klik vedle
        // dialogu Nastavení nezavře.
        mouse_area(body)
            .on_press(Message::Noop)
            .interaction(mouse::Interaction::Idle)
            .into()
    }

    /// Pod obsah `page` přidá stavový řádek dialogu, je-li co říct. Stavový řádek hlavního okna je
    /// pod ztmavením, hlášky vzniklé v Nastavení proto musí být vidět tady.
    fn with_status<'a>(
        &'a self,
        window: &'a SettingsWindow,
        page: Element<'a, Message>,
    ) -> Element<'a, Message> {
        // Obal je tu vždy, ať obsah při změně hlášky neztratí posun a klávesnici. Patka pro
        // jednu hlášku je pod ním stále a stejně vysoká, ať obsah při zmizení hlášky neposkočí
        // pod myší; oddělovač dává odrolované stránce spodní hranu.
        let status = row![Space::new().height(STATUS_ROOM)]
            .push(self.settings_status(window))
            .align_y(Alignment::Center);
        column![
            container(page).height(Length::Fill),
            self.separator(),
            status
        ]
        .height(Length::Fill)
        .into()
    }

    fn settings_status<'a>(&'a self, window: &'a SettingsWindow) -> Option<Element<'a, Message>> {
        let mut lines: Vec<Element<'a, Message>> = Vec::new();
        // „Zpět“ ke smazané poznámce patří do hlavního okna.
        if let Some(info) = self.info.as_ref().filter(|i| i.undo_trash.is_none()) {
            let line = self.status_text(&info.text, false);
            lines.push(if info.undo_item {
                let undo = self.stop_link(
                    stop_id("notice", "undo"),
                    "Zpět",
                    true,
                    Message::UndoListItem,
                    UNDO_ITEM_TIP.to_owned(),
                );
                row![line, undo]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .wrap()
                    .into()
            } else {
                line
            });
        }
        // Stránka Vaulty tutéž hlášku ukazuje u vaultu.
        let told = |notice: &str| {
            window.section == VAULTS
                && window.search.trim().is_empty()
                && window.vaults.says(notice)
        };
        if let Some(notice) = self.notice.as_ref().filter(|notice| !told(notice)) {
            let close = self.icon_cell(
                Icon::Close,
                false,
                Message::DismissNotice,
                "Zavřít hlášku".to_owned(),
                None,
            );
            lines.push(
                row![
                    container(self.status_text(notice, true)).width(Length::Fill),
                    self.stop(
                        stop_id("notice", "close"),
                        close,
                        Some(Message::DismissNotice)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            );
        }
        // Chyba motivu, kterou už ukazuje volba vzhledu, se dole neopakuje.
        let at_option = |error: &str| {
            window.errors.iter().any(|(key, shown)| {
                shown == error && key.starts_with(THEME_PREFIX) && self.option_shown(key)
            })
        };
        if let Some(error) = self
            .theme_error
            .as_ref()
            .filter(|error| window.section == "appearance" && !at_option(error))
        {
            lines.push(self.status_text(error, true));
        }
        if lines.is_empty() {
            return None;
        }
        let lines = container(column(lines).spacing(4))
            .width(Length::Fill)
            .padding([8.0, PAD_X]);
        Some(lines.into())
    }

    /// Hláška stavového řádku dialogu nebo chyba u volby: vidět je věta (první řádek), příliš
    /// dlouhá zkrácená, a celé znění s podrobnostmi je v bublině. Dotyk bubliny nemá, tam je
    /// hláška celá.
    pub(super) fn status_text<'a>(&'a self, message: &str, bad: bool) -> Element<'a, Message> {
        if self.touch_ui() {
            return self.outcome_line(message.to_owned(), bad);
        }
        let sentence = message.lines().next().unwrap_or_default();
        let short = shorten(sentence, STATUS_CHARS);
        let line = self.outcome_line(short.clone(), bad);
        if short == message {
            line
        } else {
            self.with_bubble(line, message.to_owned(), None)
        }
    }

    /// Křížek: zavře Nastavení.
    fn close_cell(&self) -> Element<'_, Message> {
        let cell = self.icon_cell(
            Icon::Close,
            false,
            msg(SettingsMessage::Close),
            "Zavřít nastavení (Esc)".to_owned(),
            None,
        );
        self.stop(
            stop_id("close", ""),
            cell,
            Some(msg(SettingsMessage::Close)),
        )
    }

    /// Navigace nastavení: nadpis, hledání, oddíly aplikace, skupiny modulů a dole „O aplikaci“.
    fn settings_nav<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let searching = !window.search.trim().is_empty();
        let active = |id: &str| !searching && window.section == id;
        let mut list = column![self.caption("APLIKACE".to_owned())].spacing(2);
        let mut about = None;
        for (id, name, icon) in SAMAR_SECTIONS {
            let current = window.section == id;
            let item = self.nav_item(icon, name, (active(id), current), id, None);
            if id == ABOUT {
                about = Some(item);
            } else {
                list = list.push(item);
            }
        }
        list = list
            .push(Space::new().height(10))
            .push(self.caption("MODULY".to_owned()));
        let modules = self.shown_modules();
        for group in self.module_groups() {
            let members = || modules.manifests().filter(|m| m.group == group);
            let total = members().count();
            let on = members().filter(|m| modules.is_enabled(m.id)).count();
            list = list.push(self.nav_item(
                group_icon(group),
                group.name(),
                (active(group.id()), window.section == group.id()),
                group.id(),
                (on < total).then_some((on, total)),
            ));
        }
        let theme = self.theme.clone();
        let base = self.theme();
        // Posuvník má místo v pravém okraji navigace; všechny její prvky jsou tak stejně široké.
        let edge = |content: Element<'a, Message>| {
            container(content)
                .width(Length::Fill)
                .padding(iced::Padding::ZERO.right(NAV_SCROLL))
        };
        let list = scrollable(list.padding(iced::Padding::ZERO.right(NAV_SCROLL)))
            .id(settings_nav_id())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status));
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Bold;
        let title = text("Nastavení")
            .font(font)
            .size(self.theme.font.size * 1.35)
            .color(style::color(self.theme.colors.heading));
        // Na telefonu je seznam oddílů celá obrazovka, křížek je proto i tady.
        let close = self.mobile.compact().then(|| self.close_cell());
        let title = row![container(title).width(Length::Fill)]
            .push(close)
            .align_y(Alignment::Center);
        container(
            column![
                edge(container(title).padding([4, 8]).into()),
                edge(self.settings_search(window)),
                list,
            ]
            .push(about.map(edge))
            .spacing(10),
        )
        .padding(iced::Padding::new(NAV_PAD).right(NAV_PAD - NAV_SCROLL))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// Položka navigace: ikona, název a u skupiny s vypnutými moduly počet zapnutých. Navigace je
    /// v kruhu fokusu jedna zastávka, oddíl `current`; mezi oddíly přecházejí šipky, Home a End.
    fn nav_item<'a>(
        &'a self,
        icon: Icon,
        label: &'static str,
        (active, current): (bool, bool),
        page: &'static str,
        count: Option<(usize, usize)>,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let counted = count.map(|(on, total)| format!("{on}/{total}"));
        // Počet se vejde vždy, dlouhý název se zkrátí výpustkou (celý je v bublině).
        let width = if self.mobile.compact() {
            self.mobile.window.width
        } else {
            NAV_WIDTH
        };
        let counted_width = counted.as_deref().map_or(0.0, |text| {
            sidebar::text_width(text, font, style::small_size(size)) + NAV_GAP
        });
        let room = width - NAV_EDGES - size.round() - NAV_GAP - counted_width;
        let shown = sidebar::ellipsize(label, font, size, room.max(0.0));
        let content = row![
            icons::themed_decor(
                icon,
                self.theme.skin.icons,
                style::color(if active { c.accent } else { c.muted }),
                size.round(),
            ),
            text(shown)
                .font(font)
                .size(size)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill)
                .color(style::color(if active { c.heading } else { c.fg })),
        ]
        .push(counted.map(|counted| self.small(counted, c.muted)))
        .spacing(NAV_GAP)
        .align_y(Alignment::Center);
        let cell = container(content).padding([4, 8]).width(Length::Fill);
        let lit = Highlight::new(
            cell,
            active,
            self.highlight_style(style::RADIUS_ROW),
            self.look.short(),
            self.look.epoch,
        );
        let item = button(lit)
            .padding(0)
            .width(Length::Fill)
            .on_press(msg(SettingsMessage::Section(page)))
            .style(|_, _| button::Style::default());
        let tip = match count {
            Some((on, total)) => format!("Otevřít {label}: zapnuto {on} z {total} modulů"),
            None => format!("Otevřít oddíl {label}"),
        };
        // Rámeček je uvnitř: u okraje posuvného seznamu by se ořízl. Šipky přejdou na sousední
        // oddíl i s fokusem.
        self.bare_stop(stop_id("nav", page), self.with_tip(item, tip))
            .on_vertical(
                Some(msg(SettingsMessage::MoveSection(-1))),
                Some(msg(SettingsMessage::MoveSection(1))),
            )
            .on_ends(
                Some(msg(SettingsMessage::MoveSection(i8::MIN))),
                Some(msg(SettingsMessage::MoveSection(i8::MAX))),
            )
            .skipped(!current)
            .inset()
            .into()
    }

    /// Drobný text rozhraní (popisy, štítky, poznámky u voleb).
    pub(super) fn small<'a>(
        &self,
        content: String,
        color: samar_theme::Rgba,
    ) -> Element<'a, Message> {
        text(content)
            .font(self.ui_font.font)
            .size(style::small_size(self.theme.font.size))
            .color(style::color(color))
            .into()
    }

    /// Štítek volby, která platí jen ze společného nastavení.
    fn fixed_badge<'a>(&'a self) -> Element<'a, Message> {
        self.with_tip(
            self.badge("jen všechny vaulty"),
            "Platí vždy ve všech vaultech".to_owned(),
        )
    }

    /// Orámovaný štítek s krátkým textem.
    pub(super) fn badge<'a>(&self, label: &str) -> Element<'a, Message> {
        let border = style::color(self.theme.colors.border);
        container(self.small(label.to_owned(), self.theme.colors.muted))
            .padding([1, 7])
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

    /// Tenká oddělovací linka.
    fn separator<'a>(&self) -> Element<'a, Message> {
        let color = style::color(self.theme.colors.border);
        container(Space::new().height(1))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(color.into()),
                ..container::Style::default()
            })
            .into()
    }

    /// Svislá linka mezi navigací a stránkou.
    fn divider<'a>(&self) -> Element<'a, Message> {
        let color = style::color(self.theme.colors.border);
        container(Space::new().width(1))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(color.into()),
                ..container::Style::default()
            })
            .into()
    }

    /// Karta stránky: malý nadpis (je-li) a pod ním řádky oddělené linkou. Řádek má svůj svislý
    /// okraj a `LINE_PAD` po stranách sám, obvykle přes [`Self::card_line`].
    pub(super) fn settings_card<'a>(
        &self,
        title: Option<&str>,
        rows: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let frame = self.card_frame(rows, false);
        match title {
            Some(title) => column![
                container(self.caption(title.to_uppercase())).padding(iced::Padding::ZERO.left(4)),
                frame,
            ]
            .spacing(6)
            .into(),
            None => frame,
        }
    }

    /// Rámeček karty s řádky; `muted` = zašedlá karta vypnutého modulu.
    fn card_frame<'a>(&self, rows: Vec<Element<'a, Message>>, muted: bool) -> Element<'a, Message> {
        let mut body = column![];
        for (index, line) in rows.into_iter().enumerate() {
            if index > 0 {
                body = body.push(self.separator());
            }
            body = body.push(
                container(line)
                    .padding([0.0, CARD_PAD - LINE_PAD])
                    .width(Length::Fill),
            );
        }
        let theme = self.theme.clone();
        container(body)
            .padding(1)
            .width(Length::Fill)
            .style(move |_| style::card(&theme, muted))
            .into()
    }

    /// Řádek karty: svislý okraj `pad_y` a zvýraznění, vede-li na něj skok (`focused`).
    pub(super) fn card_line<'a>(
        &self,
        content: impl Into<Element<'a, Message>>,
        focused: bool,
        pad_y: f32,
    ) -> Element<'a, Message> {
        if focused {
            return self.focus_frame(content, true, pad_y);
        }
        container(content)
            .width(Length::Fill)
            .padding([pad_y, LINE_PAD])
            .into()
    }

    /// Obal řádku: zvýrazněný (skok z hledání) má podbarvení, rámeček a značku pro odrolování.
    pub(super) fn focus_frame<'a>(
        &self,
        content: impl Into<Element<'a, Message>>,
        focused: bool,
        pad_y: f32,
    ) -> Element<'a, Message> {
        let cell = container(content).width(Length::Fill);
        if !focused {
            return cell.padding([pad_y, 0.0]).into();
        }
        let fill = style::color(self.theme.colors.selection);
        let accent = style::color(self.theme.colors.accent);
        cell.id(focus_id())
            .padding([pad_y.max(4.0), LINE_PAD])
            .style(move |_| container::Style {
                background: Some(fill.into()),
                border: iced::Border {
                    color: accent,
                    width: 1.0,
                    radius: style::RADIUS_ROW.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Chyba u pole; rozepsanou hodnotu jde zahodit, aby nebránila odchodu.
    pub(super) fn field_error<'a>(
        &'a self,
        window: &SettingsWindow,
        key: &'static str,
        error: &str,
    ) -> Element<'a, Message> {
        let mut line = row![self.status_text(error, true)].spacing(10);
        if window.drafts.contains_key(key) {
            line = line.push(self.stop_link(
                stop_id("discard", key),
                "Zahodit změnu",
                true,
                msg(SettingsMessage::Discard(key)),
                "Vrátit do pole uloženou hodnotu".to_owned(),
            ));
        }
        let blocked = (window.blocked == Some(key))
            .then(|| self.small(LEAVE_BLOCKED.to_owned(), self.theme.colors.fg));
        column![line.align_y(Alignment::Center).wrap()]
            .push(blocked)
            .spacing(3)
            .into()
    }

    /// Výsledek akce: úspěch běžnou barvou textu s fajfkou, chyba barvou chyby s varováním.
    pub(super) fn outcome_line<'a>(&self, content: String, bad: bool) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let (icon, color) = if bad {
            (Icon::Warning, c.error)
        } else {
            (Icon::Check, c.fg)
        };
        let side = style::small_size(self.theme.font.size).round() + 1.0;
        row![
            icons::decor(icon, style::color(color), side),
            text(content)
                .font(self.ui_font.font)
                .size(style::small_size(self.theme.font.size))
                .color(style::color(color))
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(6)
        .into()
    }

    /// Pole „Hledat v nastavení…“ s lupou; Enter otevře první výsledek.
    fn settings_search<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let size = self.theme.font.size;
        let theme = self.theme.clone();
        let input = text_input("Hledat v nastavení…", &window.search)
            .id(search_id())
            .font(self.ui_font.font)
            .size(size)
            .padding(iced::Padding {
                top: 5.0,
                bottom: 5.0,
                left: 28.0,
                right: 8.0,
            })
            .on_input(|query| msg(SettingsMessage::Search(query)))
            .on_submit(msg(SettingsMessage::SearchSubmit))
            .style(move |_, status| style::field(&theme, status));
        let glass = container(icons::decor(
            Icon::Search,
            style::color(self.theme.colors.muted),
            size.round(),
        ))
        .padding(iced::Padding::ZERO.left(8))
        .center_y(Length::Fill);
        self.with_tip(
            stack![input, glass],
            "Hledat volby, moduly a zkratky, i bez diakritiky; Enter otevře první výsledek"
                .to_owned(),
        )
    }

    /// Stránka: hlavička přes celou šířku, pod ní posuvný obsah (nebo výsledky hledání) a vpravo
    /// živý náhled, je-li pro něj místo.
    fn settings_page<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let searching = !window.search.trim().is_empty();
        // Náhled ukazuje běžící aplikaci, ne jiný vault.
        let has_preview = !searching
            && PREVIEW_SECTIONS.contains(&window.section)
            && !matches!(window.scope, Scope::Other(_))
            && window.preview.is_some();
        let page = responsive(move |size| {
            let preview = has_preview && size.width >= CENTER_MIN + PREVIEW_WIDTH;
            let center = if preview {
                size.width - PREVIEW_WIDTH
            } else {
                size.width
            };
            let schema = self.shown_schema();
            let mut content = row![self.settings_body(window, &schema, center - 2.0 * PAD_X)]
                .height(Length::Fill);
            if preview {
                content = content.push(self.settings_preview(window));
            }
            let layout = column![
                container(self.settings_header(window, &schema, size.width - 2.0 * PAD_X))
                    .padding([18.0, PAD_X]),
                self.separator(),
                content,
            ];
            // Nová stránka krátce dojede na místo; na začátek ji posune `ScrollTarget::Top`.
            let key = if searching { "" } else { window.section };
            let page = Appear::new(
                layout,
                AppearStyle {
                    cover: None,
                    slide: 6.0,
                },
                self.look.short(),
            )
            .key(key);
            keyed_column([(key, page.into())])
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        });
        // Šipky nahoru a dolů na stránce patří prvku s fokusem, oddíly nepřepínají.
        Arrows::new(page, None, None).into()
    }

    /// Posuvný obsah stránky; `room` je jeho šířka bez okrajů.
    fn settings_body<'a>(
        &'a self,
        window: &'a SettingsWindow,
        schema: &[Setting],
        room: f32,
    ) -> Element<'a, Message> {
        let page = window.section;
        let wide = room - 2.0 * CARD_PAD >= SIDE_BY_SIDE;
        let body: Element<'a, Message> = if !window.search.trim().is_empty() {
            self.search_results(window, wide)
        } else if page == "keys" {
            self.keys_editor(window, room)
        } else if page == ABOUT {
            let about = self.card_line(self.about_view(), false, 12.0);
            self.settings_card(None, vec![about])
        } else if page == VAULTS {
            self.vaults_page(window, wide)
        } else if let Some(group) = ModuleGroup::from_id(page) {
            self.group_page(window, group, schema, wide)
        } else {
            self.cards_page(window, page, schema, wide)
        };
        let theme = self.theme.clone();
        let base = self.theme();
        scrollable(container(body).width(Length::Fill).padding([18.0, PAD_X]))
            .id(settings_body_id())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status))
            .into()
    }

    /// Stránka aplikace: volby a seznamy oddílu v kartách podle [`CARDS`].
    fn cards_page<'a>(
        &'a self,
        window: &'a SettingsWindow,
        page: &str,
        schema: &[Setting],
        wide: bool,
    ) -> Element<'a, Message> {
        let settings: Vec<&Setting> = schema
            .iter()
            .filter(|s| {
                self.modules.manifest(s.section).is_none() && self.page_of(s.section) == Some(page)
            })
            .collect();
        let mut cards = column![].spacing(18);
        for card in CARDS.iter().filter(|card| card.page == page) {
            let mut rows = Vec::new();
            for own in card.keys {
                for setting in settings.iter().filter(|s| covers(own, s.key)) {
                    rows.push(self.option_row(window, setting, &window.scope, wide));
                }
                for block in BLOCKS.iter().filter(|b| covers(own, b.key)) {
                    rows.push(self.list_editor(window, block, wide));
                }
            }
            cards = cards.push(self.settings_card(Some(card.title), rows));
        }
        // Volba bez karty se neztratí (test `every_core_setting_is_on_exactly_one_card` ji nahlásí).
        let rest: Vec<_> = settings
            .iter()
            .filter(|s| {
                !CARDS
                    .iter()
                    .any(|card| card.page == page && card.holds(s.key))
            })
            .map(|setting| self.option_row(window, setting, &window.scope, wide))
            .collect();
        if !rest.is_empty() {
            cards = cards.push(self.settings_card(Some("Ostatní"), rest));
        }
        cards.into()
    }

    /// Hlavička: název, jedna věta, „Platí pro“ a zavření.
    fn settings_header<'a>(
        &'a self,
        window: &'a SettingsWindow,
        schema: &[Setting],
        room: f32,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let query = window.search.trim();
        let page = window.section;
        let (title, sentence) = if query.is_empty() {
            (self.section_title(page), page_sentence(page).to_owned())
        } else {
            ("Hledání", format!("Co v nastavení odpovídá „{query}“."))
        };
        let mut heading_font = self.ui_font.font;
        heading_font.weight = iced::font::Weight::Bold;
        let mut header = row![].spacing(12).align_y(Alignment::Center);
        if self.mobile.compact() {
            header = header.push(self.stop_link(
                stop_id("nav", "back"),
                "‹ Oddíly",
                true,
                msg(SettingsMessage::ShowNav),
                "Zpět na seznam oddílů Nastavení".to_owned(),
            ));
        }
        header = header.push(
            column![
                text(title)
                    .font(heading_font)
                    .size(size * 1.6)
                    .color(style::color(c.heading)),
                self.small(sentence, c.muted),
            ]
            .spacing(3)
            .width(Length::Fill),
        );
        let switchable = if query.is_empty() {
            self.has_scope_switch(page, schema)
        } else {
            window.scopes.len() > 1
        };
        let scope = if switchable {
            Some(self.scope_picker(window))
        } else if UNSCOPED.contains(&page) || !query.is_empty() {
            None
        } else {
            // Není z čeho vybírat: jen společné nastavení.
            Some(self.fixed_badge())
        };
        let mut below = None;
        if room >= SCOPE_BESIDE {
            header = header.push(scope);
        } else {
            below = scope;
        }
        let error = window
            .errors
            .get(SCOPE_ERROR)
            .map(|error| self.small(error.clone(), c.error));
        let exiting = self
            .exit_pending()
            .then(|| self.small(EXIT_WAITS.to_owned(), c.accent));
        column![header.push(self.close_cell())]
            .push(below)
            .push(exiting)
            .push(error)
            .spacing(8)
            .into()
    }

    /// Segmentový přepínač: aktivní segment má plochu barvy zvýraznění, změna se prolne.
    pub(super) fn segmented<'a>(
        &'a self,
        segments: Vec<(String, bool, Message, Option<String>)>,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut strip = row![].spacing(2).align_y(Alignment::Center);
        for (label, active, message, tip) in segments {
            let face = container(
                text(label)
                    .font(self.ui_font.font)
                    .size(size - 1.0)
                    .color(style::color(if active { c.on_accent } else { c.fg })),
            )
            .padding([3, 10]);
            let lit = Highlight::new(
                face,
                active,
                HighlightStyle {
                    fill: style::color(c.accent),
                    glow: self.glow(),
                    ..self.highlight_style(style::RADIUS_ROW)
                },
                self.look.short(),
                self.look.epoch,
            );
            let pressable = button(lit)
                .padding(0)
                .on_press(message)
                .style(|_, _| button::Style::default());
            strip = strip.push(match tip {
                Some(tip) => self.with_tip(pressable, tip),
                None => pressable.into(),
            });
        }
        let border = style::color(c.border);
        let background = style::color(c.bg);
        container(strip)
            .padding(2)
            .style(move |_| container::Style {
                background: Some(background.into()),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: style::RADIUS_CONTROL.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Nabídka „Platí pro“: čí nastavení stránka ukazuje a kam se zapisují změny.
    fn scope_picker<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let current = window
            .scopes
            .iter()
            .find(|item| item.scope == window.scope)
            .cloned();
        let list = self.select(
            stop_id("scope", ""),
            window.menu_epoch,
            window.scopes.clone(),
            current,
            |item: ScopeItem| msg(SettingsMessage::Scope(item.scope)),
        );
        // Název v nabídce může být zkrácený, v bublině je cesta celá.
        let tip = match &window.scope {
            Scope::Vault => {
                let place = self.workspace.as_ref().map_or_else(String::new, |ws| {
                    format!(" {}", ws.vault().root().display())
                });
                format!(
                    "Změny platí jen v otevřeném vaultu{place} a hned se projeví; zapisují se do jeho složky .samar"
                )
            }
            Scope::Global => {
                "Změny platí ve všech vaultech (globální config.toml); vault je může přepsat"
                    .to_owned()
            }
            Scope::Other(path) => format!(
                "Změny platí jen ve vaultu {}; zapisují se do jeho složky .samar a otevřený vault se nezmění",
                path.display()
            ),
        };
        row![
            self.small("Platí pro".to_owned(), self.theme.colors.muted),
            self.with_tip(container(list).max_width(SCOPE_MAX), tip),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    /// Řádek volby do karty: vlevo název, první věta popisu a odkud hodnota je, vpravo ovládací
    /// prvek s hodnotou rozsahu `scope`.
    pub(super) fn option_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        scope: &Scope,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let key = setting.key;
        let state = self.option_state(setting, scope);
        // Tajná volba hodnotu neukazuje, jen jestli a kde je uložená.
        let secret = crate::secrets::is_secret(key);
        let mut name_font = self.ui_font.font;
        name_font.weight = iced::font::Weight::Medium;
        // Klíč volby (pro ruční úpravu config.toml) je v bublině názvu.
        let mut name = row![
            self.with_tip(
                text(setting.label)
                    .font(name_font)
                    .size(size)
                    .color(style::color(c.heading)),
                format!("Klíč v nastavení: {key}"),
            )
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        // Volba platná jen globálně to říká u sebe, ať je „Platí pro“ nahoře cokoli.
        if !scoped(key) && !key.starts_with(THEME_PREFIX) {
            name = name.push(self.fixed_badge());
        }
        // Název je na střed výšky ovládacího prvku vedle něj; ten se podle délky popisu nehýbe.
        let line_height = control_line(size);
        let edge = ((line_height - size * 1.3) / 2.0).max(0.0);
        let mut info = column![name.wrap(), self.option_description(setting.description)]
            .spacing(3)
            .padding(iced::Padding::ZERO.top(edge));
        let saving = self.option_saving(key);
        if let Some(saving) = saving {
            info = info.push(self.small(saving.to_owned(), c.muted));
        } else if secret {
            info = info.push(self.secret_state(key));
        }
        if let Some(own) = &state.vault_value {
            info = info.push(self.small(
                format!(
                    "Otevřený vault má vlastní hodnotu: {}",
                    shown_value(setting, own)
                ),
                c.muted,
            ));
        }
        let (control, below) = self.option_control(window, setting, &state.value);
        // Volba, kterou jiná volba právě vyřazuje: jde jen číst a Tab ji přeskočí.
        let idle = self.option_idle(key, scope);
        if let Some(reason) = idle {
            info = info.push(self.small(reason.to_owned(), c.fg));
        }
        if idle.is_none() && self.waits_for_restart(key, &state.value) {
            info = info.push(self.small("Projeví se po restartu.".to_owned(), c.warning));
        }
        let control = if idle.is_some() {
            Inert::new(control, true).into()
        } else {
            control
        };
        let usable = saving.is_none() && idle.is_none();
        let control = self.veiled_on(self.theme.colors.surface, usable, control);
        // Značka ovládacího prvku pro kontrolu bublin (`tip_audit`).
        let control: Element<'a, Message> = container(control)
            .id(iced::widget::Id::new(OPTION_CONTROL))
            .into();
        let side_by_side = wide && !below;
        let reset = state.reset.filter(|_| saving.is_none() && !secret);
        let reset_link = reset.map(|kind| {
            let (label, tip) = match kind {
                ResetKind::Default => (
                    "Vrátit výchozí",
                    format!(
                        "Odebrat volbu z nastavení; pak platí výchozí hodnota {}",
                        shown_value(setting, &setting.default)
                    ),
                ),
                ResetKind::Shared => (
                    "Použít společné",
                    "Odebrat vlastní hodnotu vaultu; pak platí hodnota pro všechny vaulty"
                        .to_owned(),
                ),
                ResetKind::Unset => (
                    "Nechat nenastavené",
                    "Odebrat volbu z nastavení; pak platí, co popis říká o nenastavené volbě"
                        .to_owned(),
                ),
                ResetKind::Theme => (
                    "Podle motivu",
                    "Odebrat vlastní hodnotu; pak platí, co určuje motiv".to_owned(),
                ),
            };
            self.stop_note(
                stop_id("reset", key),
                label,
                msg(SettingsMessage::Reset(key)),
                tip,
            )
        });
        let origin = (!secret).then(|| {
            let shared = *scope == Scope::Global || modules::global_only(key);
            self.origin_line(origin(state.own, state.inherited, shared), reset_link, None)
        });
        // Původ hodnoty má celou šířku karty: vedle širokého prvku (barvy) by se odkaz zalomil
        // a řádek po změně poskočil.
        let bottom = iced::Padding::ZERO.bottom(edge);
        let line: Element<'a, Message> = if side_by_side {
            let line = row![info.width(Length::Fill)].push(control).spacing(16);
            container(column![line].push(origin).spacing(3))
                .padding(bottom)
                .into()
        } else {
            let info = container(info.push(origin)).padding(bottom);
            column![info, control].spacing(8).into()
        };
        let mut item = column![line].spacing(6);
        if let Some(error) = window.errors.get(key) {
            item = item.push(self.field_error(window, key, error));
        }
        self.card_line(item, window.focus == Some(key), 10.0 - edge.min(4.0))
    }

    /// Proč volba `key` v rozsahu `scope` právě nic nedělá; `None` = platí.
    fn option_idle(&self, key: &str, scope: &Scope) -> Option<&'static str> {
        let dependency = samar_settings::depends_on(key)?;
        let schema = self.schema();
        let control = schema.iter().find(|s| s.key == dependency.key)?;
        let state = self.option_state(control, scope);
        let explicit = state.own || state.inherited;
        (!dependency.met(&state.value, explicit)).then_some(dependency.reason)
    }

    /// Řádek pod volbou: odkud hodnota je, návrat o vrstvu níž a poznámka. Místo má i prázdný,
    /// aby stránka po změně hodnoty neposkočila; výplň je poslední, jinak by texty odsadila.
    pub(super) fn origin_line<'a>(
        &self,
        origin: Option<&str>,
        reset: Option<Element<'a, Message>>,
        note: Option<Element<'a, Message>>,
    ) -> iced::widget::Row<'a, Message> {
        let height = (style::small_size(self.theme.font.size) * 1.3).ceil();
        row![]
            .push(origin.map(|origin| self.small(origin.to_owned(), self.theme.colors.muted)))
            .push(reset)
            .push(note)
            .push(Space::new().height(height))
            .spacing(10)
            .align_y(Alignment::Center)
    }

    /// Odkaz stejně velký jako drobný text vedle něj.
    pub(super) fn stop_note<'a>(
        &'a self,
        id: iced::widget::Id,
        label: &str,
        message: Message,
        tip: String,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let link = button(
            text(label.to_owned())
                .font(self.ui_font.font)
                .size(style::small_size(self.theme.font.size)),
        )
        .padding(0)
        .on_press(message.clone())
        .style(move |_, status| style::flat_button(&theme, true, status));
        self.stop_text(id, self.with_tip(link, tip), Some(message))
    }

    /// Tajná volba: jestli a kde je uložená, a odkazy na její smazání a nové zjištění.
    fn secret_state<'a>(&'a self, key: &'static str) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let state = self.option_secret(key);
        let color = match state {
            SecretState::Plain | SecretState::Unknown(_) => c.warning,
            SecretState::Checking(_) | SecretState::Saved | SecretState::Missing => c.muted,
        };
        let line = self.small(state.option_text(), color);
        let mut lines = column![match state.detail() {
            Some(detail) => self.with_bubble(line, format!("Podrobnosti: {detail}"), None),
            None => line,
        }]
        .spacing(3);
        let mut links: Vec<Element<'a, Message>> = Vec::new();
        if matches!(state, SecretState::Unknown(_)) {
            let (label, tip) = if state.locked() {
                let hint = crate::secrets::UNLOCK_HINT.to_owned();
                lines = lines.push(self.small(hint, c.muted));
                (
                    "Odemknout klíčenku",
                    "Odemknout klíčenku a zjistit, jestli je hodnota uložená",
                )
            } else {
                (
                    "Zjistit znovu",
                    "Zeptat se klíčenky znovu, jestli je hodnota uložená",
                )
            };
            links.push(self.stop_link(
                stop_id("secret", key),
                label,
                true,
                msg(SettingsMessage::SecretCheck(key)),
                tip.to_owned(),
            ));
        }
        if state.locked() || matches!(state, SecretState::Saved | SecretState::Plain) {
            links.push(self.stop_link(
                stop_id("reset", key),
                crate::secrets::delete_label(key),
                true,
                msg(SettingsMessage::Reset(key)),
                "Odebrat hodnotu z klíčenky i ze souboru nastavení; nejdřív se zeptá".to_owned(),
            ));
        }
        if !links.is_empty() {
            lines = lines.push(row(links).spacing(10).align_y(Alignment::Center).wrap());
        }
        lines.into()
    }

    /// První věta popisu volby; celý popis je v bublině. Dotyk bubliny nemá, tam je popis celý.
    fn option_description<'a>(&'a self, description: &str) -> Element<'a, Message> {
        let muted = self.theme.colors.muted;
        let description = plain(description);
        let (sentence, rest) = first_sentence(&description);
        if rest.is_empty() || self.touch_ui() {
            return self.small(description, muted);
        }
        let sentence = self.small(sentence.to_owned(), muted);
        self.with_bubble(sentence, description, None)
    }

    /// Ovládací prvek podle typu volby; `true` = prvek patří pod název (široký výběr motivu).
    fn option_control<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        value: &Value,
    ) -> (Element<'a, Message>, bool) {
        let size = self.theme.font.size;
        let key = setting.key;
        let label = setting.label;
        match setting.kind {
            Kind::Bool => {
                let on = *value == Value::Bool(true);
                let switch = Switch::new(on, self.switch_style(), self.look.short())
                    .on_toggle(move |on| msg(SettingsMessage::Set(key, Value::Bool(on))));
                let switch = self.with_tip(
                    switch,
                    format!("{} volbu „{label}“", if on { "Vypnout" } else { "Zapnout" }),
                );
                let toggle = msg(SettingsMessage::Set(key, Value::Bool(!on)));
                let switch = self.stop(field_id(key), switch, Some(toggle));
                let line = Length::Fixed(control_line(size));
                (container(switch).center_y(line).into(), false)
            }
            Kind::Choice(choices) if key == "theme.preset" => {
                (self.theme_picker(choices, value), true)
            }
            Kind::Choice(choices)
                if choices.len() <= 3
                    && choices
                        .iter()
                        .map(|(_, l)| l.chars().count())
                        .sum::<usize>()
                        <= 36 =>
            {
                let segments = choices
                    .iter()
                    .map(|(choice, text)| {
                        (
                            (*text).to_owned(),
                            *value == Value::Text((*choice).to_owned()),
                            msg(SettingsMessage::Set(key, Value::Text((*choice).to_owned()))),
                            Some(format!("{label}: {text}")),
                        )
                    })
                    .collect();
                let current = choices
                    .iter()
                    .position(|(choice, _)| *value == Value::Text((*choice).to_owned()));
                let (left, right) = neighbours(choices, current, |(choice, _)| {
                    msg(SettingsMessage::Set(key, Value::Text((*choice).to_owned())))
                });
                let strip = self
                    .bare_stop(field_id(key), self.segmented(segments))
                    .on_sides(left, right);
                (strip.into(), false)
            }
            Kind::Choice(choices) => {
                let items: Vec<ChoiceItem> = choices
                    .iter()
                    .map(|(value, label)| ChoiceItem { value, label })
                    .collect();
                let current = items
                    .iter()
                    .find(|i| Value::Text(i.value.to_owned()) == *value)
                    .cloned();
                let shown = current.as_ref().map_or("", |item| item.label);
                let list = self.select(
                    field_id(key),
                    window.menu_epoch,
                    items,
                    current,
                    move |item: ChoiceItem| {
                        msg(SettingsMessage::Set(
                            key,
                            Value::Text(item.value.to_owned()),
                        ))
                    },
                );
                let tip = format!("{label}: {shown} (kliknutím vybrat jinou)");
                (self.with_tip(list, tip), false)
            }
            Kind::Int { min, max } | Kind::AutoInt { min, max } => {
                (self.stepper(window, setting, value, (min, max)), false)
            }
            Kind::Text if let Some(pick) = super::pickers::pick_of(key) => {
                (self.pick_control(window, setting, pick, value), false)
            }
            Kind::Text if is_color(key) => (self.color_control(window, setting, value), false),
            Kind::Text => {
                let secret = crate::secrets::is_secret(key);
                let shown = window.drafts.get(key).cloned().unwrap_or_else(|| {
                    if secret {
                        String::new()
                    } else {
                        value.as_text()
                    }
                });
                let placeholder = if secret {
                    self.option_secret(key).placeholder().to_owned()
                } else {
                    setting.default.as_text()
                };
                let saving = self.option_saving(key);
                let theme = self.theme.clone();
                let field = text_input(&placeholder, &shown)
                    .id(field_id(key))
                    .secure(crate::secrets::is_masked(key))
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([5, 8])
                    .width(Length::Fixed(240.0))
                    .on_input_maybe(
                        saving
                            .is_none()
                            .then_some(move |v| msg(SettingsMessage::Draft(key, v))),
                    )
                    .on_submit(msg(SettingsMessage::Commit(key)))
                    .style(move |_, status| style::field(&theme, status));
                (
                    self.with_tip(
                        Inert::new(field, saving.is_some()),
                        if let Some(saving) = saving {
                            saving.to_owned()
                        } else if secret {
                            "Uloží se Enterem nebo přechodem jinam; prázdné pole nic nezmění"
                                .to_owned()
                        } else {
                            "Uloží se Enterem nebo přechodem jinam; prázdné pole vrátí výchozí"
                                .to_owned()
                        },
                    ),
                    false,
                )
            }
        }
    }

    /// Krokování číselné volby.
    fn stepper<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        value: &Value,
        (min, max): (i64, i64),
    ) -> Element<'a, Message> {
        let key = setting.key;
        let unit = samar_settings::display_unit(key);
        let shown = window
            .drafts
            .get(key)
            .cloned()
            .unwrap_or_else(|| samar_settings::input_text(setting, value));
        self.number_field(NumberField {
            id: field_id(key),
            shown: &shown,
            current: match value {
                Value::Int(value) => *value,
                _ => min,
            },
            step: unit
                .and_then(|unit| unit.step)
                .unwrap_or_else(|| step_of(min, max)),
            min,
            max,
            on_input: move |v| msg(SettingsMessage::Draft(key, v)),
            on_submit: msg(SettingsMessage::Commit(key)),
            on_step: move |delta| msg(SettingsMessage::Step(key, delta)),
            enabled: true,
            invalid: window.errors.contains_key(key),
            unit,
            zero: samar_settings::zero_word(setting),
            auto: matches!(setting.kind, Kind::AutoInt { .. }),
            typing: window.drafts.contains_key(key),
        })
    }

    /// Krokování čísla: − pole +. Pole jde přepsat a potvrdit Enterem, šipky nahoru a dolů v něm
    /// krokují; tlačítka proto Tab přeskakuje.
    pub(super) fn number_field<'a>(
        &'a self,
        number: NumberField<'_, impl Fn(String) -> Message + 'a, impl Fn(i64) -> Message>,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let NumberField {
            step,
            min,
            max,
            current,
            enabled: editable,
            invalid,
            unit,
            zero,
            auto,
            typing,
            ..
        } = number;
        let number_of = |value: i64| match unit {
            Some(unit) => unit.number(value),
            None => value.to_string(),
        };
        let text_of = |value: i64| match unit {
            Some(unit) => unit.text(value),
            None => value.to_string(),
        };
        // Nula se slovním významem je v poli jako nápověda: psát se začne do prázdného.
        let word = zero.filter(|_| !typing && number.shown == "0");
        let least = if auto { 0 } else { min };
        let least_text = match zero {
            Some(word) if least == 0 => word.to_owned(),
            _ => text_of(least),
        };
        let theme = self.theme.clone();
        let field = text_input(
            word.unwrap_or_default(),
            if word.is_some() { "" } else { number.shown },
        )
        .id(number.id)
        .font(self.ui_font.font)
        .size(size)
        .padding(match word {
            Some(_) => [4, 6].into(),
            None => super::unit_field::padding(size),
        })
        .width(Length::Fixed((size * 7.2).clamp(94.0, 220.0)))
        .align_x(iced::alignment::Horizontal::Right)
        .on_input_maybe(editable.then_some(number.on_input))
        .on_submit_maybe(editable.then_some(number.on_submit))
        .style(move |_, status| {
            if invalid {
                style::invalid_field(&theme, status)
            } else {
                style::field(&theme, status)
            }
        });
        // Jednotka je v poli za číslem; všechna pole jsou stejně široká a čísla v nich končí na
        // stejné hraně, i když jednotku nemají.
        let field = UnitField::new(
            field,
            word.unwrap_or(number.shown),
            unit.filter(|_| word.is_none())
                .map_or("", |unit| unit.suffix),
            (self.ui_font.font, size),
            style::color(c.fg),
        );
        let on_step = number.on_step;
        let button_for = |icon: Icon, delta: i64, tip: String, enabled: bool| {
            let theme = self.theme.clone();
            let face = container(icons::glyph(
                icon,
                style::color(if enabled { c.fg } else { c.border }),
                size.round(),
            ))
            .center_x(Length::Fixed(26.0))
            .center_y(Length::Fixed(26.0));
            let pressable = button(face)
                .padding(0)
                .on_press_maybe(enabled.then(|| on_step(delta)))
                .style(move |_, status| {
                    let mut style = style::flat_button(&theme, false, status);
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        style.background = Some(style::color(theme.colors.selection).into());
                    }
                    style.border.radius = style::RADIUS_ROW.into();
                    style
                });
            self.with_tip(pressable, tip)
        };
        let value = self.with_tip(
            Inert::new(field, !editable),
            format!(
                "Rozsah {}–{}{}; krok šipkami nahoru a dolů",
                number_of(min),
                text_of(max),
                match zero {
                    Some(word) if auto => format!(", nebo 0 ({word})"),
                    Some(word) => format!(" (0 = {word})"),
                    None => String::new(),
                }
            ),
        );
        let steps = |delta: i64| editable.then(|| on_step(delta));
        let value = Arrows::new(value, steps(step), steps(-step));
        row![
            button_for(
                Icon::Minus,
                -step,
                format!("Snížit o {} (nejméně {least_text})", text_of(step)),
                editable && current > least
            ),
            value,
            button_for(
                Icon::Plus,
                step,
                format!("Zvýšit o {} (nejvýš {})", text_of(step), text_of(max)),
                editable && current < max
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
    }

    /// Barva: tečky s barvami vestavěných motivů, vzorek platné barvy a pole pro vlastní.
    fn color_control<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        value: &Value,
    ) -> Element<'a, Message> {
        let key = setting.key;
        let mut colors: Vec<samar_theme::Rgba> = Vec::new();
        // Tečky jen u hlavních barev, u ostatních by stránku zahltily.
        if matches!(
            key,
            "theme.colors.accent" | "theme.colors.fg" | "theme.colors.bg"
        ) {
            for (preset, _) in samar_theme::PRESETS {
                let color = samar_theme::Theme::preset(preset).and_then(|t| theme_color(&t, key));
                if let Some(color) = color.filter(|color| !colors.contains(color)) {
                    colors.push(color);
                }
            }
        }
        let current = value.as_text().trim().parse::<samar_theme::Rgba>().ok();
        let shown = window
            .drafts
            .get(key)
            .cloned()
            .unwrap_or_else(|| value.as_text());
        // Vzorek ukazuje barvu už při psaní. Bez vlastní hodnoty je to barva motivu; jiný vault
        // může mít jiný motiv, tam se neukazuje.
        let sample = shown.trim().parse::<samar_theme::Rgba>().ok().or_else(|| {
            (window.scope == Scope::Vault)
                .then(|| theme_color(self.target_theme(), key))
                .flatten()
        });
        // Barva motivu mezi tečkami se zvýrazní, podruhé vedle nich není.
        let active = current.or(sample);
        let mut dots = row![].spacing(6).align_y(Alignment::Center);
        let (left, right) = neighbours(
            &colors,
            colors.iter().position(|color| active == Some(*color)),
            |color| msg(SettingsMessage::Set(key, Value::Text(color.to_string()))),
        );
        let has_dots = !colors.is_empty();
        let sample = extra_sample(&colors, sample);
        for color in colors {
            let chosen = active == Some(color);
            let dot = button(self.color_dot(color, chosen))
                .padding(0)
                .on_press(msg(SettingsMessage::Set(
                    key,
                    Value::Text(color.to_string()),
                )))
                .style(|_, _| button::Style::default());
            dots = dots.push(self.with_tip(dot, format!("Použít barvu {color}")));
        }
        let size = self.theme.font.size;
        let theme = self.theme.clone();
        let field = text_input("podle motivu", &shown)
            .id(field_id(key))
            .font(self.ui_font.font)
            .size(size)
            .padding([4, 6])
            .width(Length::Fixed(104.0))
            .on_input(move |v| msg(SettingsMessage::Draft(key, v)))
            .on_submit(msg(SettingsMessage::Commit(key)))
            .style(move |_, status| style::field(&theme, status));
        let dots = has_dots.then(|| {
            self.bare_stop(stop_id("dots", key), dots.wrap().vertical_spacing(6.0))
                .on_sides(left, right)
        });
        let field = self.with_tip(
            field,
            "Vlastní barva #rrggbb, s průhledností #rrggbbaa; prázdné = podle motivu".to_owned(),
        );
        row![]
            .push(dots)
            // Místo vzorku je tu vždy: pole za ním by jinak při psaní přišlo o klávesnici.
            .push(match sample {
                Some(color) => self.with_tip(
                    self.color_dot(color, false),
                    format!("Barva, která platí: {color}"),
                ),
                None => Space::new().into(),
            })
            .push(field)
            .spacing(6)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(6.0)
            .into()
    }

    /// Kolečko barvy; vybraná má výrazný obrys.
    fn color_dot<'a>(&self, color: samar_theme::Rgba, chosen: bool) -> Element<'a, Message> {
        let ring = style::color(if chosen {
            self.theme.colors.heading
        } else {
            style::swatch_outline(&self.theme.colors)
        });
        container(Space::new())
            .width(Length::Fixed(18.0))
            .height(Length::Fixed(18.0))
            .style(move |_| container::Style {
                background: Some(style::color(color).into()),
                border: iced::Border {
                    color: ring,
                    width: if chosen { 2.0 } else { 1.0 },
                    radius: 9.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Stránka skupiny modulů: každý modul má kartu, u rozbaleného i s volbami. Vypnutý modul
    /// volby neukazuje, jen když na některou vedl skok (z hledání nebo k neplatné hodnotě).
    fn group_page<'a>(
        &'a self,
        window: &'a SettingsWindow,
        group: ModuleGroup,
        schema: &[Setting],
        wide: bool,
    ) -> Element<'a, Message> {
        let mut page = column![].spacing(14);
        for manifest in self.modules.manifests().filter(|m| m.group == group) {
            let id = manifest.id;
            let on = self.shown_modules().is_enabled(id);
            let mut rows = vec![self.module_row(window, id, wide, false)];
            if self.module_open(window, id, schema) {
                let indent = |option: Element<'a, Message>| -> Element<'a, Message> {
                    container(option)
                        .padding(iced::Padding::ZERO.left(OPTION_INDENT))
                        .into()
                };
                if !on {
                    rows.push(indent(self.module_off_hint()));
                }
                if id == modules::SYNC {
                    rows.push(indent(self.sync_moved_line()));
                }
                if id == modules::CALDAV {
                    rows.push(indent(self.calendar_moved_line()));
                }
                for setting in schema.iter().filter(|s| s.section == id) {
                    let option = self.option_row(window, setting, &window.scope, wide);
                    rows.push(indent(self.veiled(on, option)));
                }
                for block in BLOCKS.iter().filter(|b| b.section == id) {
                    rows.push(indent(
                        self.veiled(on, self.list_editor(window, block, wide)),
                    ));
                }
            }
            page = page.push(self.card_frame(rows, !on));
        }
        page.into()
    }

    /// Jsou v kartě modulu vidět jeho volby? Rozbalené, a u vypnutého jen po skoku na některou.
    pub(super) fn module_open(
        &self,
        window: &SettingsWindow,
        id: &str,
        schema: &[Setting],
    ) -> bool {
        let jumped = || {
            window.focus.is_some_and(|key| {
                schema.iter().any(|s| s.section == id && s.key == key)
                    || BLOCKS.iter().any(|b| b.section == id && b.key == key)
            })
        };
        self.settings_memory.expanded.contains(id)
            && (self.shown_modules().is_enabled(id) || jumped())
    }

    /// Název seznamové volby; klíč pro ruční úpravu config.toml je v bublině jako u voleb.
    pub(super) fn block_name<'a>(&'a self, block: &Block) -> Element<'a, Message> {
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Medium;
        self.with_tip(
            text(block.label)
                .font(font)
                .size(self.theme.font.size)
                .color(style::color(self.theme.colors.heading)),
            format!("Klíč v nastavení: {}", block.key),
        )
    }

    /// Nalezená seznamová volba: upravuje se na svém místě, výsledek na něj vede.
    fn found_block<'a>(&'a self, block: &'static Block) -> Element<'a, Message> {
        let (place, tip) = match self.modules.manifest(block.section) {
            Some(module) => (
                format!("Upravit u modulu {} ›", module.name),
                format!("Otevřít seznam mezi volbami modulu {}", module.name),
            ),
            None => {
                let title = self.section_title(block.section);
                (
                    format!("Upravit v oddílu {title} ›"),
                    format!("Otevřít seznam v oddílu {title}"),
                )
            }
        };
        container(
            column![
                self.block_name(block),
                self.small(block.description.to_owned(), self.theme.colors.muted),
                self.stop_link(
                    stop_id("goto", block.key),
                    &place,
                    true,
                    msg(SettingsMessage::Goto(block.key)),
                    tip,
                ),
            ]
            .spacing(3),
        )
        .padding([12.0, LINE_PAD])
        .into()
    }

    /// Vysvětlení nad volbami vypnutého modulu.
    fn module_off_hint<'a>(&self) -> Element<'a, Message> {
        container(self.small(
            "Zapni modul, aby se volby použily.".to_owned(),
            self.theme.colors.fg,
        ))
        .padding([8.0, LINE_PAD])
        .into()
    }

    /// Volba modulu; u vypnutého (`on` = false) zašedlá. Měnit jde i tak, použije se po zapnutí.
    fn veiled<'a>(&self, on: bool, option: Element<'a, Message>) -> Element<'a, Message> {
        self.veiled_on(self.theme.colors.bg, on, option)
    }

    /// Zašedlý prvek (`on` = false) na ploše barvy `ground`; jiná barva by byla vidět jako obdélník.
    fn veiled_on<'a>(
        &self,
        ground: samar_theme::Rgba,
        on: bool,
        option: Element<'a, Message>,
    ) -> Element<'a, Message> {
        if on {
            return option;
        }
        let veil = Color {
            a: 0.55,
            ..style::color(ground)
        };
        // Závoj jen tlumí barvy, kliky propustí.
        stack![
            option,
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(veil.into()),
                    ..container::Style::default()
                }),
        ]
        .into()
    }

    /// Čtvereček s ikonou skupiny v hlavičce modulu; u vypnutého modulu bez barvy.
    fn module_badge<'a>(
        &self,
        group: ModuleGroup,
        on: bool,
        focused: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let fill = style::color(match (on, focused) {
            (false, _) => c.border,
            // Zvýrazněný řádek má sám barvu výběru.
            (true, true) => c.surface,
            (true, false) => c.selection,
        });
        container(icons::themed_decor(
            group_icon(group),
            self.theme.skin.icons,
            style::color(if on { c.accent } else { c.muted }),
            (BADGE / 2.0).round(),
        ))
        .center_x(Length::Fixed(BADGE))
        .center_y(Length::Fixed(BADGE))
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: iced::Border {
                radius: style::RADIUS_ROW.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into()
    }

    /// Hlavička karty modulu: ikona skupiny, název, jedna věta, šipka (má-li modul volby)
    /// a vypínač. Klik na ni volby rozbalí, ve výsledcích hledání (`found`) otevře modul na jeho
    /// stránce.
    fn module_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        id: &'static str,
        wide: bool,
        found: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let Some(manifest) = self.modules.manifest(id) else {
            return Space::new().into();
        };
        let modules = self.shown_modules();
        let name = manifest.name;
        let on = modules.is_enabled(id);
        // Vypnutý modul volby neukazuje, není tedy co rozbalit.
        let has_settings = on && self.module_has_settings(id);
        let expanded = !found && self.settings_memory.expanded.contains(id);
        let description = plain(manifest.description);
        let (sentence, rest) = first_sentence(&description);
        let mut name_font = self.ui_font.font;
        name_font.weight = iced::font::Weight::Semibold;
        let arrow = (has_settings || found).then(|| {
            icons::decor(
                if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                style::color(c.muted),
                size.round(),
            )
        });
        // Rozbalená karta to píše u položek.
        let alerts = if on && !expanded && id == modules::EXTENSIONS {
            [self.waiting_extensions(), self.broken_extensions()]
        } else {
            [None, None]
        };
        let info = row![
            self.module_badge(manifest.group, on, window.focus == Some(id)),
            column![
                text(name)
                    .font(name_font)
                    .size(size)
                    .color(style::color(if on { c.heading } else { c.muted })),
                self.small(sentence.to_owned(), c.muted),
            ]
            .extend(
                alerts
                    .into_iter()
                    .flatten()
                    .map(|alert| self.small(alert, c.warning))
            )
            .spacing(3)
            .width(Length::Fill),
        ]
        .push(arrow)
        .spacing(BADGE_GAP)
        .align_y(Alignment::Center);
        // Zbytek popisu a závislosti jsou v bublině, řádek zůstane krátký.
        let names = |ids: &[&'static str]| -> String {
            ids.iter()
                .filter_map(|d| self.modules.manifest(d).map(|m| m.name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut details: Vec<String> = Vec::new();
        if !rest.is_empty() {
            details.push(rest.to_owned());
        }
        if !manifest.depends.is_empty() {
            details.push(format!("Závisí na: {}.", names(manifest.depends)));
        }
        let dependents = modules.dependents(id);
        if !dependents.is_empty() {
            details.push(format!("Potřebují ho: {}.", names(&dependents)));
        }
        let action = if found {
            Some(("Otevřít modul", SettingsMessage::Section(id)))
        } else if has_settings {
            let label = if expanded {
                "Sbalit volby modulu"
            } else {
                "Ukázat volby modulu"
            };
            Some((label, SettingsMessage::Expand(id)))
        } else {
            None
        };
        let left: Element<'a, Message> = match action {
            Some((label, message)) => {
                let message = msg(message);
                let pressable = button(info)
                    .padding(0)
                    .width(Length::Fill)
                    .on_press(message.clone())
                    .style(|_, _| button::Style::default());
                details.insert(0, format!("{label} {name}."));
                let header = self.with_tip(pressable, details.join(" "));
                self.bare_stop(stop_id("module", id), header)
                    .on_activate(Some(message))
                    .airy(5.0, 6.0)
                    .into()
            }
            None if details.is_empty() => info.width(Length::Fill).into(),
            None => self.with_tip(info.width(Length::Fill), details.join(" ")),
        };
        let mut line = row![left].spacing(16).align_y(Alignment::Center);
        if !on && wide {
            line = line.push(self.small("Vypnuto – nezobrazuje se a neběží".to_owned(), c.muted));
        }
        let switch = Switch::new(on, self.switch_style(), self.look.short())
            .on_toggle(move |enable| msg(SettingsMessage::Module(id, enable)));
        let tip = format!("{} modul {name}", if on { "Vypnout" } else { "Zapnout" });
        let toggle = Some(msg(SettingsMessage::Module(id, !on)));
        line = line.push(self.stop(stop_id("switch", id), self.with_tip(switch, tip), toggle));
        let origin = self.module_origin(window, id, manifest.default_enabled);
        // Seznam se stejným klíčem jako modul (rozšíření) ukazuje v rozbalené kartě chybu sám.
        let listed = !found
            && BLOCKS.iter().any(|block| block.key == id)
            && self.module_open(window, id, &[]);
        let error = window
            .errors
            .get(id)
            .filter(|_| !listed)
            .map(|error| self.status_text(error, true));
        let item = column![line, origin].push(error).spacing(6);
        self.card_line(item, window.focus == Some(id), 12.0)
    }

    /// Odkud je zapnutí modulu a návrat o vrstvu níž.
    fn module_origin<'a>(
        &'a self,
        window: &'a SettingsWindow,
        id: &'static str,
        default: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let (vault, shared) = self.module_layers(id);
        let shared_view = window.scope == Scope::Global;
        let own = if shared_view { shared } else { vault };
        let origin = origin(own.is_some(), shared.is_some(), shared_view);
        let state = |on: bool| if on { "zapnuto" } else { "vypnuto" };
        let mut reset = None;
        if own.is_some() {
            let (label, below) = match shared.filter(|_| !shared_view) {
                Some(shared) => ("Použít společné", shared),
                None => ("Vrátit výchozí", default),
            };
            reset = Some(self.stop_note(
                stop_id("module-reset", id),
                label,
                msg(SettingsMessage::ModuleReset(id)),
                format!(
                    "Odebrat vlastní nastavení modulu; pak platí: {}",
                    state(below)
                ),
            ));
        }
        let note = vault.filter(|_| shared_view).map(|vault| {
            self.small(
                format!("Otevřený vault má vlastní nastavení: {}", state(vault)),
                c.accent,
            )
        });
        container(self.origin_line(origin, reset, note).wrap())
            .padding(iced::Padding::ZERO.left(BADGE + BADGE_GAP))
            .into()
    }

    /// Výsledky hledání po stránkách: nadpis (odkaz na stránku), pod ním moduly, volby a zkratky,
    /// které jde měnit rovnou, a odkazy na seznamové volby.
    fn search_results<'a>(
        &'a self,
        window: &'a SettingsWindow,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let hits = self.settings_hits(&window.search);
        if hits.is_empty() {
            return column![
                self.label("Nic takového v nastavení není.", c.fg),
                self.stop_link(
                    stop_id("search-clear", ""),
                    "Vymazat hledání",
                    true,
                    msg(SettingsMessage::SearchClear),
                    "Vymazat hledání a vrátit se na oddíl (Esc)".to_owned(),
                ),
            ]
            .spacing(8)
            .into();
        }
        let shortcuts = self.shortcut_state();
        let mut heading_font = self.ui_font.font;
        heading_font.weight = iced::font::Weight::Bold;
        let mut list = column![].spacing(22);
        for group in hits {
            let title = self.section_title(group.page);
            let theme = self.theme.clone();
            let heading = button(
                text(format!("{title} ›"))
                    .font(heading_font)
                    .size(size * 1.15),
            )
            .padding(0)
            .on_press(msg(SettingsMessage::Section(group.page)))
            .style(move |_, status| style::flat_button(&theme, true, status));
            let heading = self.stop_text(
                stop_id("page", group.page),
                self.with_tip(heading, format!("Otevřít oddíl {title}")),
                Some(msg(SettingsMessage::Section(group.page))),
            );
            let mut part = column![heading].spacing(6);
            if group.items.is_empty() {
                part = part.push(self.small(page_sentence(group.page).to_owned(), c.muted));
            } else {
                let rows = group
                    .items
                    .into_iter()
                    .filter_map(|(_, hit)| match hit {
                        Hit::Module(id) => Some(self.module_row(window, id, wide, true)),
                        Hit::Key(action) => self.key_row(window, action, &shortcuts),
                        Hit::Block(block) => Some(self.found_block(block)),
                        Hit::Setting(setting) => Some(self.found_option(window, &setting, wide)),
                    })
                    .collect();
                part = part.push(self.settings_card(None, rows));
            }
            list = list.push(part);
        }
        list.into()
    }

    /// Nalezená volba; u volby modulu je nad ní odkaz, který ji ukáže mezi ostatními.
    fn found_option<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        wide: bool,
    ) -> Element<'a, Message> {
        let option = self.option_row(window, setting, &window.scope, wide);
        let Some(module) = self.modules.manifest(setting.section) else {
            return option;
        };
        let place = self.stop_link(
            stop_id("goto", setting.key),
            &format!("Modul {} ›", module.name),
            false,
            msg(SettingsMessage::Goto(setting.key)),
            format!("Ukázat volbu mezi volbami modulu {}", module.name),
        );
        let on = self.shown_modules().is_enabled(module.id);
        column![container(place).padding(iced::Padding::ZERO.top(8).left(LINE_PAD))]
            .push((!on).then(|| self.module_off_hint()))
            .push(self.veiled(on, option))
            .into()
    }

    /// Živý náhled: ukázková poznámka vykreslená editorem aplikace s aktuálním tématem,
    /// písmem, velikostí, šířkou řádku a režimem.
    fn settings_preview<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let Some(state) = &window.preview else {
            return Space::new().into();
        };
        let colors = self.editor_colors(c.fg, Color::TRANSPARENT);
        let editor = editor_view::editor(state, colors, &self.keymap, |action| {
            msg(SettingsMessage::Preview(action))
        });
        let editor = self.with_line_numbers(state, editor);
        let editor: Element<'a, Message> = match self.line_width {
            Some(width) => container(container(editor).max_width(width))
                .center_x(Length::Fill)
                .into(),
            None => editor,
        };
        let background = style::color(c.bg);
        let border = style::color(c.border);
        let card = container(editor)
            .padding([14, 16])
            .width(Length::Fill)
            .height(Length::Fixed(PREVIEW_HEIGHT))
            .clip(true)
            .style(move |_| container::Style {
                background: Some(background.into()),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: style::RADIUS_TILE.into(),
                },
                ..container::Style::default()
            });
        let width = match self.line_width {
            Some(width) => format!("{width:.0} px"),
            None => "celá šířka".to_owned(),
        };
        let facts = format!(
            "Písmo {} · {:.0} px · šířka řádku: {width}",
            self.theme.font.editor,
            self.editor_size()
        );
        container(
            column![
                self.caption("ŽIVÝ NÁHLED".to_owned()),
                card,
                text(facts)
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
            ]
            .spacing(6),
        )
        .padding(iced::Padding {
            top: 18.0,
            right: PAD_X,
            bottom: 18.0,
            // Vlevo je posuvník stránky.
            left: 12.0,
        })
        .width(Length::Fixed(PREVIEW_WIDTH))
        .height(Length::Fill)
        .into()
    }
}

/// Vzorek vedle teček: jen barva, která mezi nimi ještě není.
pub(super) fn extra_sample(
    dots: &[samar_theme::Rgba],
    sample: Option<samar_theme::Rgba>,
) -> Option<samar_theme::Rgba> {
    sample.filter(|color| !dots.contains(color))
}

/// Hodnota volby slovy, pro štítky a bubliny.
fn shown_value(setting: &Setting, value: &Value) -> String {
    if let (Value::Int(0), Some(word)) = (value, samar_settings::zero_word(setting)) {
        return word.to_owned();
    }
    if let (Value::Int(value), Some(unit)) = (value, samar_settings::display_unit(setting.key)) {
        return unit.text(*value);
    }
    match (value, setting.kind) {
        (Value::Bool(true), _) => "zapnuto".to_owned(),
        (Value::Bool(false), _) => "vypnuto".to_owned(),
        (Value::Text(value), Kind::Choice(choices)) => choices
            .iter()
            .find(|(choice, _)| choice == value)
            .map_or_else(|| value.clone(), |(_, label)| (*label).to_owned()),
        (Value::Text(value), _) if value.is_empty() => "prázdné".to_owned(),
        (value, _) => {
            let text = value.as_text();
            if text.chars().count() > SHOWN_LIMIT {
                text.chars().take(SHOWN_LIMIT).chain(['…']).collect()
            } else {
                text
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_have_no_backticks_and_split_into_sentences() {
        assert_eq!(plain("Blok ` ```map `: mapa"), "Blok map: mapa");
        assert_eq!(plain("Vzorce `$…$` a `$$…$$` se"), "Vzorce $…$ a $$…$$ se");
        for manifest in &samar_core::BUILTIN_MODULES {
            let text = plain(manifest.description);
            assert!(!text.contains('`'), "{text}");
            let (first, rest) = first_sentence(&text);
            assert!(first.ends_with('.') && !first.contains("  "), "{first}");
            assert_eq!(
                text.len(),
                first.len() + if rest.is_empty() { 0 } else { 1 } + rest.len()
            );
        }
        assert_eq!(first_sentence("Jedna. Druhá."), ("Jedna.", "Druhá."));
        assert_eq!(first_sentence("Např. takhle."), ("Např. takhle.", ""));
        assert_eq!(
            first_sentence("Vzor, např. Deník. Druhá."),
            ("Vzor, např. Deník.", "Druhá.")
        );
        assert_eq!(
            first_sentence("Klíč (první. Druhý) a „A. B“ dál. Konec."),
            ("Klíč (první. Druhý) a „A. B“ dál.", "Konec.")
        );
    }

    #[test]
    fn no_shown_description_ends_with_an_abbreviation_or_inside_brackets() {
        let schema = samar_settings::full_schema();
        let touch = schema
            .iter()
            .filter_map(|setting| samar_settings::touch_description(setting.key));
        let modules = samar_core::BUILTIN_MODULES.iter().map(|m| m.description);
        let all = schema.iter().map(|setting| setting.description);
        for description in all.chain(touch).chain(modules) {
            let text = plain(description);
            let (first, _) = first_sentence(&text);
            let body = first.trim_end_matches('.');
            assert!(!ends_with_abbreviation(body), "{first}");
            assert!(!is_enclosed(first), "{first}");
        }
    }

    #[test]
    fn the_dialog_keeps_a_margin_and_small_windows_are_covered_whole() {
        assert_eq!(dialog_size(Size::new(1920.0, 1080.0)), Some(DIALOG_MAX));
        assert_eq!(
            dialog_size(Size::new(1000.0, 700.0)),
            Some(Size::new(952.0, 652.0))
        );
        assert_eq!(dialog_size(Size::new(899.0, 700.0)), None);
        assert_eq!(dialog_size(Size::new(1280.0, 599.0)), None);
    }

    #[test]
    fn steps_follow_the_range() {
        assert_eq!(step_of(0, 8), 1);
        assert_eq!(step_of(8, 40), 1);
        assert_eq!(step_of(0, 3000), 10);
        assert_eq!(step_of(0, 4000), 10);
        assert_eq!(step_of(200, 60_000), 100);
    }
}
