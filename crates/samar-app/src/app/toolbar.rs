//! Ovládání v širokém okně (#205, #300): režim editoru, rozdělení a pravý panel na konci
//! lišty tabů, formátování pod taby. Na dotykovém zařízení mají tlačítka plochu pro prst
//! ([`TOUCH_TARGET`]), s myší jsou kompaktní a mají bublinu s popisem a zkratkou.
//!
//! Obě lišty jsou vypínatelné moduly (ADR 0009): `toolbar` a `edit-toolbar`.

use iced::widget::{Space, button, container, mouse_area, pane_grid, row, text};
use iced::{Alignment, Element, Length, Task};
use samar_core::EditorMode;

use super::board::BoardMessage;
use super::hidden_text::bar_needs_text;
use super::modules::{EDIT_TOOLBAR, TABLES, TOOLBAR};
use super::touch_bar::{BarAction, TOUCH_TARGET};
use super::{Area, Message, Samar};
use crate::icons::{self, Icon};
use crate::style;

/// Výška kompaktního tlačítka s myší.
const DESKTOP_TARGET: f32 = 28.0;

/// Obsah tlačítka: ikona nebo krátký text (písmeno formátu).
#[derive(Clone, Copy)]
pub(super) enum Face {
    Icon(Icon),
    Text(&'static str),
}

/// Tlačítka editační lišty: obsah, akce a popis do nápovědy.
pub(super) const EDIT_TOOLS: [(Face, BarAction, &str); 10] = [
    (Face::Icon(Icon::Undo), BarAction::Undo, "Vrátit"),
    (Face::Icon(Icon::Redo), BarAction::Redo, "Znovu"),
    (Face::Text("B"), BarAction::Bold, "Tučně"),
    (Face::Text("I"), BarAction::Italic, "Kurzíva"),
    (Face::Text("H"), BarAction::Heading, "Nadpis (další úroveň)"),
    (Face::Icon(Icon::List), BarAction::List, "Odrážka"),
    (Face::Icon(Icon::Task), BarAction::Task, "Úkol"),
    (Face::Icon(Icon::Link), BarAction::Link, "Odkaz [[ ]]"),
    (Face::Icon(Icon::Code), BarAction::Code, "Kód"),
    (Face::Icon(Icon::Table), BarAction::Table, "Vložit tabulku"),
];

/// Režimy editoru v přepínači.
const MODES: [(EditorMode, &str, &str); 3] = [
    (EditorMode::Source, "Zdroj", "toggle-mode"),
    (EditorMode::LivePreview, "Live", "toggle-mode"),
    (EditorMode::Reading, "Čtení", "toggle-reading"),
];

/// Zkratka, kterou nápověda u akce ukazuje: akce v `[keys]`, nebo pevná zkratka editoru.
fn shortcut_action(action: BarAction) -> Option<&'static str> {
    Some(match action {
        BarAction::Tree => "toggle-left-panel",
        BarAction::Panel => "toggle-right-panel",
        BarAction::Back => "history-back",
        BarAction::Forward => "history-forward",
        BarAction::Search => "search",
        BarAction::Commands => "command-palette",
        BarAction::Settings => "settings",
        BarAction::SplitRight => "split-right",
        BarAction::SplitDown => "split-down",
        BarAction::CloseGroup => "close-group",
        BarAction::Bold => "format-bold",
        BarAction::Italic => "format-italic",
        BarAction::Link => "format-link",
        BarAction::Code => "format-code",
        BarAction::Task => "task-toggle",
        BarAction::Table => "table-insert",
        BarAction::NewNote => "new-note",
        _ => return None,
    })
}

/// Pevné zkratky editoru (nejsou v `[keys]`).
fn fixed_shortcut(action: BarAction) -> Option<&'static str> {
    match action {
        BarAction::Undo => Some("Ctrl+Z"),
        BarAction::Redo => Some("Ctrl+Shift+Z"),
        _ => None,
    }
}

impl Samar {
    /// Je vidět panel `area` v širokém rozložení?
    pub(crate) fn side_panel_shown(&self, area: Area) -> bool {
        self.panes.iter().any(|(_, a)| *a == area)
    }

    /// Skryje nebo znovu ukáže levý či pravý panel.
    pub(super) fn toggle_side_panel(&mut self, area: Area) {
        if area == Area::Editor || self.panel_sliding() {
            return;
        }
        let shown = self
            .panes
            .iter()
            .find(|(_, a)| **a == area)
            .map(|(pane, _)| *pane);
        if let Some(pane) = shown {
            // S animacemi panel nejdřív zajede, zavře se po dojetí (`look`).
            if !self.slide_out(area) {
                let _ = self.panes.close(pane);
                self.fit_panels();
            }
            return;
        }
        let Some(editor) = self
            .panes
            .iter()
            .find(|(_, a)| **a == Area::Editor)
            .map(|(pane, _)| *pane)
        else {
            return;
        };
        let Some((new, split)) = self.panes.split(pane_grid::Axis::Vertical, editor, area) else {
            return;
        };
        if area == Area::LeftPanel {
            // Nový panel vzniká vpravo od editoru; levý se s ním prohodí.
            self.panes.swap(new, editor);
        }
        let target = self.panel_ratio(area);
        self.panes.resize(split, target);
        let start = self.slide_in(area, target);
        self.panes.resize(split, start);
        self.fit_panels();
    }

    /// Běží vysouvání nebo zasouvání panelu? Další přepnutí počká, až dojede.
    fn panel_sliding(&self) -> bool {
        self.look.panel.is_some()
    }

    /// Ukazovat lištu nástrojů v širokém okně?
    pub(crate) fn toolbar_shown(&self) -> bool {
        self.workspace.is_some() && self.module_on(TOOLBAR)
    }

    /// Velikost tlačítka podle vstupu: prst, nebo myš.
    fn tool_size(&self) -> f32 {
        if self.touch_ui() {
            TOUCH_TARGET - 6.0
        } else {
            DESKTOP_TARGET
        }
    }

    /// Text nápovědy: popis a zkratka, je-li nějaká.
    fn tool_tip(&self, label: &str, action: BarAction) -> String {
        let shortcut = shortcut_action(action)
            .and_then(|id| self.keymap.shortcut(id))
            .map(ToString::to_string)
            .or_else(|| fixed_shortcut(action).map(str::to_owned));
        match shortcut {
            Some(shortcut) => format!("{label} ({})", super::keys::readable(&shortcut)),
            None => label.to_owned(),
        }
    }

    fn tool_button(
        &self,
        face: Face,
        action: BarAction,
        active: bool,
        tip: &str,
    ) -> Element<'_, Message> {
        self.tool_button_enabled(face, action, active, tip, true)
    }

    /// Tlačítko lišty; neaktivní je tlumené a na klik nereaguje (UX-60).
    fn tool_button_enabled(
        &self,
        face: Face,
        action: BarAction,
        active: bool,
        tip: &str,
        enabled: bool,
    ) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let side = self.tool_size();
        let fg = style::color(if !enabled {
            colors.muted
        } else if active {
            colors.accent
        } else {
            colors.fg
        });
        let content: Element<'_, Message> = match face {
            Face::Icon(icon) => icons::glyph(icon, fg, (side * 0.62).round()),
            Face::Text(label) => {
                let mut font = self.ui_font.font;
                match action {
                    BarAction::Bold => font.weight = iced::font::Weight::Bold,
                    BarAction::Italic => font.style = iced::font::Style::Italic,
                    _ => {}
                }
                text(label)
                    .font(font)
                    .size(self.theme.font.size)
                    .color(fg)
                    .into()
            }
        };
        let cell = container(content)
            .center_x(Length::Fixed(side.max(side * 0.6 + 10.0)))
            .center_y(Length::Fixed(side));
        let theme = self.theme.clone();
        let pressable: Element<'_, Message> = if self.touch_ui() {
            // Dotyk: reakce už na položení prstu, editor si fokus nechá (viz touch_bar).
            let area = mouse_area(cell);
            if enabled {
                area.on_press(Message::Bar(action))
                    .interaction(iced::mouse::Interaction::Pointer)
                    .into()
            } else {
                area.into()
            }
        } else {
            button(cell)
                .padding(0)
                .on_press_maybe(enabled.then_some(Message::Bar(action)))
                .style(move |_, status| {
                    let mut style = style::flat_button(&theme, active, status);
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        style.background = Some(style::color(theme.colors.selection).into());
                    }
                    style.border.radius = style::RADIUS_CONTROL.into();
                    style
                })
                .into()
        };
        self.with_tip(pressable, self.tool_tip(tip, action))
    }

    /// Prvek s bublinou s popisem (ADR 0056, 0057). Zkratka na konci popisu v závorce
    /// („Hledat (Ctrl+Shift+F)“) se v bublině ukáže zvlášť písmem s pevnou šířkou.
    pub(crate) fn with_tip<'a>(
        &'a self,
        content: impl Into<Element<'a, Message>>,
        tip: String,
    ) -> Element<'a, Message> {
        let (label, shortcut) = split_shortcut(&tip);
        self.with_bubble(content, label.to_owned(), shortcut.map(str::to_owned))
    }

    /// Prvek s bublinou: popis a volitelná zkratka. Jediné místo, kde bubliny vznikají.
    pub(crate) fn with_bubble<'a>(
        &'a self,
        content: impl Into<Element<'a, Message>>,
        label: String,
        shortcut: Option<String>,
    ) -> Element<'a, Message> {
        // Prst nemá „najetí“: bublina by po klepnutí zůstala viset nad tlačítkem.
        if self.touch_ui() {
            return content.into();
        }
        let shortcut = shortcut.filter(|_| self.look.tip_shortcuts);
        crate::bubble::Bubble::new(
            content,
            label,
            shortcut,
            self.ui_font.font,
            self.theme.font.size - 1.0,
            self.bubble_style(),
            self.tip_timing(),
        )
        .into()
    }

    /// Přepínač režimu editoru: tři segmenty, aktuální zvýrazněný. Poznámka s nástěnkou má
    /// místo nich dvojici „Nástěnka / Markdown“.
    pub(crate) fn mode_switch(&self) -> Element<'_, Message> {
        let board = self.board_note().is_some();
        let segments: Vec<(&str, bool, Message, String)> = if board || self.board_as_markdown() {
            [("Nástěnka", false), ("Markdown", true)]
                .into_iter()
                .map(|(label, markdown)| {
                    (
                        label,
                        markdown != board,
                        Message::Board(BoardMessage::Markdown(markdown)),
                        super::keys::tip(
                            &self.keymap,
                            if markdown {
                                "Ukázat zdroj nástěnky"
                            } else {
                                "Ukázat sloupce s kartami"
                            },
                            "toggle-mode",
                        ),
                    )
                })
                .collect()
        } else {
            let current = self.editor.mode();
            MODES
                .into_iter()
                .map(|(mode, label, action)| {
                    (
                        label,
                        mode == current,
                        Message::Bar(BarAction::Mode(mode)),
                        super::keys::tip(&self.keymap, &format!("Režim {label}"), action),
                    )
                })
                .collect()
        };
        let colors = &self.theme.colors;
        let side = self.tool_size();
        let mut switch = row![].spacing(0).align_y(Alignment::Center);
        for (label, active, message, tip) in segments {
            let theme = self.theme.clone();
            let face = container(
                text(label)
                    .font(self.ui_font.font)
                    .size(self.theme.font.size - 1.0)
                    .color(style::color(if active { colors.bg } else { colors.fg })),
            )
            .padding([0, 8])
            .center_y(Length::Fixed(side));
            let segment: Element<'_, Message> = if self.touch_ui() {
                mouse_area(face.style(move |_| segment_style(&theme, active)))
                    .on_press(message)
                    .into()
            } else {
                button(face.style(move |_| segment_style(&theme, active)))
                    .padding(0)
                    .on_press(message)
                    .style(|_, _| button::Style::default())
                    .into()
            };
            switch = switch.push(self.with_tip(segment, tip));
        }
        let border = style::color(colors.border);
        container(switch)
            .style(move |_| container::Style {
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: style::RADIUS_CONTROL.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Ovládání na konci lišty tabů aktivní skupiny (modul `toolbar`): režim editoru,
    /// rozdělení a pravý panel. Hledání, paleta, nová poznámka a Nastavení jsou v levém panelu.
    pub(crate) fn tab_controls(&self) -> Option<Element<'_, Message>> {
        if !self.toolbar_shown() || self.mobile.compact() {
            return None;
        }
        let split = self
            .workspace
            .as_ref()
            .is_some_and(|workspace| workspace.parked().is_some());
        let note = self
            .workspace
            .as_ref()
            .is_some_and(|workspace| workspace.note().is_some());
        let mut bar = row![].spacing(2).align_y(Alignment::Center);
        if note {
            bar = bar.push(self.mode_switch());
            bar = bar.push(Space::new().width(8));
        }
        bar = bar
            .push(self.tool_button(
                Face::Icon(Icon::SplitRight),
                BarAction::SplitRight,
                false,
                "Rozdělit vedle sebe",
            ))
            .push(self.tool_button(
                Face::Icon(Icon::SplitDown),
                BarAction::SplitDown,
                false,
                "Rozdělit pod sebe",
            ));
        if split {
            bar = bar.push(self.tool_button(
                Face::Icon(Icon::Close),
                BarAction::CloseGroup,
                false,
                "Zavřít panel editoru",
            ));
        }
        bar = bar.push(self.tool_button(
            Face::Icon(Icon::PanelRight),
            BarAction::Panel,
            self.side_panel_shown(Area::RightPanel),
            "Pravý panel",
        ));
        Some(bar.into())
    }

    /// Tlačítko skrytí a ukázání levého panelu (je vždy vidět: v panelu vlevo od Domů, při
    /// skrytém panelu na začátku lišty tabů).
    pub(crate) fn left_panel_toggle(&self) -> Element<'_, Message> {
        let shown = self.side_panel_shown(Area::LeftPanel) && !self.panel_closing(Area::LeftPanel);
        let tip = if shown {
            samar_core::tips::PANEL_HIDE.label
        } else {
            samar_core::tips::PANEL_SHOW.label
        };
        self.tool_button(Face::Icon(Icon::PanelLeft), BarAction::Tree, false, tip)
    }

    /// Editační lišta pod taby aktivní skupiny v širokém okně. Stojí pořád na svém místě, aby se
    /// editor pod ní neposouval; když nejde psát do otevřené poznámky (fokus ve
    /// stromu, panelu), jsou tlačítka jen neaktivní (UX-60). Když aktivní tab není poznámka
    /// (plocha Domů, Úkoly, Graf…), lišta není: formátovat tam nic nejde. Na nástěnce zbude jen
    /// Vrátit a Znovu, text s kurzorem tam není vidět.
    pub(crate) fn edit_toolbar_view(&self) -> Option<Element<'_, Message>> {
        if !self.module_on(EDIT_TOOLBAR)
            || self.workspace.as_ref().is_none_or(|ws| ws.note().is_none())
        {
            return None;
        }
        let enabled = self.text_hidden() || self.can_edit_from_bar();
        let mut bar = row![].spacing(2).align_y(Alignment::Center);
        for (face, action, tip) in self.edit_tools() {
            bar = bar.push(self.tool_button_enabled(face, action, false, tip, enabled));
        }
        Some(self.toolbar_frame(bar.wrap().into()))
    }

    /// Tlačítka editační lišty bez akcí vypnutých modulů (tabulka patří modulu Tabulky).
    fn edit_tools(&self) -> impl Iterator<Item = (Face, BarAction, &'static str)> + '_ {
        let hidden = self.text_hidden();
        EDIT_TOOLS
            .into_iter()
            .filter(|(_, action, _)| *action != BarAction::Table || self.module_on(TABLES))
            .filter(move |(_, action, _)| !hidden || !bar_needs_text(*action))
    }

    fn toolbar_frame<'a>(&self, content: Element<'a, Message>) -> Element<'a, Message> {
        let border = style::color(self.theme.colors.border);
        let background = style::color(self.theme.colors.bars);
        container(content)
            .padding([2, 6])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(background.into()),
                border: iced::Border {
                    color: border,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Tlačítko Úkol: z řádku, který úkolem není, udělá `- [ ] …`; úkol přepne.
    pub(super) fn task_button(&mut self) -> Task<Message> {
        let line = self.editor.cursor_line();
        if samar_md::task_status_at(&self.editor.line_text(line)).is_some() {
            return match super::keys::message("task-toggle") {
                Some(message) => self.update(message),
                None => Task::none(),
            };
        }
        if !self.editor.is_editable() {
            return Task::none();
        }
        let revision = self.editor.editor().revision();
        self.editor
            .replace_line(line, |body| Some(as_task(body)), false, true);
        if self.editor.editor().revision() != revision {
            self.touch_autosave();
        }
        Task::none()
    }

    /// Odrážka `- ` na začátku řádku: přidá ji, nebo odebere.
    pub(super) fn toggle_list(&mut self) -> Task<Message> {
        use crate::editor_view::{Action, Motion};
        let editor = self.editor.editor();
        let line = editor.cursor().line;
        let Some(current) = editor.text().lines().nth(line).map(str::to_owned) else {
            return Task::none();
        };
        let mut tasks = vec![self.update(Message::Editor(Action::Move(Motion::LineStart, false)))];
        if current.starts_with("- ") {
            for _ in 0..2 {
                tasks.push(self.update(Message::Editor(Action::Move(Motion::Right, true))));
            }
            tasks.push(self.update(Message::Editor(Action::DeleteSelection)));
        } else {
            tasks.push(self.update(Message::Editor(Action::Insert("- ".into()))));
        }
        tasks.push(self.update(Message::Editor(Action::Move(Motion::LineEnd, false))));
        Task::batch(tasks)
    }
}

/// Řádek jako nesplněný úkol: odsazení zůstane, odrážka `-`, `*` nebo `+` se doplní zaškrtávátkem.
fn as_task(body: &str) -> String {
    let rest = body.trim_start();
    let indent = &body[..body.len() - rest.len()];
    let text = ["- ", "* ", "+ "]
        .iter()
        .find_map(|bullet| rest.strip_prefix(bullet))
        .unwrap_or(rest);
    format!("{indent}- [ ] {text}")
}

/// Rozdělí popis „Akce (Ctrl+X)“ na popis a zkratku. Závorka, která zkratkou není
/// („Řazení stromu: název (kliknutím změnit)“), zůstane součástí popisu.
fn split_shortcut(tip: &str) -> (&str, Option<&str>) {
    let Some(inner) = tip.strip_suffix(')') else {
        return (tip, None);
    };
    let Some(open) = inner.rfind(" (") else {
        return (tip, None);
    };
    let shortcut = &inner[open + 2..];
    let is_key = |part: &str| {
        matches!(
            part,
            "Ctrl" | "Alt" | "Shift" | "Super" | "Esc" | "Enter" | "Tab"
        ) || part
            .strip_prefix('F')
            .is_some_and(|number| number.parse::<u8>().is_ok())
    };
    if shortcut.split('+').any(is_key) {
        (&inner[..open], Some(shortcut))
    } else {
        (tip, None)
    }
}

fn segment_style(theme: &samar_theme::Theme, active: bool) -> container::Style {
    container::Style {
        background: active.then(|| style::color(theme.colors.accent).into()),
        border: iced::Border {
            radius: style::RADIUS_CONTROL.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn with_note(text: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", text)]);
        let mut app = app();
        app.mobile.touch_ui = false;
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        (dir, app)
    }

    fn areas(app: &Samar) -> Vec<Area> {
        let mut found: Vec<Area> = app.panes.iter().map(|(_, a)| *a).collect();
        found.sort_by_key(|a| *a as u8);
        found
    }

    #[test]
    fn side_panels_hide_and_come_back_in_place() {
        let (_dir, mut app) = with_note("A");
        let _ = app.update(Message::Bar(BarAction::Tree));
        assert_eq!(areas(&app), [Area::Editor, Area::RightPanel]);
        let _ = app.update(Message::Bar(BarAction::Panel));
        assert_eq!(areas(&app), [Area::Editor]);
        let _ = app.update(Message::Bar(BarAction::Tree));
        let _ = app.update(Message::Bar(BarAction::Panel));
        assert_eq!(
            areas(&app),
            [Area::LeftPanel, Area::Editor, Area::RightPanel]
        );
        // Levý panel je znovu vlevo od editoru, pravý vpravo.
        let layout = app.panes.layout().clone();
        let order = leaves(&layout, &app);
        assert_eq!(order, [Area::LeftPanel, Area::Editor, Area::RightPanel]);
    }

    fn leaves(node: &pane_grid::Node, app: &Samar) -> Vec<Area> {
        match node {
            pane_grid::Node::Pane(pane) => app.panes.get(*pane).copied().into_iter().collect(),
            pane_grid::Node::Split { a, b, .. } => {
                let mut out = leaves(a, app);
                out.extend(leaves(b, app));
                out
            }
        }
    }

    #[test]
    fn side_panels_toggle_from_the_palette_actions() {
        let (_dir, mut app) = with_note("A");
        let toggle = super::super::keys::message("toggle-right-panel");
        assert!(toggle.is_some());
        if let Some(message) = toggle {
            let _ = app.update(message);
        }
        assert!(!app.side_panel_shown(Area::RightPanel));
    }

    #[test]
    fn the_mode_switch_sets_the_mode() {
        let (_dir, mut app) = with_note("A");
        for mode in [
            EditorMode::Reading,
            EditorMode::Source,
            EditorMode::LivePreview,
        ] {
            let _ = app.update(Message::Bar(BarAction::Mode(mode)));
            assert_eq!(app.editor.mode(), mode);
        }
    }

    #[test]
    fn the_list_button_adds_and_removes_a_bullet() {
        let (_dir, mut app) = with_note("úkol");
        let _ = app.update(Message::Bar(BarAction::List));
        assert_eq!(app.editor.editor().text(), "- úkol");
        let _ = app.update(Message::Bar(BarAction::List));
        assert_eq!(app.editor.editor().text(), "úkol");
    }

    #[test]
    fn the_task_button_makes_a_task_then_toggles_it() {
        let (_dir, mut app) = with_note("- radek");
        let _ = app.update(Message::Bar(BarAction::Task));
        assert_eq!(app.editor.editor().text(), "- [ ] radek");
        let _ = app.update(Message::Bar(BarAction::Task));
        assert!(app.editor.editor().text().starts_with("- [x] radek"));
        assert_eq!(as_task("  text"), "  - [ ] text");
        assert_eq!(as_task("* text"), "- [ ] text");
    }

    #[test]
    fn tooltips_name_the_shortcut() {
        let (_dir, app) = with_note("A");
        assert_eq!(
            app.tool_tip("Hledat", BarAction::Search),
            "Hledat (Ctrl+Shift+F)"
        );
        assert_eq!(app.tool_tip("Vrátit", BarAction::Undo), "Vrátit (Ctrl+Z)");
        assert_eq!(
            app.tool_tip("Nová poznámka", BarAction::NewNote),
            "Nová poznámka (Ctrl+N)"
        );
        assert_eq!(app.tool_tip("Zpět", BarAction::Back), "Zpět (Alt+Vlevo)");
    }

    #[test]
    fn the_bars_follow_their_modules() {
        let (_dir, mut app) = with_note("A");
        assert!(app.toolbar_shown());
        assert!(app.edit_toolbar_view().is_some());
        let _ = app.update(Message::ToggleModule(super::super::modules::ModuleToggle {
            id: TOOLBAR,
            enable: false,
        }));
        let _ = app.update(Message::ToggleModule(super::super::modules::ModuleToggle {
            id: EDIT_TOOLBAR,
            enable: false,
        }));
        assert!(!app.toolbar_shown());
        assert!(app.edit_toolbar_view().is_none());
    }

    #[test]
    fn the_edit_bar_stays_in_place_when_the_editor_loses_focus() {
        let (_dir, mut app) = with_note("A");
        assert!(app.can_edit_from_bar());
        let _ = app.update(Message::FocusTree);
        // Fokus ve stromu: tlačítka nejdou použít, ale lišta drží své místo (UX-60).
        assert!(!app.can_edit_from_bar());
        assert!(app.edit_toolbar_view().is_some());
    }

    #[test]
    fn the_edit_bar_hides_when_the_active_tab_is_not_a_note() {
        let (_dir, mut app) = with_note("A");
        assert!(app.edit_toolbar_view().is_some());
        let _ = app.update(Message::OpenHome);
        assert!(app.edit_toolbar_view().is_none());
    }

    fn has_table_button(app: &Samar) -> bool {
        app.edit_tools()
            .any(|(_, action, _)| action == BarAction::Table)
    }

    #[test]
    fn the_table_button_follows_the_tables_module() {
        let (_dir, mut app) = with_note("A");
        assert!(has_table_button(&app));
        let _ = app.update(Message::ToggleModule(super::super::modules::ModuleToggle {
            id: TABLES,
            enable: false,
        }));
        assert!(!has_table_button(&app));
        assert!(app.edit_toolbar_view().is_some());
        let _ = app.update(Message::ToggleModule(super::super::modules::ModuleToggle {
            id: TABLES,
            enable: true,
        }));
        assert!(has_table_button(&app));
    }
}
