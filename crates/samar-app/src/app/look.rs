//! Vzhled v pohybu (ADR 0057): volby „Omezit animace“ a bublin, vzhled systému, vysunutí
//! panelu, prolnutí tématu a efekty tématu UFO.
//!
//! Animace, které běží v jednom prvku (bublina, podbarvení aktivní položky, přepínač,
//! objevení prvku), si snímky řídí samy (`crate::motion`, `crate::bubble`). Tady jsou jen ty,
//! které mění stav aplikace: poměr panelu v `pane_grid` a barvy tématu. Na snímky se aplikace
//! přihlásí jen během nich, v klidu se nic nepřekresluje.

use std::time::{Duration, Instant};

use iced::widget::pane_grid;
use iced::{Color, Element, Subscription, Task};
use samar_core::settings::{Setting, Value, lookup, read_table};

use super::{Area, Message, Samar};
use crate::bubble::{BubbleStyle, Timing};
use crate::motion::{self, HighlightStyle, SwitchStyle};
use crate::style;

// Klíče a volby vzhledu v pohybu jsou ve sdíleném schématu (`samar-settings`).
use samar_settings::{DEFAULT_TIP_DELAY, look_settings};

/// Sekce v řadě ikon levého panelu (issue #300).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Home,
    Search,
    Tasks,
    Calendar,
    Graph,
    Modules,
}

/// Zprávy vzhledu.
#[derive(Debug, Clone)]
pub(crate) enum LookMessage {
    /// Snímek během animace panelu nebo prolnutí tématu.
    Frame(Instant),
    /// Vzhled systému (světlý, tmavý) pro téma „Podle systému“.
    SystemTheme(iced::theme::Mode),
    /// Omezení pohybu v systému.
    SystemMotion(bool),
    /// Klik na ikonu sekce.
    Section(Section),
    /// Ukazatel nad ikonou sekce (tažný paprsek tématu UFO); index v řadě ikon.
    SectionHover(usize),
    /// Text pole „Filtrovat soubory…“.
    TreeFilter(String),
    /// Otevřít nebo zavřít výběr vaultu v hlavičce panelu.
    ToggleVaultMenu,
    /// Otevřít složku vaultu ve správci souborů.
    OpenVaultFolder,
    /// Měřítko okna (hustota obrazovky) pro výběr velikosti ilustrací.
    ScaleFactor(f32),
}

/// Prolnutí tématu: barvy se mísí od `from` k `to`.
#[derive(Debug, Clone)]
struct ThemeFade {
    from: samar_theme::Theme,
    to: samar_theme::Theme,
    since: Instant,
}

/// Vysouvání nebo zasouvání bočního panelu: poměr dělení `pane_grid` od `from` do `to`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanelSlide {
    area: Area,
    split: pane_grid::Split,
    from: f32,
    to: f32,
    since: Instant,
    /// Po dojetí se panel zavře.
    closing: bool,
}

/// Stav vzhledu v pohybu.
#[derive(Debug)]
pub(crate) struct Look {
    /// Počátek času pro dýchání záře a blikání hvězd.
    pub(crate) epoch: Instant,
    reduce_setting: bool,
    /// Omezení pohybu v systému; testy ho zapínají, aby animace neměnily jejich průběh.
    pub(crate) reduce_system: bool,
    pub(crate) tip_delay: Duration,
    pub(crate) tip_shortcuts: bool,
    theme_fade: Option<ThemeFade>,
    pub(crate) panel: Option<PanelSlide>,
    /// Poslední poměr levého a pravého panelu před skrytím (vrátí se při vysunutí).
    pub(super) left_ratio: Option<f32>,
    right_ratio: Option<f32>,
    /// Tažný paprsek: index ikony a čas vzplanutí.
    pub(crate) beam: Option<(usize, Instant)>,
    /// Text filtru stromu.
    pub(crate) filter: String,
    /// Je otevřený výběr vaultu v hlavičce panelu?
    pub(crate) vault_menu: bool,
    /// Kdy se výběr vaultu zavřel (doběh zavírání, ADR 0057).
    pub(crate) vault_menu_closed: Option<Instant>,
    /// Měřítko okna: ilustrace se při 2 a víc berou ve dvojnásobné hustotě.
    pub(crate) scale: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            reduce_setting: false,
            reduce_system: false,
            tip_delay: Duration::from_millis(DEFAULT_TIP_DELAY),
            tip_shortcuts: true,
            theme_fade: None,
            panel: None,
            left_ratio: None,
            right_ratio: None,
            beam: None,
            filter: String::new(),
            vault_menu: false,
            vault_menu_closed: None,
            scale: 1.0,
        }
    }
}

impl Look {
    /// Zapomene poměry zavřených panelů: změnila se jejich nastavená šířka.
    pub(super) fn forget_ratios(&mut self) {
        self.left_ratio = None;
        self.right_ratio = None;
    }

    /// Mají se animace vynechat (volba nebo systém)?
    pub(crate) fn reduced(&self) -> bool {
        self.reduce_setting || self.reduce_system
    }

    /// Běží animace, kvůli které se aplikace přihlásila k snímkům?
    pub(crate) fn animating(&self) -> bool {
        self.theme_fade.is_some() || self.panel.is_some()
    }

    /// Délka krátké animace (nula při omezení).
    pub(crate) fn short(&self) -> Duration {
        if self.reduced() {
            Duration::ZERO
        } else {
            motion::SHORT
        }
    }

    fn long(&self) -> Duration {
        if self.reduced() {
            Duration::ZERO
        } else {
            motion::LONG
        }
    }
}

/// Je v systému vypnutý pohyb? Na Linuxu se čte GNOME `enable-animations` (bez GNOME nic).
fn system_reduces_motion() -> bool {
    #[cfg(not(target_os = "android"))]
    {
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .is_some_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "false")
    }
    #[cfg(target_os = "android")]
    false
}

impl Samar {
    /// Úlohy při startu: vzhled systému (téma „Podle systému“) a omezení pohybu.
    pub(super) fn look_startup(&self) -> Task<Message> {
        let theme = iced::system::theme().map(|mode| Message::Look(LookMessage::SystemTheme(mode)));
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("samar-motion".into())
            .spawn(move || {
                let _ = tx.send(system_reduces_motion());
            });
        let motion = Task::perform(async move { rx.await.unwrap_or(false) }, |reduce| {
            Message::Look(LookMessage::SystemMotion(reduce))
        });
        Task::batch([theme, motion, Self::scale_factor_task()])
    }

    /// Zjistí měřítko okna (při startu a po změně velikosti, třeba přesunu na jiný monitor).
    pub(super) fn scale_factor_task() -> Task<Message> {
        iced::window::latest()
            .and_then(iced::window::scale_factor)
            .map(|scale| Message::Look(LookMessage::ScaleFactor(scale)))
    }

    /// Přihlášení k snímkům (jen během animace) a ke změnám vzhledu systému.
    pub(super) fn look_subscriptions(&self) -> Vec<Subscription<Message>> {
        let mut subscriptions = vec![
            iced::system::theme_changes().map(|mode| Message::Look(LookMessage::SystemTheme(mode))),
        ];
        if self.look.animating() {
            subscriptions
                .push(iced::window::frames().map(|now| Message::Look(LookMessage::Frame(now))));
        }
        subscriptions
    }

    /// Převezme volby vzhledu z nastavení (vault a globální, bez vaultu jen globální).
    pub(super) fn apply_look_settings(&mut self) {
        let [reduce, delay, shortcuts] = look_settings();
        let global = self
            .global_config
            .as_deref()
            .and_then(|path| read_table(path).ok());
        let value = |setting: &Setting| -> Value {
            match &self.workspace {
                Some(workspace) => workspace.layers().value(setting).0,
                None => global
                    .as_ref()
                    .and_then(|table| lookup(table, setting.key))
                    .and_then(|value| setting.parse(value).ok())
                    .unwrap_or_else(|| setting.default.clone()),
            }
        };
        let reduce = value(&reduce) == Value::Bool(true);
        let shortcuts = value(&shortcuts) != Value::Bool(false);
        let delay = match value(&delay) {
            Value::Int(ms) => Duration::from_millis(ms.clamp(0, 3000) as u64),
            _ => Duration::from_millis(DEFAULT_TIP_DELAY),
        };
        self.look.reduce_setting = reduce;
        self.look.tip_shortcuts = shortcuts;
        self.look.tip_delay = delay;
        if self.look.reduced() {
            self.finish_animations();
        }
    }

    /// Dokončí rozběhnuté animace hned (omezení pohybu).
    fn finish_animations(&mut self) {
        if let Some(fade) = self.look.theme_fade.take() {
            self.theme = fade.to;
        }
        if let Some(slide) = self.look.panel.take() {
            self.finish_slide(slide);
        }
    }

    pub(super) fn look_message(&mut self, message: LookMessage) -> Task<Message> {
        match message {
            LookMessage::Frame(now) => self.look_frame(now),
            LookMessage::SystemTheme(mode) => {
                let dark = mode == iced::theme::Mode::Dark;
                if dark != samar_theme::system_dark() {
                    samar_theme::set_system_dark(dark);
                    self.reload_theme_file();
                }
            }
            LookMessage::SystemMotion(reduce) => {
                self.look.reduce_system = reduce;
                if self.look.reduced() {
                    self.finish_animations();
                }
            }
            LookMessage::Section(section) => return self.open_section(section),
            LookMessage::SectionHover(index) => {
                if self.ufo_motion().beam {
                    self.look.beam = Some((index, Instant::now()));
                }
            }
            LookMessage::TreeFilter(filter) => self.look.filter = filter,
            LookMessage::ScaleFactor(scale) => {
                if scale.is_finite() && scale > 0.0 {
                    self.look.scale = scale;
                }
            }
            LookMessage::ToggleVaultMenu => {
                self.look.vault_menu = !self.look.vault_menu;
                // Zavřený výběr se ještě sroluje (ADR 0057).
                self.look.vault_menu_closed =
                    (!self.look.vault_menu && !self.look.reduced()).then(Instant::now);
            }
            LookMessage::OpenVaultFolder => {
                if let Some(workspace) = &self.workspace
                    && let Err(error) =
                        crate::system::open_in_file_manager(workspace.vault().root())
                {
                    self.notice = Some(error);
                }
            }
        }
        Task::none()
    }

    /// Znovu načte téma: soubor vaultu přes společný (nový vault, změna v Nastavení nebo vzhledu
    /// systému u tématu „Podle systému“).
    pub(super) fn reload_theme_file(&mut self) {
        let shared = self.theme_below();
        let theme = match (&self.theme_path, &shared) {
            (Some(own), _) => samar_theme::Theme::load_layered(shared.as_deref(), own),
            (None, Some(shared)) => samar_theme::Theme::load_or_default(shared),
            (None, None) => return,
        };
        self.apply_theme(theme.map_err(|error| error.to_string()));
    }

    /// Společné téma, přes které se klade téma vaultu. S tématem z proměnné prostředí platí jen
    /// ono.
    pub(super) fn theme_below(&self) -> Option<std::path::PathBuf> {
        self.shared_theme_file().filter(|_| !self.theme_override)
    }

    fn look_frame(&mut self, now: Instant) {
        let long = self.look.long();
        if let Some(fade) = &self.look.theme_fade {
            let t = motion::eased(fade.since, now, long);
            if t >= 1.0 {
                if let Some(fade) = self.look.theme_fade.take() {
                    self.theme = fade.to;
                }
            } else {
                self.theme = fade.from.blend(&fade.to, t);
            }
        }
        if let Some(slide) = self.look.panel {
            let t = motion::eased(slide.since, now, long);
            if t >= 1.0 {
                self.look.panel = None;
                self.finish_slide(slide);
            } else {
                self.panes
                    .resize(slide.split, slide.from + (slide.to - slide.from) * t);
            }
        }
    }

    fn finish_slide(&mut self, slide: PanelSlide) {
        if slide.closing {
            if let Some(pane) = self.pane_of(slide.area) {
                let _ = self.panes.close(pane);
            }
        } else {
            self.panes.resize(slide.split, slide.to);
        }
        self.fit_panels();
    }

    /// Téma, které platí: během prolnutí to, do kterého se prolíná, jinak aktuální. Text
    /// editoru má jeho barvy hned (`apply_theme`), okolí se do nich teprve prolne.
    pub(super) fn target_theme(&self) -> &samar_theme::Theme {
        self.look
            .theme_fade
            .as_ref()
            .map_or(&self.theme, |fade| &fade.to)
    }

    /// Barvy syntaxe editoru z platného tématu. Z `self.theme` během prolnutí ne: na jeho
    /// začátku má ještě barvy předchozího tématu a editor by je podržel (nadpisy tématu
    /// Default na tmavém pozadí UFO).
    pub(super) fn syntax_colors(&self) -> crate::editor_view::SyntaxColors {
        style::syntax_colors(self.target_theme(), &self.formatting)
    }

    /// Nové téma: s animacemi se barvy prolnou z dosavadních, jinak se použije hned.
    /// Vrací téma, které se má ukázat teď.
    pub(super) fn fade_theme(&mut self, theme: samar_theme::Theme) -> samar_theme::Theme {
        // Přepnutí během prolnutí pokračuje z barev, které jsou právě vidět.
        self.look.theme_fade = None;
        let current = self.theme.clone();
        if self.look.reduced() || current.colors == theme.colors {
            return theme;
        }
        let shown = current.blend(&theme, 0.0);
        self.look.theme_fade = Some(ThemeFade {
            from: current,
            to: theme,
            since: Instant::now(),
        });
        shown
    }

    fn pane_of(&self, area: Area) -> Option<pane_grid::Pane> {
        self.panes
            .iter()
            .find(|(_, a)| **a == area)
            .map(|(pane, _)| *pane)
    }

    /// Dělení, jehož přímou částí je panel `area`, a zda je panel jeho první (levou) částí.
    pub(super) fn split_of(&self, area: Area) -> Option<(pane_grid::Split, f32, bool)> {
        let pane = self.pane_of(area)?;
        fn find(
            node: &pane_grid::Node,
            pane: pane_grid::Pane,
        ) -> Option<(pane_grid::Split, f32, bool)> {
            match node {
                pane_grid::Node::Pane(_) => None,
                pane_grid::Node::Split {
                    id, ratio, a, b, ..
                } => {
                    if matches!(**a, pane_grid::Node::Pane(p) if p == pane) {
                        Some((*id, *ratio, true))
                    } else if matches!(**b, pane_grid::Node::Pane(p) if p == pane) {
                        Some((*id, *ratio, false))
                    } else {
                        find(a, pane).or_else(|| find(b, pane))
                    }
                }
            }
        }
        find(self.panes.layout(), pane)
    }

    /// Skryje boční panel; s animacemi ho nejdřív zasune.
    pub(super) fn slide_out(&mut self, area: Area) -> bool {
        if self.look.reduced() || self.look.panel.is_some() {
            return false;
        }
        let Some((split, ratio, first)) = self.split_of(area) else {
            return false;
        };
        match area {
            Area::LeftPanel => self.look.left_ratio = Some(ratio),
            _ => self.look.right_ratio = Some(ratio),
        }
        self.look.panel = Some(PanelSlide {
            area,
            split,
            from: ratio,
            to: if first { 0.0 } else { 1.0 },
            since: Instant::now(),
            closing: true,
        });
        true
    }

    /// Po vložení panelu do rozložení ho s animacemi vysune z nulové šířky.
    pub(super) fn slide_in(&mut self, area: Area, target: f32) -> f32 {
        // Panel s pevnou šířkou má poměr spočítaný z ní.
        let remembered = match area {
            _ if self.panel_fixed(area) => None,
            Area::LeftPanel => self.look.left_ratio,
            _ => self.look.right_ratio,
        }
        .unwrap_or(target);
        if area == Area::LeftPanel && self.look.beam.is_none() && self.ufo_motion().beam {
            self.look.beam = Some((1, Instant::now()));
        }
        if self.look.reduced() {
            return remembered;
        }
        let Some((split, _, first)) = self.split_of(area) else {
            return remembered;
        };
        let start = if first { 0.0 } else { 1.0 };
        self.panes.resize(split, start);
        self.look.panel = Some(PanelSlide {
            area,
            split,
            from: start,
            to: remembered,
            since: Instant::now(),
            closing: false,
        });
        start
    }

    /// Zasouvá se právě panel `area`?
    pub(crate) fn panel_closing(&self, area: Area) -> bool {
        self.look
            .panel
            .is_some_and(|slide| slide.area == area && slide.closing)
    }

    /// Klik na ikonu sekce v levém panelu.
    fn open_section(&mut self, section: Section) -> Task<Message> {
        // Sekce je pod Nastavením, takže se zavře; neplatná hodnota v něm ho nechá otevřené.
        if section != Section::Modules && !self.close_settings() {
            return self.settings_effects();
        }
        // Ikona Hledat otevřené hledání v panelu zavře a vrátí strom.
        if section == Section::Search && self.side_search_open() {
            self.side_search = None;
            return Task::none();
        }
        let message = match section {
            Section::Home => Message::OpenHome,
            Section::Search => Message::OpenOverlay(super::palette::OverlayKind::Search),
            Section::Tasks => Message::OpenTasksView,
            Section::Graph => Message::OpenGraphView,
            Section::Modules => Message::SettingsSection(super::settings::ALL_MODULES),
            Section::Calendar => {
                if !self.side_panel_shown(Area::RightPanel) {
                    self.toggle_side_panel(Area::RightPanel);
                }
                Message::PanelTab(super::bars::PanelTab::Calendar)
            }
        };
        if self.mobile.compact() {
            self.mobile.drawer = None;
        }
        self.update(message)
    }

    /// Efekty tématu po uplatnění volby „Omezit animace“: pohyblivé se vypnou, záře zůstane.
    pub(crate) fn ufo_motion(&self) -> samar_theme::Effects {
        let mut effects = self.theme.effects;
        if self.look.reduced() {
            effects.breathe = false;
            effects.beam = false;
            effects.stars = false;
            effects.float = false;
        }
        effects
    }

    /// Vznáší se ilustrace místa `slot`? Jen talíř tématu s efektem `float` a bez omezení
    /// animací; vrací počátek času pohybu.
    pub(crate) fn art_float(&self, slot: samar_theme::ArtSlot) -> Option<Instant> {
        (self.ufo_motion().float && self.theme.skin.illustrations.floats(slot))
            .then_some(self.look.epoch)
    }

    /// Barva záře tématu, má-li ho (UFO).
    pub(crate) fn glow(&self) -> Option<Color> {
        self.theme
            .effects
            .glow
            .then(|| style::color(self.theme.colors.accent))
    }

    /// Časování bubliny podle voleb.
    pub(crate) fn tip_timing(&self) -> Timing {
        Timing {
            delay: self.look.tip_delay,
            fade: if self.look.reduced() {
                Duration::ZERO
            } else {
                Duration::from_millis(140)
            },
        }
    }

    /// Vzhled bubliny podle tématu.
    pub(crate) fn bubble_style(&self) -> BubbleStyle {
        let c = &self.theme.colors;
        BubbleStyle {
            background: style::color(c.heading),
            border: style::color(c.heading),
            text: style::color(c.bg),
            muted: style::color(c.bg.mix(c.heading, 0.35)),
            glow: self.glow(),
            radius: 6.0,
        }
    }

    /// Podbarvení aktivní položky (řada ikon, řádek stromu, segment).
    pub(crate) fn highlight_style(&self, radius: f32) -> HighlightStyle {
        let c = &self.theme.colors;
        let selection = style::color(c.selection);
        HighlightStyle {
            fill: selection,
            hover: Some(Color {
                a: 0.55,
                ..selection
            }),
            underline: None,
            glow: None,
            breathe: false,
            radius,
        }
    }

    /// Podbarvení aktivní sekce: navíc záře tématu UFO, která dýchá.
    pub(crate) fn section_style(&self) -> HighlightStyle {
        HighlightStyle {
            glow: self.glow(),
            breathe: self.ufo_motion().breathe,
            ..self.highlight_style(6.0)
        }
    }

    /// Pod prázdnými plochami tématu UFO blikají hvězdy, nikdy pod textem poznámky (`clear`).
    /// S volbou „Omezit animace“ hvězdy zůstanou, jen neblikají (#303).
    pub(crate) fn with_stars<'a>(
        &self,
        content: Element<'a, Message>,
        clear: crate::scenery::Clear,
    ) -> Element<'a, Message> {
        if !self.theme.effects.stars {
            return content;
        }
        let stars = crate::scenery::Stars {
            color: Color {
                a: 0.8,
                ..style::color(self.theme.colors.heading)
            },
            keep_clear: Some(clear),
            epoch: self.look.epoch,
            still: !self.ufo_motion().stars,
        };
        iced::widget::stack![
            iced::widget::canvas(stars)
                .width(iced::Length::Fill)
                .height(iced::Length::Fill),
            content,
        ]
        .into()
    }

    /// Ilustrace skinu tématu pro místo `slot` (jen téma s ilustracemi, tedy UFO).
    pub(crate) fn art(&self, slot: samar_theme::ArtSlot) -> Option<crate::art::Art> {
        crate::art::Art::of(self.theme.skin.illustrations, slot)
    }

    /// Ilustrace pro `slot` s velikostí a zarovnáním, má-li ji téma.
    pub(crate) fn placed(
        &self,
        slot: samar_theme::ArtSlot,
        fit: crate::art::Fit,
        align: iced::alignment::Horizontal,
    ) -> Option<crate::art::Placed> {
        self.art(slot).map(|art| crate::art::Placed {
            art,
            fit,
            align,
            float: self.art_float(slot),
        })
    }

    /// Volné místo s ilustracemi nahoře (`top`) a dole (`bottom`): zabere jen to, co obsahu
    /// zbylo, a obrázek ukáže, jen když se vejde (`crate::art::spare`).
    pub(crate) fn spare_art<'a>(
        &self,
        top: Option<crate::art::Placed>,
        bottom: Option<crate::art::Placed>,
    ) -> Element<'a, Message> {
        crate::art::spare(top, bottom, self.look.scale)
    }

    /// Volné místo pod obsahem bočního panelu: ilustrace `art` (jen když se vejde) a pod ní
    /// hvězdy tématu (UFO). Hvězdy jsou jen tady, ve zbytku panelu pod posledním řádkem, nikdy
    /// pod textem řádků. `None`, když téma nemá ani ilustraci, ani hvězdy: obsah pak dostane
    /// celou výšku.
    pub(crate) fn panel_spare<'a>(
        &self,
        art: Option<crate::art::Placed>,
    ) -> Option<Element<'a, Message>> {
        let stars = self.theme.effects.stars;
        if art.is_none() && !stars {
            return None;
        }
        let spare = self.spare_art(None, art);
        if !stars {
            return Some(spare);
        }
        let stars = crate::scenery::Stars {
            color: Color {
                a: 0.8,
                ..style::color(self.theme.colors.heading)
            },
            keep_clear: None,
            epoch: self.look.epoch,
            still: !self.ufo_motion().stars,
        };
        Some(
            iced::widget::stack![
                iced::widget::canvas(stars)
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill),
                spare,
            ]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .into(),
        )
    }

    /// Vzhled přepínače s jezdcem.
    pub(crate) fn switch_style(&self) -> SwitchStyle {
        let c = &self.theme.colors;
        SwitchStyle {
            track_off: style::color(switch_off_track(c)),
            track_on: style::color(c.accent),
            knob_off: style::color(c.surface),
            knob_on: style::color(c.on_accent),
            glow: self.glow(),
            outline: None,
        }
    }
}

/// Dráha vypnutého přepínače: proti kartě (i zašedlé kartě vypnutého modulu) má kontrast nejméně
/// 3 : 1, aby nevypadala nedostupně. Jezdec má barvu karty, je tedy proti dráze stejně zřetelný.
fn switch_off_track(c: &samar_theme::Colors) -> samar_theme::Rgba {
    [c.surface, c.bg]
        .into_iter()
        .fold(c.muted, |track, ground| {
            samar_theme::ensure_contrast(track, ground, SWITCH_CONTRAST)
        })
}

/// Nejmenší kontrast ovládacího prvku proti ploše pod ním.
const SWITCH_CONTRAST: f32 = 3.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn a_switched_off_switch_is_visible_in_every_theme() {
        use samar_theme::{PRESETS, contrast_ratio, preset_colors};
        for (name, _) in PRESETS {
            let c = preset_colors(name).unwrap();
            let track = switch_off_track(&c);
            for (what, ground) in [("karta a jezdec", c.surface), ("zašedlá karta", c.bg)] {
                let ratio = contrast_ratio(track, ground);
                assert!(ratio >= SWITCH_CONTRAST, "{name}, {what}: {ratio:.2}");
            }
        }
        // Nedostupný přepínač má místo plné dráhy jen obrys.
        let off = app().switch_style();
        let unavailable = off.unavailable(Color::BLACK);
        assert!(off.outline.is_none() && off.track_off.a > 0.99);
        assert!(unavailable.outline.is_some() && unavailable.track_off.a < 0.01);
    }

    #[test]
    fn reduced_motion_hides_panels_at_once_and_keeps_static_glow() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        app.look.reduce_setting = true;
        let _ = app.update(Message::ToggleSidePanel(Area::LeftPanel));
        assert!(!app.side_panel_shown(Area::LeftPanel));
        assert!(!app.look.animating());
        app.theme = samar_theme::Theme::preset("ufo").unwrap_or_default();
        let effects = app.ufo_motion();
        assert!(effects.glow && !effects.beam && !effects.stars && !effects.breathe);
        assert!(!effects.float);
        assert!(app.art_float(samar_theme::ArtSlot::EmptyHome).is_none());
        app.look.reduce_setting = false;
        app.look.reduce_system = false;
        assert!(app.art_float(samar_theme::ArtSlot::EmptyHome).is_some());
        assert!(app.art_float(samar_theme::ArtSlot::PanelBottom).is_none());
    }

    #[test]
    fn the_panel_slides_out_and_closes_after_the_animation() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        app.look.reduce_system = false;
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(app.side_panel_shown(Area::LeftPanel));
        let _ = app.update(Message::ToggleSidePanel(Area::LeftPanel));
        // Během zasouvání je panel pořád v rozložení, aplikace chce snímky.
        assert!(app.side_panel_shown(Area::LeftPanel));
        assert!(app.look.animating());
        let later = Instant::now() + motion::LONG * 2;
        let _ = app.update(Message::Look(LookMessage::Frame(later)));
        assert!(!app.side_panel_shown(Area::LeftPanel));
        assert!(!app.look.animating());
        // Vysunutí: panel je hned v rozložení a dojede na původní šířku.
        let _ = app.update(Message::ToggleSidePanel(Area::LeftPanel));
        assert!(app.side_panel_shown(Area::LeftPanel));
        let later = Instant::now() + motion::LONG * 2;
        let _ = app.update(Message::Look(LookMessage::Frame(later)));
        let ratio = app.split_of(Area::LeftPanel).map(|(_, ratio, _)| ratio);
        assert!(ratio.is_some_and(|ratio| ratio > 0.1), "{ratio:?}");
    }

    #[test]
    fn switching_the_theme_blends_colors_then_settles() {
        let mut app = app();
        app.look.reduce_system = false;
        let target = samar_theme::Theme::preset("ocean").unwrap_or_default();
        let shown = app.fade_theme(target.clone());
        assert_ne!(shown.colors, target.colors);
        app.theme = shown;
        assert!(app.look.animating());
        let later = Instant::now() + motion::LONG * 2;
        let _ = app.update(Message::Look(LookMessage::Frame(later)));
        assert_eq!(app.theme.colors, target.colors);
        assert!(!app.look.animating());
    }

    #[test]
    fn look_settings_are_in_the_schema() {
        use samar_settings::{REDUCE_MOTION, TIP_DELAY, TIP_SHORTCUTS};
        let app = app();
        let schema = app.schema();
        for key in [REDUCE_MOTION, TIP_DELAY, TIP_SHORTCUTS] {
            assert!(schema.iter().any(|s| s.key == key), "{key}");
        }
    }
}
