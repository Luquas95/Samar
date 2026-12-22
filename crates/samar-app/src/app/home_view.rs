//! Vykreslení plochy Domů (ADR 0058): hlavička s datem a souhrnem, mřížka 12 sloupců
//! s dlaždicemi widgetů, v režimu úprav pruh nahoře, čárkované dlaždice s úchyty a vpravo
//! nabídka „Přidat widget“, která mřížku zúží. V úzkém okně jsou widgety pod sebou.
//!
//! Obsah widgetů kreslí existující kód: úryvky jako náhled odkazu (`display_lines`), kalendář
//! z pravého panelu, plátno grafu, dotazy na úkoly (`samar_query`), diagramy mermaid.

use chrono::{Datelike, Days, NaiveDate};
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::widget::{
    Space, button, checkbox, column, container, mouse_area, pick_list, pin, responsive, row,
    scrollable, stack, text, text_editor, text_input,
};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Size, mouse};
use samar_core::Period;
use samar_core::dashboard::{self, KINDS, KindInfo, Widget, WidgetKind};
use samar_theme::ArtSlot;

use super::daily::DailyMessage;
use super::home::{Corner, Grab, HomeMessage, catalog_id, note_path, task_filter};
use super::{Message, Samar, keys};
use crate::art::{Fit, Placed};
use crate::editor_view::{display_lines, drop_leading_title};
use crate::icons::{self, Icon};
use crate::motion::{Appear, AppearStyle};
use crate::style;

/// Výška řádku mřížky a mezera mezi buňkami.
pub(crate) const ROW: f32 = 72.0;
pub(crate) const GAP: f32 = 16.0;
/// Okraj plochy.
const PAD: f32 = 24.0;
/// Šířka nabídky „Přidat widget“.
const CATALOG_WIDTH: f32 = 300.0;
/// Užší mřížka skládá widgety pod sebe (telefon, úzké okno).
pub(crate) const STACK_BELOW: f32 = 720.0;
/// V režimu úprav nabídka vpravo mřížku zúží; pod sebe se skládá až u užší plochy a mezery
/// jsou menší, ať se do okna vejde celá mřížka.
const EDIT_STACK_BELOW: f32 = 520.0;
const EDIT_GAP: f32 = 10.0;
/// Výška hlavičky plochy (datum, souhrn) včetně mezery pod ní.
const HEADER: f32 = 84.0;

const DAYS: [&str; 7] = [
    "Pondělí",
    "Úterý",
    "Středa",
    "Čtvrtek",
    "Pátek",
    "Sobota",
    "Neděle",
];
const MONTHS: [&str; 12] = [
    "ledna",
    "února",
    "března",
    "dubna",
    "května",
    "června",
    "července",
    "srpna",
    "září",
    "října",
    "listopadu",
    "prosince",
];

fn msg(message: HomeMessage) -> Message {
    Message::Home(message)
}

/// „Pondělí 21. prosince“.
pub(crate) fn long_date(date: NaiveDate) -> String {
    let day = DAYS[date.weekday().num_days_from_monday() as usize % 7];
    let month = MONTHS[(date.month0() as usize) % 12];
    format!("{day} {}. {month}", date.day())
}

/// Ikona druhu widgetu.
fn kind_icon(kind: Option<WidgetKind>) -> Icon {
    match kind {
        Some(WidgetKind::DailyNote | WidgetKind::Calendar) => Icon::Calendar,
        Some(WidgetKind::Tasks) => Icon::Tasks,
        Some(WidgetKind::Recent) => Icon::History,
        Some(WidgetKind::Graph) => Icon::Graph,
        Some(WidgetKind::Note) => Icon::Note,
        Some(WidgetKind::Block) => Icon::Code,
        Some(WidgetKind::Search) => Icon::Search,
        Some(WidgetKind::QuickNote) => Icon::Zap,
        None => Icon::Info,
    }
}

/// Název poznámky z cesty (bez složky a `.md`).
fn note_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// Složka poznámky (nebo „vault“ v kořeni).
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("vault", |(folder, _)| {
        folder.rsplit('/').next().unwrap_or(folder)
    })
}

/// Čas úpravy jako v návrhu: „dnes 14:02“, „včera“, „18. 12.“.
fn when(mtime_ns: i64, today: NaiveDate) -> String {
    use chrono::TimeZone;
    let time = chrono::Local.timestamp_nanos(mtime_ns);
    let date = time.date_naive();
    if date == today {
        format!("dnes {}", time.format("%H:%M"))
    } else if Some(date) == today.checked_sub_days(Days::new(1)) {
        "včera".to_owned()
    } else {
        format!("{}. {}.", date.day(), date.month())
    }
}

/// Termín úkolu slovy: „dnes“, „zítra“, jinak datum.
fn due_label(task: &samar_index::IndexedTask, today: NaiveDate) -> Option<String> {
    let date = task.due.as_deref().or(task.scheduled.as_deref())?;
    let parsed = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some(if parsed == today {
        "dnes".to_owned()
    } else if parsed < today {
        format!("po termínu {}. {}.", parsed.day(), parsed.month())
    } else if Some(parsed) == today.checked_add_days(Days::new(1)) {
        "zítra".to_owned()
    } else {
        format!("{}. {}.", parsed.day(), parsed.month())
    })
}

/// Čárkovaný rámeček dlaždice v režimu úprav.
struct Dashed {
    color: Color,
    width: f32,
    dash: bool,
}

impl canvas::Program<Message> for Dashed {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let inset = self.width / 2.0;
        let path = Path::rounded_rectangle(
            Point::new(inset, inset),
            Size::new(bounds.width - self.width, bounds.height - self.width),
            style::RADIUS_TILE.into(),
        );
        let segments: &[f32] = if self.dash { &[6.0, 4.0] } else { &[] };
        frame.stroke(
            &path,
            Stroke {
                width: self.width,
                line_dash: LineDash {
                    segments,
                    offset: 0,
                },
                ..Stroke::default().with_color(self.color)
            },
        );
        vec![frame.into_geometry()]
    }
}

/// Plocha ve vybraném pruhu (`pick_list`): soubor a název.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BoardChoice {
    file: String,
    name: String,
}

impl std::fmt::Display for BoardChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Plocha: {}", self.name)
    }
}

impl Samar {
    /// Plocha Domů v editoru. `no_tabs` = skupina bez tabů, kterou plocha zastupuje.
    pub(crate) fn home_view(&self, no_tabs: bool) -> Element<'_, Message> {
        let _ = no_tabs;
        if self.workspace.is_none() {
            return Space::new().into();
        }
        if !self.home.editing {
            return responsive(move |size| self.home_main(size)).into();
        }
        responsive(move |size| {
            column![
                self.home_edit_bar(size.width),
                row![
                    responsive(move |size| self.home_main(size)),
                    self.home_catalog()
                ]
                .height(Length::Fill),
            ]
            .into()
        })
        .into()
    }

    /// Hlavička a mřížka; vejde-li se všechno, pod mřížkou zbude místo pro ilustraci tématu.
    fn home_main(&self, size: Size) -> Element<'_, Message> {
        let width = (size.width - 2.0 * PAD).max(200.0);
        let stacked = width
            < if self.home.editing {
                EDIT_STACK_BELOW
            } else {
                STACK_BELOW
            };
        let board = self.home.shown();
        let grid_height = self.grid_height(board, width, stacked);
        let header = self.home_header(stacked);
        let grid = self.home_grid(width, stacked);
        let content = column![header, grid].spacing(16).padding(iced::Padding {
            top: PAD,
            left: PAD,
            right: PAD,
            bottom: PAD,
        });
        let horizon = (!self.home.editing)
            .then(|| {
                self.placed(
                    ArtSlot::HomeHorizon,
                    Fit::Width { max: 1584.0 },
                    iced::alignment::Horizontal::Center,
                )
            })
            .flatten();
        let saucer = board
            .widgets
            .is_empty()
            .then(|| {
                self.placed(
                    ArtSlot::EmptyHome,
                    Fit::Natural(1.0),
                    iced::alignment::Horizontal::Center,
                )
            })
            .flatten();
        let needed = HEADER + grid_height + 2.0 * PAD;
        // Ilustrace jen ve volném místě pod mřížkou, nikdy přes dlaždice; jinak se roluje.
        if needed <= size.height && (horizon.is_some() || saucer.is_some()) {
            return column![content, self.spare_art(saucer, horizon)].into();
        }
        let theme = self.theme.clone();
        let base = self.theme();
        scrollable(content)
            .id(home_scroll_id())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status))
            .into()
    }

    /// Mezera mezi buňkami mřížky.
    fn grid_gap(&self, width: f32) -> f32 {
        if self.home.editing || width < 900.0 {
            EDIT_GAP
        } else {
            GAP
        }
    }

    /// Výška mřížky v bodech (pod sebou součet dlaždic, v režimu úprav s řádkem pro nové).
    fn grid_height(&self, board: &dashboard::Dashboard, width: f32, stacked: bool) -> f32 {
        let gap = self.grid_gap(width);
        let rows = |n: u16| f32::from(n) * ROW + f32::from(n.saturating_sub(1)) * gap;
        if stacked {
            board
                .widgets
                .iter()
                .map(|w| rows(w.rect.h.min(5)) + gap)
                .sum::<f32>()
        } else {
            let extra = u16::from(self.home.editing);
            rows(board.rows() + extra).max(ROW)
        }
    }

    /// Velké datum, souhrn a vpravo hledání, „Upravit plochu“ a „Nová poznámka“.
    fn home_header(&self, stacked: bool) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Bold;
        let today = chrono::Local::now().date_naive();
        let title_size = size * 1.75;
        let title = text(long_date(today))
            .font(bold)
            .size(title_size)
            .color(style::color(c.heading));
        // Talíř u nadpisu je vysoký jako řádek nadpisu, řádek se kvůli němu nezvětší (UFO).
        let line = (title_size * 1.3).floor();
        // Vznášející se talíř je o rozkmit menší, aby se i s ním vešel do řádku.
        let float = self.art_float(ArtSlot::HomeBadge);
        let swing = if float.is_some() {
            2.0 * crate::art::FLOAT_AMPLITUDE
        } else {
            0.0
        };
        let badge = self.art(ArtSlot::HomeBadge).map(|art| Placed {
            fit: Fit::Natural((line - swing) / art.natural_height()),
            art,
            align: iced::alignment::Horizontal::Left,
            float,
        });
        let title: Element<'_, Message> = match badge {
            Some(badge) => row![
                title,
                container(self.spare_art(Some(badge), None))
                    .padding(iced::Padding::ZERO.left(16))
                    .width(Length::Fixed(line * 2.5))
                    .height(Length::Fixed(line)),
            ]
            .align_y(Alignment::Center)
            .into(),
            None => title.into(),
        };
        let heading = column![
            title,
            text(self.home_summary())
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(c.muted)),
        ]
        .spacing(2);
        let search = self.with_tip(
            self.search_launcher("Hledat…", Length::Fixed(220.0)),
            keys::tip(&self.keymap, "Hledat v poznámkách", "search"),
        );
        let edit = self.with_tip(
            self.home_button(
                Icon::LayoutGrid,
                "Upravit plochu",
                false,
                msg(HomeMessage::Edit(true)),
            ),
            "Přesunout, přidat nebo odebrat widgety plochy".to_owned(),
        );
        let new_note = keys::message("new-note").map(|message| {
            self.with_tip(
                self.home_button(Icon::Plus, "Nová poznámka", true, message),
                keys::tip(&self.keymap, "Nová poznámka", "new-note"),
            )
        });
        let mut actions = row![search].spacing(8).align_y(Alignment::Center);
        if !self.home.editing {
            actions = actions.push(edit);
        }
        actions = actions.push(new_note);
        if stacked {
            column![heading, actions.wrap().vertical_spacing(8.0)]
                .spacing(12)
                .into()
        } else {
            row![heading.width(Length::Fill), actions]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        }
    }

    /// Pole „Hledat…“ na ploše: kliknutí otevře hledání v poznámkách (paleta s fulltextem),
    /// psaní začne tam. Vlastní text pole nemá, aby se znaky nerozdělily mezi dvě pole.
    fn search_launcher<'a>(&self, placeholder: &str, width: Length) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let face = row![
            icons::glyph(Icon::Search, style::color(c.muted), size.round()),
            text(placeholder.to_owned())
                .font(self.ui_font.font)
                .size(size)
                .color(style::color(c.muted))
                .wrapping(text::Wrapping::None),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let theme = self.theme.clone();
        button(face)
            .padding([6, 9])
            .width(width)
            .on_press(Message::OpenOverlay(super::palette::OverlayKind::Search))
            .style(move |_, status| {
                let c = &theme.colors;
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(style::color(c.bg).into()),
                    text_color: style::color(c.muted),
                    border: iced::Border {
                        color: style::color(if hovered { c.accent } else { c.border }),
                        width: 1.0,
                        radius: style::RADIUS_CONTROL.into(),
                    },
                    shadow: iced::Shadow::default(),
                    snap: true,
                }
            })
            .into()
    }

    /// Tlačítko s ikonou a popiskem; `primary` je plné barvy zvýraznění.
    fn home_button<'a>(
        &self,
        icon: Icon,
        label: &str,
        primary: bool,
        message: Message,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let fg = style::color(if primary { c.on_accent } else { c.fg });
        let face = row![
            icons::glyph(icon, fg, (size * 0.95).round()),
            text(label.to_owned())
                .font(self.ui_font.font)
                .size(size - 1.0)
                .color(fg),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let theme = self.theme.clone();
        button(face)
            .padding([6, 12])
            .on_press(message)
            .style(move |_, status| {
                let c = &theme.colors;
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let background = if primary {
                    let accent = style::color(c.accent);
                    if hovered {
                        Color { a: 0.85, ..accent }
                    } else {
                        accent
                    }
                } else if hovered {
                    style::color(c.selection)
                } else {
                    style::color(c.surface)
                };
                button::Style {
                    background: Some(background.into()),
                    text_color: fg,
                    border: iced::Border {
                        color: style::color(if primary { c.accent } else { c.border }),
                        width: 1.0,
                        radius: style::RADIUS_CONTROL.into(),
                    },
                    shadow: if primary {
                        style::glow(&theme, 0.8)
                    } else {
                        iced::Shadow::default()
                    },
                    snap: true,
                }
            })
            .into()
    }

    /// Malé tlačítko s ikonou (ozubené kolo, křížek) s bublinou.
    fn icon_button<'a>(&'a self, icon: Icon, tip: &str, message: Message) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let size = self.theme.font.size;
        let pressable = button(icons::glyph(
            icon,
            style::color(self.theme.colors.muted),
            (size * 0.95).round(),
        ))
        .padding(3)
        .on_press(message)
        .style(move |_, status| {
            let mut style = style::flat_button(&theme, false, status);
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                style.background = Some(style::color(theme.colors.selection).into());
                style.border.radius = style::RADIUS_ROW.into();
            }
            style
        });
        self.with_tip(pressable, tip.to_owned())
    }

    /// Pruh režimu úprav: vysvětlení, výběr plochy, „Vrátit výchozí“ a „Hotovo“.
    /// `width` = šířka plochy; v užší se ovládací prvky přesunou pod vysvětlení.
    fn home_edit_bar(&self, width: f32) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Bold;
        let name = self.home.dashboard.name.clone();
        let boards: Vec<BoardChoice> = self
            .home
            .boards
            .iter()
            .map(|(file, name)| BoardChoice {
                file: file.clone(),
                name: name.clone(),
            })
            .collect();
        let current = boards.iter().find(|b| b.file == self.home.board).cloned();
        let theme = self.theme.clone();
        let picker = pick_list(boards, current, |choice: BoardChoice| {
            msg(HomeMessage::Board(choice.file))
        })
        .font(self.ui_font.font)
        .text_size(size - 1.0)
        .padding([5, 10])
        .style(move |_, status| {
            let c = &theme.colors;
            let hovered = matches!(
                status,
                pick_list::Status::Hovered | pick_list::Status::Opened { .. }
            );
            pick_list::Style {
                text_color: style::color(c.fg),
                placeholder_color: style::color(c.muted),
                handle_color: style::color(c.muted),
                background: style::color(c.surface).into(),
                border: iced::Border {
                    color: style::color(if hovered { c.accent } else { c.border }),
                    width: 1.0,
                    radius: style::RADIUS_CONTROL.into(),
                },
            }
        });
        let intro = row![
            icons::decor(Icon::LayoutGrid, style::color(c.accent), size.round()),
            text(format!("Upravujete plochu {name}."))
                .font(bold)
                .size(size)
                .color(style::color(c.heading)),
            text("Za hlavičku přesunete, za roh změníte velikost. Mřížka má 12 sloupců.")
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(c.muted))
                .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let controls = row![
            self.with_tip(picker, "Která plocha se upravuje a ukazuje".to_owned()),
            self.with_tip(
                self.home_button(Icon::Plus, "Nová plocha", false, msg(HomeMessage::NewBoard)),
                "Založit další plochu (.samar/dashboards/ ve vaultu)".to_owned(),
            ),
            self.with_tip(
                self.home_button(Icon::Undo, "Vrátit výchozí", false, msg(HomeMessage::Reset)),
                "Vrátit výchozí rozložení plochy".to_owned(),
            ),
            self.with_tip(
                self.home_button(Icon::Check, "Hotovo", true, msg(HomeMessage::Edit(false))),
                "Ukončit úpravy plochy".to_owned(),
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let bar: Element<'_, Message> = if width >= 1100.0 {
            row![intro.width(Length::Fill), controls]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![intro, controls.wrap().vertical_spacing(8.0)]
                .spacing(8)
                .into()
        };
        let tint = Color {
            a: 0.10,
            ..style::color(c.accent)
        };
        let line = style::color(c.border);
        container(bar)
            .padding([10, 16])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(tint.into()),
                border: iced::Border {
                    color: line,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Mřížka dlaždic (nebo dlaždice pod sebou v úzkém okně).
    fn home_grid(&self, width: f32, stacked: bool) -> Element<'_, Message> {
        let gap = self.grid_gap(width);
        let board = self.home.shown();
        let editing = self.home.editing;
        if board.widgets.is_empty() && !editing {
            return container(self.label(
                "Plocha je prázdná. Widgety přidáte tlačítkem „Upravit plochu“.",
                self.theme.colors.muted,
            ))
            .padding([24, 0])
            .into();
        }
        if stacked {
            let mut list = column![].spacing(gap);
            for index in board.order() {
                let Some(widget) = board.widgets.get(index) else {
                    continue;
                };
                let h = f32::from(widget.rect.h.min(5)) * ROW
                    + f32::from(widget.rect.h.min(5).saturating_sub(1)) * gap;
                list = list.push(self.tile(index, widget, None, h, false));
            }
            if editing {
                list = list.push(self.label(
                    "Přesun a změna velikosti jdou v širším okně; tady widgety přidáte a odeberete.",
                    self.theme.colors.muted,
                ));
            }
            return list.width(Length::Fill).into();
        }
        let cell =
            (width - gap * f32::from(dashboard::COLUMNS - 1)) / f32::from(dashboard::COLUMNS);
        let x = |col: u16| f32::from(col) * (cell + gap);
        let y = |line: u16| f32::from(line) * (ROW + gap);
        let span = |n: u16, unit: f32| f32::from(n) * unit + f32::from(n.saturating_sub(1)) * gap;
        let rows = board.rows() + u16::from(editing);
        let height = span(rows.max(1), ROW);
        let mut layers: Vec<Element<'_, Message>> = Vec::new();
        if editing {
            // Vodítka sloupců pod dlaždicemi.
            let tint = Color {
                a: 0.05,
                ..style::color(self.theme.colors.accent)
            };
            let mut guides = row![].spacing(gap);
            for _ in 0..dashboard::COLUMNS {
                guides = guides.push(
                    container(Space::new())
                        .width(Length::Fixed(cell))
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(tint.into()),
                            border: iced::Border {
                                radius: style::RADIUS_ROW.into(),
                                ..iced::Border::default()
                            },
                            ..container::Style::default()
                        }),
                );
            }
            layers.push(guides.into());
            // Místo pro nový widget pod posledním řádkem.
            let drop = container(
                row![
                    icons::decor(
                        Icon::Plus,
                        style::color(self.theme.colors.accent),
                        self.theme.font.size.round()
                    ),
                    self.label("Widget přidáte z nabídky vpravo", self.theme.colors.accent),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill);
            let dashed = canvas::Canvas::new(Dashed {
                color: style::color(self.theme.colors.accent),
                width: 1.0,
                dash: true,
            })
            .width(Length::Fill)
            .height(Length::Fill);
            layers.push(
                pin(container(stack![dashed, drop])
                    .width(Length::Fixed(width))
                    .height(Length::Fixed(ROW)))
                .position(Point::new(0.0, y(board.rows())))
                .into(),
            );
        }
        for (index, widget) in board.widgets.iter().enumerate() {
            let rect = widget.rect;
            let w = span(rect.w, cell);
            let h = span(rect.h, ROW);
            layers.push(
                pin(self.tile(index, widget, Some(w), h, editing))
                    .position(Point::new(x(rect.x), y(rect.y)))
                    .into(),
            );
        }
        let grid = iced::widget::Stack::with_children(layers)
            .width(Length::Fixed(width))
            .height(Length::Fixed(height));
        if !editing {
            return grid.into();
        }
        // Jen v režimu úprav: poloha ukazatele pro tažení (v klidu se nic neposílá).
        let cell_size = (cell + gap, ROW + gap);
        mouse_area(grid)
            .on_move(move |at| {
                msg(HomeMessage::Pointer {
                    at,
                    cell: cell_size,
                })
            })
            .into()
    }

    /// Dlaždice widgetu: hlavička (v úpravách úchyt, rozměr, nastavení, odebrání) a obsah.
    /// `width` `None` = celá šířka (pod sebou).
    fn tile<'a>(
        &'a self,
        index: usize,
        widget: &'a Widget,
        width: Option<f32>,
        height: f32,
        editing: bool,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Bold;
        let kind = widget.known();
        let dragged = self.home.drag.filter(|drag| drag.index == index);
        let grid = width.is_some();

        let icon_tile = container(icons::decor(
            kind_icon(kind),
            style::color(c.accent),
            (size * 0.95).round(),
        ))
        .center_x(Length::Fixed(28.0))
        .center_y(Length::Fixed(28.0))
        .style({
            let tint = Color {
                a: 0.14,
                ..style::color(c.accent)
            };
            move |_| container::Style {
                background: Some(tint.into()),
                border: iced::Border {
                    radius: style::RADIUS_ROW.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            }
        });
        // Hlavička se nikdy nezalomí: v úzké dlaždici se název zkrátí s výpustkou a údaj
        // vpravo zmizí dřív, než by se název nebo popisek velikosti stlačil.
        let small = style::small_size(size);
        let title_size = size * 1.05;
        let mut title = self.widget_title(widget);
        let mut info = self.widget_info(widget);
        // Celé znění pro bublinu: v úzké dlaždici se název zkrátí a údaj vpravo zmizí.
        let full_title = match &info {
            Some(info) => format!("{title} · {info}"),
            None => title.clone(),
        };
        let dims = editing.then(|| format!("{}\u{a0}×\u{a0}{}", widget.rect.w, widget.rect.h));
        if let Some(width) = width {
            let font = self.ui_font.font;
            let button = (size * 0.95).round() + 6.0 + 10.0;
            // Okraje dlaždice, ikona druhu a mezery řady včetně mezery u výplně, s rezervou.
            let mut fixed = 16.0 * 2.0 + 28.0 + 10.0 + 10.0 + 8.0;
            if editing {
                // Úchyt, popisek velikosti a tlačítko Odebrat.
                fixed += size.round() + 10.0 + button;
            }
            if kind.is_some() {
                fixed += button;
            }
            if let Some(dims) = &dims {
                fixed += super::sidebar::text_width(dims, font, small) + 10.0;
            }
            let title_full = super::sidebar::text_width(&title, bold, title_size);
            let info_width = info.as_deref().map_or(0.0, |info| {
                super::sidebar::text_width(info, font, small) + 10.0
            });
            if title_full + info_width > width - fixed {
                info = None;
            }
            let room = (width - fixed).max(0.0);
            title = super::sidebar::ellipsize(&title, bold, title_size, room);
        }
        let mut header = row![].spacing(10).align_y(Alignment::Center);
        if editing && grid {
            header = header.push(self.with_tip(
                icons::glyph(Icon::Grip, style::color(c.muted), size.round()),
                "Přesunout widget (táhněte za hlavičku)".to_owned(),
            ));
        }
        header = header
            .push(icon_tile)
            .push(
                self.with_bubble(
                    text(title)
                        .font(bold)
                        .size(title_size)
                        .color(style::color(c.heading))
                        .wrapping(text::Wrapping::None),
                    full_title,
                    None,
                ),
            )
            .push(Space::new().width(Length::Fill));
        if let Some(info) = info {
            header = header.push(
                text(info)
                    .font(self.ui_font.font)
                    .size(small)
                    .color(style::color(c.muted))
                    .wrapping(text::Wrapping::None),
            );
        }
        if let Some(dims) = dims {
            header = header.push(
                text(dims)
                    .font(self.ui_font.font)
                    .size(small)
                    .color(style::color(c.muted))
                    .wrapping(text::Wrapping::None),
            );
        }
        if kind.is_some() {
            header = header.push(self.icon_button(
                Icon::Settings,
                "Nastavení widgetu",
                msg(HomeMessage::Gear(index)),
            ));
        }
        if editing {
            header = header.push(self.icon_button(
                Icon::Close,
                "Odebrat widget z plochy",
                msg(HomeMessage::Remove(index)),
            ));
        }
        let header: Element<'a, Message> = if editing && grid {
            mouse_area(header)
                .on_press(msg(HomeMessage::Grab(index, Grab::Move)))
                .interaction(if dragged.is_some() {
                    mouse::Interaction::Grabbing
                } else {
                    mouse::Interaction::Grab
                })
                .into()
        } else {
            header.into()
        };
        let body = if self.home.gear == Some(index) {
            self.widget_settings(index, widget)
        } else {
            self.widget_body(index, widget)
        };
        let theme = self.theme.clone();
        let content = container(
            column![
                header,
                container(body)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .clip(true)
            ]
            .spacing(12),
        )
        .padding(16)
        .width(width.map_or(Length::Fill, Length::Fixed))
        .height(Length::Fixed(height))
        .style(move |_| {
            let c = &theme.colors;
            container::Style {
                background: Some(style::color(c.surface).into()),
                border: iced::Border {
                    color: if editing {
                        Color::TRANSPARENT
                    } else {
                        style::color(c.border)
                    },
                    width: 1.0,
                    radius: style::RADIUS_TILE.into(),
                },
                shadow: if dragged.is_some() {
                    style::glow(&theme, 1.0)
                } else {
                    iced::Shadow::default()
                },
                ..container::Style::default()
            }
        });
        let tile: Element<'a, Message> = if editing {
            let mut layers: Vec<Element<'a, Message>> = vec![
                content.into(),
                canvas::Canvas::new(Dashed {
                    color: style::color(if dragged.is_some() { c.accent } else { c.muted }),
                    width: if dragged.is_some() { 2.0 } else { 1.0 },
                    dash: dragged.is_none(),
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            ];
            if let Some(width) = width {
                layers.extend(self.corner_handles(index, width, height));
                if let Some(drag) = dragged.filter(|d| matches!(d.grab, Grab::Resize(_))) {
                    let _ = drag;
                    let label = container(
                        text(dashboard::size_label(widget.rect.w, widget.rect.h))
                            .font(self.ui_font.font)
                            .size(style::small_size(size))
                            .color(style::color(c.bg)),
                    )
                    .padding([4, 10])
                    .style({
                        let fill = style::color(c.heading);
                        move |_| container::Style {
                            background: Some(fill.into()),
                            border: iced::Border {
                                radius: style::RADIUS_ROW.into(),
                                ..iced::Border::default()
                            },
                            ..container::Style::default()
                        }
                    });
                    layers.push(
                        container(label)
                            .align_right(Length::Fill)
                            .align_bottom(Length::Fill)
                            .padding(16)
                            .into(),
                    );
                }
            }
            iced::widget::Stack::with_children(layers)
                .width(width.map_or(Length::Fill, Length::Fixed))
                .height(Length::Fixed(height))
                .into()
        } else {
            content.into()
        };
        Appear::new(
            tile,
            AppearStyle {
                cover: None,
                slide: 6.0,
            },
            self.look.short(),
        )
        .into()
    }

    /// Čtyři rohy dlaždice pro změnu velikosti.
    fn corner_handles<'a>(
        &'a self,
        index: usize,
        width: f32,
        height: f32,
    ) -> Vec<Element<'a, Message>> {
        const SIDE: f32 = 12.0;
        let accent = style::color(self.theme.colors.accent);
        let fill = style::color(self.theme.colors.bg);
        [
            (Corner::TopLeft, 0.0, 0.0),
            (Corner::TopRight, width - SIDE, 0.0),
            (Corner::BottomLeft, 0.0, height - SIDE),
            (Corner::BottomRight, width - SIDE, height - SIDE),
        ]
        .into_iter()
        .map(|(corner, x, y)| {
            let square = container(Space::new())
                .width(Length::Fixed(SIDE))
                .height(Length::Fixed(SIDE))
                .style(move |_| container::Style {
                    background: Some(fill.into()),
                    border: iced::Border {
                        color: accent,
                        width: 1.5,
                        radius: 3.0.into(),
                    },
                    ..container::Style::default()
                });
            let interaction = match corner {
                Corner::TopLeft | Corner::BottomRight => mouse::Interaction::ResizingDiagonallyDown,
                Corner::TopRight | Corner::BottomLeft => mouse::Interaction::ResizingDiagonallyUp,
            };
            let handle = mouse_area(square)
                .on_press(msg(HomeMessage::Grab(index, Grab::Resize(corner))))
                .interaction(interaction);
            pin(self.with_tip(handle, "Změnit velikost (táhněte za roh)".to_owned()))
                .position(Point::new(x, y))
                .into()
        })
        .collect()
    }

    /// Název dlaždice.
    fn widget_title(&self, widget: &Widget) -> String {
        let Some(kind) = widget.known() else {
            return format!("Neznámý widget „{}“", widget.kind);
        };
        let note = widget.text("note").trim();
        match kind {
            WidgetKind::Tasks => match widget.text("filter") {
                "week" => "Úkoly na týden".to_owned(),
                "custom" => "Úkoly".to_owned(),
                _ => "Úkoly dnes".to_owned(),
            },
            WidgetKind::Note if !note.is_empty() => {
                let heading = widget.text("heading").trim();
                if heading.is_empty() {
                    format!("Poznámka · {}", note_name(note))
                } else {
                    format!("Poznámka · {} › {heading}", note_name(note))
                }
            }
            WidgetKind::Block => {
                let path = note_path(note);
                let number = usize::try_from(widget.int("index").unwrap_or(1)).unwrap_or(1);
                match self.home.blocks.get(&(path, number)) {
                    Some(Some(block)) if !block.language.is_empty() => {
                        format!("Blok · {}", block.language)
                    }
                    _ => "Blok".to_owned(),
                }
            }
            WidgetKind::Search if !widget.text("query").trim().is_empty() => {
                format!("Hledání · {}", widget.text("query").trim())
            }
            WidgetKind::Graph => match self.home.graph.center.as_deref() {
                Some(center) => format!("Graf · {}", note_name(center)),
                None => "Graf".to_owned(),
            },
            _ => kind.info().name.to_owned(),
        }
    }

    /// Údaj vpravo v hlavičce (cesta, počet).
    fn widget_info(&self, widget: &Widget) -> Option<String> {
        match widget.known()? {
            WidgetKind::DailyNote => self.today_note_path(),
            WidgetKind::Tasks if self.module_on(super::modules::TASKS) => {
                let source = task_filter(widget.text("filter"), widget.text("query"));
                self.home_tasks(&source)
                    .ok()
                    .map(|tasks| tasks.len().to_string())
            }
            WidgetKind::Block => {
                let note = widget.text("note").trim();
                (!note.is_empty()).then(|| {
                    format!(
                        "{} › blok {}",
                        note_path(note),
                        widget.int("index").unwrap_or(1)
                    )
                })
            }
            _ => None,
        }
    }

    /// Obsah widgetu.
    fn widget_body<'a>(&'a self, index: usize, widget: &'a Widget) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let Some(kind) = widget.known() else {
            return self.label(
                "Tento druh widgetu zná jiná verze Samaru. V souboru plochy zůstane beze změny.",
                c.muted,
            );
        };
        if let Some(module) = kind.info().module
            && !self.module_on(module)
        {
            let name = samar_core::builtin_manifest(module)
                .map_or(module.to_owned(), |m| m.name.to_owned());
            return column![
                self.label(format!("Modul {name} je vypnutý."), c.muted),
                self.with_tip(
                    self.link_small(
                        "Zapnout modul",
                        true,
                        msg(HomeMessage::EnableModule(module))
                    ),
                    format!("Zapnout modul {name}"),
                ),
            ]
            .spacing(6)
            .into();
        }
        match kind {
            WidgetKind::DailyNote => self.daily_body(),
            WidgetKind::Tasks => {
                let source = task_filter(widget.text("filter"), widget.text("query"));
                self.task_list(&source, "Na dnešek nic nečeká.")
            }
            WidgetKind::Calendar => self.daily_calendar_view(),
            WidgetKind::Recent => self.recent_body(widget),
            WidgetKind::Graph => self.graph_body(),
            WidgetKind::Note => self.note_body(widget),
            WidgetKind::Block => self.block_body(widget),
            WidgetKind::Search => self.search_body(widget),
            WidgetKind::QuickNote => self.quick_body(index),
        }
    }

    /// Řádky úryvku poznámky jako v náhledu odkazu (nadpisy tučně).
    fn excerpt_lines<'a>(&self, text_: &str, title: &str) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut lines = display_lines(text_, 90);
        drop_leading_title(&mut lines, title);
        let mut body = column![].spacing(4);
        for (line, bold) in lines {
            if line.is_empty() {
                body = body.push(Space::new().height(Length::Fixed(size / 2.0)));
                continue;
            }
            let mut font = self.ui_font.font;
            if bold {
                font.weight = iced::font::Weight::Bold;
            }
            body = body.push(
                text(line)
                    .font(font)
                    .size(if bold { size * 1.05 } else { size })
                    .color(style::color(if bold { c.heading } else { c.fg })),
            );
        }
        body.into()
    }

    fn daily_body(&self) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let today = chrono::Local::now().date_naive();
        let Some(path) = self.today_note_path() else {
            return Space::new().into();
        };
        let excerpt = self
            .home
            .excerpts
            .get(&(path.clone(), String::new()))
            .and_then(Option::as_ref);
        let preview: Element<'_, Message> = match excerpt {
            Some(excerpt) if !excerpt.text.trim().is_empty() => {
                self.excerpt_lines(&excerpt.text, &excerpt.title)
            }
            Some(_) => self.label("Dnešní poznámka je zatím prázdná.", c.muted),
            None => self.label("Dnešní poznámka ještě není.", c.muted),
        };
        let open_label = if excerpt.is_some() {
            "Otevřít a psát"
        } else {
            "Založit a psát"
        };
        let mut actions = row![self.with_tip(
            self.home_button(
                Icon::PenLine,
                open_label,
                true,
                Message::Daily(DailyMessage::OpenCurrent(Period::Day)),
            ),
            keys::tip(&self.keymap, "Otevřít dnešní denní poznámku", "daily-note"),
        )]
        .spacing(8);
        if let Some(yesterday) = today.checked_sub_days(Days::new(1)) {
            actions = actions.push(self.with_tip(
                self.home_button(
                    Icon::Back,
                    "Včera",
                    false,
                    Message::Daily(DailyMessage::Open(Period::Day, yesterday)),
                ),
                "Otevřít včerejší denní poznámku".to_owned(),
            ));
        }
        column![container(preview).height(Length::Fill).clip(true), actions]
            .spacing(12)
            .into()
    }

    /// Seznam úkolů podle dotazu se zaškrtávátky (widget Úkoly, blok `tasks`).
    fn task_list<'a>(&'a self, source: &str, empty: &str) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let today = chrono::Local::now().date_naive();
        let tasks = match self.home_tasks(source) {
            Ok(tasks) => tasks,
            Err(error) => return self.label(format!("Dotaz na úkoly: {error}"), c.error),
        };
        if tasks.is_empty() {
            return self.label(empty.to_owned(), c.muted);
        }
        let mut list = column![].spacing(6);
        for task in tasks {
            let done = matches!(task.status, 'x' | 'X');
            let theme = self.theme.clone();
            let toggle = msg(HomeMessage::ToggleTask {
                path: task.path.clone(),
                line: task.line,
                text: task.text.clone(),
            });
            let check = checkbox(done)
                .on_toggle(move |_| toggle.clone())
                .size(size)
                .style(move |_, status| style::checkbox(&theme, status));
            let mut detail = samar_query::tasks::stem_of(&task.path).to_owned();
            if let Some(due) = due_label(task, today) {
                detail.push_str(" · ");
                detail.push_str(&due);
            }
            let theme = self.theme.clone();
            let title = button(
                column![
                    text(task.title.clone())
                        .font(self.ui_font.font)
                        .size(size)
                        .color(style::color(if done { c.muted } else { c.fg })),
                    text(detail)
                        .font(self.ui_font.font)
                        .size(style::small_size(size))
                        .color(style::color(c.muted)),
                ]
                .spacing(1),
            )
            .padding(0)
            .width(Length::Fill)
            .on_press(Message::OpenNote(task.path.clone()))
            .style(move |_, status| style::flat_button(&theme, false, status));
            list = list.push(
                row![
                    self.with_tip(check, "Odškrtnout úkol přímo v poznámce".to_owned()),
                    self.with_tip(title, format!("Otevřít {}", task.path)),
                ]
                .spacing(10)
                .align_y(Alignment::Start),
            );
        }
        scrollable(list).height(Length::Fill).into()
    }

    fn recent_body<'a>(&'a self, widget: &Widget) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        if self.home.recent.is_empty() {
            return self.label("Zatím žádné poznámky.", c.muted);
        }
        let today = chrono::Local::now().date_naive();
        let count = usize::try_from(widget.int("count").unwrap_or(8).clamp(1, 30)).unwrap_or(8);
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Bold;
        let mut list = column![].spacing(2);
        for note in self.home.recent.iter().take(count) {
            let theme = self.theme.clone();
            let font = self.ui_font.font;
            let small = style::small_size(size);
            let (fg, muted) = (style::color(c.fg), style::color(c.muted));
            let name = note_name(&note.path).to_owned();
            let folder = folder_of(&note.path).to_owned();
            let date = when(note.mtime_ns, today);
            // V úzké dlaždici zmizí nejdřív složka a název se zkrátí s výpustkou.
            let line = responsive(move |room| {
                let width =
                    |content: &str, font, size| super::sidebar::text_width(content, font, size);
                let fixed = size.round() + 8.0 + 8.0 + width(&date, font, small) + 8.0;
                let name_full = width(&name, bold, size);
                let folder_width = if folder.is_empty() {
                    0.0
                } else {
                    width(&folder, font, small) + 8.0
                };
                let show_folder = name_full + folder_width + fixed <= room.width;
                let shown =
                    super::sidebar::ellipsize(&name, bold, size, (room.width - fixed).max(0.0));
                let mut line = row![
                    icons::decor(Icon::Note, muted, size.round()),
                    text(shown)
                        .font(bold)
                        .size(size)
                        .color(fg)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                if show_folder {
                    line = line.push(
                        text(folder.clone())
                            .font(font)
                            .size(small)
                            .color(muted)
                            .wrapping(text::Wrapping::None),
                    );
                }
                line.push(Space::new().width(Length::Fill))
                    .push(
                        text(date.clone())
                            .font(font)
                            .size(small)
                            .color(muted)
                            .wrapping(text::Wrapping::None),
                    )
                    .into()
            })
            .height(Length::Shrink);
            let open = button(line)
                .padding([6, 4])
                .width(Length::Fill)
                .on_press(Message::OpenNote(note.path.clone()))
                .style(move |_, status| {
                    let mut style = style::flat_button(&theme, false, status);
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        style.background = Some(style::color(theme.colors.selection).into());
                        style.border.radius = style::RADIUS_ROW.into();
                    }
                    style
                });
            list = list.push(self.with_tip(open, format!("Otevřít {}", note.path)));
        }
        scrollable(list).height(Length::Fill).into()
    }

    fn graph_body(&self) -> Element<'_, Message> {
        let c = &self.theme.colors;
        if self.home.graph.center.is_none() {
            return self.label(
                "Vyberte poznámku ozubeným kolem (bez výběru naposledy otevřená).",
                c.muted,
            );
        }
        if !self.home.graph.has_nodes() {
            return self.label(
                "Okolí poznámky se načítá, nebo poznámka nemá odkazy.",
                c.muted,
            );
        }
        self.graph_canvas(&self.home.graph, |m| Message::Home(HomeMessage::Graph(m)))
    }

    fn note_body<'a>(&'a self, widget: &Widget) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let note = widget.text("note").trim();
        if note.is_empty() {
            return self.label("Vyberte poznámku ozubeným kolem.", c.muted);
        }
        let path = note_path(note);
        let key = (path.clone(), widget.text("heading").to_owned());
        let body = match self.home.excerpts.get(&key) {
            Some(Some(excerpt)) => {
                let mut content = column![self.excerpt_lines(&excerpt.text, &excerpt.title)];
                if excerpt.fragment_missing {
                    content = content.push(self.label(
                        format!("Oddíl „{}“ v poznámce není, ukazuji celou.", key.1),
                        c.warning,
                    ));
                }
                content.spacing(8).into()
            }
            Some(None) => self.label(format!("Poznámka {path} neexistuje."), c.warning),
            None => self.label("Načítám…", c.muted),
        };
        let open = mouse_area(container(body).width(Length::Fill).height(Length::Fill))
            .on_press(Message::OpenNote(path.clone()))
            .interaction(mouse::Interaction::Pointer);
        self.with_tip(open, format!("Otevřít {path} v editoru"))
    }

    fn block_body<'a>(&'a self, widget: &Widget) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let note = widget.text("note").trim();
        if note.is_empty() {
            return self.label("Vyberte poznámku a pořadí bloku ozubeným kolem.", c.muted);
        }
        let path = note_path(note);
        let number = usize::try_from(widget.int("index").unwrap_or(1)).unwrap_or(1);
        let Some(Some(block)) = self.home.blocks.get(&(path.clone(), number)) else {
            return self.label(
                format!("V poznámce {path} není blok č. {number}."),
                c.warning,
            );
        };
        let open = self.with_tip(
            self.link_small("Otevřít v editoru", true, Message::OpenNote(path.clone())),
            format!("Otevřít {path}"),
        );
        let result: Element<'a, Message> = match block.language.as_str() {
            "tasks" if self.module_on(super::modules::TASKS) => {
                self.task_list(&block.source, "Dotazu nevyhovuje žádný úkol.")
            }
            "mermaid" if self.module_on(super::modules::MERMAID) => {
                let colors = self.editor_colors(c.fg, style::color(c.accent));
                crate::editor_view::Diagram {
                    source: block.source.clone(),
                    size,
                    colors,
                }
                .into()
            }
            _ => match self.home.block_views.get(&(path.clone(), number)) {
                // Výsledek bloku jako v poznámce (režim čtení); klik do něj otevře poznámku.
                Some(view) => {
                    let colors = self.editor_colors(c.fg, Color::TRANSPARENT);
                    let key = path.clone();
                    crate::editor_view::editor(view, colors, &self.keymap, move |action| {
                        msg(HomeMessage::BlockView(key.clone(), number, action))
                    })
                }
                None => text(block.source.clone())
                    .font(iced::Font::MONOSPACE)
                    .size(style::small_size(size))
                    .color(style::color(c.fg))
                    .into(),
            },
        };
        column![container(result).height(Length::Fill).clip(true), open]
            .spacing(6)
            .into()
    }

    fn search_body<'a>(&'a self, widget: &Widget) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let query = widget.text("query").trim();
        if query.is_empty() {
            return column![
                self.with_tip(
                    self.search_launcher("Hledat v poznámkách…", Length::Fill),
                    keys::tip(&self.keymap, "Hledat v poznámkách", "search")
                ),
                self.label(
                    "Uložený dotaz nastavíte ozubeným kolem; widget pak ukáže výsledky.",
                    c.muted,
                ),
            ]
            .spacing(8)
            .into();
        }
        let Some(hits) = self.home.hits.get(query) else {
            return self.label("Hledám…", c.muted);
        };
        if hits.is_empty() {
            return self.label("Nic nenalezeno.", c.muted);
        }
        let mut list = column![].spacing(6);
        for hit in hits {
            let theme = self.theme.clone();
            // Úryvek na jeden řádek (bez zvýraznění a zalomení z poznámky).
            let snippet: String = hit
                .snippet
                .replace(['[', ']'], "")
                .split_whitespace()
                .filter(|word| *word != "---")
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect();
            let entry = button(
                column![
                    text(note_name(&hit.path).to_owned())
                        .font(self.ui_font.font)
                        .size(size)
                        .color(style::color(c.fg)),
                    text(snippet)
                        .font(self.ui_font.font)
                        .size(style::small_size(size))
                        .color(style::color(c.muted)),
                ]
                .spacing(1),
            )
            .padding([2, 0])
            .width(Length::Fill)
            .on_press(Message::OpenNote(hit.path.clone()))
            .style(move |_, status| style::flat_button(&theme, false, status));
            list = list.push(self.with_tip(entry, format!("Otevřít {}", hit.path)));
        }
        scrollable(list).height(Length::Fill).into()
    }

    fn quick_body(&self, index: usize) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let target = self.quick_target(index);
        let placeholder = match &target {
            Some(path) if Some(path) == self.today_note_path().as_ref() => {
                "Napiš myšlenku. Uloží se na konec dnešní denní poznámky…".to_owned()
            }
            Some(path) => format!("Napiš myšlenku. Uloží se na konec {path}…"),
            None => "Zvolte poznámku ozubeným kolem.".to_owned(),
        };
        let Some(content) = self.home.quick.get(&index) else {
            return self.label(placeholder, c.muted);
        };
        let theme = self.theme.clone();
        let editor = text_editor(content)
            .placeholder(placeholder)
            .font(self.ui_font.font)
            .size(size)
            .padding(10)
            .height(Length::Fill)
            .on_action(move |action| msg(HomeMessage::QuickEdit(index, action)))
            .style(move |_, status| {
                let c = &theme.colors;
                let focused = matches!(status, text_editor::Status::Focused { .. });
                text_editor::Style {
                    background: style::color(c.bg).into(),
                    border: iced::Border {
                        color: style::color(if focused { c.accent } else { c.border }),
                        width: 1.0,
                        radius: style::RADIUS_CONTROL.into(),
                    },
                    placeholder: style::color(c.muted),
                    value: style::color(c.fg),
                    selection: style::color(c.selection),
                }
            });
        let tip = match &target {
            Some(path) => format!("Připsat text na konec {path}"),
            None => "Nejdřív zvolte poznámku".to_owned(),
        };
        column![
            editor,
            container(self.with_tip(
                self.home_button(
                    Icon::Check,
                    "Uložit",
                    true,
                    msg(HomeMessage::QuickSave(index))
                ),
                tip,
            ))
            .align_right(Length::Fill),
        ]
        .spacing(8)
        .into()
    }

    /// Nastavení widgetu (ozubené kolo): volby podle druhu.
    fn widget_settings<'a>(&'a self, index: usize, widget: &'a Widget) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let field = |label: &str, key: &'static str, placeholder: &str| -> Element<'a, Message> {
            let theme = self.theme.clone();
            column![
                text(label.to_owned())
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
                self.with_bubble(
                    text_input(placeholder, widget.text(key))
                        .font(self.ui_font.font)
                        .size(size)
                        .padding([5, 8])
                        .on_input(move |value| msg(HomeMessage::SetOption(index, key, value)))
                        .style(move |_, status| style::field(&theme, status)),
                    format!("{label}; změna se uloží hned"),
                    None,
                ),
            ]
            .spacing(4)
            .into()
        };
        let choice = |key: &'static str, current: String, options: &[(&str, &str)], what: &str| {
            self.segmented(
                options
                    .iter()
                    .map(|(value, label)| {
                        (
                            (*label).to_owned(),
                            current == *value,
                            msg(HomeMessage::SetOption(index, key, (*value).to_owned())),
                            Some(format!("{what}: {label}")),
                        )
                    })
                    .collect(),
            )
        };
        let mut form = column![].spacing(10);
        match widget.known() {
            Some(WidgetKind::Tasks) => {
                let filter = match widget.text("filter") {
                    "" => "today".to_owned(),
                    other => other.to_owned(),
                };
                form = form.push(choice(
                    "filter",
                    filter.clone(),
                    &[
                        ("today", "Dnes"),
                        ("week", "Týden"),
                        ("custom", "Vlastní filtr"),
                    ],
                    "Které úkoly ukázat",
                ));
                if filter == "custom" {
                    form = form.push(field(
                        "Dotaz jako v bloku tasks (řádky oddělte středníkem)",
                        "query",
                        "not done; due before tomorrow",
                    ));
                }
            }
            Some(WidgetKind::Graph) => {
                form = form
                    .push(field(
                        "Poznámka uprostřed (prázdné = naposledy otevřená)",
                        "note",
                        "Projekty/Samar",
                    ))
                    .push(choice(
                        "depth",
                        widget.int("depth").unwrap_or(1).to_string(),
                        &[("1", "Sousedé"), ("2", "2 kroky"), ("3", "3 kroky")],
                        "Hloubka okolí",
                    ));
            }
            Some(WidgetKind::Note) => {
                form = form
                    .push(field(
                        "Poznámka (cesta od kořene vaultu)",
                        "note",
                        "Projekty/Samar",
                    ))
                    .push(field(
                        "Oddíl (nadpis, prázdné = celá poznámka)",
                        "heading",
                        "",
                    ));
            }
            Some(WidgetKind::Block) => {
                let number = widget.int("index").unwrap_or(1).max(1);
                form = form
                    .push(field("Poznámka s blokem", "note", "Projekty/_stav"))
                    .push(
                        row![
                            self.label("Pořadí bloku v poznámce:", c.muted),
                            self.icon_button(
                                Icon::Minus,
                                "Předchozí blok",
                                msg(HomeMessage::SetOption(
                                    index,
                                    "index",
                                    (number - 1).max(1).to_string()
                                )),
                            ),
                            self.label(number.to_string(), c.fg),
                            self.icon_button(
                                Icon::Plus,
                                "Další blok",
                                msg(HomeMessage::SetOption(
                                    index,
                                    "index",
                                    (number + 1).to_string()
                                )),
                            ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
            }
            Some(WidgetKind::Search) => {
                form = form.push(field(
                    "Uložený dotaz (prázdné = pole hledání)",
                    "query",
                    "samar",
                ));
            }
            Some(WidgetKind::QuickNote) => {
                let target = match widget.text("target") {
                    "note" => "note",
                    _ => "daily",
                };
                form = form.push(choice(
                    "target",
                    target.to_owned(),
                    &[
                        ("daily", "Dnešní denní poznámka"),
                        ("note", "Zvolená poznámka"),
                    ],
                    "Kam se zápis uloží",
                ));
                if target == "note" {
                    form = form.push(field("Poznámka", "note", "Inbox"));
                }
            }
            Some(WidgetKind::Recent) => {
                form = form.push(choice(
                    "count",
                    widget.int("count").unwrap_or(8).to_string(),
                    &[("5", "5"), ("8", "8"), ("12", "12"), ("20", "20")],
                    "Počet poznámek",
                ));
            }
            _ => {
                form = form.push(self.label("Tento widget nemá nastavení.", c.muted));
            }
        }
        form = form.push(self.with_tip(
            self.link_small("Hotovo", true, msg(HomeMessage::Gear(index))),
            "Zavřít nastavení widgetu".to_owned(),
        ));
        scrollable(form).height(Length::Fill).into()
    }

    /// Nabídka „Přidat widget“ vpravo v režimu úprav.
    fn home_catalog(&self) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Bold;
        let theme = self.theme.clone();
        let search = stack![
            text_input("Hledat widget…", &self.home.catalog)
                .id(catalog_id())
                .font(self.ui_font.font)
                .size(size)
                .padding(iced::Padding {
                    top: 6.0,
                    bottom: 6.0,
                    left: 30.0,
                    right: 8.0,
                })
                .on_input(|query| msg(HomeMessage::Catalog(query)))
                .style(move |_, status| style::field(&theme, status)),
            container(icons::glyph(
                Icon::Search,
                style::color(c.muted),
                size.round()
            ))
            .padding(iced::Padding::ZERO.left(9))
            .center_y(Length::Fill),
        ];
        let search = self.with_tip(search, "Hledat widget podle názvu nebo popisu".to_owned());
        let query = samar_core::fold_text(self.home.catalog.trim());
        let matches = |info: &KindInfo| {
            query.is_empty()
                || samar_core::fold_text(info.name).contains(&query)
                || samar_core::fold_text(info.description).contains(&query)
        };
        let mut list = column![
            text("Přidat widget")
                .font(bold)
                .size(size * 1.4)
                .color(style::color(c.heading)),
            search,
        ]
        .spacing(10);
        for (title, range) in [("Z MODULŮ", 0..5), ("VLASTNÍ OBSAH", 5..KINDS.len())] {
            let items: Vec<&KindInfo> = KINDS[range].iter().filter(|i| matches(i)).collect();
            if items.is_empty() {
                continue;
            }
            list = list.push(
                text(title)
                    .font(bold)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
            );
            for info in items {
                list = list.push(self.catalog_item(info));
            }
        }
        list = list.push(Space::new().height(Length::Fixed(8.0)));
        list = list.push(
            text("Při spuštění otevřít")
                .font(bold)
                .size(size)
                .color(style::color(c.heading)),
        );
        list = list.push(self.startup_choice());
        let theme = self.theme.clone();
        let base = self.theme();
        let surface = style::color(c.surface);
        let line = style::color(c.border);
        container(
            scrollable(list.padding(16))
                .height(Length::Fill)
                .style(move |_, status| style::scroll(&theme, &base, status)),
        )
        .width(Length::Fixed(CATALOG_WIDTH))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(surface.into()),
            border: iced::Border {
                color: line,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
    }

    /// Položka nabídky: ikona, název, popis a stav („Na ploše“, „+“, „Zapnout modul“).
    fn catalog_item(&self, info: &KindInfo) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let mut bold = self.ui_font.font;
        bold.weight = iced::font::Weight::Bold;
        let off = info.module.filter(|module| !self.module_on(module));
        let on_board = self.home.dashboard.contains(info.kind);
        let status: Element<'_, Message> = if off.is_some() {
            text("Zapnout modul")
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(c.accent))
                .into()
        } else if on_board {
            text("Na ploše")
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(c.muted))
                .into()
        } else {
            icons::glyph(Icon::Plus, style::color(c.accent), size.round())
        };
        let muted = off.is_some();
        let face = row![
            container(icons::glyph(
                kind_icon(Some(info.kind)),
                style::color(if muted { c.muted } else { c.accent }),
                size.round()
            ))
            .center_x(Length::Fixed(32.0))
            .center_y(Length::Fixed(32.0)),
            column![
                text(info.name)
                    .font(bold)
                    .size(size)
                    .color(style::color(if muted { c.muted } else { c.fg })),
                text(info.description)
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(c.muted)),
            ]
            .spacing(1)
            .width(Length::Fill),
            status,
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let message = match off {
            Some(module) => msg(HomeMessage::EnableModule(module)),
            None => msg(HomeMessage::Add(info.kind)),
        };
        let theme = self.theme.clone();
        let pressable = button(face)
            .padding([8, 10])
            .width(Length::Fill)
            .on_press(message)
            .style(move |_, status| {
                let c = &theme.colors;
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(style::color(if hovered { c.selection } else { c.bg }).into()),
                    text_color: style::color(c.fg),
                    border: iced::Border {
                        color: style::color(if hovered { c.accent } else { c.border }),
                        width: 1.0,
                        radius: style::RADIUS_CONTROL.into(),
                    },
                    shadow: iced::Shadow::default(),
                    snap: true,
                }
            });
        let tip = match off {
            Some(_) => format!("Zapnout modul widgetu {}", info.name),
            None if on_board => format!("{} už na ploše je; přidat další", info.name),
            None => format!("Přidat widget {} na plochu", info.name),
        };
        self.with_tip(pressable, tip)
    }

    /// Segmenty „Při spuštění otevřít“ (stejná volba jako v Nastavení → Plocha Domů).
    fn startup_choice(&self) -> Element<'_, Message> {
        let current = self
            .workspace
            .as_ref()
            .map_or_else(String::new, |workspace| {
                let setting = super::home::startup_setting();
                let (value, source) = workspace.layers().value(&setting);
                if source == samar_core::settings::Source::Default
                    && workspace.homepage_note().is_some()
                {
                    "note".to_owned()
                } else {
                    value.as_text()
                }
            });
        let short = [
            ("home", "Domů"),
            ("last", "Poslední"),
            ("daily", "Denní"),
            ("note", "Vybranou…"),
        ];
        let segments = self.segmented(
            short
                .iter()
                .map(|(value, label)| {
                    let full = super::home::STARTUP_CHOICES
                        .iter()
                        .find(|(v, _)| v == value)
                        .map_or(*label, |(_, l)| l);
                    (
                        (*label).to_owned(),
                        current == *value,
                        msg(HomeMessage::Startup(value)),
                        Some(format!("Při spuštění otevřít: {full}")),
                    )
                })
                .collect(),
        );
        if current != "note" {
            return segments;
        }
        // „Vybranou…“: která poznámka. Bez ní se při spuštění otevře plocha Domů.
        let note = self
            .workspace
            .as_ref()
            .and_then(|workspace| {
                super::settings::core_schema()
                    .into_iter()
                    .find(|s| s.key == super::home::HOMEPAGE_KEY)
                    .map(|setting| workspace.layers().value(&setting).0.as_text())
            })
            .unwrap_or_default();
        let found = self
            .workspace
            .as_ref()
            .and_then(|workspace| workspace.homepage_note())
            .is_some();
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let theme = self.theme.clone();
        let hint = match (note.trim().is_empty(), found) {
            (true, _) => "Napište poznámku; bez ní se otevře plocha Domů.",
            (false, false) => "Taková poznámka není; otevře se plocha Domů.",
            (false, true) => "Tahle poznámka se otevře při spuštění.",
        };
        column![
            segments,
            self.with_bubble(
                text_input("Poznámka, např. Projekty/Plán", &note)
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([5, 8])
                    .on_input(|value| Message::Home(HomeMessage::Homepage(value)))
                    .style(move |_, status| style::field(&theme, status)),
                "Poznámka otevřená při spuštění (cesta od kořene vaultu, .md lze vynechat)"
                    .to_owned(),
                None,
            ),
            text(hint)
                .font(self.ui_font.font)
                .size(style::small_size(size))
                .color(style::color(if found { c.muted } else { c.warning })),
        ]
        .spacing(6)
        .into()
    }
}

/// Rolování plochy.
pub(crate) fn home_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("home-scroll")
}

/// Posun plochy v režimu úprav, při kterém je řádek mřížky `row` nahoře (s okrajem nad ním).
pub(crate) fn widget_scroll_top(row: u16) -> f32 {
    HEADER + f32::from(row) * (ROW + EDIT_GAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_reads_like_the_design() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        assert_eq!(long_date(date), "Pondělí 21. prosince");
        let date = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(long_date(date), "Pátek 1. ledna");
    }

    #[test]
    fn notes_are_named_with_their_folder() {
        assert_eq!(note_name("Projekty/Samar.md"), "Samar");
        assert_eq!(folder_of("Projekty/Samar.md"), "Projekty");
        assert_eq!(folder_of("README.md"), "vault");
        assert_eq!(folder_of("a/b/c.md"), "b");
    }
}
