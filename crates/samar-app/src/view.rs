//! Vykreslení: levý panel (vault, poznámky), editor se stavovým řádkem a pravý panel.

use iced::widget::{
    Space, button, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Background, Color, Element, Length};
use samar_core::TreeEntry;

use crate::app::focus_ring::prompt_stop_id;
use crate::app::notice::{StatusItem, Yields};
use crate::app::sidebar::{ellipsize, text_width};
use crate::app::vaults::Face;
use crate::app::{
    Area, IndexStatus, MenuItem, Message, Prompt, PromptEnter, Samar, keys, plural, tree,
};
use crate::editor_view;
use crate::editor_view::EditorState;
use crate::icons::{self, Icon};
use crate::style;
use crate::tabs::Tabs;
use crate::workspace::{Problem, SplitDirection};

/// Tlačítko dotazu: popisek, bublina a zpráva.
pub(crate) type PromptButton<'a> = (&'a str, &'static str, Message);

/// „Zrušit“ v dotazech.
pub(crate) const CANCEL: PromptButton<'static> = (
    "Zrušit",
    "Zavřít dotaz, nic se nestane (Esc)",
    Message::PromptCancel,
);

/// Bezpečné tlačítko dotazu na čekající mazání při synchronizaci: neruší nic, jen odkládá.
const LATER: PromptButton<'static> = (
    "Teď ne",
    "Zavřít dotaz; nic se nezmění a dotaz zůstane ve stavovém řádku (Esc)",
    Message::PromptCancel,
);

/// Cesta pro zobrazení: domovská složka jako `~`.
pub(crate) fn tilde(path: &std::path::Path) -> String {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
    match home.and_then(|home| path.strip_prefix(home).ok().map(std::path::Path::to_owned)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// Název tabu: pohled aplikace svým názvem, poznámka bez složky a bez `.md`.
pub(crate) fn tab_name(path: &str) -> &str {
    if path.is_empty() {
        "Domů"
    } else if path == crate::workspace::TASKS_VIEW {
        "Úkoly"
    } else if path == crate::workspace::GRAPH_VIEW {
        "Graf"
    } else if path == crate::workspace::AGENT_VIEW {
        "Agent"
    } else if path == crate::workspace::MEDIA_VIEW {
        "Média"
    } else if path == crate::workspace::DELETED_VIEW {
        "Koš"
    } else {
        let name = path.rsplit('/').next().unwrap_or(path);
        // `.md` se neukazuje ani u kresby Excalidraw; ostatní dokumenty mají příponu.
        name.strip_suffix(".md").unwrap_or(name)
    }
}

/// Nejvíc místa pro název v tabu: celý tab s křížkem a okraji pak má asi 240 bodů.
const TAB_NAME: f32 = 205.0;

/// Identifikátor lišty tabů aktivní skupiny (odrolování k aktivnímu tabu, UX-31).
pub(crate) fn tab_bar_id() -> iced::widget::Id {
    iced::widget::Id::new("tab-bar")
}
impl Samar {
    pub(crate) fn area_view(&self, area: Area) -> Element<'_, Message> {
        match area {
            Area::LeftPanel => {
                crate::pointer::right_press(self.left_panel(), Message::MenuPointer).into()
            }
            Area::Editor => self.editor_area(),
            Area::RightPanel => self.right_panel(),
        }
    }

    pub(crate) fn label<'a>(
        &self,
        message: impl text::IntoFragment<'a>,
        color: samar_theme::Rgba,
    ) -> Element<'a, Message> {
        text(message)
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .color(style::color(color))
            .into()
    }

    /// Tlačítko jako text; `active` ho zvýrazní.
    pub(crate) fn link<'a>(
        &self,
        label: String,
        active: bool,
        message: Message,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        button(
            text(label)
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([2, 0])
        .width(Length::Fill)
        .on_press(message)
        .style(move |_, status| style::flat_button(&theme, active, status))
        .into()
    }

    /// Uvítací obrazovka bez otevřeného vaultu.
    pub(crate) fn welcome_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let logo = iced::widget::canvas(crate::logo::Logo { animate: true })
            .width(96)
            .height(96);
        let mut body = column![
            logo,
            text("Vítej v Samaru")
                .font(self.ui_font.font)
                .size(size * 1.8)
                .color(style::color(colors.accent)),
            self.label(
                "Poznámky jsou obyčejné soubory .md ve složce, které Samar říká vault. \
                 Založ si nový, otevři složku, kterou už máš (třeba vault z Obsidianu), \
                 nebo si prohlédni ukázku.",
                colors.fg,
            ),
        ]
        .spacing(12)
        .max_width(560);

        for (index, (title, hint, message)) in self.welcome_actions().into_iter().enumerate() {
            let selected = index == self.welcome_selected;
            body = body.push(self.welcome_action(
                format!("{}  {title}", index + 1),
                hint,
                message,
                selected,
            ));
        }
        body = body.push(self.label(
            "Šipky nebo Tab vyberou akci, Enter ji spustí, číslo ji spustí rovnou.",
            colors.muted,
        ));

        let lists = [
            ("Vaulty z Obsidianu", &self.obsidian_vaults[..]),
            ("Nedávné", self.recent.paths()),
        ];
        for (title, paths) in lists {
            if paths.is_empty() {
                continue;
            }
            body = body.push(Space::new().height(4));
            body = body.push(self.label(title, colors.muted));
            for path in paths {
                body = body.push(self.link(tilde(path), false, Message::OpenVault(path.clone())));
            }
        }

        let theme = self.theme.clone();
        let base = self.theme();
        scrollable(
            container(body)
                .padding(32)
                .width(Length::Fill)
                .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_, status| style::scroll(&theme, &base, status))
        .into()
    }

    /// Akce uvítací obrazovky (název, vysvětlivka, zpráva) v pořadí, v jakém se ukazují
    /// a vybírají klávesnicí (UX-02).
    pub(crate) fn welcome_actions(&self) -> Vec<(&'static str, String, Message)> {
        let mut actions = Vec::new();
        if let Some(path) = samar_core::onboarding::default_vault_path() {
            actions.push((
                "Vytvořit nový vault",
                format!("Založí složku {} s uvítací poznámkou.", tilde(&path)),
                Message::CreateVault(path),
            ));
        }
        actions.push((
            "Vytvořit vault jinde…",
            "Vyber prázdnou složku, Samar do ní přidá uvítací poznámku.".into(),
            Message::PickNewVault,
        ));
        actions.push((
            "Otevřít existující složku…",
            "Složka s poznámkami .md, například vault z Obsidianu.".into(),
            Message::PickVault,
        ));
        if let Some(path) = samar_core::onboarding::sample_vault_path() {
            actions.push((
                "Prohlédnout ukázkový vault",
                format!(
                    "Ukázky všech podporovaných syntaxí, rozbalí se do {}.",
                    tilde(&path)
                ),
                Message::OpenSampleVault,
            ));
        }
        actions
    }

    /// Velké tlačítko uvítací obrazovky: název a vysvětlivka; vybrané (`primary`) má zelený
    /// rámeček.
    fn welcome_action<'a>(
        &self,
        title: String,
        hint: String,
        message: Message,
        primary: bool,
    ) -> Element<'a, Message> {
        let colors = self.theme.colors.clone();
        let content = column![
            text(title)
                .font(self.ui_font.font)
                .size(self.theme.font.size * 1.1),
            text(hint)
                .font(self.ui_font.font)
                .size(self.theme.font.size * 0.9)
                .color(style::color(colors.muted)),
        ]
        .spacing(2);
        button(content)
            .padding([10, 14])
            .width(Length::Fill)
            .on_press(message)
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let edge = if primary || hovered {
                    colors.accent
                } else {
                    colors.border
                };
                button::Style {
                    background: None,
                    text_color: style::color(if hovered { colors.accent } else { colors.fg }),
                    border: iced::Border {
                        color: style::color(edge),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    shadow: iced::Shadow::default(),
                    snap: true,
                }
            })
            .into()
    }

    /// Jeden řádek stromu: odsazení, šipka rozbalení, ikona, název v barvě položky a u složky
    /// počet poznámek. Aktivní poznámka má podbarvení, které se prolne (ADR 0057).
    pub(crate) fn tree_row(&self, entry: &TreeEntry, active: bool) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let workspace = self.workspace.as_ref();
        let styled = workspace.and_then(|ws| ws.style().rgb(&entry.path));
        let color = crate::app::sidebar::row_color(&self.theme, active, styled);
        let muted = style::color(colors.muted);
        let expanded = workspace.is_some_and(|ws| ws.is_expanded(&entry.path));
        // Soubor šipku nemá a jeho ikona je na jejím místě, na úrovni sousedních složek.
        let chevron = entry.is_dir.then(|| {
            icons::decor(
                if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                muted,
                (size * 0.9).round(),
            )
        });
        let icon: Option<Element<'_, Message>> =
            match workspace.and_then(|ws| ws.style().icon(&entry.path)) {
                Some(icon) => Some(text(icon.to_owned()).size(size).into()),
                None if entry.is_dir => None,
                None => Some(icons::decor(
                    if entry.name.ends_with(".md") || !entry.name.contains('.') {
                        Icon::Note
                    } else {
                        Icon::File
                    },
                    muted,
                    size.round(),
                )),
            };
        let count = entry
            .is_dir
            .then(|| workspace.map_or(0, |ws| ws.note_count(&entry.path)))
            .filter(|count| *count > 0)
            .map(|count| {
                text(count.to_string())
                    .font(self.ui_font.font)
                    .size(size - 2.0)
                    .color(muted)
            });
        let dropping = self
            .drag
            .as_ref()
            .is_some_and(|source| source != &entry.path)
            && self.hover.as_deref() == Some(entry.path.as_str());
        // Cíl otevřené kontextové nabídky je podbarvený (UX-16), řádek s fokusem klávesnice
        // orámovaný (UX-04).
        let marked = dropping || self.menu.as_deref() == Some(entry.path.as_str());
        let focused =
            self.tree_has_focus() && self.tree_cursor.as_deref() == Some(entry.path.as_str());
        let accent = style::color(colors.accent);

        // Odsazení drží mezeru řádku (6) i bez šipky.
        let content = row![Space::new().width(Length::Fixed(14.0 * entry.depth as f32))]
            .push(chevron)
            .push(icon)
            .push(
                text(entry.name.clone())
                    .font(self.ui_font.font)
                    .size(size)
                    .color(color)
                    .width(Length::Fill),
            )
            .push(count)
            .spacing(6)
            .align_y(iced::Alignment::Center);
        let lit = crate::motion::Highlight::new(
            container(content).padding([2, 5]).width(Length::Fill),
            active || marked,
            self.highlight_style(style::RADIUS_ROW),
            self.look.short(),
            self.look.epoch,
        );
        // Podbarvení je o bod menší než řádek, aby rámeček nezakrylo ani u otevřené poznámky.
        let framed = container(lit)
            .padding(1)
            .width(Length::Fill)
            .style(move |_| {
                let mut style = container::Style::default();
                if focused {
                    style.border = iced::Border {
                        color: accent,
                        width: 1.0,
                        radius: style::RADIUS_ROW.into(),
                    };
                }
                style
            });
        let area = mouse_area(framed)
            .on_press(Message::DragStart(entry.path.clone()))
            .on_enter(Message::HoverEnter(entry.path.clone()))
            .on_exit(Message::HoverLeave(entry.path.clone()))
            .on_right_press(Message::ContextMenu(entry.path.clone()))
            .on_middle_press(Message::OpenInNewTab(entry.path.clone()));
        let area = if entry.is_dir {
            area
        } else {
            area.on_double_click(Message::TreeEdit(entry.path.clone()))
        };
        // Celá cesta v bublině: název ve stromu je bez složky a u dlouhých se zalomí (ADR 0056).
        self.with_bubble(area, entry.path.clone(), None)
    }

    /// Editor omezený na šířku řádku z `[editor] line-width`, vycentrovaný v panelu. Hvězdy
    /// tématu UFO jsou jen po stranách sloupce textu.
    fn readable<'a>(&self, editor: Element<'a, Message>) -> Element<'a, Message> {
        match self.line_width {
            Some(width) => self.with_stars(
                container(container(editor).max_width(width))
                    .center_x(Length::Fill)
                    .height(Length::Fill)
                    .into(),
                crate::scenery::Clear::Center(width),
            ),
            None => editor,
        }
    }

    /// Kontextové menu stromu, plovoucí u místa pravého kliku.
    pub(crate) fn tree_menu_view(&self, path: &str) -> Element<'_, Message> {
        let is_dir = path.is_empty()
            || self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.rows().iter().any(|r| r.path == path && r.is_dir));
        // Skupiny oddělené čarou; smazání je samo na konci a barvou chyby (UX-16).
        let mut groups: Vec<Vec<MenuItem>> = match (path.is_empty(), is_dir) {
            (true, _) => vec![vec![MenuItem::NewNote, MenuItem::NewFolder]],
            (false, true) => vec![
                vec![MenuItem::FolderNote],
                vec![MenuItem::NewNote, MenuItem::NewFolder],
                vec![MenuItem::Rename, MenuItem::MoveTo, MenuItem::Style],
                vec![MenuItem::CopyPath],
            ],
            (false, false) => vec![
                vec![MenuItem::OpenInNewTab, MenuItem::ToggleBookmark],
                vec![MenuItem::NewNote, MenuItem::NewFolder],
                vec![
                    MenuItem::Duplicate,
                    MenuItem::Rename,
                    MenuItem::MoveTo,
                    MenuItem::Style,
                ],
                vec![MenuItem::CopyPath],
            ],
        };
        if crate::system::HAS_FILE_MANAGER
            && let Some(last) = groups.last_mut()
        {
            last.push(MenuItem::ShowInFileManager);
        }
        if !path.is_empty() {
            groups.push(vec![MenuItem::Trash]);
        }
        let mut menu = column![];
        let mut rows = 0;
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                let border = style::color(self.theme.colors.border);
                menu = menu.push(
                    container(Space::new().height(1))
                        .width(Length::Fill)
                        .padding([0, 6])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(border)),
                            ..container::Style::default()
                        }),
                );
            }
            for item in group {
                rows += 1;
                let message = Some(Message::MenuPick(*item, path.to_owned()));
                let label = match item {
                    MenuItem::Rename => format!("{} (F2)", item.label()),
                    MenuItem::Trash if self.deletes_directly() => {
                        "Smazat natrvalo (Delete)".to_owned()
                    }
                    MenuItem::Trash => format!("{} (Delete)", item.label()),
                    MenuItem::ToggleBookmark => {
                        crate::app::palette::bookmark_label(self.note_bookmarked(Some(path)))
                            .to_owned()
                    }
                    _ => item.label().to_owned(),
                };
                menu = menu.push(if *item == MenuItem::Trash {
                    self.danger_menu_item(label, message)
                } else {
                    self.menu_item(label, message)
                });
            }
        }
        self.floating_menu(menu, rows, self.menu_at, Message::CloseMenu)
    }

    /// Dialog uprostřed okna: název, potvrzení smazání, nebo výběr ikony a barvy.
    pub(crate) fn prompt_view<'a>(&'a self, prompt: &'a Prompt) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let mut body = column![].spacing(8);
        match prompt {
            Prompt::NewNote { .. }
            | Prompt::NewFolder { .. }
            | Prompt::Rename { .. }
            | Prompt::Extract { .. } => {
                // Titulek říká, kam položka vznikne a co se přejmenovává (UX-16, UX-18).
                let folder = |parent: &str| {
                    if parent.is_empty() {
                        "kořen vaultu".to_owned()
                    } else {
                        format!("složka {parent}")
                    }
                };
                let title = match prompt {
                    Prompt::NewNote { parent } => format!("Nová poznámka ({})", folder(parent)),
                    Prompt::NewFolder { parent } => format!("Nová složka ({})", folder(parent)),
                    Prompt::Extract { folder: parent } => {
                        format!("Nová poznámka z výběru ({})", folder(parent))
                    }
                    Prompt::Rename { path } => format!("Přejmenovat „{path}“"),
                    _ => String::new(),
                };
                body = body.push(self.label(title, colors.fg));
                body = body.push(
                    text_input("Název", &self.prompt_input)
                        .style(style::input(&self.theme))
                        .id(tree::prompt_id())
                        .font(self.ui_font.font)
                        .size(size)
                        .on_input(Message::PromptInput)
                        .on_submit(Message::PromptSubmit),
                );
                let (verb, tip) = match prompt {
                    Prompt::Rename { .. } => ("Přejmenovat", "Přejmenovat na zadaný název"),
                    Prompt::NewFolder { .. } => ("Vytvořit", "Založit složku se zadaným názvem"),
                    _ => ("Vytvořit", "Založit poznámku se zadaným názvem"),
                };
                body = body.push(self.prompt_buttons([(verb, tip, Message::PromptSubmit), CANCEL]));
            }
            Prompt::ConfirmClose => {
                body = body.push(self.label(
                    "Poznámku nejde uložit (konflikt s diskem nebo chyba zápisu).",
                    colors.warning,
                ));
                body = body.push(self.label(
                    "Neuložený text je v záchranné kopii v .samar/rescue/ a po dalším \
                     spuštění ho Samar nabídne k obnově.",
                    colors.fg,
                ));
                body = body.push(self.prompt_buttons([
                    (
                        "Zpět k poznámce",
                        "Nechat aplikaci otevřenou",
                        Message::PromptCancel,
                    ),
                    (
                        "Zavřít",
                        "Zavřít aplikaci; neuložený text zůstane v záchranné kopii",
                        Message::PromptSubmit,
                    ),
                ]));
            }
            Prompt::Rescue { path, more } => {
                body = body.push(self.label("Obnovit neuložený text?", colors.fg));
                let mut line =
                    format!("Při minulém ukončení zůstal neuložený text poznámky „{path}“.");
                if *more > 0 {
                    line.push_str(&format!(" Dalších záchranných kopií: {more}."));
                }
                body = body.push(self.label(line, colors.fg));
                body = body.push(self.prompt_buttons([
                    (
                        "Obnovit",
                        "Otevřít poznámku s neuloženým textem",
                        Message::PromptSubmit,
                    ),
                    (
                        "Zahodit (zůstane v historii)",
                        "Záchrannou kopii přesunout do historie verzí",
                        Message::RescueDiscard(path.clone()),
                    ),
                    (
                        "Později",
                        "Zeptat se znovu při dalším otevření vaultu (Esc)",
                        Message::PromptCancel,
                    ),
                ]));
            }
            Prompt::ConfirmSync {
                first,
                lines,
                deletes,
            } => {
                let title = if *first {
                    "Plán první synchronizace s tímto úložištěm"
                } else {
                    "Potvrdit mazání při synchronizaci"
                };
                body = body.push(self.label(title, colors.fg));
                body = self.sync_question_lines(body, *first, lines);
                let confirm = if deletes.is_empty() {
                    ("Synchronizovat", "Provést synchronizaci podle plánu")
                } else {
                    (
                        "Smazat a synchronizovat",
                        "Provést synchronizaci i s uvedeným mazáním",
                    )
                };
                let confirm = (confirm.0, confirm.1, Message::PromptSubmit);
                body = body.push(self.sync_question_buttons(confirm, *first, !deletes.is_empty()));
            }
            Prompt::ConfirmTasks {
                first,
                lines,
                deletes,
                side,
            } => {
                let title = if *first {
                    "Plán první synchronizace úkolů s tímto kalendářem"
                } else {
                    side.title()
                };
                body = body.push(self.label(title, colors.fg));
                body = self.sync_question_lines(body, *first, lines);
                let confirm = if deletes.is_empty() {
                    (
                        "Synchronizovat úkoly",
                        "Provést synchronizaci úkolů podle plánu",
                    )
                } else {
                    side.confirm()
                };
                let confirm = (confirm.0, confirm.1, Message::PromptSubmit);
                body = body.push(self.sync_question_buttons(confirm, *first, !deletes.is_empty()));
            }
            Prompt::ConfirmTrash { path, unlisted } => {
                if self.deletes_directly() {
                    body =
                        body.push(self.label(format!("Smazat „{path}“ natrvalo?"), colors.warning));
                    body = body.push(self.label(
                        "Položka zmizí natrvalo, bez koše a bez „Zpět“. Vrátit ji může jen \
                         server, pokud má vlastní koš.",
                        colors.warning,
                    ));
                } else {
                    body = body.push(self.label(format!("Přesunout „{path}“ do koše?"), colors.fg));
                }
                if *unlisted > 0 {
                    body = body.push(self.label(
                        format!(
                            "Složka obsahuje i soubory, které strom neukazuje ({unlisted}); \
                             smažou se s ní."
                        ),
                        colors.warning,
                    ));
                }
                let (verb, tip) = if self.deletes_directly() {
                    ("Smazat natrvalo", "Smazat položku bez koše")
                } else {
                    (
                        "Přesunout do koše",
                        "Přesunout položku do koše, odkud jde vrátit",
                    )
                };
                body =
                    body.push(self.confirm_buttons(
                        (verb, tip, Message::PromptSubmit),
                        self.deletes_directly(),
                    ));
            }
            Prompt::ConfirmModuleOff {
                name, dependents, ..
            } => {
                body = body.push(self.label(format!("Vypnout modul „{name}“?"), colors.fg));
                body = body.push(self.label(
                    format!(
                        "Závisí na něm a vypnou se s ním: {}.",
                        dependents.join(", ")
                    ),
                    colors.warning,
                ));
                body = body.push(self.prompt_buttons([
                    (
                        "Vypnout",
                        "Vypnout modul i ty, které na něm závisí",
                        Message::PromptSubmit,
                    ),
                    CANCEL,
                ]));
            }
            Prompt::PlainPassword { locked: true, .. } => {
                body = body.push(self.label("Systémová klíčenka je zamčená", colors.heading));
                body = body.push(self.label(
                    "Heslo se do ní uloží, až ji odemkneš. Jinak ho jde uložit jen čitelně do \
                     souboru sync.toml ve složce s nastavením aplikace (ne do vaultu); přečte ho \
                     každý, kdo se k souboru dostane.",
                    colors.fg,
                ));
                body = body.push(self.label(crate::secrets::UNLOCK_HINT, colors.muted));
                body = body.push(self.prompt_buttons([
                    (
                        "Zkusit znovu",
                        "Odemknout klíčenku a uložit heslo do ní",
                        Message::PromptRetry,
                    ),
                    (
                        "Uložit čitelně do souboru",
                        "Uložit připojení i s čitelným heslem do sync.toml",
                        Message::PromptSubmit,
                    ),
                    (
                        "Neukládat",
                        "Vrátit se k formuláři; nic se neuloží (Esc)",
                        Message::PromptCancel,
                    ),
                ]));
            }
            Prompt::PlainPassword { .. } => {
                body = body.push(self.label("Uložit heslo čitelně do souboru?", colors.heading));
                body = body.push(self.label(
                    "Systémová klíčenka není dostupná. Heslo jde uložit jen čitelně do souboru \
                     sync.toml ve složce s nastavením aplikace (ne do vaultu); přečte ho každý, \
                     kdo se k souboru dostane. Až klíčenka bude dostupná, heslo se do ní přesune.",
                    colors.warning,
                ));
                body = body.push(self.prompt_buttons([
                    (
                        "Neukládat",
                        "Vrátit se k formuláři; nic se neuloží",
                        Message::PromptCancel,
                    ),
                    (
                        "Uložit čitelně",
                        "Uložit připojení i s čitelným heslem do sync.toml",
                        Message::PromptSubmit,
                    ),
                ]));
            }
            Prompt::PlainOption { key, locked: true } => {
                body = body.push(self.label("Systémová klíčenka je zamčená", colors.heading));
                body = body.push(self.label(
                    format!(
                        "Hodnota volby „{}“ se do ní uloží, až ji odemkneš. Jinak ji jde uložit jen \
                         čitelně do souboru config.toml ve složce s nastavením aplikace (ne do \
                         vaultu); přečte ji každý, kdo se k souboru dostane.",
                        self.option_label(key)
                    ),
                    colors.fg,
                ));
                body = body.push(self.label(crate::secrets::UNLOCK_HINT, colors.muted));
                body = body.push(self.prompt_buttons([
                    (
                        "Zkusit znovu",
                        "Odemknout klíčenku a uložit hodnotu do ní",
                        Message::PromptRetry,
                    ),
                    (
                        "Uložit čitelně do souboru",
                        "Uložit hodnotu čitelně do globálního config.toml",
                        Message::PromptSubmit,
                    ),
                    (
                        "Neukládat",
                        "Zahodit napsanou hodnotu; nic se neuloží (Esc)",
                        Message::PromptCancel,
                    ),
                ]));
            }
            Prompt::PlainOption { key, .. } => {
                let label = self.option_label(key);
                body = body.push(self.label(
                    format!("Uložit „{label}“ čitelně do souboru?"),
                    colors.heading,
                ));
                body = body.push(self.label(
                    "Systémová klíčenka není dostupná. Hodnotu jde uložit jen čitelně do souboru \
                     config.toml ve složce s nastavením aplikace (ne do vaultu); přečte ji každý, \
                     kdo se k souboru dostane.",
                    colors.warning,
                ));
                body = body.push(self.prompt_buttons([
                    (
                        "Neukládat",
                        "Zahodit napsanou hodnotu; nic se neuloží",
                        Message::PromptCancel,
                    ),
                    (
                        "Uložit čitelně",
                        "Uložit hodnotu čitelně do globálního config.toml",
                        Message::PromptSubmit,
                    ),
                ]));
            }
            Prompt::ConfirmDeleteOption { key } => {
                let question = format!("{}?", crate::secrets::delete_label(key));
                body = body.push(self.label(question, colors.heading));
                body = body.push(self.label(
                    format!(
                        "Hodnota volby „{}“ se odebere ze systémové klíčenky i ze souboru \
                         config.toml. Vrátit ji nejde, jen zadat znovu.",
                        self.option_label(key)
                    ),
                    colors.fg,
                ));
                body = body.push(self.confirm_buttons(
                    (
                        "Smazat",
                        "Smazat uloženou hodnotu z klíčenky i ze souboru",
                        Message::PromptSubmit,
                    ),
                    true,
                ));
            }
            Prompt::ConfirmResetList { key } => {
                let (question, detail, confirm) = self.reset_list_question(key);
                body = body.push(self.label(question, colors.heading));
                body = body.push(self.label(detail, colors.fg));
                body = body.push(self.confirm_buttons(
                    (
                        confirm,
                        "Odebrat celý seznam z nastavení",
                        Message::PromptSubmit,
                    ),
                    true,
                ));
            }
            Prompt::ApproveExtension(request) => {
                let strong = |line: String, weight| {
                    let mut font = self.ui_font.font;
                    font.weight = weight;
                    text(line)
                        .font(font)
                        .size(self.theme.font.size)
                        .color(style::color(colors.heading))
                };
                body = body.push(strong(request.title(), iced::font::Weight::Bold));
                let mut grants = column![].spacing(3);
                for line in request.grants() {
                    grants = grants.push(strong(line, iced::font::Weight::Medium));
                }
                body = body.push(grants);
                for line in request.details() {
                    body = body.push(self.label(line, colors.muted));
                }
                body = body.push(self.approve_hash_link(request));
                body = body.push(self.label(request.warning(), colors.warning));
                body = body.push(self.confirm_buttons(
                    (
                        "Schválit",
                        "Zapsat nový otisk do společného nastavení",
                        Message::PromptSubmit,
                    ),
                    false,
                ));
            }
            Prompt::ConfirmPurge(what) => {
                let (question, detail, confirm) = what.question();
                body = body.push(self.label(question, colors.heading));
                body = body.push(self.label(detail.clone(), colors.warning));
                body = body.push(
                    self.confirm_buttons((confirm, "Smazat nevratně", Message::PromptSubmit), true),
                );
            }
            Prompt::UnsavedSettings { what, .. } => {
                let (title, detail) = what.question();
                body = body.push(self.label(title, colors.heading));
                body = body.push(self.label(detail, colors.muted));
                body = body.push(self.prompt_buttons([
                    ("Uložit", "Uložit změny a pokračovat", Message::PromptSubmit),
                    (
                        "Zahodit",
                        "Zahodit neuložené změny a pokračovat",
                        what.discard(),
                    ),
                    (
                        "Zpět k úpravám",
                        "Nechat údaje rozepsané (Esc)",
                        Message::PromptCancel,
                    ),
                ]));
            }
            Prompt::ConfirmForgetVault { .. }
            | Prompt::ConfirmDisconnect { .. }
            | Prompt::ConfirmDisconnectCalendar { .. } => {
                if let Some((question, detail, confirm)) = Self::vault_question(prompt) {
                    body = body.push(self.label(question, colors.fg));
                    body = body.push(self.label(detail, colors.muted));
                    // Odpojení maže uložené heslo, odebrání ze seznamu nic.
                    let deletes = matches!(
                        prompt,
                        Prompt::ConfirmDisconnect { .. } | Prompt::ConfirmDisconnectCalendar { .. }
                    );
                    body = body.push(
                        self.confirm_buttons((confirm, detail, Message::PromptSubmit), deletes),
                    );
                }
            }
            Prompt::VaultReplace(state) => body = body.push(self.vault_replace_view(state)),
            Prompt::ConfirmBulk { title, lines, .. } => {
                body = body.push(self.label(title.clone(), colors.fg));
                for line in lines {
                    body = body.push(self.label(line.clone(), colors.fg));
                }
                body = body.push(self.prompt_buttons([
                    ("Provést", "Provést uvedené změny", Message::PromptSubmit),
                    CANCEL,
                ]));
            }
            Prompt::Style { path } => {
                body = body.push(self.label("Ikona", colors.muted));
                let mut icons = row![].spacing(6);
                for icon in tree::ICONS {
                    icons = icons.push(self.choice(
                        (*icon).to_owned(),
                        style::color(colors.fg),
                        Message::SetIcon(path.clone(), Some((*icon).to_owned())),
                    ));
                }
                icons = icons.push(self.choice(
                    "×".into(),
                    style::color(colors.muted),
                    Message::SetIcon(path.clone(), None),
                ));
                body = body.push(icons.wrap());
                body = body.push(self.label("Barva", colors.muted));
                let mut swatches = row![].spacing(6);
                for (r, g, b) in tree::COLORS {
                    swatches = swatches.push(self.choice(
                        "■".into(),
                        Color::from_rgb8(*r, *g, *b),
                        Message::SetColor(path.clone(), Some(format!("#{r:02x}{g:02x}{b:02x}"))),
                    ));
                }
                swatches = swatches.push(self.choice(
                    "×".into(),
                    style::color(colors.muted),
                    Message::SetColor(path.clone(), None),
                ));
                body = body.push(swatches.wrap());
                body = body.push(self.prompt_buttons([(
                    "Hotovo",
                    "Zavřít výběr ikony a barvy",
                    Message::PromptCancel,
                )]));
            }
        }
        if let Some(error) = &self.prompt_error {
            body = body.push(self.label(error.clone(), colors.error));
        }
        // Dotaz nad Nastavením zakrývá jeho patičku, kde by hláška jinak byla.
        if let Some(notice) = self.notice.as_ref().filter(|_| self.settings.is_some()) {
            body = body.push(self.label(notice.clone(), colors.warning));
        }
        let width = (self.mobile.window.width - 32.0).clamp(240.0, 420.0);
        // Dotaz na neuložené údaje dobíhá i po zavření Nastavení, místo proto nemění.
        if self.settings.is_some() || matches!(prompt, Prompt::UnsavedSettings { .. }) {
            return self.modal_over_settings(body, width, Message::PromptCancel);
        }
        self.modal(body, width, Message::PromptCancel)
    }

    /// Potvrzení a „Zrušit“ otevřeného dotazu. Nevratnou akci Enter nepotvrdí
    /// ([`Samar::prompt_enter`]): hlavní tlačítko je pak „Zrušit“. `deletes` = potvrzení něco
    /// nevratně smaže a má barvu chyby.
    fn confirm_buttons<'a>(
        &'a self,
        confirm: PromptButton<'a>,
        deletes: bool,
    ) -> Element<'a, Message> {
        if self.prompt_enter() == Some(PromptEnter::Confirm) {
            self.button_row([confirm, CANCEL], deletes.then_some(0))
        } else {
            self.button_row([CANCEL, confirm], deletes.then_some(1))
        }
    }

    /// Řádky dotazu synchronizace: plán tlumeně; u čekajícího mazání výstražně jen první věta
    /// (co hrozí), výčet a vysvětlení běžnou barvou.
    fn sync_question_lines<'a>(
        &'a self,
        mut body: iced::widget::Column<'a, Message>,
        first: bool,
        lines: &[String],
    ) -> iced::widget::Column<'a, Message> {
        let colors = &self.theme.colors;
        for (index, line) in lines.iter().enumerate() {
            let color = match (first, index) {
                (true, _) => colors.muted,
                (false, 0) => colors.warning,
                (false, _) => colors.fg,
            };
            body = body.push(self.label(line.clone(), color));
        }
        body
    }

    /// Tlačítka dotazu synchronizace. Dotaz na čekající mazání se neruší, jen odkládá: bezpečné
    /// tlačítko je „Teď ne“ a Enter patří jemu.
    fn sync_question_buttons<'a>(
        &'a self,
        confirm: PromptButton<'a>,
        first: bool,
        deletes: bool,
    ) -> Element<'a, Message> {
        if first || !deletes {
            self.confirm_buttons(confirm, deletes)
        } else {
            self.button_row([LATER, confirm], Some(1))
        }
    }

    /// Řada tlačítek dotazu, všude stejná: první je zvýrazněné a spustí ho i Enter
    /// ([`Samar::prompt_enter`]), mezi nimi se chodí tabulátorem a šipkami.
    pub(crate) fn prompt_buttons<'a, const N: usize>(
        &'a self,
        buttons: [PromptButton<'a>; N],
    ) -> Element<'a, Message> {
        self.button_row(buttons, None)
    }

    /// Tlačítko, které Enter spustí v tuto chvíli: to s fokusem, bez fokusu (nebo s fokusem
    /// v textovém poli) první. `None` = fokus má jiný prvek dotazu.
    fn enter_button(&self, buttons: &[PromptButton<'_>]) -> Option<usize> {
        match &self.prompt_focus {
            None => Some(0),
            Some(id) => buttons
                .iter()
                .position(|(_, _, message)| *id == prompt_stop_id(message)),
        }
    }

    fn button_row<'a, const N: usize>(
        &'a self,
        buttons: [PromptButton<'a>; N],
        danger: Option<usize>,
    ) -> Element<'a, Message> {
        let mut line = row![].spacing(12).align_y(iced::Alignment::Center);
        let enter = self.enter_button(&buttons);
        for (index, (label, tip, message)) in buttons.into_iter().enumerate() {
            let label = if enter == Some(index) {
                format!("{label} (Enter)")
            } else {
                label.to_owned()
            };
            let face = if danger == Some(index) {
                Face::Danger
            } else if index == 0 {
                Face::Strong
            } else {
                Face::Plain
            };
            let face = self.face_button(&label, tip.to_owned(), face, Some(message.clone()));
            line = line.push(self.prompt_stop(face, message));
        }
        line.wrap().vertical_spacing(8.0).into()
    }

    /// Malé tlačítko s jedním znakem (ikona nebo vzorek barvy).
    fn choice<'a>(&self, label: String, color: Color, message: Message) -> Element<'a, Message> {
        let face = button(
            text(label)
                .font(self.ui_font.font)
                .size(self.theme.font.size)
                .color(color),
        )
        .padding([0, 2])
        .on_press(message.clone())
        .style(|_, _| button::Style {
            background: None,
            ..button::Style::default()
        });
        self.prompt_stop(face.into(), message)
    }

    fn editor_area(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match &self.workspace {
            Some(workspace) => match workspace.parked() {
                Some(parked) => {
                    let active = self.pane(
                        workspace.tabs(),
                        &self.editor,
                        workspace.note().is_some(),
                        true,
                    );
                    let other = self.pane(parked.tabs(), parked.editor(), parked.has_note(), false);
                    let (first, second) = if workspace.active_second() {
                        (other, active)
                    } else {
                        (active, other)
                    };
                    let direction = workspace.split_direction().unwrap_or(SplitDirection::Right);
                    let line = self.split_line(direction);
                    match direction {
                        SplitDirection::Down => column![first, line, second].into(),
                        SplitDirection::Right => row![first, line, second].into(),
                    }
                }
                None => self.pane(
                    workspace.tabs(),
                    &self.editor,
                    workspace.note().is_some(),
                    true,
                ),
            },
            // Bez vaultu uvítací obrazovka: založit, otevřít nebo vyzkoušet vault (issue #105).
            None => self.welcome_view(),
        };

        column![
            container(body).width(Length::Fill).height(Length::Fill),
            container(self.status_row())
                .padding([6, 12])
                .width(Length::Fill),
        ]
        .into()
    }

    /// Panel editoru: lišta tabů a poznámka (nebo domovský tab).
    fn pane<'a>(
        &'a self,
        tabs: &'a Tabs,
        editor: &'a EditorState,
        has_note: bool,
        is_active: bool,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        // Vault je otevřený, ale žádná poznámka ne: místo editoru je domovský tab.
        let main: Element<'_, Message> = if !has_note
            && self.workspace.is_some()
            && tabs.active_path() == Some(crate::workspace::TASKS_VIEW)
        {
            self.tasks_view()
        } else if !has_note
            && self.workspace.is_some()
            && tabs.active_path() == Some(crate::workspace::GRAPH_VIEW)
        {
            self.graph_view()
        } else if !has_note
            && self.workspace.is_some()
            && tabs.active_path() == Some(crate::workspace::AGENT_VIEW)
        {
            self.agent_view()
        } else if !has_note
            && self.workspace.is_some()
            && tabs.active_path() == Some(crate::workspace::MEDIA_VIEW)
        {
            self.media_view()
        } else if !has_note
            && self.workspace.is_some()
            && tabs.active_path() == Some(crate::workspace::DELETED_VIEW)
        {
            self.deleted_view()
        } else if !has_note
            && self.workspace.is_some()
            && let Some(path) = tabs
                .active_path()
                .filter(|p| samar_core::DocumentKind::of(p).is_some())
        {
            self.doc_view(path)
        } else if !has_note && self.workspace.is_some() {
            self.with_stars(
                self.home_view(tabs.is_empty()),
                crate::scenery::Clear::Span(0.0, 600.0),
            )
        } else if is_active && has_note && self.board_note().is_some() {
            self.board_view()
        } else {
            let text = if is_active { colors.fg } else { colors.muted };
            // Kurzor má jen aktivní panel.
            let cursor = if is_active {
                style::color(colors.accent)
            } else {
                Color::TRANSPARENT
            };
            let colors = self.editor_colors(text, cursor);
            if is_active {
                let widget = editor_view::editor(editor, colors, &self.keymap, Message::Editor);
                // Editor je ve `stack` vždy, i bez vyskakovacího okna: kdyby se kvůli liště nad
                // výběrem přesunul ve stromu prvků, Iced by mu založil nový stav a rozpracované
                // tažení výběru by skončilo po prvním pohybu myši.
                let popup = self
                    .completion_popup()
                    .or_else(|| self.preview_popup())
                    .or_else(|| self.selection_toolbar())
                    .unwrap_or_else(|| Space::new().width(Length::Shrink).into());
                self.readable(
                    self.with_line_numbers(editor, iced::widget::stack![widget, popup].into()),
                )
            } else {
                self.readable(self.with_line_numbers(
                    editor,
                    editor_view::inactive_editor(
                        editor,
                        colors,
                        &self.keymap,
                        Message::OtherEditor,
                    ),
                ))
            }
        };
        let toolbar: Element<'_, Message> = match (
            is_active.then(|| self.board_switch_bar()).flatten(),
            is_active.then(|| self.note_toolbar()).flatten(),
        ) {
            (Some(switch), Some(bar)) => column![switch, bar].into(),
            (Some(bar), None) | (None, Some(bar)) => bar,
            (None, None) => Space::new().height(Length::Shrink).into(),
        };
        let conflict = is_active
            .then(|| self.conflict_bar())
            .flatten()
            .unwrap_or_else(|| Space::new().height(Length::Shrink).into());
        // Lišta hledání je pod taby aktivní skupiny, taby neposkočí (UX-22). Místo ní je vždy
        // prázdný prvek, aby editor zůstal na stejném místě ve stromu prvků (jinak by Iced
        // založil nový stav editoru).
        let find_bar = is_active
            .then(|| self.find_bar())
            .flatten()
            .unwrap_or_else(|| Space::new().height(Length::Shrink).into());
        // Lišta formátování pod taby aktivní skupiny (s myší; dotyk ji má velkou dole).
        let edit_bar = (is_active && !self.touch_ui() && !self.mobile.compact())
            .then(|| self.edit_toolbar_view())
            .flatten()
            .unwrap_or_else(|| Space::new().height(Length::Shrink).into());
        column![
            self.tab_bar(tabs, is_active),
            conflict,
            edit_bar,
            find_bar,
            toolbar,
            container(main)
                .padding(12)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::FillPortion(1))
        .height(Length::FillPortion(1))
        .into()
    }

    /// Čísla řádků vlevo od editoru (`editor.line-numbers`), mimo režim čtení.
    pub(crate) fn with_line_numbers<'a>(
        &self,
        state: &'a EditorState,
        editor: Element<'a, Message>,
    ) -> Element<'a, Message> {
        if !self.line_numbers || state.mode() == samar_core::EditorMode::Reading {
            return editor;
        }
        let colors = &self.theme.colors;
        row![
            editor_view::line_numbers(state, style::color(colors.muted), style::color(colors.fg)),
            editor,
        ]
        .into()
    }

    /// Barvy editoru z tématu; shody hledání jsou tlumeně žluté, aktuální plně barvou
    /// zvýraznění a písmo v ní je černé nebo bílé podle kontrastu (`SyntaxColors::text_on`, #281).
    pub(crate) fn editor_colors(
        &self,
        text: samar_theme::Rgba,
        cursor: Color,
    ) -> editor_view::Colors {
        let colors = &self.theme.colors;
        let (selection, selected_text) = colors.text_selection();
        let tint = |rgba: samar_theme::Rgba, alpha: f32| Color {
            a: alpha,
            ..style::color(rgba)
        };
        editor_view::Colors {
            text: style::color(text),
            cursor,
            selection: style::color(selection),
            selected_text: style::color(selected_text),
            found: tint(colors.warning, 0.2),
            found_current: style::color(colors.accent),
            task: style::color(colors.accent),
            muted: style::color(colors.muted),
            warning: style::color(colors.warning),
            error: style::color(colors.error),
            border: style::color(colors.border),
            background: style::color(colors.bg),
        }
    }

    /// Dělicí čára mezi panely.
    fn split_line(&self, direction: SplitDirection) -> Element<'_, Message> {
        let color = style::color(self.theme.colors.border);
        let (width, height) = match direction {
            SplitDirection::Right => (Length::Fixed(1.0), Length::Fill),
            SplitDirection::Down => (Length::Fill, Length::Fixed(1.0)),
        };
        container(Space::new())
            .width(width)
            .height(height)
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                ..container::Style::default()
            })
            .into()
    }

    /// Lišta tabů s tlačítky historie zpět a vpřed; bez otevřeného vaultu a tabů je prázdná.
    fn tab_bar<'a>(&'a self, tabs: &'a Tabs, is_active: bool) -> Element<'a, Message> {
        let Some(workspace) = &self.workspace else {
            return Space::new().height(Length::Shrink).into();
        };
        // I bez tabů lišta zůstane: nese tlačítko skrytého panelu a ovládání.
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let history = |icon: Icon, tip: String, enabled: bool, message: Message| {
            let theme = self.theme.clone();
            let color = style::color(if enabled { colors.fg } else { colors.muted });
            let button = button(icons::glyph(icon, color, size.round()))
                .padding([3, 6])
                .style(move |_, status| style::flat_button(&theme, false, status));
            let button = if enabled {
                button.on_press(message)
            } else {
                button.style(move |_, _| button::Style::default())
            };
            self.with_tip(button, tip)
        };
        // Skrytý levý panel: tlačítko pro jeho ukázání je na začátku lišty první skupiny.
        let first = match workspace.parked() {
            Some(_) => is_active != workspace.active_second(),
            None => true,
        };
        let toggle = (first
            && !self.mobile.compact()
            && (!self.side_panel_shown(Area::LeftPanel) || self.panel_closing(Area::LeftPanel)))
        .then(|| self.left_panel_toggle());
        let mut bar = row![]
            .push(toggle)
            .push(history(
                Icon::Back,
                keys::tip(&self.keymap, "Zpět v historii", "history-back"),
                is_active && tabs.can_go_back(),
                Message::HistoryBack,
            ))
            .push(history(
                Icon::Forward,
                keys::tip(&self.keymap, "Vpřed v historii", "history-forward"),
                is_active && tabs.can_go_forward(),
                Message::HistoryForward,
            ))
            .spacing(2)
            .align_y(iced::Alignment::Center);

        let mut list = row![].spacing(4).align_y(iced::Alignment::Center);
        // Zavřený tab se na svém místě ještě zúží na nulu (ADR 0057).
        let ghost = |label: &str| -> Element<'a, Message> {
            row![
                container(
                    text(ellipsize(label, font, size, TAB_NAME))
                        .font(font)
                        .size(size)
                        .color(style::color(colors.fg))
                )
                .padding([2, 6]),
                container(icons::decor(
                    Icon::Close,
                    style::color(colors.muted),
                    (size * 0.8).round(),
                ))
                .padding([4, 4]),
            ]
            .align_y(iced::Alignment::Center)
            .into()
        };
        for (index, path) in tabs.paths().enumerate() {
            if let Some(closed) = self.closing_tab_at(is_active, index, ghost) {
                list = list.push(closed);
            }
            let active = tabs.active_index() == Some(index);
            let name = tab_name(path);
            let dirty = is_active && active && workspace.is_dirty(&self.editor);
            // Dlouhý název se zkrátí, tečka neuloženého textu zůstane vidět; celou cestu má
            // bublina.
            let label = if dirty {
                let room = TAB_NAME - text_width(" ●", font, size);
                format!("{} ●", ellipsize(name, font, size, room))
            } else {
                ellipsize(name, font, size, TAB_NAME)
            };
            let theme = self.theme.clone();
            let open = button(text(label).font(font).size(size))
                .padding([2, 6])
                .on_press(if is_active {
                    Message::ActivateTab(index)
                } else {
                    Message::OtherTab(index)
                })
                .style(move |_, status| style::flat_button(&theme, active, status));
            let theme = self.theme.clone();
            let close = button(icons::glyph(
                Icon::Close,
                style::color(colors.muted),
                (size * 0.8).round(),
            ))
            .padding([4, 4])
            .on_press(if is_active {
                Message::CloseTab(index)
            } else {
                Message::OtherCloseTab(index)
            })
            .style(move |_, status| style::flat_button(&theme, false, status));
            // Zkratka zavře aktivní tab, proto ji bublina ukáže jen u něj (z mapy kláves).
            let close_tip = if is_active && active {
                keys::tip(&self.keymap, "Zavřít tab", "close-tab")
            } else {
                "Zavřít tab".to_owned()
            };
            let close = self.with_tip(close, close_tip);
            // Celá cesta v tooltipu rozliší stejně pojmenované taby; pohled aplikace má popis
            // místo cesty (UX-31).
            let tip = if crate::workspace::is_view(path) {
                format!("{name} (pohled)")
            } else {
                path.to_owned()
            };
            let open = self.with_tip(open, tip);
            // Aktivní tab má plochu barvy editoru a čáru barvy zvýraznění, obojí se prolne;
            // nový tab krátce dojede na své místo (ADR 0057).
            let tab = crate::motion::Highlight::new(
                row![open, close].align_y(iced::Alignment::Center),
                active,
                crate::motion::HighlightStyle {
                    fill: style::color(colors.bg),
                    underline: Some(style::color(colors.accent)),
                    ..self.highlight_style(style::RADIUS_ROW)
                },
                self.look.short(),
                self.look.epoch,
            );
            list = list.push(crate::motion::Appear::new(
                tab,
                crate::motion::AppearStyle {
                    cover: None,
                    slide: 4.0,
                },
                self.look.short(),
            ));
        }
        if let Some(closed) = self.closing_tab_at(is_active, tabs.len(), ghost) {
            list = list.push(closed);
        }
        let theme = self.theme.clone();
        let base = self.theme();
        bar = bar.push(
            scrollable(list)
                .id(if is_active {
                    tab_bar_id()
                } else {
                    iced::widget::Id::new("tab-bar-other")
                })
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(2).scroller_width(2),
                ))
                .width(Length::Fill)
                .style(move |_, status| style::scroll(&theme, &base, status)),
        );
        if is_active {
            bar = bar.push(self.tab_controls());
        }
        let theme = self.theme.clone();
        container(bar.spacing(8))
            .padding([4, 12])
            .width(Length::Fill)
            .style(move |_| style::bar(&theme))
            .into()
    }

    /// Stavový řádek: pozice, stav ukládání, konflikt s tlačítky, chyby a upozornění.
    fn status_row(&self) -> Element<'_, Message> {
        self.status_line(move || self.status_items())
    }

    /// Údaje stavového řádku a hlášky za nimi.
    fn status_items(&self) -> Vec<StatusItem<'_>> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let label = |message: &str, color: Color| {
            text(message.to_owned())
                .font(font)
                .size(size)
                .color(color)
                .wrapping(text::Wrapping::None)
        };
        let part = |message: String, color: Color, yields: Option<Yields>| {
            StatusItem::fixed(label(&message, color), message, yields)
        };
        // Údaj stavového řádku s bublinou, která ho vysvětlí (ADR 0056).
        let tipped = |message: String, color: Color, tip: String, yields: Option<Yields>| {
            StatusItem::fixed(self.with_tip(label(&message, color), tip), message, yields)
        };

        let cursor = self.editor.editor().cursor();
        let mut items = Vec::new();
        // Paleta příkazů pro dotyk a zařízení bez klávesnice (#125); s klávesnicí Ctrl+P.
        if self.workspace.is_some() {
            let theme = self.theme.clone();
            let name = "Příkazy";
            items.push(StatusItem::fixed(
                self.with_tip(
                    button(text(name).font(font).size(size))
                        .padding(0)
                        .on_press(Message::OpenOverlay(
                            crate::app::palette::OverlayKind::Palette,
                        ))
                        .style(move |_, status| style::flat_button(&theme, true, status)),
                    keys::tip(&self.keymap, "Paleta příkazů", "command-palette"),
                ),
                name,
                None,
            ));
        }
        // Údaje o kurzoru a počet slov jen u otevřené poznámky, ne na Domů, v grafu ani
        // u dokumentu (UX-32).
        let note_open = self
            .workspace
            .as_ref()
            .is_some_and(|workspace| workspace.note().is_some());
        if note_open {
            items.push(tipped(
                format!("Ř {}, S {}", cursor.line + 1, cursor.column + 1),
                style::color(colors.muted),
                format!("Řádek {}, sloupec {}", cursor.line + 1, cursor.column + 1),
                Some(Yields::Cursor),
            ));
            if let Some(count) = self.word_count_text() {
                items.push(tipped(
                    count,
                    style::color(colors.muted),
                    "Počet slov a znaků poznámky (s výběrem jen výběru)".to_owned(),
                    Some(Yields::Words),
                ));
            }
        }

        match &self.workspace {
            Some(workspace) => {
                if let Some(note) = workspace.note() {
                    match note.problem() {
                        // Co se stalo a co s tím, řekne pruh nad textem (`conflict_bar`).
                        Some(Problem::Conflict(_)) => items.push(tipped(
                            "neukládá se".into(),
                            style::color(colors.warning),
                            "Vyber nad textem, která verze poznámky platí".to_owned(),
                            None,
                        )),
                        Some(Problem::Failed(error)) => {
                            items.push(StatusItem::message(
                                format!("Uložení selhalo: {error}"),
                                style::color(colors.error),
                            ));
                        }
                        None if workspace.is_dirty(&self.editor) => {
                            items.push(tipped(
                                "● neuloženo".into(),
                                style::color(colors.accent),
                                keys::tip(
                                    &self.keymap,
                                    "Změny se za chvíli uloží samy; uložit hned",
                                    "save",
                                ),
                                Some(Yields::Saved),
                            ));
                        }
                        None => items.push(tipped(
                            "uloženo".into(),
                            style::color(colors.muted),
                            "Poznámka je uložená na disku".to_owned(),
                            Some(Yields::Saved),
                        )),
                    }
                }
            }
            None => items.push(part(
                "Bez vaultu se text neukládá.".into(),
                style::color(colors.warning),
                None,
            )),
        }

        match &self.index_status {
            IndexStatus::Idle => {}
            IndexStatus::Running(None) => items.push(part(
                "Indexuji…".into(),
                style::color(colors.muted),
                Some(Yields::Index),
            )),
            IndexStatus::Running(Some(progress)) => items.push(part(
                format!("Indexuji {}/{}", progress.done, progress.total),
                style::color(colors.muted),
                Some(Yields::Index),
            )),
            IndexStatus::Ready(count) => items.push(tipped(
                format!(
                    "Index: {}",
                    plural(*count, "poznámka", "poznámky", "poznámek")
                ),
                style::color(colors.muted),
                "Index pro hledání, odkazy a úkoly je aktuální".to_owned(),
                Some(Yields::Index),
            )),
            IndexStatus::Failed(error) => items.push(StatusItem::message(
                format!("Index selhal: {error}"),
                style::color(colors.error),
            )),
        }

        // Stav synchronizace je vždy na jeden řádek s krátkým textem; chyba a podrobnosti jsou
        // v bublině.
        if let Some(state) = self.sync_state() {
            items.push(self.sync_part(state, Message::SyncAsk));
        }
        if let Some(state) = self.caldav_state() {
            items.push(self.sync_part(state, Message::CalDavAsk));
        }
        items.extend(self.time_status());
        items.extend(self.notice_items());
        if let Some(error) = &self.theme_error {
            items.push(StatusItem::message(error, style::color(colors.error)));
        }
        let mut warned: Vec<&str> = Vec::new();
        for (resolved, name) in [
            (self.ui_font, &self.theme.font.ui),
            (self.editor_font, &self.theme.font.editor),
        ] {
            // UI i editor mívají stejný font, upozornění stačí jednou.
            if !resolved.found && !warned.contains(&name.as_str()) {
                warned.push(name);
                items.push(StatusItem::message(
                    format!("Font „{name}“ není nainstalovaný, používám Figtree."),
                    style::color(colors.warning),
                ));
            }
        }
        items
    }
}
