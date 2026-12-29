//! Kontextové menu editoru (#206): pravé tlačítko myši, na dotyku dlouhý stisk. Schránka,
//! formát výběru a podle místa pod kurzorem i odkaz, úkol nebo tabulka.
//!
//! Menu leží ve vrstvě přes celé okno: klik mimo něj (i pravým tlačítkem) ho zavře, stejně jako
//! Escape.

use iced::widget::{Space, button, column, container, mouse_area, rule, scrollable, text};
use iced::{Element, Length, Padding, Point, Task};
use samar_md::{Align, Link, TableOp, Wrap};

use super::format::FormatAction;
use super::table::TableAction;
use super::tasks::TaskCommand;
use super::touch_bar::BarAction;
use super::{Message, Samar};
use crate::editor_view::{Action, ContextRequest, LinkRequest};
use crate::style;

/// Šířka menu; podle ní se drží uvnitř okna.
const MENU_WIDTH: f32 = 260.0;
/// Výška jedné položky (odhad pro umístění u spodního okraje).
const ITEM_HEIGHT: f32 = 26.0;

/// Otevřené menu: kde je a co bylo pod kurzorem.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditorMenu {
    pub at: Point,
    pub link: Option<Link>,
    pub task: bool,
    pub table: bool,
    pub selection: bool,
    /// Nadpis nebo položka u kurzoru jde sbalit (`Some(false)`) nebo je sbalená (`Some(true)`).
    pub fold: Option<bool>,
    /// Neznámé slovo pod kurzorem: řádek, bajty, slovo a návrhy.
    pub spelling: Option<(usize, std::ops::Range<usize>, String, Vec<String>)>,
}

/// Položka menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuAction {
    Cut,
    Copy,
    Paste,
    PastePlain,
    SelectAll,
    Format(Wrap),
    OpenLink,
    OpenLinkNewTab,
    CopyLinkTarget,
    EditTask,
    ToggleTask,
    Table(TableAction),
    Fold,
}

/// Akce tabulky v menu (ostatní jsou v paletě).
const TABLE_ITEMS: [(TableOp, &str); 9] = [
    (TableOp::InsertRowAbove, "Přidat řádek nad"),
    (TableOp::InsertRowBelow, "Přidat řádek pod"),
    (TableOp::DeleteRow, "Smazat řádek"),
    (TableOp::InsertColumnLeft, "Přidat sloupec vlevo"),
    (TableOp::InsertColumnRight, "Přidat sloupec vpravo"),
    (TableOp::DeleteColumn, "Smazat sloupec"),
    (TableOp::Align(Align::Left), "Zarovnat sloupec vlevo"),
    (TableOp::Align(Align::Center), "Zarovnat sloupec na střed"),
    (TableOp::Align(Align::Right), "Zarovnat sloupec vpravo"),
];

/// Cíl odkazu, jak ho uživatel zná: URL, nebo `poznámka#nadpis`.
fn link_target(link: &Link) -> String {
    let mut target = link.target.clone();
    if let Some(heading) = &link.heading {
        target.push('#');
        target.push_str(heading);
    }
    if let Some(block) = &link.block {
        target.push_str("#^");
        target.push_str(block);
    }
    target
}

impl Samar {
    /// Otevře menu podle žádosti editoru.
    pub(super) fn open_editor_menu(&mut self, request: ContextRequest) {
        let line = self.editor.cursor_line();
        let task = samar_md::task_status_at(&self.editor.line_text(line)).is_some();
        self.preview = None;
        self.close_completion();
        self.editor_menu = Some(EditorMenu {
            at: request.window,
            link: request.link,
            task,
            table: self.editor.in_table(),
            selection: self.editor.editor().selected_text().is_some(),
            fold: self
                .module_on(super::modules::FOLDING)
                .then(|| self.editor.fold_state_at_cursor())
                .flatten(),
            spelling: self
                .module_on(super::modules::SPELLCHECK)
                .then(|| self.editor.misspelling_at_cursor())
                .flatten(),
        });
    }

    pub(super) fn editor_menu_action(&mut self, action: MenuAction) -> Task<Message> {
        let Some(menu) = self.editor_menu.take() else {
            return Task::none();
        };
        self.editor.request_focus();
        let message = match action {
            MenuAction::Cut => return self.bar_action(BarAction::Cut),
            MenuAction::Copy => return self.bar_action(BarAction::Copy),
            MenuAction::Paste => return self.bar_action(BarAction::Paste),
            MenuAction::PastePlain => {
                return iced::clipboard::read().map(|contents| match contents {
                    Some(contents) => Message::Editor(Action::Insert(contents)),
                    None => Message::Noop,
                });
            }
            MenuAction::SelectAll => Message::Editor(Action::SelectAll),
            MenuAction::Format(wrap) => Message::Format(FormatAction::Wrap(wrap)),
            MenuAction::OpenLink | MenuAction::OpenLinkNewTab => {
                if let Some(link) = menu.link {
                    self.follow_link(LinkRequest {
                        link,
                        new_tab: action == MenuAction::OpenLinkNewTab,
                        source: String::new(),
                    });
                }
                return Task::none();
            }
            MenuAction::CopyLinkTarget => {
                return match &menu.link {
                    Some(link) => iced::clipboard::write(link_target(link)),
                    None => Task::none(),
                };
            }
            MenuAction::EditTask => Message::TaskCommand(TaskCommand::Dialog),
            MenuAction::ToggleTask => Message::TaskCommand(TaskCommand::Toggle),
            MenuAction::Table(table) => Message::Table(table),
            MenuAction::Fold => Message::Editor(Action::FoldAtCursor),
        };
        self.update(message)
    }

    /// Položka menu; `enabled = false` ji ukáže šedě a bez akce.
    fn menu_entry<'a>(
        &self,
        label: &'a str,
        action: MenuAction,
        enabled: bool,
    ) -> Element<'a, Message> {
        self.menu_item(label, enabled.then_some(Message::EditorMenu(action)))
    }

    /// Položka plovoucího menu; bez zprávy je zašedlá a nejde zvolit.
    /// Položka nabídky, která maže: barva `error` (UX-16).
    pub(crate) fn danger_menu_item<'a>(
        &self,
        label: impl text::IntoFragment<'a>,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let mut entry = button(
            text(label)
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .style(move |_, status| {
            let mut style = style::flat_button(&theme, false, status);
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                style.background = Some(style::color(theme.colors.selection).into());
            }
            style.text_color = style::color(theme.colors.error);
            style
        });
        if let Some(message) = message {
            entry = entry.on_press(message);
        }
        entry.into()
    }

    pub(crate) fn menu_item<'a>(
        &self,
        label: impl text::IntoFragment<'a>,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        let enabled = message.is_some();
        let theme = self.theme.clone();
        let entry = button(
            text(label)
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .style(move |_, status| {
            let mut style = style::flat_button(&theme, false, status);
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                style.background = Some(style::color(theme.colors.selection).into());
            }
            if !enabled {
                style.text_color = style::color(theme.colors.muted);
            }
            style
        });
        match message {
            Some(message) => entry.on_press(message).into(),
            None => entry.into(),
        }
    }

    pub(crate) fn menu_rule(&self) -> Element<'_, Message> {
        let border = style::color(self.theme.colors.border);
        rule::horizontal(1)
            .style(move |_| rule::Style {
                color: border,
                radius: 0.0.into(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            })
            .into()
    }

    /// Vrstva s menu přes celé okno.
    pub(crate) fn editor_menu_view<'a>(&'a self, menu: &'a EditorMenu) -> Element<'a, Message> {
        let editable = self.editor.is_editable();
        let mut items = column![];
        let mut count = 0;
        if let Some((line, range, word, suggestions)) = &menu.spelling
            && editable
        {
            if suggestions.is_empty() {
                items = items.push(self.menu_item("Žádné návrhy", None));
                count += 1;
            }
            for suggestion in suggestions {
                items = items.push(self.menu_item(
                    suggestion.as_str(),
                    Some(Message::SpellFix(*line, range.clone(), suggestion.clone())),
                ));
                count += 1;
            }
            items = items
                .push(self.menu_item(
                    format!("Přidat „{word}“ do slovníku"),
                    Some(Message::LearnWord(word.clone())),
                ))
                .push(self.menu_rule());
            count += 1;
        }
        let mut items = items.extend([
            self.menu_entry("Vyjmout", MenuAction::Cut, editable && menu.selection),
            self.menu_entry("Kopírovat", MenuAction::Copy, menu.selection),
            self.menu_entry("Vložit", MenuAction::Paste, editable),
            self.menu_entry("Vložit jako prostý text", MenuAction::PastePlain, editable),
            self.menu_entry("Vybrat vše", MenuAction::SelectAll, true),
        ]);
        count += 5;
        // Se zapnutou lištou u výběru by tu formátování bylo podruhé.
        if editable && !self.formats_at_selection() {
            items = items.push(self.menu_rule());
            for (label, wrap) in [
                ("Tučně", Wrap::Bold),
                ("Kurzíva", Wrap::Italic),
                ("Zvýraznění", Wrap::Highlight),
                ("Kód", Wrap::Code),
                ("Odkaz [[ ]]", Wrap::Link),
            ] {
                items = items.push(self.menu_entry(label, MenuAction::Format(wrap), true));
            }
            count += 5;
        }
        if let Some(link) = &menu.link {
            items = items.push(self.menu_rule());
            let internal = !link.target.contains("://");
            items = items
                .push(self.menu_entry("Otevřít odkaz", MenuAction::OpenLink, true))
                .push(self.menu_entry("Otevřít v novém tabu", MenuAction::OpenLinkNewTab, internal))
                .push(self.menu_entry("Kopírovat cíl odkazu", MenuAction::CopyLinkTarget, true));
            count += 3;
        }
        if menu.task && editable {
            items = items
                .push(self.menu_rule())
                .push(self.menu_entry("Upravit úkol…", MenuAction::EditTask, true))
                .push(self.menu_entry("Přepnout stav úkolu", MenuAction::ToggleTask, true));
            count += 2;
        }
        if let Some(folded) = menu.fold {
            let label = if folded {
                "Rozbalit"
            } else {
                "Sbalit nadpis nebo položku"
            };
            items =
                items
                    .push(self.menu_rule())
                    .push(self.menu_entry(label, MenuAction::Fold, true));
            count += 1;
        }
        if menu.table && editable {
            items = items.push(self.menu_rule());
            for (op, label) in TABLE_ITEMS {
                items = items.push(self.menu_entry(
                    label,
                    MenuAction::Table(TableAction::Op(op)),
                    true,
                ));
            }
            count += TABLE_ITEMS.len();
        }

        self.floating_menu(items, count, menu.at, Message::CloseEditorMenu)
    }

    /// Plovoucí menu u bodu `at` (v okně) nad celým oknem; klik mimo pošle `close`.
    pub(crate) fn floating_menu<'a>(
        &'a self,
        items: iced::widget::Column<'a, Message>,
        count: usize,
        at: Point,
        close: Message,
    ) -> Element<'a, Message> {
        let window = self.mobile.window;
        let height = (count as f32 * ITEM_HEIGHT + 16.0).min(window.height - 16.0);
        let x = at.x.min(window.width - MENU_WIDTH - 8.0).max(0.0);
        let y = at.y.min(window.height - height - 8.0).max(0.0);
        let theme = self.theme.clone();
        let base = self.theme();
        let panel = container(
            scrollable(items.width(Length::Fill))
                .style(move |_, status| style::scroll(&theme, &base, status)),
        )
        .padding(4)
        .width(Length::Fixed(MENU_WIDTH))
        .max_height(height)
        .style(|_| {
            let mut style = style::panel(&self.theme);
            style.background = Some(style::color(self.theme.colors.bg).into());
            style.shadow = iced::Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.6),
                offset: iced::Vector::new(0.0, 3.0),
                blur_radius: 10.0,
            };
            style.border = iced::Border {
                color: style::color(self.theme.colors.border),
                width: 1.0,
                radius: 6.0.into(),
            };
            style
        });
        mouse_area(
            container(column![panel, Space::new().height(Length::Fill)])
                .padding(Padding {
                    top: y,
                    left: x,
                    ..Padding::ZERO
                })
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(close.clone())
        .on_right_press(close)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn with_note(text: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("a.md", text), ("b.md", "B")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        (dir, app)
    }

    fn request(app: &mut Samar, link: Option<Link>) {
        app.open_editor_menu(ContextRequest {
            window: Point::new(100.0, 100.0),
            link,
        });
    }

    #[test]
    fn the_menu_knows_tasks_tables_and_selection() {
        let (_dir, mut app) = with_note("- [ ] úkol");
        request(&mut app, None);
        let menu = app.editor_menu.clone();
        assert!(
            menu.as_ref()
                .is_some_and(|m| m.task && !m.table && !m.selection)
        );
        let _ = app.update(Message::EditorMenu(MenuAction::ToggleTask));
        assert!(app.editor.editor().text().starts_with("- [x] úkol"));
        assert!(app.editor_menu.is_none());

        let (_dir, mut app) = with_note("| a | b |\n| --- | --- |\n| 1 | 2 |");
        let _ = app.update(Message::Editor(Action::SelectAll));
        request(&mut app, None);
        assert!(
            app.editor_menu
                .as_ref()
                .is_some_and(|m| m.table && m.selection)
        );
    }

    #[test]
    fn format_and_table_entries_edit_the_note() {
        let (_dir, mut app) = with_note("slovo");
        let _ = app.update(Message::Editor(Action::SelectAll));
        request(&mut app, None);
        let _ = app.update(Message::EditorMenu(MenuAction::Format(Wrap::Bold)));
        assert_eq!(app.editor.editor().text(), "**slovo**");

        let (_dir, mut app) = with_note("| a | b |\n| --- | --- |\n| 1 | 2 |");
        request(&mut app, None);
        let _ = app.update(Message::EditorMenu(MenuAction::Table(TableAction::Op(
            TableOp::DeleteColumn,
        ))));
        assert!(!app.editor.editor().text().contains('a'));
    }

    #[test]
    fn formatting_is_in_the_menu_only_without_the_selection_toolbar() {
        use crate::app::modules::ModuleToggle;
        let (_dir, mut app) = with_note("slovo");
        let bold = |app: &mut Samar| {
            request(app, None);
            iced_test::Simulator::new(app.view()).find("Tučně").is_ok()
        };
        assert!(app.formats_at_selection());
        assert!(!bold(&mut app));
        let _ = app.update(Message::ToggleModule(ModuleToggle {
            id: crate::app::modules::SELECTION_TOOLBAR,
            enable: false,
        }));
        assert!(bold(&mut app));
    }

    #[test]
    fn the_link_entries_open_the_link() {
        let text = "# Nadpis\n\n[[#Nadpis]]";
        let (_dir, mut app) = with_note(text);
        let link = samar_md::parse(text).links.into_iter().next();
        assert_eq!(link.as_ref().map(link_target).as_deref(), Some("#Nadpis"));
        let _ = app.update(Message::Editor(Action::Move(
            crate::editor_view::Motion::DocEnd,
            false,
        )));
        assert_eq!(app.editor.cursor_line(), 2);
        request(&mut app, link);
        let _ = app.update(Message::EditorMenu(MenuAction::OpenLink));
        assert_eq!(app.editor.cursor_line(), 0);
    }

    #[test]
    fn escape_and_a_click_outside_close_the_menu() {
        let (_dir, mut app) = with_note("text");
        request(&mut app, None);
        let _ = app.update(Message::CloseEditorMenu);
        assert!(app.editor_menu.is_none());
        request(&mut app, None);
        let _ = app.update(Message::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            modifiers: iced::keyboard::Modifiers::empty(),
            handled: false,
        });
        assert!(app.editor_menu.is_none());
    }

    #[test]
    fn a_right_click_in_the_editor_asks_for_the_menu() {
        let (_dir, mut app) = with_note("text");
        let _ = app.update(Message::Editor(Action::ContextMenu {
            point: Point::new(5.0, 5.0),
            window: Point::new(300.0, 200.0),
        }));
        assert_eq!(
            app.editor_menu.as_ref().map(|m| m.at),
            Some(Point::new(300.0, 200.0))
        );
    }
}
