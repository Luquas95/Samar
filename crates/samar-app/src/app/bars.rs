//! Lišty a stavový řádek: plovoucí formátovací lišta nad výběrem (cMenu), konfigurovatelná
//! lišta poznámky (Note Toolbar, `[[toolbar.item]]`), osnova v pravém panelu a počet slov
//! a znaků ve stavovém řádku.

use iced::widget::{button, column, container, row, text};
use iced::{Element, Length, Padding, Task};
use samar_core::{ToolbarCommand, ToolbarItem};
use samar_md::Wrap;

use super::format::FormatAction;
use super::{Message, Samar, keys};
use crate::editor_view::{Action, LinkRequest};
use crate::style;

/// Výška plovoucí lišty nad výběrem.
const SELECTION_BAR_HEIGHT: f32 = 30.0;

/// Volby lišt a stavového řádku z `config.toml` vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bars {
    /// Plovoucí lišta nad výběrem (`[toolbar] selection`).
    pub selection: bool,
    /// Počet slov a znaků ve stavovém řádku (`[status] word-count`).
    pub word_count: bool,
    /// Položky lišty poznámky (`[[toolbar.item]]`).
    pub items: Vec<ToolbarItem>,
}

impl Default for Bars {
    fn default() -> Self {
        Self {
            selection: true,
            word_count: true,
            items: Vec::new(),
        }
    }
}

/// Co je v pravém panelu vidět.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PanelTab {
    #[default]
    Links,
    Outline,
    Properties,
    Tags,
    /// Kalendář denních poznámek.
    Calendar,
}

/// Tlačítka plovoucí lišty: popisek, značka a text bubliny ze společné tabulky.
/// Zvýraznění je `==`, ne „H“: v editační liště „H“ znamená nadpis (UX-12).
const SELECTION_BUTTONS: [(&str, Wrap, samar_core::tips::Tip); 6] = [
    ("B", Wrap::Bold, samar_core::tips::FORMAT_BOLD),
    ("I", Wrap::Italic, samar_core::tips::FORMAT_ITALIC),
    ("S", Wrap::Strike, samar_core::tips::FORMAT_STRIKE),
    ("==", Wrap::Highlight, samar_core::tips::FORMAT_HIGHLIGHT),
    ("</>", Wrap::Code, samar_core::tips::FORMAT_CODE),
    ("[[ ]]", Wrap::Link, samar_core::tips::FORMAT_LINK),
];

/// Mezera mezi plovoucí lištou a textem.
const SELECTION_BAR_GAP: f32 = 6.0;

/// Horní okraj plovoucí lišty nad výběrem (UX-12): nad řádkem nad výběrem s odstupem, aby
/// lišta nezakryla výběr ani řádek nad ním. Když se tam nevejde, je pod výběrem.
/// `row_above` je horní okraj řádku nad výběrem (u výběru na prvním viditelném řádku jeho
/// vlastní horní okraj), `selection_bottom` spodní okraj výběru.
fn selection_bar_top(row_above: f32, selection_bottom: f32, viewport_height: f32) -> f32 {
    let above = row_above - SELECTION_BAR_HEIGHT - SELECTION_BAR_GAP;
    if above >= 0.0 {
        above
    } else {
        (selection_bottom + SELECTION_BAR_GAP)
            .min((viewport_height - SELECTION_BAR_HEIGHT).max(0.0))
    }
}

/// Český tvar podle počtu: 1 slovo, 2–4 slova, 0 a 5+ slov.
pub(crate) fn plural(count: usize, one: &str, few: &str, many: &str) -> String {
    let form = match count {
        1 => one,
        2..=4 => few,
        _ => many,
    };
    format!("{count} {form}")
}

impl Samar {
    /// Načte volby lišt z vaultu; neznámé akce a chybné položky ohlásí upozorněním.
    pub(super) fn load_bars(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let (items, mut warnings) = workspace.toolbar_items();
        for item in &items {
            if let ToolbarCommand::Action(action) = &item.command
                && keys::message(action).is_none()
            {
                warnings.push(format!(
                    "Lišta poznámky: neznámá akce „{action}“ u položky „{}“.",
                    item.label
                ));
            }
        }
        self.bars = Bars {
            selection: workspace.selection_toolbar(),
            word_count: workspace.word_count(),
            items,
        };
        if !warnings.is_empty() && self.notice.is_none() {
            self.notice = Some(warnings.join(" "));
        }
    }

    /// Provede položku lišty poznámky.
    pub(super) fn run_toolbar_item(&mut self, index: usize) -> Task<Message> {
        let Some(item) = self.bars.items.get(index).cloned() else {
            return Task::none();
        };
        match item.command {
            ToolbarCommand::Action(action) => match keys::message(&action) {
                Some(message) => self.update(message),
                None => Task::none(),
            },
            ToolbarCommand::Insert(_) if self.text_hidden() => Task::none(),
            ToolbarCommand::Insert(text) => {
                self.insert_text(&text);
                self.editor.request_focus();
                Task::none()
            }
            ToolbarCommand::Open(target) => {
                let link = samar_md::parse(&format!("[[{target}]]"))
                    .links
                    .into_iter()
                    .next();
                match link {
                    Some(link) => self.follow_link(LinkRequest {
                        link,
                        new_tab: false,
                        source: String::new(),
                    }),
                    None => self.notice = Some(format!("Lišta poznámky: neplatný cíl „{target}“.")),
                }
                Task::none()
            }
        }
    }

    /// Přesune kurzor na řádek (osnova) a vrátí fokus editoru.
    pub(super) fn goto_line(&mut self, line: usize) {
        self.editor.apply(Action::GotoLine(line));
        self.editor.request_focus();
    }

    /// Mění položka lišty text u kurzoru? Na nástěnce se pak neukazuje.
    fn item_needs_text(&self, item: &ToolbarItem) -> bool {
        match &item.command {
            ToolbarCommand::Action(action) => {
                keys::message(action).is_some_and(|m| self.blocked_by_hidden_text(&m))
            }
            ToolbarCommand::Insert(_) => true,
            ToolbarCommand::Open(_) => false,
        }
    }

    /// Položky lišty poznámky pro otevřenou poznámku (podle složky).
    pub(super) fn toolbar_items_for_note(&self) -> Vec<(usize, &ToolbarItem)> {
        let relative = self
            .workspace
            .as_ref()
            .and_then(|workspace| workspace.note())
            .map(|note| note.relative().to_owned());
        let Some(relative) = relative else {
            return Vec::new();
        };
        let hidden = self.text_hidden();
        self.bars
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.applies_to(&relative))
            .filter(|(_, item)| !hidden || !self.item_needs_text(item))
            .collect()
    }

    /// Lišta poznámky nad editorem; bez položek není vidět.
    pub(crate) fn note_toolbar(&self) -> Option<Element<'_, Message>> {
        if !self.module_on(super::modules::NOTE_TOOLBAR) {
            return None;
        }
        let items = self.toolbar_items_for_note();
        if items.is_empty() {
            return None;
        }
        let mut bar = row![].spacing(4);
        for (index, item) in items {
            let theme = self.theme.clone();
            // Bublina řekne, co položka udělá; zkratka akce je z mapy kláves (ADR 0056).
            let tip = match &item.command {
                ToolbarCommand::Action(action) => keys::tip(&self.keymap, &item.label, action),
                ToolbarCommand::Insert(text) => format!("Vložit „{}“", text.trim()),
                ToolbarCommand::Open(target) => format!("Otevřít [[{target}]]"),
            };
            bar = bar.push(
                self.with_tip(
                    button(
                        text(item.label.clone())
                            .font(self.ui_font.font)
                            .size(self.theme.font.size),
                    )
                    .padding([2, 8])
                    .on_press(Message::ToolbarItem(index))
                    .style(move |_, status| style::flat_button(&theme, false, status)),
                    tip,
                ),
            );
        }
        let border = style::color(self.theme.colors.border);
        Some(
            container(bar)
                .padding([4, 12])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: border,
                        width: 0.0,
                        radius: 0.0.into(),
                    },
                    ..container::Style::default()
                })
                .into(),
        )
    }

    /// Je zapnutá formátovací lišta u výběru? S dotykem ji nahrazuje editační lišta: dotyk na
    /// plovoucí lištu by vzal i editor pod ní a výběr zrušil.
    pub(crate) fn formats_at_selection(&self) -> bool {
        self.bars.selection && !self.touch_ui() && self.module_on(super::modules::SELECTION_TOOLBAR)
    }

    /// Plovoucí formátovací lišta nad výběrem aktivního editoru (jen při psaní, jeden výběr).
    pub(crate) fn selection_toolbar(&self) -> Option<Element<'_, Message>> {
        let editor = self.editor.editor();
        if !self.formats_at_selection()
            || !self.editor.is_editable()
            || self.editor.is_suspended()
            || editor.has_multiple_cursors()
            || editor.selection().is_empty()
        {
            return None;
        }
        let rects = self.editor.selection_rects();
        let first = rects.first()?;
        let last = rects.last()?;
        let viewport = self.editor.viewport();
        let width = SELECTION_BUTTONS.len() as f32 * 44.0 + 8.0;
        let top = selection_bar_top(
            self.editor.row_top_above(first.y).unwrap_or(first.y),
            last.y + last.height,
            viewport.height,
        );
        let left = first.x.min((viewport.width - width).max(0.0)).max(0.0);

        let mut bar = row![].spacing(2);
        for (label, wrap, entry) in SELECTION_BUTTONS {
            let theme = self.theme.clone();
            let mut font = self.ui_font.font;
            match wrap {
                Wrap::Bold => font.weight = iced::font::Weight::Bold,
                Wrap::Italic => font.style = iced::font::Style::Italic,
                _ => {}
            }
            let tip = keys::tip_of(&self.keymap, &entry);
            bar = bar.push(
                self.with_tip(
                    button(
                        container(text(label).font(font).size(self.theme.font.size))
                            .center_x(Length::Fill),
                    )
                    .width(Length::Fixed(42.0))
                    .padding([3, 2])
                    .on_press(Message::Format(FormatAction::Wrap(wrap)))
                    .style(move |_, status| style::flat_button(&theme, false, status)),
                    tip,
                ),
            );
        }
        let border = style::color(self.theme.colors.border);
        let background = style::color(self.theme.colors.bg);
        let panel = container(bar).padding(3).style(move |_| container::Style {
            background: Some(iced::Background::Color(background)),
            border: iced::Border {
                color: border,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        });
        Some(
            container(panel)
                .padding(Padding {
                    top,
                    left,
                    right: 0.0,
                    bottom: 0.0,
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        )
    }

    /// Počet slov a znaků pro stavový řádek (s výběrem jen výběru).
    pub(crate) fn word_count_text(&self) -> Option<String> {
        if !self.bars.word_count || !self.module_on(super::modules::WORD_COUNT) {
            return None;
        }
        Some(match self.editor.selection_stats() {
            Some(stats) => format!(
                "výběr: {} · {}",
                plural(stats.words, "slovo", "slova", "slov"),
                plural(stats.characters, "znak", "znaky", "znaků")
            ),
            None => {
                let stats = self.editor.text_stats();
                format!(
                    "{} · {}",
                    plural(stats.words, "slovo", "slova", "slov"),
                    plural(stats.characters, "znak", "znaky", "znaků")
                )
            }
        })
    }

    /// Osnova aktivní poznámky: nadpisy odsazené podle úrovně, aktuální sekce zvýrazněná.
    pub(crate) fn outline_view(&self) -> Element<'_, Message> {
        let headings = self.editor.outline();
        if headings.is_empty() {
            return self.label("Poznámka nemá nadpisy.", self.theme.colors.muted);
        }
        let top = headings
            .iter()
            .map(|(_, level, _)| *level)
            .min()
            .unwrap_or(1);
        let cursor = self.editor.editor().cursor().line;
        let current = headings.iter().rposition(|(line, _, _)| *line <= cursor);
        let mut list = column![].spacing(0);
        for (index, (line, level, title)) in headings.into_iter().enumerate() {
            let indent = f32::from(level - top) * 14.0;
            let label = if title.is_empty() {
                "(bez názvu)".to_owned()
            } else {
                title
            };
            list = list.push(
                container(self.panel_focus_frame(
                    self.link(label, current == Some(index), Message::GotoLine(line)),
                    index,
                ))
                .padding(Padding {
                    left: indent,
                    ..Padding::ZERO
                }),
            );
        }
        list.into()
    }
}

#[cfg(test)]
mod tests {
    use super::{SELECTION_BAR_GAP, SELECTION_BAR_HEIGHT, plural, selection_bar_top};

    #[test]
    fn selection_bar_stays_above_the_row_above_or_goes_below() {
        // Výběr na řádku 100–120, řádek nad ním začíná na 80: lišta končí nad ním.
        let top = selection_bar_top(80.0, 120.0, 600.0);
        assert!(top + SELECTION_BAR_HEIGHT + SELECTION_BAR_GAP <= 80.0 + 0.01);
        // Nahoře není místo: lišta je pod výběrem, nezakryje ho.
        let top = selection_bar_top(10.0, 40.0, 600.0);
        assert!(top >= 40.0, "{top}");
        // Ani u spodního okraje nevyjede z editoru.
        let top = selection_bar_top(5.0, 590.0, 600.0);
        assert!(top + SELECTION_BAR_HEIGHT <= 600.0 + 0.01);
    }

    #[test]
    fn czech_plurals() {
        assert_eq!(plural(0, "slovo", "slova", "slov"), "0 slov");
        assert_eq!(plural(1, "slovo", "slova", "slov"), "1 slovo");
        assert_eq!(plural(3, "slovo", "slova", "slov"), "3 slova");
        assert_eq!(plural(5, "slovo", "slova", "slov"), "5 slov");
        assert_eq!(plural(22, "znak", "znaky", "znaků"), "22 znaků");
    }
}
