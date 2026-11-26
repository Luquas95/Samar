//! Kompaktní (mobilní) rozložení pro úzká okna a telefony (fáze 10, ADR 0039): jeden panel
//! (editor) a šuplíky, které se vysouvají přes něj: vlevo strom souborů, vpravo pravý panel.
//! Šuplík otevře tlačítko v liště, nebo švihnutí prstem; výběr poznámky ho zavře.

use iced::widget::{Space, column, container, mouse_area, row, stack};
use iced::{Element, Length, Size};

use super::{Area, Message, Samar};
use crate::style;

/// Okna užší než tato šířka (v bodech) dostanou kompaktní rozložení.
pub(crate) const COMPACT_WIDTH: f32 = 720.0;
/// Šuplík zabere nejvýš tuto část šířky a nejvýš tolik bodů.
const DRAWER_SHARE: f32 = 0.86;
const DRAWER_MAX: f32 = 380.0;

/// Strana, ze které se šuplík vysouvá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Mobile {
    /// Poslední známá velikost okna.
    pub window: Size,
    pub drawer: Option<Side>,
}

impl Default for Mobile {
    fn default() -> Self {
        Self {
            window: Size::new(1280.0, 800.0),
            drawer: None,
        }
    }
}

impl Mobile {
    pub fn compact(&self) -> bool {
        self.window.width < COMPACT_WIDTH
    }

    /// Šířka šuplíku v bodech.
    pub fn drawer_width(&self) -> f32 {
        (self.window.width * DRAWER_SHARE).clamp(220.0, DRAWER_MAX)
    }

    /// Švihnutí prstem: doprava (`1`) vytáhne levý šuplík nebo zavře pravý, doleva naopak.
    /// Mimo kompaktní rozložení nic nedělá.
    pub fn swipe(&mut self, direction: i8) {
        if !self.compact() {
            return;
        }
        self.drawer = match (direction.signum(), self.drawer) {
            (1, Some(Side::Right)) => None,
            (1, _) => Some(Side::Left),
            (-1, Some(Side::Left)) => None,
            (-1, _) => Some(Side::Right),
            (_, drawer) => drawer,
        };
    }

    /// Okno se zvětšilo nad práh: šuplíky už nejsou potřeba.
    pub fn resized(&mut self, size: Size) {
        self.window = size;
        if !self.compact() {
            self.drawer = None;
        }
    }
}

impl Samar {
    /// Cesta aktivního tabu (pro poznání, že se přepnula poznámka).
    pub(super) fn active_tab(&self) -> Option<String> {
        self.workspace
            .as_ref()
            .and_then(|w| w.tabs().active_path().map(str::to_owned))
    }

    /// Kompaktní rozložení: lišta s tlačítky šuplíků, editor a případně vysunutý šuplík.
    pub(super) fn compact_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let bar = container(
            row![
                self.small_link(
                    "☰",
                    self.mobile.drawer == Some(Side::Left),
                    Message::Drawer(Some(Side::Left))
                ),
                Space::new().width(Length::Fill),
                self.small_link(
                    "⋮",
                    self.mobile.drawer == Some(Side::Right),
                    Message::Drawer(Some(Side::Right))
                ),
            ]
            .align_y(iced::Alignment::Center),
        )
        .padding([6, 14])
        .width(Length::Fill);
        let main: Element<'_, Message> = column![bar, self.area_view(Area::Editor)]
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let Some(side) = self.mobile.drawer else {
            return main;
        };
        let panel = container(self.area_view(match side {
            Side::Left => Area::LeftPanel,
            Side::Right => Area::RightPanel,
        }))
        .width(Length::Fixed(self.mobile.drawer_width()))
        .height(Length::Fill)
        .style(|_| container::Style {
            // Šuplík musí být neprůhledný, jinak by pod ním prosvítal editor.
            background: Some(style::color(self.theme.colors.bg).into()),
            ..style::panel(&self.theme)
        });
        let scrim = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| {
                container::Style {
                    background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55).into()),
                    ..container::Style::default()
                }
            }),
        )
        .on_press(Message::Drawer(None));
        let _ = colors;
        let layer: Element<'_, Message> = match side {
            Side::Left => row![panel, scrim].into(),
            Side::Right => row![scrim, panel].into(),
        };
        stack![main, layer].into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn narrow() -> Mobile {
        let mut mobile = Mobile::default();
        mobile.resized(Size::new(400.0, 800.0));
        mobile
    }

    #[test]
    fn narrow_windows_are_compact() {
        assert!(!Mobile::default().compact());
        assert!(narrow().compact());
        let mut edge = Mobile::default();
        edge.resized(Size::new(COMPACT_WIDTH, 600.0));
        assert!(!edge.compact());
        assert!(narrow().drawer_width() <= 400.0 * DRAWER_SHARE + 0.1);
        let mut wide = Mobile::default();
        wide.resized(Size::new(2000.0, 900.0));
        assert_eq!(wide.drawer_width(), DRAWER_MAX);
    }

    #[test]
    fn swipes_move_between_the_drawers() {
        let mut mobile = narrow();
        mobile.swipe(1);
        assert_eq!(mobile.drawer, Some(Side::Left));
        mobile.swipe(-1);
        assert_eq!(mobile.drawer, None);
        mobile.swipe(-1);
        assert_eq!(mobile.drawer, Some(Side::Right));
        mobile.swipe(1);
        assert_eq!(mobile.drawer, None);
        mobile.swipe(0);
        assert_eq!(mobile.drawer, None);
    }

    #[test]
    fn a_wide_window_ignores_swipes_and_closes_drawers() {
        let mut mobile = Mobile::default();
        mobile.swipe(1);
        assert_eq!(mobile.drawer, None);
        let mut mobile = narrow();
        mobile.swipe(1);
        mobile.resized(Size::new(1200.0, 800.0));
        assert_eq!(mobile.drawer, None);
    }

    #[test]
    fn choosing_a_note_closes_the_drawer() {
        let dir = vault_dir(&[("a.md", "A"), ("b.md", "B")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::WindowSized(Size::new(400.0, 800.0)));
        let _ = app.update(Message::Drawer(Some(Side::Left)));
        assert_eq!(app.mobile.drawer, Some(Side::Left));
        let _ = app.update(Message::OpenNote("b.md".into()));
        assert_eq!(app.mobile.drawer, None);
        // Zavření šuplíku bez přepnutí poznámky ho nechá být.
        let _ = app.update(Message::Drawer(Some(Side::Right)));
        let _ = app.update(Message::OpenNote("b.md".into()));
        assert_eq!(app.mobile.drawer, Some(Side::Right));
    }

    #[test]
    fn the_editor_reports_swipes_to_the_app() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::WindowSized(Size::new(400.0, 800.0)));
        let _ = app.update(Message::Editor(crate::editor_view::Action::Swipe(1)));
        assert_eq!(app.mobile.drawer, Some(Side::Left));
    }
}
