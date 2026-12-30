//! Volby okna, bočních panelů, kalendářů a výchozích pohledů (schéma v `samar-settings`).
//!
//! Volby okna a vyhlazování hran se čtou před vznikem okna, proto jen ze společného nastavení.
//! Zapamatovaná velikost okna a šířky panelů nejsou nastavení, ale stav: ukládají se do
//! `ui-state.toml` při zavření aplikace.

use iced::widget::pane_grid;
use iced::{Point, Size, Task, window};
use samar_core::date::WeekStart;
use samar_core::settings::{Setting, Source, Value, lookup, read_table};
use samar_core::{PanelWidths, UiState, WindowPlace};
use samar_settings::{
    ANTIALIASING_KEY, FIRST_WEEKDAY_KEY, LEFT_WIDTH_KEY, REMEMBER_WIDTH_KEY, REMEMBER_WINDOW_KEY,
    RIGHT_TAB_KEY, RIGHT_WIDTH_KEY, TASK_FILTER_KEY, TASK_VIEW_KEY, WINDOW_HEIGHT_KEY,
    WINDOW_WIDTH_KEY, antialiasing_setting, window_settings,
};

use super::bars::PanelTab;
use super::{Area, EDITOR_RATIO, LEFT_RATIO, MIN_PANEL_WIDTH, Message, Samar};

/// Nejmenší velikost okna.
pub(super) const MIN_WINDOW: Size = Size::new(640.0, 400.0);

/// S čím aplikace startuje.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Startup {
    pub(super) size: Size,
    /// `None` = polohu určí systém.
    pub(super) position: Option<Point>,
    pub(super) antialiasing: bool,
}

impl Startup {
    pub(super) fn load() -> Self {
        let table = samar_core::settings::global_config_path()
            .and_then(|path| read_table(&path).ok())
            .unwrap_or_default();
        let place = UiState::default_path().and_then(|path| UiState::load(&path).window);
        Self::new(&table, place)
    }

    fn new(table: &toml::Table, place: Option<WindowPlace>) -> Self {
        let value = |setting: &Setting| setting_value(table, setting);
        let window = window_settings();
        let option = |key: &str| window.iter().find(|s| s.key == key).map(value);
        let number = |key, default: f32| match option(key) {
            Some(Value::Int(number)) => number as f32,
            _ => default,
        };
        let remember = option(REMEMBER_WINDOW_KEY) == Some(Value::Bool(true));
        // Poškozený stav (nula, nekonečno) se nepoužije.
        let place = place.filter(|place| {
            remember
                && place.width.is_finite()
                && place.height.is_finite()
                && place.width >= MIN_WINDOW.width
                && place.height >= MIN_WINDOW.height
        });
        let size = place.map_or_else(
            || {
                Size::new(
                    number(WINDOW_WIDTH_KEY, 1280.0),
                    number(WINDOW_HEIGHT_KEY, 800.0),
                )
            },
            |place| Size::new(place.width, place.height),
        );
        let position = place
            .and_then(|place| Some(Point::new(place.x?, place.y?)))
            .filter(|point| point.x.is_finite() && point.y.is_finite());
        let antialiasing = value(&antialiasing_setting()).as_text();
        debug_assert_eq!(antialiasing_setting().key, ANTIALIASING_KEY);
        Self {
            size,
            position,
            antialiasing: super::gpu::msaa(&antialiasing),
        }
    }

    pub(super) fn window_position(self) -> window::Position {
        self.position
            .map_or(window::Position::Default, window::Position::Specific)
    }
}

/// Velikost okna a šířky bočních panelů, jak právě jsou.
#[derive(Debug, Default)]
pub(crate) struct Frame {
    window: Option<Size>,
    position: Option<Point>,
    /// Šířky panelů v pixelech; `None` = poměr k oknu.
    left: Option<f32>,
    right: Option<f32>,
    /// Naposledy převzaté volby panelů: šířka levého, pravého a pamatování.
    applied: Option<(i64, i64, bool)>,
    /// Vault, kterému šířky patří (klíč v `ui-state.toml`).
    vault: Option<String>,
}

impl Frame {
    pub(super) fn moved(&mut self, position: Point) {
        self.position = Some(position);
    }

    fn width(&mut self, area: Area) -> &mut Option<f32> {
        match area {
            Area::LeftPanel => &mut self.left,
            _ => &mut self.right,
        }
    }
}

const PANELS: [Area; 2] = [Area::LeftPanel, Area::RightPanel];

impl Samar {
    /// Hodnota volby `key` v otevřeném vaultu a odkud je; bez vaultu ze společného nastavení.
    fn option_value(&self, key: &str) -> Option<(Value, Source)> {
        let schema = self.schema();
        let setting = schema.iter().find(|setting| setting.key == key)?;
        if let Some(workspace) = &self.workspace {
            let layers = workspace.layers();
            return Some(if samar_settings::global_only(key) {
                layers.global_value(setting)
            } else {
                layers.value(setting)
            });
        }
        let table = read_table(self.global_config.as_deref()?).ok()?;
        Some(
            match lookup(&table, key).and_then(|v| setting.parse(v).ok()) {
                Some(value) => (value, Source::Global),
                None => (setting.default.clone(), Source::Default),
            },
        )
    }

    /// Výslovně nastavená textová hodnota volby (`None` = platí výchozí).
    fn chosen(&self, key: &str) -> Option<String> {
        let (value, source) = self.option_value(key)?;
        (source != Source::Default).then(|| value.as_text())
    }

    /// Převezme volby kalendářů a panelů (po otevření vaultu a po změně nastavení).
    pub(super) fn apply_prefs(&mut self) {
        let first = self.chosen(FIRST_WEEKDAY_KEY).unwrap_or_default();
        let start = WeekStart::from_setting(&first);
        if start != self.week_start {
            self.week_start = start;
            self.refresh_calendar();
        }
        self.editor.set_week_start(start);
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(crate::workspace::Workspace::parked_editor_mut)
        {
            editor.set_week_start(start);
        }
        self.apply_panel_options();
    }

    /// Výchozí záložka pravého panelu, pohled a filtr úkolů. Jen po otevření vaultu a jen
    /// výslovně nastavené: jinak zůstane, co bylo vidět.
    pub(super) fn apply_start_views(&mut self) {
        if let Some(tab) = self.chosen(RIGHT_TAB_KEY) {
            let tab = match tab.as_str() {
                "outline" => PanelTab::Outline,
                "properties" => PanelTab::Properties,
                "tags" => PanelTab::Tags,
                "calendar" => PanelTab::Calendar,
                _ => PanelTab::Links,
            };
            self.panel_tab = if self.panel_tab_enabled(tab) {
                tab
            } else {
                PanelTab::Links
            };
        }
        let (view, filter) = (self.chosen(TASK_VIEW_KEY), self.chosen(TASK_FILTER_KEY));
        self.views.start_with(view.as_deref(), filter.as_deref());
    }

    fn apply_panel_options(&mut self) {
        let width = |key| match self.option_value(key) {
            Some((Value::Int(width), _)) => width,
            _ => 0,
        };
        let options = (
            width(LEFT_WIDTH_KEY),
            width(RIGHT_WIDTH_KEY),
            self.remember_panels(),
        );
        let vault = self.layout_key();
        // Jiný vault: šířky dosavadního se uloží a nový začíná ze svého nastavení.
        let switched = self.frame.applied.is_none() || self.frame.vault != vault;
        if switched {
            self.store_panels();
        }
        let before = self.frame.applied.replace(options).filter(|_| !switched);
        self.frame.vault = vault;
        let changed = |new: i64, old: Option<i64>| old != Some(new);
        let left = changed(options.0, before.map(|b| b.0));
        let right = changed(options.1, before.map(|b| b.1));
        let set = |width: i64| (width > 0).then(|| (width as f32).max(MIN_PANEL_WIDTH));
        if left {
            self.frame.left = set(options.0);
        }
        if right {
            self.frame.right = set(options.1);
        }
        if switched && options.2 {
            // Po otevření má zapamatovaná šířka přednost před nastavenou.
            let saved = self.saved_panels();
            let usable =
                |width: Option<f32>| width.filter(|w| w.is_finite() && *w >= MIN_PANEL_WIDTH);
            self.frame.left = usable(saved.left).or(self.frame.left);
            self.frame.right = usable(saved.right).or(self.frame.right);
        } else if !switched {
            // Šířku výslovně vrácenou na „automaticky“ nesmí po startu přebít zapamatovaná.
            self.forget_panels(
                left && self.frame.left.is_none(),
                right && self.frame.right.is_none(),
            );
        }
        if left || right {
            // Šířka vrácená na výchozí je zase poměr k oknu.
            for (area, changed) in [(Area::LeftPanel, left), (Area::RightPanel, right)] {
                if changed
                    && self.frame.width(area).is_none()
                    && let Some((split, ..)) = self.split_of(area)
                {
                    self.panes.resize(split, default_ratio(area));
                }
            }
            self.look.forget_ratios();
            self.fit_panels();
        }
    }

    fn remember_panels(&self) -> bool {
        matches!(
            self.option_value(REMEMBER_WIDTH_KEY),
            Some((Value::Bool(true), _))
        )
    }

    /// Okno změnilo velikost: panely s pevnou šířkou si ji drží.
    pub(super) fn frame_resized(&mut self, size: Size) {
        self.frame.window = Some(size);
        self.fit_panels();
    }

    /// Místo, které dělení `split` rozděluje (šířka v pixelech).
    fn split_room(&self, split: pane_grid::Split) -> Option<f32> {
        let regions = self
            .panes
            .layout()
            .split_regions(1.0, 0.0, self.frame.window?);
        regions.get(&split).map(|(_, region, _)| region.width)
    }

    /// Poměr dělení, při kterém má panel `area` svou pevnou šířku; bez ní výchozí.
    pub(super) fn panel_ratio(&self, area: Area) -> f32 {
        let width = match area {
            Area::LeftPanel => self.frame.left,
            _ => self.frame.right,
        };
        let fixed = width.and_then(|width| {
            let (split, _, first) = self.split_of(area)?;
            let room = self.split_room(split).filter(|room| *room > 0.0)?;
            // Editor musí zůstat vidět i v úzkém okně.
            let share = (width / room).clamp(0.05, 0.6);
            Some(if first { share } else { 1.0 - share })
        });
        fixed.unwrap_or(default_ratio(area))
    }

    /// Má panel `area` pevnou šířku?
    pub(super) fn panel_fixed(&self, area: Area) -> bool {
        match area {
            Area::LeftPanel => self.frame.left.is_some(),
            _ => self.frame.right.is_some(),
        }
    }

    /// Vrátí panelům pevnou šířku po změně okna nebo rozložení.
    pub(super) fn fit_panels(&mut self) {
        // Vysouvání panelu poměr mění samo.
        if self.look.panel.is_some() {
            return;
        }
        // Dělení jsou v sobě a pořadí závisí na tom, který panel se otevřel později: levý
        // podruhé srovná i případ, kdy je uvnitř pravého.
        for area in [Area::LeftPanel, Area::RightPanel, Area::LeftPanel] {
            if self.panel_fixed(area)
                && let Some((split, ..)) = self.split_of(area)
            {
                let ratio = self.panel_ratio(area);
                self.panes.resize(split, ratio);
            }
        }
    }

    /// Uživatel přetáhl dělení `split`: panel vedle něj má novou šířku.
    pub(super) fn panel_dragged(&mut self, split: pane_grid::Split) {
        let remember = self.remember_panels();
        for area in PANELS {
            if !remember && !self.panel_fixed(area) {
                continue;
            }
            if let Some((own, ratio, first)) = self.split_of(area)
                && own == split
                && let Some(room) = self.split_room(split)
            {
                let share = if first { ratio } else { 1.0 - ratio };
                *self.frame.width(area) = Some((room * share).max(MIN_PANEL_WIDTH));
            }
        }
    }

    /// Konec aplikace: uloží velikost okna a šířky panelů, mají-li se pamatovat.
    pub(super) fn exit(&mut self) -> Task<Message> {
        self.save_frame();
        self.store_property_drafts();
        iced::exit()
    }

    fn save_frame(&self) {
        self.store_panels();
        let remember = matches!(
            self.option_value(REMEMBER_WINDOW_KEY),
            Some((Value::Bool(true), _))
        );
        if let (Some(path), Some(size), true) = (&self.ui_state_path, self.frame.window, remember) {
            let mut state = UiState::load(path);
            state.window = Some(WindowPlace {
                width: size.width,
                height: size.height,
                x: self.frame.position.map(|p| p.x),
                y: self.frame.position.map(|p| p.y),
            });
            // Stav okna je jen pohodlí, nepovedené uložení konec aplikace nezdrží.
            let _ = state.save(path);
        }
    }

    /// Šířky panelů zapamatované pro vault, kterému právě patří `frame`.
    fn saved_panels(&self) -> PanelWidths {
        match (&self.ui_state_path, &self.frame.vault) {
            (Some(path), Some(vault)) => UiState::load(path).panel_widths(vault),
            _ => PanelWidths::default(),
        }
    }

    /// Uloží šířky panelů vaultu, kterému patří, má-li si je pamatovat. Šířka, kterou aplikace
    /// nezná (panel podle poměru k oknu), dřív uloženou nepřepíše.
    fn store_panels(&self) {
        let remember = self.frame.applied.is_some_and(|(.., remember)| remember);
        let known = self.frame.left.is_some() || self.frame.right.is_some();
        if remember && known {
            self.write_panels(|widths| PanelWidths {
                left: self.frame.left.or(widths.left),
                right: self.frame.right.or(widths.right),
            });
        }
    }

    /// Zapomene uložené šířky, které uživatel vrátil na „automaticky“.
    fn forget_panels(&self, left: bool, right: bool) {
        let saved = self.saved_panels();
        if (left && saved.left.is_some()) || (right && saved.right.is_some()) {
            self.write_panels(|widths| PanelWidths {
                left: widths.left.filter(|_| !left),
                right: widths.right.filter(|_| !right),
            });
        }
    }

    fn write_panels(&self, change: impl FnOnce(PanelWidths) -> PanelWidths) {
        let (Some(path), Some(vault)) = (&self.ui_state_path, &self.frame.vault) else {
            return;
        };
        let mut state = UiState::load(path);
        let widths = change(state.panel_widths(vault));
        if state.vault_panels.get(vault) != Some(&widths) {
            state.vault_panels.insert(vault.clone(), widths);
            // Šířky jsou jen pohodlí, nepovedené uložení nic nezdrží.
            let _ = state.save(path);
        }
    }

    /// Čeká hodnota `value` volby `key` na restart, protože aplikace běží s jinou?
    pub(super) fn waits_for_restart(&self, key: &str, value: &Value) -> bool {
        samar_settings::needs_restart(key)
            && match key {
                ANTIALIASING_KEY => super::gpu::msaa(&value.as_text()) != self.running.antialiasing,
                _ => self
                    .running
                    .values
                    .iter()
                    .any(|(own, running)| *own == key && running != value),
            }
    }
}

/// Hodnoty voleb platných až po restartu, se kterými aplikace běží.
#[derive(Debug, Default)]
pub(crate) struct Running {
    antialiasing: bool,
    values: Vec<(&'static str, Value)>,
}

impl Running {
    /// Přečte je ze společného nastavení `path`, stejně jako [`Startup`].
    pub(super) fn load(path: Option<&std::path::Path>) -> Self {
        let table = path
            .and_then(|path| read_table(path).ok())
            .unwrap_or_default();
        Self {
            antialiasing: Startup::new(&table, None).antialiasing,
            values: window_settings()
                .iter()
                .map(|setting| (setting.key, setting_value(&table, setting)))
                .collect(),
        }
    }
}

/// Hodnota volby v tabulce, neplatná nebo chybějící = výchozí.
fn setting_value(table: &toml::Table, setting: &Setting) -> Value {
    lookup(table, setting.key)
        .and_then(|value| setting.parse(value).ok())
        .unwrap_or_else(|| setting.default.clone())
}

/// Poměr dělení bez pevné šířky.
fn default_ratio(area: Area) -> f32 {
    match area {
        Area::LeftPanel => LEFT_RATIO,
        _ => EDITOR_RATIO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use crate::app::views::ViewKind;

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    #[test]
    fn the_window_starts_as_set_or_as_it_was_closed() {
        let place = WindowPlace {
            width: 1000.0,
            height: 700.0,
            x: Some(40.0),
            y: Some(50.0),
        };
        let start = Startup::new(&table(""), Some(place));
        assert_eq!(
            (start.size, start.position),
            (Size::new(1280.0, 800.0), None)
        );
        let start = Startup::new(&table("[window]\nwidth = 900\nheight = 10"), None);
        assert_eq!(
            start.size,
            Size::new(900.0, 800.0),
            "neplatná výška = výchozí"
        );
        let remember = table("[window]\nremember = true\nwidth = 900");
        let start = Startup::new(&remember, Some(place));
        assert_eq!(start.size, Size::new(1000.0, 700.0));
        assert_eq!(start.position, Some(Point::new(40.0, 50.0)));
        assert_eq!(Startup::new(&remember, None).size, Size::new(900.0, 800.0));
        let broken = WindowPlace {
            width: 0.0,
            ..place
        };
        let start = Startup::new(&remember, Some(broken));
        assert_eq!((start.size.width, start.position), (900.0, None));
    }

    #[test]
    fn antialiasing_can_be_forced() {
        if std::env::var_os("SAMAR_MSAA").is_none() {
            let start = |value: &str| {
                let text = format!("[appearance]\nantialiasing = \"{value}\"");
                Startup::new(&table(&text), None).antialiasing
            };
            assert!(start("on") && !start("off"));
        }
    }

    fn panel_width(app: &Samar, area: Area) -> f32 {
        let (split, ratio, first) = app.split_of(area).unwrap();
        let room = app.split_room(split).unwrap();
        room * if first { ratio } else { 1.0 - ratio }
    }

    #[test]
    fn panels_keep_their_width_and_remember_a_drag() {
        let config = "[panels]\nleft-width = 300\nright-width = 260\nremember-width = true\n";
        let dir = vault_dir(&[("a.md", "x"), (".samar/config.toml", config)]);
        let state = tempfile::tempdir().unwrap();
        let start = || {
            let mut app = app();
            app.ui_state_path = Some(state.path().join("ui-state.toml"));
            let _ = app.update(Message::WindowSized(Size::new(1200.0, 800.0)));
            let _ = app.update(Message::OpenVault(dir.path().to_owned()));
            app
        };
        let near = |app: &Samar, area, width: f32| {
            let real = panel_width(app, area);
            assert!(
                (real - width).abs() < 2.0,
                "{area:?}: {real}, čekám {width}"
            );
        };
        let mut app = start();
        near(&app, Area::LeftPanel, 300.0);
        near(&app, Area::RightPanel, 260.0);
        // Větší okno panely neroztáhne, ani jejich zavření a otevření.
        let _ = app.update(Message::WindowSized(Size::new(1600.0, 900.0)));
        app.toggle_side_panel(Area::LeftPanel);
        app.toggle_side_panel(Area::LeftPanel);
        near(&app, Area::LeftPanel, 300.0);
        near(&app, Area::RightPanel, 260.0);
        // Tažení platí i po restartu.
        let (split, ..) = app.split_of(Area::LeftPanel).unwrap();
        let ratio = 400.0 / app.split_room(split).unwrap();
        let _ = app.update(Message::Resized(pane_grid::ResizeEvent { split, ratio }));
        let _ = app.exit();
        near(&start(), Area::LeftPanel, 400.0);
    }

    fn drag(app: &mut Samar, area: Area, width: f32) {
        let (split, _, first) = app.split_of(area).unwrap();
        let share = width / app.split_room(split).unwrap();
        let ratio = if first { share } else { 1.0 - share };
        let _ = app.update(Message::Resized(pane_grid::ResizeEvent { split, ratio }));
    }

    #[test]
    fn every_vault_keeps_its_own_panel_widths() {
        let remember = "[panels]\nremember-width = true\n";
        let a = vault_dir(&[("a.md", "x"), (".samar/config.toml", remember)]);
        let b = vault_dir(&[("b.md", "x")]);
        let state = tempfile::tempdir().unwrap();
        let file = state.path().join("ui-state.toml");
        // Starší verze psala šířky společně.
        std::fs::write(&file, "[panels]\nleft = 350.0\nright = 280.0\n").unwrap();
        let start = |vault: &std::path::Path| {
            let mut app = app();
            app.ui_state_path = Some(file.clone());
            let _ = app.update(Message::WindowSized(Size::new(1200.0, 800.0)));
            let _ = app.update(Message::OpenVault(vault.to_owned()));
            app
        };
        let near = |app: &Samar, area, width: f32| {
            let real = panel_width(app, area);
            assert!((real - width).abs() < 2.0, "{area:?}: {real} ≠ {width}");
        };
        // Start s B, přepnutí na A a zavření: šířky A se načtou a zůstanou.
        let mut app = start(b.path());
        let default = panel_width(&app, Area::LeftPanel);
        let _ = app.update(Message::OpenVault(a.path().to_owned()));
        near(&app, Area::LeftPanel, 350.0);
        near(&app, Area::RightPanel, 280.0);
        drag(&mut app, Area::LeftPanel, 400.0);
        // B má po přepnutí svou výchozí šířku, ne ruční z A, a jeho zavření A nepřepíše.
        let _ = app.update(Message::OpenVault(b.path().to_owned()));
        near(&app, Area::LeftPanel, default);
        assert!(!app.panel_fixed(Area::LeftPanel));
        let _ = app.exit();
        let mut app = start(a.path());
        near(&app, Area::LeftPanel, 400.0);
        near(&app, Area::RightPanel, 280.0);
        // Ani neznámá šířka uloženou nesmaže.
        app.frame.left = None;
        let _ = app.exit();
        near(&start(a.path()), Area::LeftPanel, 400.0);
    }

    #[test]
    fn a_width_returned_to_automatic_is_forgotten() {
        let config =
            |width: i64| format!("[panels]\nleft-width = {width}\nremember-width = true\n");
        let dir = vault_dir(&[("a.md", "x"), (".samar/config.toml", &config(300))]);
        let state = tempfile::tempdir().unwrap();
        let start = || {
            let mut app = app();
            app.ui_state_path = Some(state.path().join("ui-state.toml"));
            let _ = app.update(Message::WindowSized(Size::new(1200.0, 800.0)));
            let _ = app.update(Message::OpenVault(dir.path().to_owned()));
            app
        };
        let mut app = start();
        drag(&mut app, Area::LeftPanel, 400.0);
        let _ = app.exit();
        let mut app = start();
        assert!(app.panel_fixed(Area::LeftPanel));
        std::fs::write(dir.path().join(".samar/config.toml"), config(0)).unwrap();
        app.reload_config();
        assert!(!app.panel_fixed(Area::LeftPanel));
        let _ = app.exit();
        assert!(!start().panel_fixed(Area::LeftPanel));
    }

    #[test]
    fn options_read_at_the_start_wait_for_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "[appearance]\nantialiasing = \"on\"\n[window]\nwidth = 900\n",
        )
        .unwrap();
        let mut app = app();
        app.running = Running::load(Some(&file));
        let text = |value: &str| Value::Text(value.to_owned());
        if std::env::var_os("SAMAR_MSAA").is_none() {
            assert!(app.waits_for_restart(ANTIALIASING_KEY, &text("off")));
        }
        assert!(!app.waits_for_restart(ANTIALIASING_KEY, &text("on")));
        assert!(app.waits_for_restart(WINDOW_WIDTH_KEY, &Value::Int(1000)));
        assert!(!app.waits_for_restart(WINDOW_WIDTH_KEY, &Value::Int(900)));
        assert!(!app.waits_for_restart(WINDOW_HEIGHT_KEY, &Value::Int(800)));
        assert!(!app.waits_for_restart(REMEMBER_WINDOW_KEY, &Value::Bool(true)));
    }

    #[test]
    fn start_views_follow_the_settings() {
        let config = "[panels]\nright-tab = \"outline\"\n[calendar]\nfirst-weekday = \"sunday\"\n\
                      [tasks]\ndefault-view = \"kanban\"\ndefault-filter = \"all\"\n";
        let dir = vault_dir(&[("a.md", "x"), (".samar/config.toml", config)]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert_eq!(app.panel_tab, PanelTab::Outline);
        assert_eq!(app.week_start, WeekStart::Sunday);
        assert_eq!(app.views.shown(), (ViewKind::Kanban, ""));
        // Bez voleb jako dosud.
        let plain = vault_dir(&[("a.md", "x")]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(plain.path().to_owned()));
        assert_eq!(app.panel_tab, PanelTab::Links);
        assert_eq!(app.week_start, WeekStart::Monday);
        assert_eq!(app.views.shown(), (ViewKind::List, "not done"));
    }
}
