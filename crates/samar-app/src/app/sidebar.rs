//! Levý panel (issue #300, ADR 0057): shora řada ikon sekcí, hlavička vaultu s výběrem,
//! filtr souborů, připnuté položky, strom souborů s počty ve složkách, patička (Koš, složka
//! vaultu) a úplně dole Nastavení.
//!
//! Ikona sekce vypnutého modulu v řadě není. Tlačítko skrytí panelu je vždy vidět: tady vlevo
//! od Domů, při skrytém panelu na začátku lišty tabů (`view::tab_bar`).

use std::hash::{Hash, Hasher};
use std::time::Instant;

use iced::alignment::Horizontal;
use iced::widget::{
    Space, button, canvas, column, container, keyed_column, mouse_area, responsive, row,
    scrollable, stack, text, text_input,
};
use iced::{Alignment, Color, Element, Length};
use samar_core::tips;
use samar_theme::ArtSlot;

use super::bars::PanelTab;
use super::look::{LookMessage, Section};
use super::modules::{CALENDAR, GRAPH, TASK_VIEWS};
use super::{Area, Message, Samar, keys, tree};
use crate::art::Fit;
use crate::icons::{self, Icon};
use crate::motion::{self, Appear, AppearStyle, Collapse, Highlight};
use crate::scenery::Beam;
use crate::style;

/// Strana čtvercové buňky ikony v řadě sekcí.
pub(crate) const ICON_CELL: f32 = 32.0;
/// Mezera mezi ikonami v řadě.
const ICON_GAP: f32 = 2.0;
/// Mezera pod řadou ikon; do ní ještě dosvítí tažný paprsek.
const BEAM_DROP: f32 = 4.0;
/// Vnitřní okraj panelu.
const PANEL_PAD: f32 = 10.0;
/// Nejvýš tolik výsledků filtru se vykreslí.
const FILTER_LIMIT: usize = 200;
/// Popis odkazu na složku vaultu v patičce.
const VAULT_FOLDER: &str = "Otevřít složku vaultu";

/// Šířka textu `content` v písmu `font` o velikosti `size` (jeden řádek).
pub(crate) fn text_width(content: &str, font: iced::Font, size: f32) -> f32 {
    use iced::advanced::text::{self as core_text, Paragraph as _};
    <iced::Renderer as core_text::Renderer>::Paragraph::with_text(core_text::Text {
        content,
        bounds: iced::Size::INFINITE,
        size: iced::Pixels(size),
        line_height: core_text::LineHeight::default(),
        font,
        align_x: core_text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: core_text::Shaping::Advanced,
        wrapping: core_text::Wrapping::None,
    })
    .min_bounds()
    .width
}

/// Text zkrácený s výpustkou „…“ tak, aby byl nejvýš `max` bodů široký (Iced 0.14 výpustku
/// neumí). Vejde-li se celý, vrátí se beze změny.
pub(crate) fn ellipsize(content: &str, font: iced::Font, size: f32, max: f32) -> String {
    if text_width(content, font, size) <= max {
        return content.to_owned();
    }
    let chars: Vec<char> = content.chars().collect();
    // Nejdelší začátek, za který se výpustka ještě vejde (půlení intervalu).
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if text_width(&candidate, font, size) <= max {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let kept: String = chars[..low].iter().collect();
    format!("{}…", kept.trim_end())
}

/// Text zkrácený uprostřed, aby byl nejvýš `max` bodů široký: u cesty zůstane začátek i konec.
pub(crate) fn ellipsize_middle(content: &str, font: iced::Font, size: f32, max: f32) -> String {
    if text_width(content, font, size) <= max {
        return content.to_owned();
    }
    let chars: Vec<char> = content.chars().collect();
    // Konec cesty (název složky nebo poznámky) dostane o něco víc místa než začátek.
    let kept = |count: usize| {
        let start = count * 2 / 5;
        let head: String = chars[..start].iter().collect();
        let tail: String = chars[chars.len() - (count - start)..].iter().collect();
        format!("{}…{}", head.trim_end(), tail.trim_start())
    };
    let (mut low, mut high) = (0, chars.len().saturating_sub(1));
    while low < high {
        let mid = (low + high).div_ceil(2);
        if text_width(&kept(mid), font, size) <= max {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    kept(low)
}

/// Popisky řádků nabídky zkrácené uprostřed na šířku `max`. Dva různé řádky nevypadají stejně:
/// liší-li se jen v tom, co by zkrácení schovalo, začnou až místem, kde se rozcházejí.
pub(crate) fn ellipsize_rows(
    labels: &[String],
    font: iced::Font,
    size: f32,
    max: f32,
) -> Vec<String> {
    let short: Vec<String> = labels
        .iter()
        .map(|label| ellipsize_middle(label, font, size, max))
        .collect();
    let shared = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let twin = labels
                .iter()
                .enumerate()
                .filter(|(other, text)| short[*other] == short[index] && *text != label)
                .map(|(_, text)| shared(label, text))
                .min();
            match twin {
                Some(same) => {
                    let rest: String = label.chars().skip(same.saturating_sub(3)).collect();
                    ellipsize(&format!("…{rest}"), font, size, max)
                }
                None => short[index].clone(),
            }
        })
        .collect()
}

/// Šířka patičky, do které se vejde „Koš“ i celý odkaz na složku vaultu: ikona, mezera
/// a text řádku Koš s okraji, mezera, odkaz (písmo o 1 menší) s okraji a malá rezerva.
fn footer_full_width(font: iced::Font, size: f32) -> f32 {
    let trash = size.round() + 8.0 + text_width("Koš", font, size) + 12.0;
    let link = text_width(&format!("{VAULT_FOLDER} ›"), font, size - 1.0) + 12.0;
    trash + 4.0 + link + 8.0
}

/// Sekce v řadě ikon: sekce, ikona a text bubliny ze společné tabulky (popis a akce, jejíž
/// zkratku bublina ukáže).
const SECTIONS: [(Section, Icon, tips::Tip); 6] = [
    (Section::Home, Icon::Home, tips::SECTION_HOME),
    (Section::Search, Icon::Search, tips::SECTION_SEARCH),
    (Section::Tasks, Icon::Tasks, tips::SECTION_TASKS),
    (Section::Calendar, Icon::Calendar, tips::SECTION_CALENDAR),
    (Section::Graph, Icon::Graph, tips::SECTION_GRAPH),
    (Section::Modules, Icon::Modules, tips::SECTION_MODULES),
];

/// Id pole „Filtrovat soubory…“.
pub(crate) fn tree_filter_id() -> iced::widget::Id {
    iced::widget::Id::new("tree-filter")
}

/// Kolik buněk se vejde na řádek řady ikon širokého `width` (aspoň jedna).
pub(crate) fn icons_per_line(width: f32) -> usize {
    let fits = ((width + ICON_GAP) / (ICON_CELL + ICON_GAP)).floor();
    // Nekonečná šířka dá všechny buňky na jeden řádek (`as` se zastaví na `usize::MAX`).
    if fits >= 1.0 { fits as usize } else { 1 }
}

/// Střed buňky v řadě ikon zalomené po `per_line` buňkách (0 = tlačítko skrytí panelu), pro
/// tažný paprsek: vodorovně a svisle od levého horního rohu řady.
pub(crate) fn icon_center(slot: usize, per_line: usize) -> (f32, f32) {
    let per_line = per_line.max(1);
    let step = ICON_CELL + ICON_GAP;
    (
        (slot % per_line) as f32 * step + ICON_CELL / 2.0,
        (slot / per_line) as f32 * step + ICON_CELL / 2.0,
    )
}

/// Klíč řádku stromu: rozbalená složka dostane nové řádky s vlastním stavem (objeví se).
fn row_key(path: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

/// Název poznámky bez složky a přípony.
fn note_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

impl Samar {
    /// Má sekce ikonu? Sekce vypnutého modulu v řadě není (ADR 0009).
    fn section_on(&self, section: Section) -> bool {
        match section {
            Section::Tasks => self.module_on(TASK_VIEWS),
            Section::Calendar => self.module_on(CALENDAR),
            Section::Graph => self.module_on(GRAPH),
            Section::Home | Section::Search | Section::Modules => true,
        }
    }

    /// Je sekce právě otevřená (aktivní tab nebo kalendář v pravém panelu)?
    fn section_active(&self, section: Section) -> bool {
        let Some(workspace) = &self.workspace else {
            return false;
        };
        let path = workspace.tabs().active_path();
        match section {
            Section::Home => workspace.note().is_none() && path == Some(""),
            Section::Tasks => path == Some(crate::workspace::TASKS_VIEW),
            Section::Graph => path == Some(crate::workspace::GRAPH_VIEW),
            Section::Calendar => {
                self.side_panel_shown(Area::RightPanel) && self.panel_tab == PanelTab::Calendar
            }
            Section::Search => self.side_search_open(),
            Section::Modules => false,
        }
    }

    /// Čtvercová buňka s ikonou a podbarvením; `active` ji zvýrazní (u UFO záře).
    pub(super) fn icon_cell<'a>(
        &'a self,
        icon: Icon,
        active: bool,
        message: Message,
        tip: String,
        slot: Option<usize>,
    ) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let fg = style::color(if active { c.accent } else { c.fg });
        // Ikony sekcí podle sady tématu (UFO: vesmírné ikony Phosphor), ostatní Lucide.
        let cell = container(icons::themed_glyph(icon, self.theme.skin.icons, fg, 18.0))
            .center_x(Length::Fixed(ICON_CELL))
            .center_y(Length::Fixed(ICON_CELL));
        let style = if slot.is_some() {
            self.section_style()
        } else {
            self.highlight_style(style::RADIUS_ROW)
        };
        let lit = Highlight::new(cell, active, style, self.look.short(), self.look.epoch);
        let pressable = button(lit)
            .padding(0)
            .on_press(message)
            .style(|_, _| button::Style::default());
        // Najetí na ikonu sekce rozsvítí tažný paprsek (jen UFO s animacemi; jinak by každé
        // najetí zbytečně překreslovalo).
        let element: Element<'a, Message> = match slot.filter(|_| self.ufo_motion().beam) {
            Some(slot) => mouse_area(pressable)
                .on_enter(Message::Look(LookMessage::SectionHover(slot)))
                .into(),
            None => pressable.into(),
        };
        self.with_tip(element, tip)
    }

    /// Řada ikon: skrytí panelu, pak sekce zapnutých modulů. Po `per_line` buňkách se
    /// zalomí na další řádek, takže se v úzkém panelu nikdy neořízne.
    fn section_row(&self, per_line: usize) -> Element<'_, Message> {
        let hide = if self.mobile.compact() {
            Message::Drawer(None)
        } else {
            Message::ToggleSidePanel(Area::LeftPanel)
        };
        let mut cells = vec![self.icon_cell(
            Icon::PanelLeft,
            false,
            hide,
            keys::tip_of(&self.keymap, &tips::PANEL_HIDE),
            None,
        )];
        let mut slot = 0;
        for (section, icon, entry) in SECTIONS {
            if !self.section_on(section) {
                continue;
            }
            slot += 1;
            let tip = keys::tip_of(&self.keymap, &entry);
            cells.push(self.icon_cell(
                icon,
                self.section_active(section),
                Message::Look(LookMessage::Section(section)),
                tip,
                Some(slot),
            ));
        }
        let per_line = per_line.max(1);
        let mut lines = column![].spacing(ICON_GAP);
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            lines = lines.push(
                row(cells.by_ref().take(per_line))
                    .spacing(ICON_GAP)
                    .align_y(Alignment::Center),
            );
        }
        lines.into()
    }

    /// Malý nadpis skupiny (PŘIPNUTÉ, SOUBORY).
    pub(super) fn caption<'a>(&self, label: String) -> Element<'a, Message> {
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Semibold;
        text(label)
            .font(font)
            .size(self.theme.font.size - 2.0)
            .color(style::color(self.theme.colors.muted))
            .into()
    }

    /// Plochý řádek s ikonou a textem (připnuté, výsledky filtru, patička).
    fn icon_row<'a>(
        &self,
        icon: Icon,
        label: String,
        color: samar_theme::Rgba,
        message: Message,
    ) -> Element<'a, Message> {
        let size = self.theme.font.size;
        let theme = self.theme.clone();
        button(
            row![
                icons::themed_decor(
                    icon,
                    self.theme.skin.icons,
                    style::color(self.theme.colors.muted),
                    size.round()
                ),
                text(label)
                    .font(self.ui_font.font)
                    .size(size)
                    .color(style::color(color)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([3, 6])
        .width(Length::Fill)
        .on_press(message)
        .style(move |_, status| {
            let mut style = style::flat_button(&theme, false, status);
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                style.background = Some(style::color(theme.colors.selection).into());
            }
            style.border.radius = style::RADIUS_ROW.into();
            style
        })
        .into()
    }

    /// Hlavička vaultu: název s výběrem vaultu (cíl pro přesun do kořene, pravé tlačítko =
    /// menu), nová poznámka a nová složka.
    fn vault_header(&self, name: String) -> Element<'_, Message> {
        responsive(move |room| self.vault_header_row(&name, room.width))
            .height(Length::Shrink)
            .into()
    }

    /// Hlavička vaultu v panelu širokém `width`.
    fn vault_header_row(&self, name: &str, width: f32) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let size = self.theme.font.size;
        let dropping = self.drag.is_some() && self.hover.as_deref() == Some("");
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Bold;
        let theme = self.theme.clone();
        // V úzkém panelu se název zkrátí s výpustkou, aby nenarazil na ikony vpravo; celé
        // znění je v bublině.
        let chevron = (size * 0.9).round();
        let room = (width - 2.0 * (ICON_CELL + ICON_GAP) - 12.0 - 6.0 - chevron - 4.0).max(0.0);
        let shown = ellipsize(name, font, size + 2.0, room);
        let tip = if shown == name {
            "Vybrat vault".to_owned()
        } else {
            format!("{name} · vybrat vault")
        };
        let picker = button(
            row![
                text(shown)
                    .font(font)
                    .size(size + 2.0)
                    .color(style::color(c.heading))
                    .wrapping(text::Wrapping::None),
                icons::decor(
                    if self.look.vault_menu {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    style::color(c.muted),
                    chevron,
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 6])
        .on_press(Message::Look(LookMessage::ToggleVaultMenu))
        .style(move |_, status| {
            let mut style = style::flat_button(&theme, false, status);
            if dropping || matches!(status, button::Status::Hovered) {
                style.background = Some(style::color(theme.colors.selection).into());
            }
            style.border.radius = style::RADIUS_CONTROL.into();
            style
        });
        let picker = self.with_tip(picker, tip);
        let title = mouse_area(container(picker).width(Length::Fill))
            .on_enter(Message::HoverEnter(String::new()))
            .on_exit(Message::HoverLeave(String::new()))
            .on_right_press(Message::ContextMenu(String::new()));
        row![
            title,
            self.icon_cell(
                Icon::NewNote,
                false,
                Message::NewEntry(true),
                keys::tip_of(&self.keymap, &tips::NEW_NOTE),
                None,
            ),
            self.icon_cell(
                Icon::NewFolder,
                false,
                Message::NewEntry(false),
                keys::tip_of(&self.keymap, &tips::NEW_FOLDER),
                None,
            ),
        ]
        .spacing(ICON_GAP)
        .align_y(Alignment::Center)
        .into()
    }

    /// Výběr vaultu pod hlavičkou; při otevření krátce dojede na místo.
    fn vault_menu(&self) -> Element<'_, Message> {
        Appear::new(
            self.vault_menu_panel(),
            AppearStyle {
                cover: None,
                slide: 6.0,
            },
            self.look.short(),
        )
        .into()
    }

    /// Místo výběru vaultu: otevřený výběr, zavřený během doběhu (sroluje se), jinak nic.
    fn vault_menu_slot(&self) -> Element<'_, Message> {
        if self.look.vault_menu {
            return self.vault_menu();
        }
        match self.look.vault_menu_closed {
            Some(since) if motion::running(since, Instant::now(), self.look.short()) => {
                Collapse::new(self.vault_menu_panel(), since, self.look.short(), false).into()
            }
            _ => Space::new().height(Length::Shrink).into(),
        }
    }

    /// Výběr vaultu pod hlavičkou: nedávné vaulty a otevření jiné složky.
    fn vault_menu_panel(&self) -> Element<'_, Message> {
        let c = &self.theme.colors;
        let current = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.vault().root().to_owned());
        let mut list = column![].spacing(2);
        for path in self.recent.paths() {
            if current.as_deref() == Some(path.as_path()) {
                continue;
            }
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            let row = self.icon_row(
                Icon::FolderOpen,
                name,
                c.fg,
                Message::OpenVault(path.clone()),
            );
            list = list.push(self.with_tip(row, format!("Otevřít vault {}", path.display())));
        }
        let row = self.icon_row(
            Icon::FolderOpen,
            "Otevřít jinou složku…".to_owned(),
            c.accent,
            Message::PickVault,
        );
        list = list.push(self.with_tip(row, "Vybrat složku a otevřít ji jako vault".to_owned()));
        let theme = self.theme.clone();
        let menu = container(list)
            .padding(4)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(style::color(theme.colors.bg).into()),
                border: iced::Border {
                    color: style::color(theme.colors.border),
                    width: 1.0,
                    radius: style::RADIUS_CONTROL.into(),
                },
                shadow: style::glow(&theme, 0.6),
                ..container::Style::default()
            });
        menu.into()
    }

    /// Pole „Filtrovat soubory…“.
    fn tree_filter(&self) -> Element<'_, Message> {
        let theme = self.theme.clone();
        let field = text_input("Filtrovat soubory…", &self.look.filter)
            .id(tree_filter_id())
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([5, 8])
            .on_input(|filter| Message::Look(LookMessage::TreeFilter(filter)))
            .style(move |_, status| style::field(&theme, status));
        self.with_tip(
            field,
            "Ukázat jen poznámky, jejichž cesta obsahuje text".to_owned(),
        )
    }

    /// Připnuté položky (záložky vaultu).
    fn pinned<'a>(&'a self, bookmarks: &'a [String]) -> Element<'a, Message> {
        let mut list = column![self.caption("PŘIPNUTÉ".to_owned())].spacing(2);
        for path in bookmarks {
            let row = self.icon_row(
                Icon::Pin,
                note_name(path).to_owned(),
                self.theme.colors.fg,
                Message::OpenNote(path.clone()),
            );
            list = list.push(self.with_bubble(row, path.clone(), None));
        }
        list.into()
    }

    /// Nadpis stromu: počet poznámek a přepínač řazení.
    fn files_caption(&self, count: usize, sort: &'static str) -> Element<'_, Message> {
        responsive(move |room| self.files_caption_row(count, sort, room.width))
            .height(Length::Shrink)
            .into()
    }

    /// Nadpis stromu v panelu širokém `width`. Přepínač řazení se nikdy nezalomí; když se
    /// vedle něj nadpis nevejde, zkrátí se s výpustkou a celý je v bublině.
    fn files_caption_row(&self, count: usize, sort: &str, width: f32) -> Element<'_, Message> {
        let theme = self.theme.clone();
        let small = self.theme.font.size - 2.0;
        let sort_button = button(
            text(sort.to_owned())
                .font(self.ui_font.font)
                .size(small)
                .color(style::color(self.theme.colors.muted))
                .wrapping(text::Wrapping::None),
        )
        .padding([0, 4])
        .on_press(Message::CycleSort)
        .style(move |_, status| style::flat_button(&theme, false, status));
        let caption = format!("SOUBORY · {count}");
        let mut font = self.ui_font.font;
        font.weight = iced::font::Weight::Semibold;
        let room = (width - text_width(sort, self.ui_font.font, small) - 8.0 - 6.0).max(0.0);
        let shown = ellipsize(&caption, font, small, room);
        let title: Element<'_, Message> = if shown == caption {
            self.caption(caption)
        } else {
            self.with_tip(
                text(shown)
                    .font(font)
                    .size(small)
                    .color(style::color(self.theme.colors.muted))
                    .wrapping(text::Wrapping::None),
                format!(
                    "Soubory: {}",
                    super::bars::plural(count, "poznámka", "poznámky", "poznámek")
                ),
            )
        };
        row![
            title,
            Space::new().width(Length::Fill),
            self.with_tip(
                sort_button,
                format!("Řazení stromu: {sort} (kliknutím změnit)")
            ),
        ]
        .align_y(Alignment::Center)
        .into()
    }

    /// Strom souborů, nebo při vyplněném filtru seznam odpovídajících poznámek. `height`
    /// je `Fill`, nebo `Shrink`, když pod stromem může být ilustrace tématu (zbytek místa).
    fn tree_list(&self, height: Length) -> Element<'_, Message> {
        let Some(workspace) = &self.workspace else {
            return Space::new().into();
        };
        let theme = self.theme.clone();
        let base = self.theme();
        let content: Element<'_, Message> = if self.look.filter.trim().is_empty() {
            let active = workspace.note().map(|note| note.relative());
            let cover = style::color(self.theme.colors.surface);
            let rows = workspace.rows().iter().map(|entry| {
                let row = self.tree_row(entry, active == Some(entry.path.as_str()));
                let row: Element<'_, Message> = Appear::new(
                    row,
                    AppearStyle {
                        cover: Some(cover),
                        slide: 4.0,
                    },
                    self.look.short(),
                )
                .into();
                (row_key(&entry.path), row)
            });
            keyed_column(rows).into()
        } else {
            let found = crate::workspace::filter_notes(workspace.notes(), &self.look.filter);
            let mut list = column![].spacing(1);
            if found.is_empty() {
                list = list.push(self.label("Nic neodpovídá.", self.theme.colors.muted));
            }
            for path in found.into_iter().take(FILTER_LIMIT) {
                let row = self.icon_row(
                    Icon::Note,
                    path.strip_suffix(".md").unwrap_or(path).to_owned(),
                    self.theme.colors.fg,
                    Message::OpenNote(path.to_owned()),
                );
                list = list.push(self.with_bubble(row, path.to_owned(), None));
            }
            list.into()
        };
        // Místo vpravo pro posuvník, aby nepřekryl počty ve složkách.
        scrollable(container(content).padding(iced::Padding {
            right: 12.0,
            ..iced::Padding::ZERO
        }))
        .id(tree::tree_scroll_id())
        .width(Length::Fill)
        .height(height)
        .style(move |_, status| style::scroll(&theme, &base, status))
        .into()
    }

    /// Patička: Koš a otevření složky vaultu ve správci souborů. V úzkém panelu se odkaz na
    /// složku zkrátí na ikonu s bublinou, aby se popisek „Koš“ nikdy nesmáčkl.
    fn panel_footer(&self) -> Element<'_, Message> {
        if !crate::system::HAS_FILE_MANAGER {
            return self.trash_row();
        }
        let full = footer_full_width(self.ui_font.font, self.theme.font.size);
        responsive(move |room| {
            let mut footer = row![self.trash_row()].spacing(4).align_y(Alignment::Center);
            footer = if room.width >= full {
                footer.push(self.vault_folder_link())
            } else {
                footer.push(self.icon_cell(
                    Icon::FolderOpen,
                    false,
                    Message::Look(LookMessage::OpenVaultFolder),
                    VAULT_FOLDER.to_owned(),
                    None,
                ))
            };
            footer.into()
        })
        .height(Length::Shrink)
        .into()
    }

    /// Řádek „Koš“ v patičce.
    fn trash_row(&self) -> Element<'_, Message> {
        let row = self.icon_row(
            Icon::Trash,
            "Koš".to_owned(),
            self.theme.colors.fg,
            Message::OpenDeletedView,
        );
        self.with_tip(row, "Koš a historie smazaných poznámek".to_owned())
    }

    /// Odkaz „Otevřít složku vaultu ›“ s textem.
    fn vault_folder_link(&self) -> Element<'_, Message> {
        let theme = self.theme.clone();
        let link = button(
            text(format!("{VAULT_FOLDER} ›"))
                .font(self.ui_font.font)
                .size(self.theme.font.size - 1.0)
                .color(style::color(self.theme.colors.muted))
                .wrapping(text::Wrapping::None),
        )
        .padding([3, 6])
        .on_press(Message::Look(LookMessage::OpenVaultFolder))
        .style(move |_, status| style::flat_button(&theme, false, status));
        self.with_tip(link, "Otevřít složku vaultu ve správci souborů".to_owned())
    }

    /// Nastavení úplně dole, samostatně pod čarou.
    fn panel_settings(&self) -> Element<'_, Message> {
        let line = style::color(self.theme.colors.border);
        let settings = Message::Bar(super::touch_bar::BarAction::Settings);
        let label = keys::tip_of(&self.keymap, &tips::SETTINGS);
        let row = self.icon_row(
            Icon::Settings,
            "Nastavení".to_owned(),
            self.theme.colors.fg,
            settings,
        );
        column![
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(line.into()),
                    ..container::Style::default()
                }),
            self.with_tip(row, label),
        ]
        .spacing(6)
        .into()
    }

    /// Řada ikon s tažným paprskem (UFO): krátce vzplane pod ikonou, na kterou ukazatel najel.
    /// Paprsek zůstane v pásu řady ikon a mezery pod ní, na hlavičku vaultu nedosáhne.
    /// V úzkém panelu se řada zalomí (`icons_per_line`); jen během vysouvání panelu zůstane
    /// v jednom řádku a ořízne se, jinak by strom pod ní během animace poskakoval.
    pub(super) fn section_row_with_beam(&self) -> Element<'_, Message> {
        responsive(move |size| {
            let per_line = if self.look.panel.is_some() {
                usize::MAX
            } else {
                icons_per_line(size.width)
            };
            let (x, y) = self
                .look
                .beam
                .map_or((0.0, 0.0), |(slot, _)| icon_center(slot, per_line));
            let beam = Beam {
                color: style::color(self.theme.colors.accent),
                origin: x,
                from: y + 7.0,
                since: self
                    .look
                    .beam
                    .filter(|_| self.ufo_motion().beam)
                    .map(|(_, since)| since),
            };
            // Plátno je nahoře, ale ukazatel nezachytí, takže najetí na ikonu dál funguje.
            stack![
                column![self.section_row(per_line), Space::new().height(BEAM_DROP)],
                canvas(beam).width(Length::Fill).height(Length::Fill),
            ]
            .into()
        })
        .height(Length::Shrink)
        .into()
    }

    /// Celý levý panel.
    pub(crate) fn left_panel(&self) -> Element<'_, Message> {
        let Some(workspace) = &self.workspace else {
            return self.left_panel_without_vault();
        };
        // Fulltext v panelu (UX-21) zabere místo filtru a stromu; patička zůstane.
        if let Some(search) = self.side_search.as_ref().filter(|_| !self.mobile.compact()) {
            let body = column![
                self.vault_header(workspace.vault().name()),
                self.vault_menu_slot(),
                self.side_search_view(search),
                self.panel_footer(),
                self.panel_settings(),
            ]
            .spacing(8);
            return container(column![
                self.section_row_with_beam(),
                container(body).padding([8, 0]),
            ])
            .padding(PANEL_PAD)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        }
        let mut body = column![
            self.vault_header(workspace.vault().name()),
            self.vault_menu_slot(),
            self.tree_filter(),
        ]
        .spacing(8);
        if !workspace.bookmarks().is_empty() && self.look.filter.trim().is_empty() {
            body = body.push(self.pinned(workspace.bookmarks()));
        }
        // Ilustrace tématu (UFO) jen ve volném místě pod stromem: strom dostane místo první
        // a obrázek se ukáže, jen když se do zbytku vejde celý. Strom s ilustrací je uvnitř
        // `responsive`, aby strom nepřebral místo patičce, která následuje (ta se rozloží
        // dřív než plocha `Fill`).
        let art = self.placed(
            ArtSlot::PanelBottom,
            Fit::Width { max: 480.0 },
            Horizontal::Center,
        );
        body = body.push(self.files_caption(workspace.notes().len(), workspace.sort().label()));
        // Hvězdy tématu (UFO) jsou jen ve stejném volném místě, ne pod řádky stromu.
        body = if art.is_some() || self.theme.effects.stars {
            body.push(responsive(move |_| {
                column![self.tree_list(Length::Shrink)]
                    .push(self.panel_spare(art))
                    .spacing(8)
                    .into()
            }))
        } else {
            body.push(self.tree_list(Length::Fill))
        };
        body = body.push(self.panel_footer()).push(self.panel_settings());
        let content = column![
            self.section_row_with_beam(),
            container(body).padding([8, 0]),
        ];
        container(content)
            .padding(PANEL_PAD)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Panel bez vaultu (úzké okno): otevření složky a nedávné vaulty.
    fn left_panel_without_vault(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let mut body = column![self.label("Žádný vault", colors.muted)].spacing(4);
        body = body.push(self.link("Otevřít složku…".into(), true, Message::PickVault));
        if !self.recent.paths().is_empty() {
            body = body.push(self.label("Nedávné", colors.muted));
            for path in self.recent.paths() {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                body = body.push(self.link(name, false, Message::OpenVault(path.clone())));
            }
        }
        container(body)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Barva textu řádku stromu: aktivní nadpisovou barvou, jinak barvou z `.samar/tree.toml`.
pub(crate) fn row_color(
    theme: &samar_theme::Theme,
    active: bool,
    styled: Option<(u8, u8, u8)>,
) -> Color {
    match (active, styled) {
        (true, _) => style::color(theme.colors.heading),
        (false, Some((r, g, b))) => Color::from_rgb8(r, g, b),
        (false, None) => style::color(theme.colors.fg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::modules::ModuleToggle;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn a_disabled_module_has_no_section_icon() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(app.section_on(Section::Graph));
        let _ = app.update(Message::ToggleModule(ModuleToggle {
            id: GRAPH,
            enable: false,
        }));
        assert!(!app.section_on(Section::Graph));
        assert!(app.section_on(Section::Home));
    }

    #[test]
    fn home_section_opens_the_home_tab_and_modules_open_settings() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let _ = app.update(Message::Look(LookMessage::Section(Section::Home)));
        assert!(app.section_active(Section::Home));
        let _ = app.update(Message::Look(LookMessage::Section(Section::Modules)));
        // Ikona Moduly otevře Nastavení na první skupině modulů.
        assert_eq!(
            app.settings.as_ref().map(|window| window.section),
            Some(samar_core::ModuleGroup::ALL[0].id())
        );
    }

    #[test]
    fn the_filter_narrows_the_tree_to_matching_notes() {
        let dir = vault_dir(&[("Projekty/Samar.md", "x"), ("Deník.md", "y")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let workspace = app.workspace.as_ref().map(|w| w.notes().to_vec());
        assert_eq!(workspace.map(|n| n.len()), Some(2));
        let _ = app.update(Message::Look(LookMessage::TreeFilter("sam".into())));
        let notes = app
            .workspace
            .as_ref()
            .map(|w| crate::workspace::filter_notes(w.notes(), &app.look.filter).len());
        assert_eq!(notes, Some(1));
        assert_eq!(
            app.workspace.as_ref().map(|w| w.note_count("Projekty")),
            Some(1)
        );
    }

    #[test]
    fn the_footer_link_shortens_before_the_trash_label_would_shrink() {
        let font = iced::Font::default();
        let full = footer_full_width(font, 13.0);
        let link = text_width("Otevřít složku vaultu ›", font, 12.0);
        let trash = text_width("Koš", font, 13.0);
        assert!(link > 60.0 && trash > 10.0, "{link} {trash}");
        assert!(full > link + trash, "{full}");
        assert!(footer_full_width(font, 16.0) > full);
    }

    #[test]
    fn beam_slots_sit_under_the_icons() {
        let x = |slot| icon_center(slot, usize::MAX).0;
        assert!(x(1) > x(0));
        assert!((x(1) - x(0) - (ICON_CELL + ICON_GAP)).abs() < 1e-3);
        assert!((x(0) - ICON_CELL / 2.0).abs() < 1e-3);
        // Zalomená řada: čtvrtá buňka při třech na řádek je pod první.
        let (first, fourth) = (icon_center(0, 3), icon_center(3, 3));
        assert!((first.0 - fourth.0).abs() < 1e-3);
        assert!((fourth.1 - first.1 - (ICON_CELL + ICON_GAP)).abs() < 1e-3);
    }

    #[test]
    fn as_many_icons_fit_on_a_line_as_the_width_allows() {
        let width = |cells: f32| cells * ICON_CELL + (cells - 1.0) * ICON_GAP;
        assert_eq!(icons_per_line(width(7.0)), 7);
        assert_eq!(icons_per_line(width(7.0) - 1.0), 6);
        assert_eq!(icons_per_line(width(3.0) + 1.0), 3);
        assert_eq!(icons_per_line(10.0), 1);
        assert_eq!(icons_per_line(0.0), 1);
        assert_eq!(icons_per_line(f32::NAN), 1);
        assert_eq!(icons_per_line(f32::INFINITY), usize::MAX);
    }
}
