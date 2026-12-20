//! Kompaktní (mobilní) rozložení pro úzká okna a telefony (fáze 10, ADR 0039): jeden panel
//! (editor) a šuplíky, které se vysouvají přes něj: vlevo strom souborů, vpravo pravý panel.
//! Šuplík otevře tlačítko v liště, nebo švihnutí prstem; výběr poznámky ho zavře.

use std::time::{Duration, Instant};

use iced::widget::{Space, column, container, mouse_area, row, stack};
use iced::{Element, Length, Padding, Point, Size};

use super::{Area, Message, Samar};
use crate::style;

/// Okna užší než tato šířka (v bodech) dostanou kompaktní rozložení.
pub(crate) const COMPACT_WIDTH: f32 = 720.0;
/// Šuplík zabere nejvýš tuto část šířky a nejvýš tolik bodů.
const DRAWER_SHARE: f32 = 0.86;
const DRAWER_MAX: f32 = 380.0;

/// Vodorovný posun prstu (v bodech), od kterého je dotyk švihnutí.
const SWIPE_DISTANCE: f32 = 60.0;
/// Prst se smí při klepnutí a dlouhém stisku posunout nejvýš o tolik bodů.
const TAP_SLOP: f32 = 12.0;
/// Dotyk delší než tohle je dlouhý stisk (kontextové menu).
const LONG_PRESS: Duration = Duration::from_millis(500);

/// Co znamenal dokončený dotyk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Touch {
    /// Klepnutí nebo tažení, které se nedá jinak zařadit.
    Tap,
    LongPress,
    /// Švihnutí doprava (`1`) nebo doleva (`-1`).
    Swipe(i8),
}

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
    /// Okraje, které zakrývá systém (stavový řádek, lišta gest, klávesnice; #115, #120).
    pub insets: Padding,
    pub drawer: Option<Side>,
    /// Kde a kdy se prst dotkl obrazovky.
    pub touch: Option<(Point, Instant)>,
    /// Dotykové lišty (#203): na Androidu od startu, jinde po prvním dotyku.
    pub touch_ui: bool,
}

impl Default for Mobile {
    fn default() -> Self {
        Self {
            window: Size::new(1280.0, 800.0),
            insets: Padding::ZERO,
            drawer: None,
            touch: None,
            touch_ui: cfg!(target_os = "android"),
        }
    }
}

impl Mobile {
    pub fn compact(&self) -> bool {
        self.usable().width < COMPACT_WIDTH
    }

    /// Plocha okna, kterou systém nezakrývá.
    pub fn usable(&self) -> Size {
        Size::new(
            (self.window.width - self.insets.left - self.insets.right).max(0.0),
            (self.window.height - self.insets.top - self.insets.bottom).max(0.0),
        )
    }

    /// Nastaví okraje zakryté systémem (nahoře, vpravo, dole, vlevo). Hlásí je jen Android.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn set_insets(&mut self, [top, right, bottom, left]: [f32; 4]) {
        self.insets = Padding {
            top,
            right,
            bottom,
            left,
        };
        if !self.compact() {
            self.drawer = None;
        }
    }

    /// Šířka šuplíku v bodech.
    pub fn drawer_width(&self) -> f32 {
        (self.usable().width * DRAWER_SHARE).clamp(220.0, DRAWER_MAX)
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

    /// Zařadí dokončený dotyk podle posunu a délky od začátku.
    pub fn touch_ended(&mut self, point: Point, at: Instant) -> Touch {
        let Some((start, since)) = self.touch.take() else {
            return Touch::Tap;
        };
        let (dx, dy) = (point.x - start.x, point.y - start.y);
        if dx.abs() >= SWIPE_DISTANCE && dx.abs() > dy.abs() * 1.5 {
            return Touch::Swipe(if dx > 0.0 { 1 } else { -1 });
        }
        if dx.abs() <= TAP_SLOP
            && dy.abs() <= TAP_SLOP
            && at.saturating_duration_since(since) >= LONG_PRESS
        {
            return Touch::LongPress;
        }
        Touch::Tap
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
    /// Švihnutí, které nepřišlo přes editor: domovská obrazovka a seznamy (úkoly, agent, média)
    /// editor nemají, takže gesto rozpozná aplikace. Graf, plátna, dokumenty a nástěnky mají
    /// tažení prstem vlastní, tam švihnutí šuplík neotevírá.
    pub(super) fn swipe_without_editor(&self) -> bool {
        let Some(workspace) = &self.workspace else {
            return false;
        };
        if workspace.note().is_some() {
            return false;
        }
        matches!(
            workspace.tabs().active_path(),
            None | Some(
                "" | crate::workspace::TASKS_VIEW
                    | crate::workspace::AGENT_VIEW
                    | crate::workspace::MEDIA_VIEW
                    | crate::workspace::DELETED_VIEW
            )
        )
    }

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
        let bar: Element<'_, Message> = if self.touch_ui() {
            self.touch_top_bar()
        } else {
            bar.into()
        };
        // Velká dotyková lišta jen při dotyku; úzké okno desktopu ovládané myší má běžnou
        // editační lištu (UX-34). Šuplíky zůstávají (ADR 0039).
        let edit_bar = if self.touch_ui() {
            self.touch_edit_bar()
        } else {
            self.edit_toolbar_view()
        };
        let main: Element<'_, Message> = column![bar, self.area_view(Area::Editor)]
            .push(edit_bar)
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
    fn system_insets_shrink_the_usable_area() {
        let mut mobile = Mobile::default();
        mobile.resized(Size::new(800.0, 1280.0));
        assert!(!mobile.compact());
        mobile.set_insets([24.0, 0.0, 600.0, 120.0]);
        assert_eq!(mobile.usable(), Size::new(680.0, 656.0));
        assert!(mobile.compact(), "užší než práh po odečtení okrajů");
        mobile.drawer = Some(Side::Left);
        mobile.set_insets([24.0, 0.0, 48.0, 0.0]);
        assert_eq!(mobile.drawer, None, "zase široké okno šuplík zavře");
        mobile.set_insets([2000.0, 0.0, 0.0, 0.0]);
        assert_eq!(mobile.usable().height, 0.0);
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
    fn touches_are_taps_long_presses_or_swipes() {
        let start = Instant::now();
        let mut mobile = narrow();
        let mut ended = |to: Point, after: u64| {
            mobile.touch = Some((Point::new(100.0, 100.0), start));
            mobile.touch_ended(to, start + Duration::from_millis(after))
        };
        assert_eq!(ended(Point::new(103.0, 98.0), 100), Touch::Tap);
        assert_eq!(ended(Point::new(104.0, 101.0), 700), Touch::LongPress);
        assert_eq!(ended(Point::new(200.0, 110.0), 200), Touch::Swipe(1));
        assert_eq!(ended(Point::new(20.0, 90.0), 200), Touch::Swipe(-1));
        // Svislý pohyb (rolování) švihnutí není.
        assert_eq!(ended(Point::new(170.0, 300.0), 200), Touch::Tap);
    }

    #[test]
    fn swiping_over_an_open_drawer_or_back_closes_it() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::WindowSized(Size::new(400.0, 800.0)));
        let start = Instant::now();

        let _ = app.update(Message::Drawer(Some(Side::Left)));
        let _ = app.update(Message::TouchStarted(Point::new(300.0, 200.0), start));
        let _ = app.update(Message::TouchEnded(Point::new(120.0, 210.0), start));
        assert_eq!(app.mobile.drawer, None);

        // Systémové Zpět (na Androidu Escape) zavře šuplík.
        let _ = app.update(Message::Drawer(Some(Side::Right)));
        let _ = app.update(Message::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            modifiers: iced::keyboard::Modifiers::empty(),
            handled: false,
        });
        assert_eq!(app.mobile.drawer, None);
    }

    #[test]
    fn long_press_on_a_tree_row_opens_its_menu() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let start = Instant::now();
        let at = Point::new(50.0, 50.0);
        let _ = app.update(Message::TouchStarted(at, start));
        let _ = app.update(Message::DragStart("a.md".into()));
        let _ = app.update(Message::HoverEnter("a.md".into()));
        let _ = app.update(Message::TouchEnded(at, start + Duration::from_millis(800)));
        assert_eq!(app.menu.as_deref(), Some("a.md"));
        assert!(app.drag.is_none());
    }

    #[test]
    fn a_swipe_on_the_home_screen_opens_the_drawer() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::WindowSized(Size::new(400.0, 800.0)));
        let _ = app.update(Message::OpenHome);
        assert!(app.workspace.as_ref().is_some_and(|w| w.note().is_none()));
        let start = Instant::now();
        let _ = app.update(Message::TouchStarted(Point::new(60.0, 300.0), start));
        let _ = app.update(Message::TouchEnded(
            Point::new(300.0, 305.0),
            start + Duration::from_millis(200),
        ));
        assert_eq!(app.mobile.drawer, Some(Side::Left));
    }

    #[test]
    fn a_swipe_over_the_editor_is_left_to_the_editor() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::WindowSized(Size::new(400.0, 800.0)));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let start = Instant::now();
        let _ = app.update(Message::TouchStarted(Point::new(60.0, 300.0), start));
        let _ = app.update(Message::TouchEnded(
            Point::new(300.0, 305.0),
            start + Duration::from_millis(200),
        ));
        // Švihnutí v editoru hlásí widget editoru (Action::Swipe), aplikace ho nezdvojí.
        assert_eq!(app.mobile.drawer, None);
    }

    #[test]
    fn a_name_prompt_from_the_palette_keeps_the_drawer_closed() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::WindowSized(Size::new(400.0, 800.0)));
        let _ = app.update(Message::OpenNote("a.md".into()));
        assert_eq!(app.mobile.drawer, None);
        let _ = app.update(Message::NewEntry(true));
        // Dialog je uprostřed okna, strom kvůli němu vysouvat netřeba.
        assert!(app.prompt.is_some());
        assert_eq!(app.mobile.drawer, None);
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
