//! Nástěnka Kanban nad `.md` souborem (formát pluginu Kanban): poznámka s `kanban-plugin` ve
//! frontmatteru se v aktivním panelu ukáže jako sloupce s kartami místo editoru. Karty jde
//! přetáhnout (i v rámci sloupce), zaškrtnout a přidat, sloupce přidat. Každá úprava je jedna
//! změna textu editoru (undo, automatické uložení); úpravy dělá `samar_md::kanban`.
//! Přepínač „Markdown“ ukáže zdroj v editoru.

use std::collections::{HashMap, HashSet};

use iced::widget::{
    Space, checkbox, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Element, Length};
use samar_md::Board;

use super::{Message, Samar};
use crate::style;

/// Zpráva nástěnky.
#[derive(Debug, Clone)]
pub(crate) enum BoardMessage {
    /// Ukázat zdroj (`true`) nebo nástěnku.
    Markdown(bool),
    DragStart {
        lane: usize,
        card: usize,
    },
    /// Ukazatel je nad pozicí `index` ve sloupci `lane` (před kartou, nebo na konci).
    Hover {
        lane: usize,
        index: usize,
    },
    Toggle {
        lane: usize,
        card: usize,
    },
    NewCard(usize, String),
    AddCard(usize),
    NewLane(String),
    AddLane,
}

/// Stav nástěnek (na poznámku).
#[derive(Debug, Clone, Default)]
pub(crate) struct BoardState {
    /// Poznámky, které se ukazují jako Markdown.
    markdown: HashSet<String>,
    dragged: Option<(usize, usize)>,
    hover: Option<(usize, usize)>,
    new_cards: HashMap<usize, String>,
    new_lane: String,
}

impl Samar {
    /// Cesta otevřené poznámky, je-li to nástěnka a má se ukázat jako nástěnka.
    pub(crate) fn board_note(&self) -> Option<String> {
        if !self.module_on(super::modules::KANBAN) {
            return None;
        }
        let path = self
            .workspace
            .as_ref()?
            .note()
            .map(|note| note.relative().to_owned())?;
        if self.board.markdown.contains(&path) {
            return None;
        }
        samar_md::is_kanban(&self.editor.editor().text()).then_some(path)
    }

    /// Je otevřená poznámka nástěnka zobrazená jako Markdown?
    pub(crate) fn board_as_markdown(&self) -> bool {
        self.module_on(super::modules::KANBAN)
            && self
                .workspace
                .as_ref()
                .and_then(|ws| ws.note())
                .is_some_and(|note| self.board.markdown.contains(note.relative()))
            && samar_md::is_kanban(&self.editor.editor().text())
    }

    /// Nahradí text poznámky výsledkem úpravy nástěnky (jedno undo).
    fn apply_board(&mut self, change: impl FnOnce(&str) -> Option<String>) {
        let before = self.editor.editor().text();
        let Some(after) = change(&before) else {
            return;
        };
        if after != before && self.editor.replace_all_text(&after) {
            self.touch_autosave();
        }
    }

    pub(super) fn board_message(&mut self, message: BoardMessage) {
        let path = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned());
        match message {
            BoardMessage::Markdown(show) => {
                if let Some(path) = path {
                    if show {
                        self.board.markdown.insert(path);
                    } else {
                        self.board.markdown.remove(&path);
                    }
                }
            }
            BoardMessage::DragStart { lane, card } => {
                self.board.dragged = Some((lane, card));
                self.board.hover = None;
            }
            BoardMessage::Hover { lane, index } => self.board.hover = Some((lane, index)),
            BoardMessage::Toggle { lane, card } => {
                self.apply_board(|text| samar_md::toggle_card(text, lane, card));
            }
            BoardMessage::NewCard(lane, value) => {
                self.board.new_cards.insert(lane, value);
            }
            BoardMessage::AddCard(lane) => {
                let title = self.board.new_cards.remove(&lane).unwrap_or_default();
                self.apply_board(|text| samar_md::add_card(text, lane, &title));
            }
            BoardMessage::NewLane(value) => self.board.new_lane = value,
            BoardMessage::AddLane => {
                let title = std::mem::take(&mut self.board.new_lane);
                self.apply_board(|text| samar_md::add_lane(text, &title));
            }
        }
    }

    /// Puštění karty: přesune ji na pozici pod ukazatelem. Vrací `false`, když se nic netáhlo.
    pub(super) fn board_pointer_released(&mut self) -> bool {
        let Some((lane, card)) = self.board.dragged.take() else {
            return false;
        };
        if let Some((to, index)) = self.board.hover.take() {
            self.apply_board(|text| samar_md::move_card(text, lane, card, to, index));
        }
        true
    }

    /// Nástěnka: sloupce s kartami, přidání karty a sloupce, přepínač Markdown.
    pub(crate) fn board_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let msg = |m: BoardMessage| Message::Board(m);
        let board = Board::parse(&self.editor.editor().text());
        let dragging = self.board.dragged.is_some();
        let accent = style::color(colors.accent);
        let border = style::color(colors.border);
        let hovered =
            |lane: usize, index: usize| dragging && self.board.hover == Some((lane, index));

        let mut lanes = row![].spacing(10);
        for (lane_index, lane) in board.lanes.iter().enumerate() {
            let title = if lane.complete {
                format!("{} ✓ · {}", lane.title, lane.cards.len())
            } else {
                format!("{} · {}", lane.title, lane.cards.len())
            };
            let mut cards = column![self.label(title, colors.accent)].spacing(6);
            for (card_index, card) in lane.cards.iter().enumerate() {
                let marker = hovered(lane_index, card_index);
                let toggle = msg(BoardMessage::Toggle {
                    lane: lane_index,
                    card: card_index,
                });
                let content = container(
                    row![
                        checkbox(card.checked)
                            .size(size * 0.9)
                            .style({
                                let theme = self.theme.clone();
                                move |_, status| style::checkbox(&theme, status)
                            })
                            .on_toggle(move |_| toggle.clone()),
                        text(card.text.clone())
                            .font(self.ui_font.font)
                            .size(size)
                            .color(style::color(if card.checked {
                                colors.muted
                            } else {
                                colors.fg
                            }))
                            .width(Length::Fill),
                    ]
                    .spacing(6),
                )
                .padding([4, 6])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: border,
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..container::Style::default()
                });
                // Čára nad kartou ukazuje, kam se tahaná karta vloží.
                cards = cards.push(
                    container(Space::new().height(Length::Fixed(2.0)))
                        .width(Length::Fill)
                        .style(move |_| container::Style {
                            background: marker.then_some(iced::Background::Color(accent)),
                            ..container::Style::default()
                        }),
                );
                cards = cards.push(
                    mouse_area(content)
                        .on_press(msg(BoardMessage::DragStart {
                            lane: lane_index,
                            card: card_index,
                        }))
                        .on_enter(msg(BoardMessage::Hover {
                            lane: lane_index,
                            index: card_index,
                        }))
                        .interaction(iced::mouse::Interaction::Grab),
                );
            }
            let end = lane.cards.len();
            let marker = hovered(lane_index, end);
            let new_card = self
                .board
                .new_cards
                .get(&lane_index)
                .cloned()
                .unwrap_or_default();
            cards = cards.push(
                mouse_area(
                    container(
                        text_input("+ karta", &new_card)
                            .font(self.ui_font.font)
                            .size(size)
                            .padding([3, 6])
                            .on_input(move |v| msg(BoardMessage::NewCard(lane_index, v)))
                            .on_submit(msg(BoardMessage::AddCard(lane_index))),
                    )
                    .padding([4, 0])
                    .style(move |_| container::Style {
                        border: iced::Border {
                            color: if marker {
                                accent
                            } else {
                                iced::Color::TRANSPARENT
                            },
                            width: 1.0,
                            radius: 3.0.into(),
                        },
                        ..container::Style::default()
                    }),
                )
                .on_enter(msg(BoardMessage::Hover {
                    lane: lane_index,
                    index: end,
                })),
            );
            let theme = self.theme.clone();
            let base = self.theme();
            lanes = lanes.push(
                container(
                    scrollable(cards.padding(6))
                        .height(Length::Fill)
                        .style(move |_, status| style::scroll(&theme, &base, status)),
                )
                .width(Length::Fixed(260.0))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: border,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..container::Style::default()
                }),
            );
        }
        lanes = lanes.push(
            column![
                text_input("+ sloupec", &self.board.new_lane)
                    .font(self.ui_font.font)
                    .size(size)
                    .padding([3, 6])
                    .on_input(move |v| msg(BoardMessage::NewLane(v)))
                    .on_submit(msg(BoardMessage::AddLane)),
            ]
            .width(Length::Fixed(200.0)),
        );
        let theme = self.theme.clone();
        let base = self.theme();
        let header = row![
            self.label("Nástěnka Kanban", colors.muted),
            Space::new().width(Length::Fill),
            self.link_small(
                "Zobrazit Markdown",
                false,
                msg(BoardMessage::Markdown(true))
            ),
        ]
        .align_y(iced::Alignment::Center);
        column![
            header,
            scrollable(lanes)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::default()
                ))
                .height(Length::Fill)
                .style(move |_, status| style::scroll(&theme, &base, status)),
        ]
        .spacing(8)
        .into()
    }

    /// Lišta nad zdrojem nástěnky s návratem na nástěnku.
    pub(crate) fn board_markdown_bar(&self) -> Element<'_, Message> {
        row![
            self.label("Nástěnka Kanban (Markdown)", self.theme.colors.muted),
            Space::new().width(Length::Fill),
            self.link_small(
                "Zobrazit nástěnku",
                true,
                Message::Board(BoardMessage::Markdown(false))
            ),
        ]
        .padding([4, 12])
        .align_y(iced::Alignment::Center)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    const BOARD: &str = "---\nkanban-plugin: basic\n---\n\n## A\n\n- [ ] Jedna\n- [ ] Dvě\n\n## B\n\n**Complete**\n";

    #[test]
    fn kanban_note_shows_a_board_and_edits_its_text() {
        let dir = vault_dir(&[("n.md", BOARD), ("p.md", "# obyčejná")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("p.md");
        assert_eq!(app.board_note(), None);
        app.open_note("n.md");
        assert_eq!(app.board_note().as_deref(), Some("n.md"));

        // Přetažení druhé karty do sloupce hotových ji zaškrtne.
        app.board_message(BoardMessage::DragStart { lane: 0, card: 1 });
        app.board_message(BoardMessage::Hover { lane: 1, index: 0 });
        assert!(app.board_pointer_released());
        assert!(
            app.editor
                .editor()
                .text()
                .ends_with("**Complete**\n- [x] Dvě\n")
        );
        // Jedno undo vrátí přesun.
        let _ = app.update(Message::Editor(crate::editor_view::Action::Undo));
        assert_eq!(app.editor.editor().text(), BOARD);

        app.board_message(BoardMessage::NewCard(0, "Tři".into()));
        app.board_message(BoardMessage::AddCard(0));
        assert!(
            app.editor
                .editor()
                .text()
                .contains("- [ ] Dvě\n- [ ] Tři\n")
        );
        app.board_message(BoardMessage::Toggle { lane: 0, card: 0 });
        assert!(app.editor.editor().text().contains("- [x] Jedna\n"));
        app.board_message(BoardMessage::NewLane("C".into()));
        app.board_message(BoardMessage::AddLane);
        assert_eq!(Board::parse(&app.editor.editor().text()).lanes.len(), 3);

        app.board_message(BoardMessage::Markdown(true));
        assert_eq!(app.board_note(), None);
        assert!(app.board_as_markdown());
        app.board_message(BoardMessage::Markdown(false));
        assert!(app.board_note().is_some());
        assert!(!app.board_pointer_released());
    }
}
