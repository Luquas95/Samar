//! Vykreslení Nastavení (issue #306): levý panel je navigace nastavení, uprostřed nadpis oddílu
//! a řádky voleb vygenerované ze schématu (ADR 0010), vpravo živý náhled ukázkové poznámky.
//!
//! - **Navigace:** stejná řada ikon jako v levém panelu, pole „Hledat v nastavení…“, skupina
//!   Samar (pevné oddíly), skupina Moduly s počtem zapnutých (modul s volbami má položku
//!   s tečkou stavu) a „Všechny moduly…“; dole zvýrazněná ikona Nastavení, která ho zavře.
//! - **Řádek volby:** vlevo název a popis, vpravo ovládací prvek podle typu volby (přepínač,
//!   segmenty, výběr, krokování čísla, barevné tečky, pole). Volba změněná oproti výchozí
//!   hodnotě má „Změněno oproti výchozí hodnotě.“ a „Vrátit výchozí“. V úzkém sloupci jde prvek
//!   pod název, nic se neořízne.
//! - **Živý náhled:** ukázková poznámka v editoru aplikace (`editor_view`), u oddílů Vzhled
//!   a Editor. V úzkém okně zmizí dřív, než by se volby smáčkly.

use iced::widget::{
    Space, button, column, container, keyed_column, mouse_area, pick_list, responsive, row,
    scrollable, stack, text, text_input,
};
use iced::{Alignment, Color, Element, Length, mouse};
use samar_core::settings::{Kind, Setting, Source, Value};

use super::settings::{
    ALL_MODULES, ChoiceItem, PREVIEW_SECTIONS, SAMAR_SECTIONS, Scope, SettingsMessage,
    SettingsWindow, THEME_PREFIX, search_id, settings_body_id,
};
use super::{Area, Message, Samar, keys, modules};
use crate::editor_view;
use crate::icons::{self, Icon};
use crate::motion::{Appear, AppearStyle, Highlight, HighlightStyle};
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

/// Volby, kterých se týká přepínač „tento vault / všechny vaulty“: ne vzhled (`theme.toml`
/// vaultu) a ne volby platné jen globálně.
fn scoped(key: &str) -> bool {
    !key.starts_with(THEME_PREFIX) && !modules::global_only(key)
}

/// Ikona modulu v navigaci (moduly se sekcí v řadě ikon mají stejnou, ostatní obecnou).
fn module_icon(id: &str) -> Icon {
    match id {
        modules::TASKS | modules::TASK_VIEWS => Icon::Tasks,
        modules::CALENDAR | modules::DAILY_NOTES => Icon::Calendar,
        modules::GRAPH => Icon::Graph,
        modules::TEMPLATES => Icon::LayoutTemplate,
        modules::SYNC => Icon::Refresh,
        modules::HISTORY => Icon::History,
        _ => Icon::Modules,
    }
}

impl Samar {
    /// Nastavení přes celé okno: navigace v místě levého panelu, volby a živý náhled.
    pub(crate) fn settings_view<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let body: Element<'a, Message> = if self.mobile.compact() {
            // Telefon: seznam oddílů, nebo volby oddílu s odkazem zpět.
            if window.nav_open {
                self.settings_nav(window)
            } else {
                self.settings_page(window, false)
            }
        } else {
            let ratio = self.left_panel_ratio();
            responsive(move |size| match ratio {
                Some(ratio) => {
                    // Navigace má šířku levého panelu, který zastupuje.
                    let width = (size.width * ratio).clamp(180.0, 420.0);
                    let theme = self.theme.clone();
                    row![
                        container(self.settings_nav(window))
                            .width(Length::Fixed(width))
                            .height(Length::Fill)
                            .style(move |_| style::side_panel(&theme)),
                        self.settings_page(window, false),
                    ]
                    .into()
                }
                None => self.settings_page(window, true),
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

    /// Navigace nastavení: řada ikon, hledání, skupiny Samar a Moduly, dole Nastavení.
    fn settings_nav<'a>(&'a self, window: &'a SettingsWindow) -> Element<'a, Message> {
        let searching = !window.search.trim().is_empty();
        let active = |id: &str| !searching && window.section == id;
        let mut list = column![self.caption("SAMAR".to_owned())].spacing(2);
        for (id, name, icon) in SAMAR_SECTIONS {
            list = list.push(self.nav_item(
                icon,
                name.to_owned(),
                active(id),
                msg(SettingsMessage::Section(id)),
                None,
            ));
        }
        let total = self.modules.manifests().count();
        let on = self
            .modules
            .manifests()
            .filter(|m| self.modules.is_enabled(m.id))
            .count();
        list = list
            .push(Space::new().height(10))
            .push(self.caption(format!("MODULY · {on} Z {total} ZAPNUTO")));
        let mut listed = self.nav_modules();
        // Otevřený modul bez vlastních voleb (z přehledu všech modulů) je v navigaci také.
        if let Some(manifest) = self.modules.manifest(window.section)
            && !listed.iter().any(|(id, _)| *id == manifest.id)
        {
            listed.push((manifest.id, manifest.name));
        }
        for (id, name) in listed {
            let enabled = self.modules.is_enabled(id);
            list = list.push(self.nav_item(
                module_icon(id),
                name.to_owned(),
                active(id),
                msg(SettingsMessage::Section(id)),
                Some(enabled),
            ));
        }
        list = list.push(self.nav_item(
            Icon::Modules,
            "Všechny moduly…".to_owned(),
            active(ALL_MODULES),
            msg(SettingsMessage::Section(ALL_MODULES)),
            None,
        ));
        let theme = self.theme.clone();
        let base = self.theme();
        let list = scrollable(list.padding(iced::Padding::ZERO.right(10)))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status));
        let line = style::color(self.theme.colors.border);
        let bottom = column![
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(line.into()),
                    ..container::Style::default()
                }),
            row![self.icon_cell(
                Icon::Settings,
                true,
                msg(SettingsMessage::Close),
                "Zavřít Nastavení (Esc)".to_owned(),
                None,
            )],
        ]
        .spacing(6);
        let content = column![
            self.section_row_with_beam(),
            container(column![self.settings_search(window), list, bottom].spacing(10))
                .padding([8, 0])
                .height(Length::Fill),
        ];
        container(content)
            .padding(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Položka navigace: ikona, název, u modulu tečka stavu (zapnutý svítí zvýrazněním).
    fn nav_item<'a>(
        &'a self,
        icon: Icon,
        label: String,
        active: bool,
        message: Message,
        module_on: Option<bool>,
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
            text(label.clone())
                .font(self.ui_font.font)
                .size(size)
                .color(style::color(if active { c.heading } else { c.fg })),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Some(on) = module_on {
            content = content.push(self.status_dot(on));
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
            .on_press(message)
            .style(|_, _| button::Style::default());
        match module_on {
            // Tečka sama nic neříká: bublina řekne stav modulu (ADR 0056).
            Some(on) => self.with_tip(
                item,
                format!("{label}: modul {}", if on { "zapnutý" } else { "vypnutý" }),
            ),
            None => self.with_tip(item, format!("Otevřít oddíl {label}")),
        }
    }

    /// Tečka stavu modulu: zapnutý barvou zvýraznění, vypnutý tlumeně.
    fn status_dot<'a>(&self, on: bool) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let fill = style::color(if on { c.accent } else { c.border });
        let glow = if on {
            style::glow(&self.theme, 0.6)
        } else {
            iced::Shadow::default()
        };
        container(Space::new())
            .width(Length::Fixed(7.0))
            .height(Length::Fixed(7.0))
            .style(move |_| container::Style {
                background: Some(fill.into()),
                border: iced::Border {
                    radius: 4.0.into(),
                    ..iced::Border::default()
                },
                shadow: glow,
                ..container::Style::default()
            })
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
            "Hledat volbu podle názvu, popisu nebo klíče; Enter otevře první výsledek".to_owned(),
        )
    }

    /// Volby oddílu (nebo výsledky hledání) a vpravo živý náhled, je-li pro něj místo.
    fn settings_page<'a>(
        &'a self,
        window: &'a SettingsWindow,
        panel_button: bool,
    ) -> Element<'a, Message> {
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
            let wide = (center - 2.0 * PAD_X).min(CENTER_MAX) >= SIDE_BY_SIDE;
            // Nový oddíl má nový stav: obsah začne nahoře a krátce dojede na místo.
            let key = if searching { "" } else { window.section };
            let page = Appear::new(
                self.settings_center(window, wide, panel_button),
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

    /// Sloupec voleb: nadpis, věta o okamžitém projevu, přepínač rozsahu a obsah oddílu.
    fn settings_center<'a>(
        &'a self,
        window: &'a SettingsWindow,
        wide: bool,
        panel_button: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let query = window.search.trim().to_lowercase();
        let section = window.section;
        let schema = self.schema();
        let (title, subtitle) = if !query.is_empty() {
            (
                "Hledání".to_owned(),
                format!(
                    "Volby a moduly, které odpovídají „{}“.",
                    window.search.trim()
                ),
            )
        } else {
            let subtitle = match section {
                "lists" => "Seznamy se upravují jako TOML a ukládají tlačítkem Uložit.",
                "about" => "Verze, licence a umístění souborů nastavení.",
                "appearance" => {
                    "Změny se projeví hned. Nic se neukládá tlačítkem. Téma, písma a barvy patří tomuto vaultu (theme.toml)."
                }
                _ => "Změny se projeví hned. Nic se neukládá tlačítkem.",
            };
            (self.section_title(section), subtitle.to_owned())
        };
        let mut heading_font = self.ui_font.font;
        heading_font.weight = iced::font::Weight::Bold;
        let mut header = row![].spacing(12).align_y(Alignment::Start);
        if panel_button {
            header = header.push(self.icon_cell(
                Icon::PanelLeft,
                false,
                Message::ToggleSidePanel(Area::LeftPanel),
                keys::tip(&self.keymap, "Ukázat panel", "toggle-left-panel"),
                None,
            ));
        }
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
                text(subtitle)
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
            ]
            .spacing(4)
            .width(Length::Fill),
        );
        let shows_scope = if query.is_empty() {
            match section {
                "keys" | "lists" => true,
                "about" | ALL_MODULES => false,
                _ => schema.iter().any(|s| s.section == section && scoped(s.key)),
            }
        } else {
            true
        };
        if shows_scope && self.workspace.is_some() {
            header = header.push(self.scope_switch(window.scope));
        }
        let body: Element<'a, Message> = if !query.is_empty() {
            self.search_results(window, &query, wide)
        } else {
            match section {
                "keys" => self.keys_editor(window),
                "lists" => self.blocks_editor(window),
                "about" => self.about_view(),
                ALL_MODULES => self.all_modules_view(),
                _ if self.modules.manifest(section).is_some() => {
                    self.module_page(window, section, &schema, wide)
                }
                _ => {
                    let mut rows = column![];
                    for setting in schema.iter().filter(|s| s.section == section) {
                        rows = rows.push(self.option_row(window, setting, wide));
                    }
                    rows.into()
                }
            }
        };
        let page = column![header, body]
            .spacing(18)
            .max_width(CENTER_MAX)
            .padding([28.0, PAD_X]);
        let theme = self.theme.clone();
        let base = self.theme();
        scrollable(page)
            .id(settings_body_id())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status))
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

    /// Přepínač „tento vault / všechny vaulty“: kam se zapisují změny (`config.toml` vaultu,
    /// nebo globální).
    fn scope_switch<'a>(&'a self, scope: Scope) -> Element<'a, Message> {
        self.segmented(vec![
            (
                "tento vault".to_owned(),
                scope == Scope::Vault,
                msg(SettingsMessage::Scope(Scope::Vault)),
                Some("Změny platí jen v tomto vaultu (.samar/config.toml ve vaultu)".to_owned()),
            ),
            (
                "všechny vaulty".to_owned(),
                scope == Scope::Global,
                msg(SettingsMessage::Scope(Scope::Global)),
                Some(
                    "Změny platí ve všech vaultech (globální config.toml); vault je může přepsat"
                        .to_owned(),
                ),
            ),
        ])
    }

    /// Řádek volby podle návrhu: vlevo název a popis, vpravo ovládací prvek; u změněné volby
    /// „Změněno oproti výchozí hodnotě.“ a „Vrátit výchozí“. Pod řádkem je linka.
    pub(super) fn option_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        setting: &Setting,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let key = setting.key;
        let (value, source) = self.setting_value(setting);
        let mut name_font = self.ui_font.font;
        name_font.weight = iced::font::Weight::Medium;
        // Klíč volby (pro ruční úpravu config.toml) je v bublině názvu.
        let name = self.with_tip(
            text(setting.label)
                .font(name_font)
                .size(size)
                .color(style::color(c.heading)),
            format!("Klíč v nastavení: {key}"),
        );
        let small = |content: String, color| {
            text(content)
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(color))
        };
        let mut info = column![name, small(setting.description.to_owned(), c.muted)].spacing(3);
        if modules::global_only(key) && !setting.description.contains("globální") {
            info = info.push(small(
                "Platí jen v globálním nastavení (všechny vaulty).".to_owned(),
                c.muted,
            ));
        }
        let (control, below) = self.option_control(window, setting, &value);
        // Značka ovládacího prvku pro kontrolu bublin (`tip_audit`).
        let control: Element<'a, Message> = container(control)
            .id(iced::widget::Id::new(OPTION_CONTROL))
            .into();
        let changed = source != Source::Default;
        let side_by_side = wide && !below;
        let origin = match source {
            Source::Vault if key.starts_with(THEME_PREFIX) => "theme.toml tohoto vaultu",
            Source::Vault => "tento vault",
            _ => "všechny vaulty",
        };
        let reset_link = || {
            self.with_tip(
                self.link_small("Vrátit výchozí", true, msg(SettingsMessage::Reset(key))),
                format!(
                    "Odebrat volbu z nastavení ({origin}); pak platí výchozí hodnota {}",
                    shown_default(setting)
                ),
            )
        };
        // Vedle prvku jako v návrhu; v úzkém sloupci pod popisem, aby se prvek nesmáčkl.
        let reset = (changed && side_by_side).then(reset_link);
        if changed {
            let mut note = row![small("Změněno oproti výchozí hodnotě.".to_owned(), c.muted)]
                .spacing(10)
                .align_y(Alignment::Center);
            if !side_by_side {
                note = note.push(reset_link());
            }
            info = info.push(note.wrap());
        }
        let line: Element<'a, Message> = if side_by_side {
            let mut line = row![info.width(Length::Fill)]
                .spacing(16)
                .align_y(Alignment::Center);
            if let Some(reset) = reset {
                line = line.push(reset);
            }
            line.push(control).into()
        } else {
            column![info, control].spacing(8).into()
        };
        let mut item = column![line].spacing(6);
        if let Some(error) = window.errors.get(key) {
            item = item.push(small(error.clone(), c.error));
        }
        let focused = window.focus == Some(key);
        let fill = style::color(c.selection);
        let accent = style::color(c.accent);
        let separator = style::color(c.border);
        let cell = container(item)
            .width(Length::Fill)
            .padding(if focused { [12.0, 10.0] } else { [12.0, 0.0] })
            .style(move |_| container::Style {
                background: focused.then(|| fill.into()),
                border: iced::Border {
                    color: if focused { accent } else { Color::TRANSPARENT },
                    width: if focused { 1.0 } else { 0.0 },
                    radius: style::RADIUS_ROW.into(),
                },
                ..container::Style::default()
            });
        column![
            cell,
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(separator.into()),
                    ..container::Style::default()
                }),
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
                let switch = crate::motion::Switch::new(on, self.switch_style(), self.look.short())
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
                .font(self.ui_font.font)
                .text_size(size)
                .padding([4, 10]);
                (
                    self.with_tip(list, format!("{label}: {shown} (kliknutím vybrat jinou)")),
                    false,
                )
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
                        "Uložit Enterem; prázdné pole vrátí výchozí".to_owned(),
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
            self.with_tip(field, format!("Rozsah {min}–{max}; potvrdit Enterem")),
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
            .font(self.ui_font.font)
            .size(size)
            .padding([4, 6])
            .width(Length::Fixed(104.0))
            .on_input(move |v| msg(SettingsMessage::Draft(key, v)))
            .on_submit(msg(SettingsMessage::Commit(key)))
            .style(move |_, status| style::field(&theme, status));
        dots.push(self.with_tip(
            field,
            "Vlastní barva #rrggbb, potvrdit Enterem; prázdné = podle tématu".to_owned(),
        ))
        .wrap()
        .vertical_spacing(6.0)
        .into()
    }

    /// Oddíl modulu: přepínač zapnutí s popisem a závislostmi, pak volby modulu.
    fn module_page<'a>(
        &'a self,
        window: &'a SettingsWindow,
        id: &'static str,
        schema: &[Setting],
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let on = self.modules.is_enabled(id);
        let mut page = column![self.module_row(id, false)];
        let own: Vec<&Setting> = schema.iter().filter(|s| s.section == id).collect();
        if !own.is_empty() {
            for setting in own {
                page = page.push(self.option_row(window, setting, wide));
            }
        } else if !on && self.modules.all_settings().any(|s| s.section == id) {
            page = page.push(
                container(self.label("Volby modulu se ukážou po jeho zapnutí.", c.muted))
                    .padding([12, 0]),
            );
        } else {
            page = page
                .push(container(self.label("Modul nemá další volby.", c.muted)).padding([12, 0]));
        }
        page.into()
    }

    /// Řádek modulu: název (v přehledu odkaz na oddíl modulu), popis, závislosti a přepínač.
    fn module_row<'a>(&'a self, id: &'static str, link: bool) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let Some(manifest) = self.modules.manifest(id) else {
            return Space::new().into();
        };
        let on = self.modules.is_enabled(id);
        let mut name_font = self.ui_font.font;
        name_font.weight = iced::font::Weight::Medium;
        let title: Element<'a, Message> = if link {
            let theme = self.theme.clone();
            let name = button(
                text(manifest.name)
                    .font(name_font)
                    .size(size)
                    .color(style::color(c.heading)),
            )
            .padding(0)
            .on_press(msg(SettingsMessage::Section(id)))
            .style(move |_, status| style::flat_button(&theme, false, status));
            self.with_tip(name, format!("Otevřít oddíl modulu {}", manifest.name))
        } else {
            text("Modul zapnutý")
                .font(name_font)
                .size(size)
                .color(style::color(c.heading))
                .into()
        };
        let small = |content: String, color| {
            text(content)
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(color))
        };
        let mut info = column![
            row![title, self.status_dot(on)]
                .spacing(8)
                .align_y(Alignment::Center),
            small(manifest.description.to_owned(), c.muted),
        ]
        .spacing(3);
        let mut details: Vec<String> = Vec::new();
        if !manifest.depends.is_empty() {
            let names: Vec<&str> = manifest
                .depends
                .iter()
                .filter_map(|d| self.modules.manifest(d).map(|m| m.name))
                .collect();
            details.push(format!("Závisí na: {}", names.join(", ")));
        }
        let dependents: Vec<&str> = self
            .modules
            .dependents(id)
            .iter()
            .filter_map(|d| self.modules.manifest(d).map(|m| m.name))
            .collect();
        if !dependents.is_empty() {
            details.push(format!("Potřebují ho: {}", dependents.join(", ")));
        }
        if !link {
            details.push("Zapnutí platí pro tento vault.".to_owned());
        }
        if !details.is_empty() {
            info = info.push(small(details.join(" · "), c.muted));
        }
        let switch = crate::motion::Switch::new(on, self.switch_style(), self.look.short())
            .on_toggle(move |enable| msg(SettingsMessage::Module(id, enable)));
        let switch = self.with_tip(
            switch,
            format!(
                "{} modul {}",
                if on { "Vypnout" } else { "Zapnout" },
                manifest.name
            ),
        );
        let separator = style::color(c.border);
        column![
            container(
                row![info.width(Length::Fill), switch]
                    .spacing(16)
                    .align_y(Alignment::Center)
            )
            .padding([12, 0]),
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(separator.into()),
                    ..container::Style::default()
                }),
        ]
        .into()
    }

    /// Přehled všech modulů s přepínači; název vede na oddíl modulu.
    fn all_modules_view(&self) -> Element<'_, Message> {
        let mut list = column![self.label(
            "Vypnutý modul se neinicializuje: jeho příkazy, panely a bloky zmizí. Vypnutí vypne i moduly, které na něm závisí. Zapnutí platí pro tento vault.",
            self.theme.colors.muted,
        )]
        .spacing(0);
        for manifest in self.modules.manifests() {
            list = list.push(self.module_row(manifest.id, true));
        }
        list.into()
    }

    /// Výsledky hledání: oddíly, volby (s odkazem na jejich oddíl) a moduly.
    fn search_results<'a>(
        &'a self,
        window: &'a SettingsWindow,
        query: &str,
        wide: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let hits = self.settings_hits(query);
        let mut list = column![].spacing(0);
        if hits.is_empty() {
            return self.label("Nic nenalezeno.", c.muted);
        }
        for section in hits.sections {
            let title = self.section_title(section);
            list = list.push(self.with_tip(
                self.link_small(
                    &format!("Oddíl {title} ›"),
                    true,
                    msg(SettingsMessage::Section(section)),
                ),
                format!("Otevřít oddíl {title}"),
            ));
        }
        for setting in &hits.settings {
            let place = self.section_title(setting.section);
            list = list.push(
                container(self.with_tip(
                    self.link_small(
                        &format!("{place} ›"),
                        true,
                        msg(SettingsMessage::Goto(setting.key)),
                    ),
                    format!("Přejít na volbu v oddílu {place}"),
                ))
                .padding(iced::Padding::ZERO.top(10)),
            );
            list = list.push(self.option_row(window, setting, wide));
        }
        if !hits.modules.is_empty() {
            list = list.push(
                container(self.caption(format!("MODULY · {}", hits.modules.len())))
                    .padding(iced::Padding::ZERO.top(16)),
            );
            for id in hits.modules {
                list = list.push(self.module_row(id, true));
            }
        }
        list.into()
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

/// Výchozí hodnota volby pro bublinu „Vrátit výchozí“.
fn shown_default(setting: &Setting) -> String {
    match (&setting.default, setting.kind) {
        (Value::Bool(true), _) => "(zapnuto)".to_owned(),
        (Value::Bool(false), _) => "(vypnuto)".to_owned(),
        (Value::Text(value), Kind::Choice(choices)) => choices
            .iter()
            .find(|(choice, _)| choice == value)
            .map_or_else(|| format!("({value})"), |(_, label)| format!("({label})")),
        (Value::Text(value), _) if value.is_empty() => "(prázdné)".to_owned(),
        (value, _) => format!("({})", value.as_text()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_range() {
        assert_eq!(step_of(0, 8), 1);
        assert_eq!(step_of(8, 40), 1);
        assert_eq!(step_of(0, 3000), 10);
        assert_eq!(step_of(0, 4000), 10);
        assert_eq!(step_of(200, 60_000), 100);
    }
}
