//! Vykreslení Nastavení (issue #306): vlevo navigace, uprostřed nadpis stránky a řádky voleb
//! vygenerované ze schématu (ADR 0010), vpravo živý náhled ukázkové poznámky.
//!
//! - **Navigace:** nahoře „Zpět do poznámek“, pole „Hledat v nastavení…“, oddíly aplikace
//!   a skupiny modulů. Ukazuje se vždy, i když je levý panel aplikace skrytý.
//! - **Hlavička** stojí nad posuvnou částí: název, jedna věta, rozsah („Upravuji: Tento vault |
//!   Všechny vaulty“) a zavření. Kde je možný jen jeden rozsah, je místo přepínače štítek.
//! - **Řádek volby:** vlevo název a popis, vpravo ovládací prvek podle typu volby (přepínač,
//!   segmenty, výběr, krokování čísla, barevné tečky, pole). V úzkém sloupci jde prvek pod název,
//!   nic se neořízne.
//! - **Skupina modulů:** řádek modulu s přepínačem; volby modulu se rozbalí na místě pod ním.
//! - **Živý náhled:** ukázková poznámka v editoru aplikace (`editor_view`), u oddílů Vzhled
//!   a Editor. V úzkém okně zmizí dřív, než by se volby smáčkly.

use iced::widget::{
    Space, button, column, container, keyed_column, mouse_area, pick_list, responsive, row,
    scrollable, stack, text, text_input,
};
use iced::{Alignment, Color, Element, Length, mouse};
use samar_core::ModuleGroup;
use samar_core::settings::{Kind, Setting, Value};

use super::settings::{
    BLOCKS, Block, ChoiceItem, Hit, PREVIEW_SECTIONS, ResetKind, SAMAR_SECTIONS, Scope,
    SettingsMessage, SettingsWindow, THEME_PREFIX, field_id, focus_id, scoped, search_id,
    settings_body_id,
};
use super::{Area, LEFT_RATIO, Message, Samar};
use crate::editor_view;
use crate::icons::{self, Icon};
use crate::motion::{Appear, AppearStyle, Highlight, HighlightStyle, Switch};
use crate::style;

/// Šířka panelu živého náhledu.
pub(super) const PREVIEW_WIDTH: f32 = 300.0;
/// Nejmenší šířka sloupce voleb, při které se vedle něj ještě ukáže náhled.
pub(super) const CENTER_MIN: f32 = 480.0;
/// Nejširší sloupec voleb.
const CENTER_MAX: f32 = 820.0;
/// Vodorovný okraj sloupce voleb.
const PAD_X: f32 = 32.0;
/// Od této šířky obsahu je ovládací prvek vedle názvu volby, jinak pod ním.
const SIDE_BY_SIDE: f32 = 540.0;
/// Od této šířky obsahu je přepínač rozsahu vedle nadpisu stránky, jinak pod ním.
const SCOPE_BESIDE: f32 = 520.0;
/// Nejmenší a největší šířka navigace.
const NAV_WIDTH: (f32, f32) = (240.0, 420.0);
/// Šířka místa pro šipku rozbalení.
const ARROW_CELL: f32 = 24.0;
/// Odsazení voleb modulu: víc než název modulu, ať se volba neplete s dalším modulem.
pub(super) const OPTION_INDENT: f32 = 2.0 * ARROW_CELL;
/// Nejdelší hodnota vypsaná ve štítku volby (počet znaků).
const SHOWN_LIMIT: usize = 60;
/// Výška karty s ukázkovou poznámkou.
const PREVIEW_HEIGHT: f32 = 380.0;
/// Id obalu ovládacího prvku volby: kontrola bublin (`tip_audit`) ověří, že má bublinu.
pub(crate) const OPTION_CONTROL: &str = "samar-option-control";

fn msg(message: SettingsMessage) -> Message {
    Message::Settings(message)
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
        "appearance" => "Téma, písma, barvy a pohyb rozhraní.",
        "editor" => "Jak se poznámky zobrazují a píšou.",
        "files" => "Kam se ukládají poznámky a přílohy a co se indexuje.",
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

/// První věta popisu a zbytek.
fn first_sentence(description: &str) -> (&str, &str) {
    description
        .match_indices(". ")
        .find(|(index, _)| {
            description[index + 2..]
                .chars()
                .next()
                .is_some_and(char::is_uppercase)
        })
        .map_or((description, ""), |(index, _)| {
            (&description[..=index], &description[index + 2..])
        })
}

impl Samar {
    /// Nastavení přes celé okno: navigace v místě levého panelu, volby a živý náhled.
    pub(crate) fn settings_view<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let body: Element<'a, Message> = if self.mobile.compact() {
            // Telefon: seznam oddílů, nebo volby oddílu s odkazem zpět.
            if window.nav_open {
                self.settings_nav(window)
            } else {
                self.settings_page(window)
            }
        } else {
            // Navigace má šířku levého panelu, který zastupuje; při skrytém tu, kterou měl naposledy.
            let ratio = self
                .left_panel_ratio()
                .filter(|_| self.look.panel.is_none())
                .or(self.look.left_ratio)
                .unwrap_or(LEFT_RATIO);
            responsive(move |size| {
                let width = (size.width * ratio).clamp(NAV_WIDTH.0, NAV_WIDTH.1);
                let theme = self.theme.clone();
                row![
                    container(self.settings_nav(window))
                        .width(Length::Fixed(width))
                        .height(Length::Fill)
                        .style(move |_| style::side_panel(&theme)),
                    self.settings_page(window),
                ]
                .into()
            })
            .into()
        };
        let background = style::color(self.theme.colors.bg);
        // Vrstva přes celé okno: kliky ani ukazatel neprojdou k panelům pod ní.
        mouse_area(
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(background.into()),
                    ..container::Style::default()
                }),
        )
        .on_press(Message::Noop)
        .interaction(mouse::Interaction::Idle)
        .into()
    }

    /// Poměr šířky levého panelu, je-li vidět (navigace nastavení má jeho šířku).
    fn left_panel_ratio(&self) -> Option<f32> {
        use iced::widget::pane_grid::{Axis, Node};
        // Podíl šířky okna: po skrytí a znovu ukázání je panel v rozdělení uvnitř stromu.
        fn share(
            node: &Node,
            is_left: &dyn Fn(&iced::widget::pane_grid::Pane) -> bool,
        ) -> Option<f32> {
            match node {
                Node::Pane(pane) => is_left(pane).then_some(1.0),
                Node::Split {
                    axis, ratio, a, b, ..
                } => {
                    let across = *axis == Axis::Vertical;
                    if let Some(part) = share(a, is_left) {
                        Some(if across { ratio * part } else { part })
                    } else {
                        share(b, is_left)
                            .map(|part| if across { (1.0 - ratio) * part } else { part })
                    }
                }
            }
        }
        share(self.panes.layout(), &|pane| {
            self.panes.get(*pane) == Some(&Area::LeftPanel)
        })
    }

    /// Navigace nastavení: zpět do poznámek, hledání, oddíly aplikace a skupiny modulů.
    fn settings_nav<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let searching = !window.search.trim().is_empty();
        let active = |id: &str| !searching && window.section == id;
        let mut list = column![self.caption("APLIKACE".to_owned())].spacing(2);
        for (id, name, icon) in SAMAR_SECTIONS {
            list = list.push(self.nav_item(icon, name, active(id), id, None));
        }
        list = list
            .push(Space::new().height(10))
            .push(self.caption("MODULY".to_owned()));
        for group in self.module_groups() {
            let members = || self.modules.manifests().filter(|m| m.group == group);
            let total = members().count();
            let on = members().filter(|m| self.modules.is_enabled(m.id)).count();
            list = list.push(self.nav_item(
                group_icon(group),
                group.name(),
                active(group.id()),
                group.id(),
                (on < total).then_some((on, total)),
            ));
        }
        let theme = self.theme.clone();
        let base = self.theme();
        let list = scrollable(list.padding(iced::Padding::ZERO.right(10)))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status));
        container(column![self.back_button(), self.settings_search(window), list].spacing(10))
            .padding(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Viditelný odchod z Nastavení přes celou šířku navigace.
    fn back_button(&self) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Medium;
        let theme = self.theme.clone();
        let back = button(
            row![
                text("‹ Zpět do poznámek")
                    .font(font)
                    .size(size)
                    .color(style::color(c.heading)),
                Space::new().width(Length::Fill),
                text("Esc")
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
            ]
            .align_y(Alignment::Center),
        )
        .padding([7, 10])
        .width(Length::Fill)
        .on_press(msg(SettingsMessage::Close))
        .style(move |_, status| {
            let c = &theme.colors;
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(style::color(if hovered { c.selection } else { c.bg }).into()),
                border: iced::Border {
                    color: style::color(c.border),
                    width: 1.0,
                    radius: style::RADIUS_CONTROL.into(),
                },
                ..button::Style::default()
            }
        });
        self.with_tip(
            back,
            "Zavřít nastavení a vrátit se do poznámek (Esc)".to_owned(),
        )
    }

    /// Položka navigace: ikona, název a u skupiny s vypnutými moduly počet zapnutých.
    fn nav_item<'a>(
        &'a self,
        icon: Icon,
        label: &'static str,
        active: bool,
        page: &'static str,
        count: Option<(usize, usize)>,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut content = row![
            icons::themed_decor(
                icon,
                self.theme.skin.icons,
                style::color(if active { c.accent } else { c.muted }),
                size.round(),
            ),
            text(label)
                .font(self.ui_font.font)
                .size(size)
                .color(style::color(if active { c.heading } else { c.fg })),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Some((on, total)) = count {
            content = content.push(self.small(format!("{on}/{total}"), c.muted));
        }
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
        self.with_tip(item, tip)
    }

    /// Drobný text rozhraní (popisy, štítky, poznámky u voleb).
    fn small<'a>(&self, content: String, color: samar_theme::Rgba) -> Element<'a, Message> {
        text(content)
            .font(self.ui_font.font)
            .size(style::small_size(self.theme.font.size))
            .color(style::color(color))
            .into()
    }

    /// Štítek rozsahu, ve kterém věc platí.
    fn scope_badge<'a>(&'a self, scope: Scope) -> Element<'a, Message> {
        let border = style::color(self.theme.colors.border);
        let (label, tip) = match scope {
            Scope::Vault => ("Tento vault", "Platí jen v tomto vaultu"),
            Scope::Global => ("Všechny vaulty", "Platí vždy ve všech vaultech"),
        };
        let badge = container(self.small(label.to_owned(), self.theme.colors.muted))
            .padding([1, 7])
            .style(move |_| container::Style {
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: style::RADIUS_ROW.into(),
                },
                ..container::Style::default()
            });
        self.with_tip(badge, tip.to_owned())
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
            .padding([pad_y.max(4.0), 10.0])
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
        let mut line = row![self.small(error.to_owned(), self.theme.colors.error)].spacing(10);
        if window.drafts.contains_key(key) || window.key_drafts.contains_key(key) {
            line = line.push(self.with_tip(
                self.link_small("Zahodit změnu", true, msg(SettingsMessage::Discard(key))),
                "Vrátit do pole uloženou hodnotu".to_owned(),
            ));
        }
        line.align_y(Alignment::Center).wrap().into()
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

    /// Obsah stránky (nebo výsledky hledání) a vpravo živý náhled, je-li pro něj místo.
    fn settings_page<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let searching = !window.search.trim().is_empty();
        let has_preview =
            !searching && PREVIEW_SECTIONS.contains(&window.section) && window.preview.is_some();
        responsive(move |size| {
            let preview = has_preview && size.width >= CENTER_MIN + PREVIEW_WIDTH;
            let center = if preview {
                size.width - PREVIEW_WIDTH
            } else {
                size.width
            };
            let room = center.min(CENTER_MAX) - 2.0 * PAD_X;
            // Nová stránka krátce dojede na místo; na začátek ji posune `ScrollTarget::Top`.
            let key = if searching { "" } else { window.section };
            let page = Appear::new(
                self.settings_center(window, room),
                AppearStyle {
                    cover: None,
                    slide: 6.0,
                },
                self.look.short(),
            )
            .key(key);
            let mut layout = row![keyed_column([(key, page.into())]).width(Length::Fill)];
            if preview {
                layout = layout.push(self.settings_preview(window));
            }
            layout.height(Length::Fill).into()
        })
        .into()
    }

    /// Hlavička stránky a pod ní posuvný obsah; `room` je šířka obsahu bez okrajů.
    fn settings_center<'a>(
        &'a self,
        window: &'a SettingsWindow,
        room: f32,
    ) -> Element<'a, Message> {
        let searching = !window.search.trim().is_empty();
        let page = window.section;
        let schema = self.schema();
        let wide = room >= SIDE_BY_SIDE;
        let switchable = if searching {
            self.workspace.is_some()
        } else {
            self.has_scope_switch(page, &schema)
        };
        // Bez přepínače jsou na stránce jen věci s pevným rozsahem.
        let scope = if switchable {
            window.scope
        } else {
            Scope::Vault
        };
        let body: Element<'a, Message> = if searching {
            self.search_results(window, scope, wide)
        } else {
            match page {
                "keys" => self.keys_editor(window),
                "about" => self.about_view(),
                _ => match ModuleGroup::from_id(page) {
                    Some(group) => self.group_page(window, group, &schema, scope, wide),
                    None => {
                        let mut rows = column![];
                        for setting in schema.iter().filter(|s| {
                            self.modules.manifest(s.section).is_none()
                                && self.page_of(s.section) == Some(page)
                        }) {
                            rows = rows.push(self.option_row(window, setting, scope, wide));
                        }
                        for block in BLOCKS.iter().filter(|b| b.section == page) {
                            rows = rows.push(self.block_editor(window, block));
                        }
                        rows.into()
                    }
                },
            }
        };
        let theme = self.theme.clone();
        let base = self.theme();
        let header = self.settings_header(window, &schema, switchable, room);
        column![
            container(header)
                .max_width(CENTER_MAX)
                .padding(iced::Padding {
                    top: 28.0,
                    right: PAD_X,
                    bottom: 12.0,
                    left: PAD_X,
                }),
            scrollable(
                container(body)
                    .max_width(CENTER_MAX)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: PAD_X,
                        bottom: 28.0,
                        left: PAD_X,
                    })
            )
            .id(settings_body_id())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status)),
        ]
        .into()
    }

    /// Hlavička: název, jedna věta, rozsah a zavření.
    fn settings_header<'a>(
        &'a self,
        window: &'a SettingsWindow,
        schema: &[Setting],
        switchable: bool,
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
        let mut header = row![].spacing(12).align_y(Alignment::Start);
        if self.mobile.compact() {
            header = header.push(self.with_tip(
                self.link_small("‹ Oddíly", true, msg(SettingsMessage::ShowNav)),
                "Zpět na seznam oddílů Nastavení".to_owned(),
            ));
        }
        header = header.push(
            column![
                text(title)
                    .font(heading_font)
                    .size(size * 1.7)
                    .color(style::color(c.heading)),
                self.small(sentence, c.muted),
            ]
            .spacing(4)
            .width(Length::Fill),
        );
        let group = ModuleGroup::from_id(page);
        let scope: Option<Element<'a, Message>> = if switchable {
            Some(self.scope_switch(window.scope))
        } else if self.workspace.is_none() || !query.is_empty() {
            None
        } else if group.is_some() {
            Some(self.scope_badge(Scope::Vault))
        } else {
            // Stránka jen s volbami pevného rozsahu.
            schema
                .iter()
                .find(|s| self.page_of(s.section) == Some(page))
                .map(|s| {
                    self.scope_badge(if s.key.starts_with(THEME_PREFIX) {
                        Scope::Vault
                    } else {
                        Scope::Global
                    })
                })
        };
        let beside = room >= SCOPE_BESIDE;
        let mut below = None;
        if beside {
            header = header.push(scope);
        } else {
            below = scope;
        }
        if !self.mobile.compact() {
            header = header.push(self.icon_cell(
                Icon::Close,
                false,
                msg(SettingsMessage::Close),
                "Zavřít nastavení (Esc)".to_owned(),
                None,
            ));
        }
        column![header].push(below).spacing(8).into()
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

    /// Přepínač „Upravuji: Tento vault | Všechny vaulty“: kterou vrstvu stránka ukazuje a kam se
    /// zapisují změny (`config.toml` vaultu, nebo globální).
    fn scope_switch<'a>(&'a self, scope: Scope) -> Element<'a, Message> {
        let switch = self.segmented(vec![
            (
                "Tento vault".to_owned(),
                scope == Scope::Vault,
                msg(SettingsMessage::Scope(Scope::Vault)),
                Some("Změny platí jen v tomto vaultu (.samar/config.toml ve vaultu)".to_owned()),
            ),
            (
                "Všechny vaulty".to_owned(),
                scope == Scope::Global,
                msg(SettingsMessage::Scope(Scope::Global)),
                Some(
                    "Změny platí ve všech vaultech (globální config.toml); vault je může přepsat"
                        .to_owned(),
                ),
            ),
        ]);
        row![
            self.small("Upravuji:".to_owned(), self.theme.colors.muted),
            switch
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    /// Řádek volby: vlevo název, popis a odkud hodnota je, vpravo ovládací prvek s hodnotou
    /// rozsahu `scope`. Pod řádkem je linka.
    pub(super) fn option_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        scope: Scope,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let key = setting.key;
        let state = self.option_state(setting, scope);
        let changed = state.value != setting.default;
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
        // Volba s pevným rozsahem to říká u sebe, ať je přepínač nahoře kdekoli.
        if !scoped(key) {
            name = name.push(self.scope_badge(if key.starts_with(THEME_PREFIX) {
                Scope::Vault
            } else {
                Scope::Global
            }));
        }
        let mut info =
            column![name.wrap(), self.small(plain(setting.description), c.muted)].spacing(3);
        if state.inherited {
            info = info.push(self.small("Ze společného nastavení".to_owned(), c.accent));
        }
        if let Some(own) = &state.vault_value {
            info = info.push(self.small(
                format!(
                    "Tento vault má vlastní hodnotu: {}",
                    shown_value(setting, own)
                ),
                c.accent,
            ));
        }
        let (control, below) = self.option_control(window, setting, &state.value);
        // Značka ovládacího prvku pro kontrolu bublin (`tip_audit`).
        let control: Element<'a, Message> = container(control)
            .id(iced::widget::Id::new(OPTION_CONTROL))
            .into();
        let side_by_side = wide && !below;
        let reset_link = state.reset.map(|kind| {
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
            };
            self.with_tip(
                self.link_small(label, true, msg(SettingsMessage::Reset(key))),
                tip,
            )
        });
        // Vedle prvku; v úzkém sloupci pod popisem, aby se prvek nesmáčkl.
        let (beside, under) = if side_by_side {
            (reset_link, None)
        } else {
            (None, reset_link)
        };
        if changed || under.is_some() {
            let mut note = row![].spacing(10).align_y(Alignment::Center);
            if changed {
                note = note.push(self.small("Změněno oproti výchozí hodnotě.".to_owned(), c.muted));
            }
            info = info.push(note.push(under).wrap());
        }
        let line: Element<'a, Message> = if side_by_side {
            row![info.width(Length::Fill)]
                .push(beside)
                .push(control)
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![info, control].spacing(8).into()
        };
        let mut item = column![line].spacing(6);
        if let Some(error) = window.errors.get(key) {
            item = item.push(self.field_error(window, key, error));
        }
        column![
            self.focus_frame(item, window.focus == Some(key), 12.0),
            self.separator(),
        ]
        .into()
    }

    /// Ovládací prvek podle typu volby; `true` = prvek patří pod název (široký výběr tématu).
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
                (
                    self.with_tip(
                        switch,
                        format!("{} volbu „{label}“", if on { "Vypnout" } else { "Zapnout" }),
                    ),
                    false,
                )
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
                (self.segmented(segments), false)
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
                let list = pick_list(items, current, move |item: ChoiceItem| {
                    msg(SettingsMessage::Set(
                        key,
                        Value::Text(item.value.to_owned()),
                    ))
                })
                .on_open(msg(SettingsMessage::Menu(true)))
                .on_close(msg(SettingsMessage::Menu(false)))
                .font(self.ui_font.font)
                .text_size(size)
                .padding([4, 10]);
                let list =
                    self.with_tip(list, format!("{label}: {shown} (kliknutím vybrat jinou)"));
                // Otevřený seznam nejde zavřít zvenku. Po Esc se proto změní počet prvků před
                // ním, seznam dostane nový stav a s ním je zase zavřený.
                let mut slot = row![];
                for _ in 0..window.menu_epoch % 2 {
                    slot = slot.push(Space::new());
                }
                (slot.push(list).into(), false)
            }
            Kind::Int { min, max } => (self.stepper(window, key, value, min, max), false),
            Kind::Text if key.starts_with("theme.colors.") => {
                (self.color_control(window, setting, value), false)
            }
            Kind::Text => {
                let shown = window
                    .drafts
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| value.as_text());
                let theme = self.theme.clone();
                let field = text_input(&setting.default.as_text(), &shown)
                    .id(field_id(key))
                    .secure(crate::secrets::is_masked(key))
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([5, 8])
                    .width(Length::Fixed(240.0))
                    .on_input(move |v| msg(SettingsMessage::Draft(key, v)))
                    .on_submit(msg(SettingsMessage::Commit(key)))
                    .style(move |_, status| style::field(&theme, status));
                (
                    self.with_tip(
                        field,
                        "Uloží se Enterem nebo přechodem jinam; prázdné pole vrátí výchozí"
                            .to_owned(),
                    ),
                    false,
                )
            }
        }
    }

    /// Krokování čísla: − pole +. Pole jde přepsat a potvrdit Enterem.
    fn stepper<'a>(
        &'a self,
        window: &'a SettingsWindow,
        key: &'static str,
        value: &Value,
        min: i64,
        max: i64,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let step = step_of(min, max);
        let shown = window
            .drafts
            .get(key)
            .cloned()
            .unwrap_or_else(|| value.as_text());
        let theme = self.theme.clone();
        let field = text_input("", &shown)
            .id(field_id(key))
            .font(self.ui_font.font)
            .size(size)
            .padding([4, 6])
            .width(Length::Fixed(72.0))
            .align_x(iced::alignment::Horizontal::Center)
            .on_input(move |v| msg(SettingsMessage::Draft(key, v)))
            .on_submit(msg(SettingsMessage::Commit(key)))
            .style(move |_, status| style::field(&theme, status));
        let current = match value {
            Value::Int(value) => *value,
            _ => min,
        };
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
                .on_press_maybe(enabled.then(|| msg(SettingsMessage::Step(key, delta))))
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
        row![
            button_for(
                Icon::Minus,
                -step,
                format!("Snížit o {step} (nejméně {min})"),
                current > min
            ),
            self.with_tip(field, format!("Rozsah {min}–{max}")),
            button_for(
                Icon::Plus,
                step,
                format!("Zvýšit o {step} (nejvýš {max})"),
                current < max
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
    }

    /// Barevné tečky (barvy dané role ve vestavěných tématech) a pole pro vlastní #rrggbb.
    fn color_control<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        value: &Value,
    ) -> Element<'a, Message> {
        let key = setting.key;
        let role = key.rsplit('.').next().unwrap_or_default();
        let mut colors: Vec<samar_theme::Rgba> = Vec::new();
        for (preset, _) in samar_theme::PRESETS {
            let Some(palette) = samar_theme::preset_colors(preset) else {
                continue;
            };
            let color = match role {
                "accent" => palette.accent,
                "fg" => palette.fg,
                "bg" => palette.bg,
                _ => continue,
            };
            if !colors.contains(&color) {
                colors.push(color);
            }
        }
        let current = value.as_text().trim().parse::<samar_theme::Rgba>().ok();
        let mut dots = row![].spacing(6).align_y(Alignment::Center);
        for color in colors {
            let chosen = current == Some(color);
            let ring = style::color(if chosen {
                self.theme.colors.heading
            } else {
                self.theme.colors.border
            });
            let face = container(Space::new())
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
                });
            let dot = button(face)
                .padding(0)
                .on_press(msg(SettingsMessage::Set(
                    key,
                    Value::Text(color.to_string()),
                )))
                .style(|_, _| button::Style::default());
            dots = dots.push(self.with_tip(dot, format!("Použít barvu {color}")));
        }
        let size = self.theme.font.size;
        let shown = window
            .drafts
            .get(key)
            .cloned()
            .unwrap_or_else(|| value.as_text());
        let theme = self.theme.clone();
        let field = text_input("podle tématu", &shown)
            .id(field_id(key))
            .font(self.ui_font.font)
            .size(size)
            .padding([4, 6])
            .width(Length::Fixed(104.0))
            .on_input(move |v| msg(SettingsMessage::Draft(key, v)))
            .on_submit(msg(SettingsMessage::Commit(key)))
            .style(move |_, status| style::field(&theme, status));
        dots.push(self.with_tip(
            field,
            "Vlastní barva #rrggbb; prázdné = podle tématu".to_owned(),
        ))
        .wrap()
        .vertical_spacing(6.0)
        .into()
    }

    /// Stránka skupiny modulů: řádek každého modulu a pod rozbaleným jeho volby.
    fn group_page<'a>(
        &'a self,
        window: &'a SettingsWindow,
        group: ModuleGroup,
        schema: &[Setting],
        scope: Scope,
        wide: bool,
    ) -> Element<'a, Message> {
        let mut page = column![];
        for manifest in self.modules.manifests().filter(|m| m.group == group) {
            page = page.push(self.module_row(window, manifest.id, scope, false));
            if !self.settings_memory.expanded.contains(manifest.id) {
                continue;
            }
            let mut options = column![];
            for setting in schema.iter().filter(|s| s.section == manifest.id) {
                options = options.push(self.option_row(window, setting, scope, wide));
            }
            for block in BLOCKS.iter().filter(|b| b.section == manifest.id) {
                options = options.push(self.block_editor(window, block));
            }
            page = page.push(
                container(self.module_options(manifest.id, options.into()))
                    .padding(iced::Padding::ZERO.left(OPTION_INDENT)),
            );
        }
        page.into()
    }

    /// Seznamová volba: název, popis s ukázkou, víceřádkové pole s TOML a jeho uložení.
    fn block_editor<'a>(
        &'a self,
        window: &'a SettingsWindow,
        block: &'static Block,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let key = block.key;
        let Some(content) = self.settings_blocks.get(key) else {
            return Space::new().into();
        };
        let editor = iced::widget::text_editor(content)
            .font(iced::Font::MONOSPACE)
            .size(size)
            .height(Length::Fixed(110.0))
            .on_action(move |action| msg(SettingsMessage::BlockEdit(key, action)));
        let mut item = column![
            self.block_name(block),
            self.small(block.description.to_owned(), c.muted),
            self.small(
                "Upravuje se jako TOML a uloží se až tlačítkem Uložit; to zápis zkontroluje, chybnou položku nahlásí a vynechá.".to_owned(),
                c.muted,
            ),
            editor,
            self.with_tip(
                self.link_small("Uložit", true, msg(SettingsMessage::BlockSave(key))),
                format!("Zkontrolovat a uložit seznam {key}"),
            ),
        ]
        .spacing(4);
        if let Some(error) = window.errors.get(key) {
            item = item.push(self.label(error.clone(), c.error));
        }
        column![
            self.focus_frame(item, window.focus == Some(key), 12.0),
            self.separator(),
        ]
        .into()
    }

    /// Název seznamové volby; klíč pro ruční úpravu config.toml je v bublině jako u voleb.
    fn block_name<'a>(&'a self, block: &Block) -> Element<'a, Message> {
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
        column![
            container(
                column![
                    self.block_name(block),
                    self.small(block.description.to_owned(), self.theme.colors.muted),
                    self.with_tip(
                        self.link_small(&place, true, msg(SettingsMessage::Goto(block.key))),
                        tip,
                    ),
                ]
                .spacing(3)
            )
            .padding([12, 0]),
            self.separator(),
        ]
        .into()
    }

    /// Volby modulu; u vypnutého zašedlé s vysvětlením. Měnit jdou i tak, použijí se po zapnutí.
    fn module_options<'a>(
        &'a self,
        id: &str,
        options: Element<'a, Message>,
    ) -> Element<'a, Message> {
        if self.modules.is_enabled(id) {
            return options;
        }
        let veil = Color {
            a: 0.55,
            ..style::color(self.theme.colors.bg)
        };
        column![
            container(self.small(
                "Zapni modul, aby se volby použily.".to_owned(),
                self.theme.colors.fg
            ))
            .padding(iced::Padding::ZERO.top(10)),
            // Závoj jen tlumí barvy, kliky propustí.
            stack![
                options,
                container(Space::new())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(veil.into()),
                        ..container::Style::default()
                    }),
            ],
        ]
        .into()
    }

    /// Řádek modulu: šipka (má-li modul volby), název, jedna věta a přepínač. Klik na název volby
    /// rozbalí, ve výsledcích hledání (`found`) otevře modul na jeho stránce.
    fn module_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        id: &'static str,
        scope: Scope,
        found: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let Some(manifest) = self.modules.manifest(id) else {
            return Space::new().into();
        };
        let name = manifest.name;
        let on = self.modules.is_enabled(id);
        let has_settings = self.module_has_settings(id);
        let expanded = !found && self.settings_memory.expanded.contains(id);
        let description = plain(manifest.description);
        let (sentence, rest) = first_sentence(&description);
        let mut name_font = self.ui_font.font;
        name_font.weight = iced::font::Weight::Medium;
        let arrow: Element<'a, Message> = if has_settings || found {
            icons::decor(
                if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                style::color(c.muted),
                size.round(),
            )
        } else {
            Space::new().into()
        };
        let info = row![
            container(arrow)
                .width(Length::Fixed(ARROW_CELL))
                .padding(iced::Padding::ZERO.top(2)),
            column![
                text(name)
                    .font(name_font)
                    .size(size)
                    .color(style::color(c.heading)),
                self.small(sentence.to_owned(), c.muted),
            ]
            .spacing(3)
            .width(Length::Fill),
        ];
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
        let dependents = self.modules.dependents(id);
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
                let pressable = button(info)
                    .padding(0)
                    .width(Length::Fill)
                    .on_press(msg(message))
                    .style(|_, _| button::Style::default());
                details.insert(0, format!("{label} {name}."));
                self.with_tip(pressable, details.join(" "))
            }
            None if details.is_empty() => info.width(Length::Fill).into(),
            None => self.with_tip(info.width(Length::Fill), details.join(" ")),
        };
        let mut line = row![left].spacing(16).align_y(Alignment::Center);
        // Zapnutí se zapisuje jen do vaultu: v pohledu „Všechny vaulty“ měnit nejde.
        let shared_view = scope == Scope::Global;
        let mut look = self.switch_style();
        if shared_view {
            line = line.push(self.scope_badge(Scope::Vault));
            look.track_on.a *= 0.4;
            look.glow = None;
        }
        let mut switch = Switch::new(on, look, self.look.short());
        if !shared_view {
            switch = switch.on_toggle(move |enable| msg(SettingsMessage::Module(id, enable)));
        }
        let tip = if shared_view {
            "Moduly se zapínají pro každý vault zvlášť; přepni nahoře na „Tento vault“".to_owned()
        } else {
            format!("{} modul {name}", if on { "Vypnout" } else { "Zapnout" })
        };
        line = line.push(self.with_tip(switch, tip));
        column![
            self.focus_frame(line, window.focus == Some(id), 12.0),
            self.separator()
        ]
        .into()
    }

    /// Výsledky hledání po stránkách: nadpis (odkaz na stránku), pod ním moduly, volby a zkratky,
    /// které jde měnit rovnou, a odkazy na seznamové volby.
    fn search_results<'a>(
        &'a self,
        window: &'a SettingsWindow,
        scope: Scope,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let hits = self.settings_hits(&window.search);
        if hits.is_empty() {
            return column![
                self.label("Nic takového v nastavení není.", c.fg),
                self.with_tip(
                    self.link_small("Vymazat hledání", true, msg(SettingsMessage::SearchClear)),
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
            let mut rows = column![self.with_tip(heading, format!("Otevřít oddíl {title}"))];
            if group.items.is_empty() {
                rows = rows.push(self.small(page_sentence(group.page).to_owned(), c.muted));
            }
            for (_, hit) in group.items {
                rows = rows.push(match hit {
                    Hit::Module(id) => self.module_row(window, id, scope, true),
                    Hit::Key(action) => container(self.key_row(window, action, &shortcuts))
                        .padding([4, 0])
                        .into(),
                    Hit::Block(block) => self.found_block(block),
                    Hit::Setting(setting) => self.found_option(window, &setting, scope, wide),
                });
            }
            list = list.push(rows);
        }
        list.into()
    }

    /// Nalezená volba; u volby modulu je nad ní odkaz, který ji ukáže mezi ostatními.
    fn found_option<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        scope: Scope,
        wide: bool,
    ) -> Element<'a, Message> {
        let option = self.option_row(window, setting, scope, wide);
        let Some(module) = self.modules.manifest(setting.section) else {
            return option;
        };
        let place = self.with_tip(
            self.link_small(
                &format!("Modul {} ›", module.name),
                false,
                msg(SettingsMessage::Goto(setting.key)),
            ),
            format!("Ukázat volbu mezi volbami modulu {}", module.name),
        );
        column![
            container(place).padding(iced::Padding::ZERO.top(8)),
            self.module_options(module.id, option),
        ]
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
        let theme = self.theme.clone();
        container(
            column![
                self.caption("ŽIVÝ NÁHLED".to_owned()),
                card,
                text(facts)
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
            ]
            .spacing(10),
        )
        .padding([28, 18])
        .width(Length::Fixed(PREVIEW_WIDTH))
        .height(Length::Fill)
        .style(move |_| style::side_panel(&theme))
        .into()
    }
}

/// Hodnota volby slovy, pro štítky a bubliny.
fn shown_value(setting: &Setting, value: &Value) -> String {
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
