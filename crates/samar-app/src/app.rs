//! Stav aplikace, aktualizace a vykreslení: tři panely (soubory | editor | postranní panel)
//! s měnitelnou šířkou a téma z `theme.toml`, které se živě přenačítá.

use std::fs;
use std::path::PathBuf;

use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::widget::{column, container, pane_grid, text};
use iced::{Element, Length, Settings, Size, Subscription, Task, Theme, stream, window};
use samar_theme::ThemeError;

use crate::fonts::{Resolved, SystemFonts};
use crate::{icon, style};

const TITLE: &str = "Samar";
/// Proměnná prostředí s cestou k vlastnímu `theme.toml` (jinak `~/.config/samar/theme.toml`).
const THEME_ENV: &str = "SAMAR_THEME";

const LEFT_RATIO: f32 = 0.2;
/// Poměr dělení zbytku (editor | pravý panel) po odečtení levého panelu.
const EDITOR_RATIO: f32 = 0.75;
const MIN_PANEL_WIDTH: f32 = 120.0;
const SPLIT_GRAB_LEEWAY: f32 = 6.0;

pub fn run() -> iced::Result {
    iced::application(Samar::new, Samar::update, Samar::view)
        .title(Samar::title)
        .theme(Samar::theme)
        .subscription(Samar::subscription)
        .settings(Settings {
            antialiasing: true,
            ..Settings::default()
        })
        .window(window::Settings {
            size: Size::new(1280.0, 800.0),
            min_size: Some(Size::new(640.0, 400.0)),
            icon: icon::window_icon(),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "samar".into(),
                ..Default::default()
            },
            ..window::Settings::default()
        })
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    LeftPanel,
    Editor,
    RightPanel,
}

#[derive(Debug, Clone)]
enum Message {
    Resized(pane_grid::ResizeEvent),
    /// Soubor tématu se změnil; chyba je text, aby zprávu šlo klonovat.
    ThemeReloaded(Result<samar_theme::Theme, String>),
}

#[derive(Debug)]
struct Samar {
    panes: pane_grid::State<Area>,
    theme: samar_theme::Theme,
    theme_path: Option<PathBuf>,
    /// Poslední chyba při čtení `theme.toml`; platí dál předchozí funkční téma.
    theme_error: Option<String>,
    system_fonts: SystemFonts,
    ui_font: Resolved,
    editor_font: Resolved,
}

impl Samar {
    fn new() -> (Self, Task<Message>) {
        let theme_path = std::env::var_os(THEME_ENV)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(samar_theme::default_path);
        Self::with_theme_path(theme_path)
    }

    fn with_theme_path(theme_path: Option<PathBuf>) -> (Self, Task<Message>) {
        if let Some(dir) = theme_path.as_deref().and_then(std::path::Path::parent) {
            // Sledovaná složka musí existovat; nepovedlo-li se ji založit, sledování to nahlásí.
            let _ = fs::create_dir_all(dir);
        }

        let (theme, theme_error) = match theme_path
            .as_deref()
            .map(samar_theme::Theme::load_or_default)
        {
            Some(Ok(theme)) => (theme, None),
            Some(Err(error)) => (samar_theme::Theme::amoled(), Some(error.to_string())),
            None => (samar_theme::Theme::amoled(), None),
        };

        let system_fonts = SystemFonts::load();
        let ui_font = system_fonts.resolve(&theme.font.ui);
        let editor_font = system_fonts.resolve(&theme.font.editor);

        let app = Self {
            panes: pane_grid::State::with_configuration(layout()),
            theme,
            theme_path,
            theme_error,
            system_fonts,
            ui_font,
            editor_font,
        };
        (app, Task::none())
    }

    fn title(&self) -> String {
        TITLE.to_owned()
    }

    fn theme(&self) -> Theme {
        style::iced_theme(&self.theme)
    }

    fn subscription(&self) -> Subscription<Message> {
        match &self.theme_path {
            Some(path) => Subscription::run_with(path.clone(), watch_theme),
            None => Subscription::none(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                self.panes.resize(split, ratio);
            }
            Message::ThemeReloaded(Ok(theme)) => {
                self.ui_font = self.system_fonts.resolve(&theme.font.ui);
                self.editor_font = self.system_fonts.resolve(&theme.font.editor);
                self.theme = theme;
                self.theme_error = None;
            }
            // Rozbitý soubor tématu nesmí shodit ani přebarvit aplikaci, jen se ohlásí.
            Message::ThemeReloaded(Err(error)) => self.theme_error = Some(error),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        pane_grid(&self.panes, |_, area, _| {
            pane_grid::Content::new(self.area_view(*area)).style(|_| style::panel(&self.theme))
        })
        .spacing(1)
        .min_size(MIN_PANEL_WIDTH)
        .on_resize(SPLIT_GRAB_LEEWAY, Message::Resized)
        .style(|_| style::splits(&self.theme))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn area_view(&self, area: Area) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let muted = style::color(colors.muted);

        let body = match area {
            Area::LeftPanel => column![
                text("Soubory")
                    .font(self.ui_font.font)
                    .size(size)
                    .color(muted)
            ],
            Area::RightPanel => column![
                text("Panel")
                    .font(self.ui_font.font)
                    .size(size)
                    .color(muted)
            ],
            Area::Editor => {
                let mut body = column![
                    text(TITLE)
                        .font(self.editor_font.font)
                        .size(size * 2.0)
                        .color(style::color(colors.accent)),
                    text("Editor přibude ve fázi 0.3.")
                        .font(self.editor_font.font)
                        .size(size)
                        .color(muted),
                ]
                .spacing(8);
                if let Some(error) = &self.theme_error {
                    body = body.push(
                        text(format!("Téma se nepodařilo načíst: {error}"))
                            .font(self.ui_font.font)
                            .size(size)
                            .color(style::color(colors.error)),
                    );
                }
                let mut warned: Vec<&str> = Vec::new();
                for (resolved, name) in [
                    (self.ui_font, &self.theme.font.ui),
                    (self.editor_font, &self.theme.font.editor),
                ] {
                    // UI i editor mívají stejný font, upozornění stačí jednou.
                    if !resolved.found && !warned.contains(&name.as_str()) {
                        warned.push(name);
                        body = body.push(
                            text(format!(
                                "Font „{name}“ není nainstalovaný, používám systémový monospace."
                            ))
                            .font(self.ui_font.font)
                            .size(size)
                            .color(style::color(colors.warning)),
                        );
                    }
                }
                body
            }
        };
        container(body)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Levý panel | editor | pravý panel (pojmy podle docs/GLOSSARY.md).
fn layout() -> pane_grid::Configuration<Area> {
    pane_grid::Configuration::Split {
        axis: pane_grid::Axis::Vertical,
        ratio: LEFT_RATIO,
        a: Box::new(pane_grid::Configuration::Pane(Area::LeftPanel)),
        b: Box::new(pane_grid::Configuration::Split {
            axis: pane_grid::Axis::Vertical,
            ratio: EDITOR_RATIO,
            a: Box::new(pane_grid::Configuration::Pane(Area::Editor)),
            b: Box::new(pane_grid::Configuration::Pane(Area::RightPanel)),
        }),
    }
}

/// Proud zpráv o změně souboru tématu; watcher žije, dokud běží tento stream.
#[expect(
    clippy::ptr_arg,
    reason = "`Subscription::run_with` vyžaduje `fn(&D)` pro `D = PathBuf`"
)]
fn watch_theme(path: &PathBuf) -> impl Stream<Item = Message> + use<> {
    let path = path.clone();
    stream::channel(4, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded();
        let watcher = samar_theme::watch(&path, move |theme| {
            // Příjemce zanikl spolu se subscription, pak je odeslání zbytečné.
            let _ = tx.unbounded_send(theme.map_err(|error: ThemeError| error.to_string()));
        });
        let _watcher = match watcher {
            Ok(watcher) => watcher,
            Err(error) => {
                let _ = output
                    .send(Message::ThemeReloaded(Err(error.to_string())))
                    .await;
                return;
            }
        };
        while let Some(theme) = rx.next().await {
            if output.send(Message::ThemeReloaded(theme)).await.is_err() {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panels(configuration: &pane_grid::Configuration<Area>, out: &mut Vec<Area>) {
        match configuration {
            pane_grid::Configuration::Split { a, b, .. } => {
                panels(a, out);
                panels(b, out);
            }
            pane_grid::Configuration::Pane(area) => out.push(*area),
        }
    }

    #[test]
    fn layout_is_files_editor_side_in_order() {
        let mut found = Vec::new();
        panels(&layout(), &mut found);
        assert_eq!(found, [Area::LeftPanel, Area::Editor, Area::RightPanel]);
    }

    /// Vykreslí okno bez displeje a uloží ho do `docs/screenshots/okno.png`
    /// (existující soubor porovná). Spuštění: `cargo test -p samar-app -- --ignored screenshot`.
    #[test]
    #[ignore = "generuje screenshot do docs/"]
    fn screenshot() {
        let (app, _) = Samar::with_theme_path(None);
        let mut ui = iced_test::Simulator::with_size(
            Settings::default(),
            Size::new(1280.0, 800.0),
            app.view(),
        );
        let snapshot = ui.snapshot(&app.theme()).expect("vykreslení selhalo");
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/screenshots/okno.png"
        );
        fs::create_dir_all(std::path::Path::new(path).parent().expect("složka")).expect("složka");
        assert!(snapshot.matches_image(path).expect("uložení selhalo"));
    }
}
