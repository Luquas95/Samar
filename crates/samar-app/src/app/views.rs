//! Pohledy na úkoly celého vaultu v tabu „Úkoly“: seznam (dotaz v jazyce Tasks), kanban
//! (sloupce podle stavu, tagu nebo nadpisu), kalendář (měsíc a týden) a agenda (po termínu,
//! dnes, zítra, příštích 7 dní). Data jsou úkoly z indexu (`Tasks::all`); úpravy se zapisují
//! přímo do poznámek (`Workspace::edit_task_in_file`) a pohled se obnoví po přeindexování.
//! Karty jde přetáhnout: v kanbanu se změní stav, tag nebo nadpis, v kalendáři termín.

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use iced::widget::{
    Space, button, checkbox, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Element, Length};
use samar_index::IndexedTask;
use samar_md::StatusKind;
use samar_query::tasks::{Context, TaskQuery, stem_of, tags_of};

use super::{Message, Samar};
use crate::editor_view::TaskRequest;
use crate::style;

/// Druh pohledu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ViewKind {
    #[default]
    List,
    Kanban,
    Calendar,
    Agenda,
    /// Pomodoro a měření času.
    Time,
}

impl ViewKind {
    const ALL: [Self; 5] = [
        Self::List,
        Self::Kanban,
        Self::Calendar,
        Self::Agenda,
        Self::Time,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::List => "Seznam",
            Self::Kanban => "Kanban",
            Self::Calendar => "Kalendář",
            Self::Agenda => "Agenda",
            Self::Time => "Čas",
        }
    }
}

/// Podle čeho jsou sloupce kanbanu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum KanbanBy {
    #[default]
    Status,
    Tag,
    Heading,
}

impl KanbanBy {
    const ALL: [Self; 3] = [Self::Status, Self::Tag, Self::Heading];

    fn label(self) -> &'static str {
        match self {
            Self::Status => "podle stavu",
            Self::Tag => "podle tagu",
            Self::Heading => "podle nadpisu",
        }
    }
}

/// Kalendář po měsících nebo po týdnech.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CalendarMode {
    #[default]
    Month,
    Week,
}

/// Kam jde karta pustit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DropTarget {
    Status(char),
    /// Sloupec tagu (`None` = bez tagu).
    Tag(Option<String>),
    Heading(String),
    Day(NaiveDate),
}

/// Přetahovaná karta: úkol a sloupec, ze kterého jde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dragged {
    path: String,
    line: usize,
    text: String,
    from: Option<DropTarget>,
}

/// Zpráva pohledů.
#[derive(Debug, Clone)]
pub(crate) enum ViewMessage {
    Kind(ViewKind),
    Filter(String),
    KanbanBy(KanbanBy),
    CalendarMode(CalendarMode),
    /// Posun kalendáře o měsíc nebo týden (záporně zpět), 0 = dnešek.
    CalendarShift(i32),
    Toggle {
        path: String,
        line: usize,
        text: String,
    },
    DragStart(Dragged),
    Hover(DropTarget),
    Unhover(DropTarget),
}

/// Stav pohledů (drží se i při zavření tabu).
#[derive(Debug, Clone)]
pub(crate) struct Views {
    kind: ViewKind,
    /// Filtr v jazyce dotazů Tasks; pokyny oddělené `;`.
    filter: String,
    kanban_by: KanbanBy,
    calendar: CalendarMode,
    /// Den, podle kterého se ukazuje měsíc nebo týden kalendáře.
    anchor: NaiveDate,
    dragged: Option<Dragged>,
    hover: Option<DropTarget>,
}

impl Views {
    /// Přepne na pohled `kind`.
    pub(crate) fn show(&mut self, kind: ViewKind) {
        self.kind = kind;
    }
}

impl Default for Views {
    fn default() -> Self {
        Self {
            kind: ViewKind::default(),
            filter: "not done".to_owned(),
            kanban_by: KanbanBy::default(),
            calendar: CalendarMode::default(),
            anchor: chrono::Local::now().date_naive(),
            dragged: None,
            hover: None,
        }
    }
}

const DATE_FORMAT: &str = "%Y-%m-%d";

fn date(value: Option<&str>) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value?, DATE_FORMAT).ok()
}

/// Datum úkolu pro kalendář a agendu: termín, jinak naplánování, jinak začátek.
fn task_date(task: &IndexedTask) -> Option<NaiveDate> {
    date(task.due.as_deref())
        .or_else(|| date(task.scheduled.as_deref()))
        .or_else(|| date(task.start.as_deref()))
}

/// Den úkolu v agendě: termín, jinak naplánování; naplánovaný úkol v minulosti patří na dnešek
/// (po termínu je jen úkol s termínem). Začátek do agendy nepatří.
fn agenda_date(task: &IndexedTask, today: NaiveDate) -> Option<NaiveDate> {
    date(task.due.as_deref()).or_else(|| date(task.scheduled.as_deref()).map(|d| d.max(today)))
}

/// Sloupec úkolu v kanbanu (může být ve více sloupcích tagů).
fn columns_of(task: &IndexedTask, by: KanbanBy) -> Vec<DropTarget> {
    match by {
        KanbanBy::Status => vec![DropTarget::Status(if task.status == 'X' {
            'x'
        } else {
            task.status
        })],
        KanbanBy::Tag => {
            let tags = tags_of(&task.text);
            if tags.is_empty() {
                vec![DropTarget::Tag(None)]
            } else {
                tags.into_iter().map(|t| DropTarget::Tag(Some(t))).collect()
            }
        }
        KanbanBy::Heading => vec![DropTarget::Heading(
            task.heading.clone().unwrap_or_default(),
        )],
    }
}

impl Samar {
    /// Otevře tab s pohledy na úkoly.
    pub(super) fn open_tasks_view(&mut self) {
        if !self.module_on(super::modules::TASK_VIEWS) {
            self.inform("Modul Pohledy na úkoly je vypnutý.");
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        self.notice = workspace.open_tasks_view(&mut self.editor).err();
        self.settle_autosave();
    }

    pub(super) fn view_message(&mut self, message: ViewMessage) {
        let views = &mut self.views;
        match message {
            ViewMessage::Kind(kind) => views.kind = kind,
            ViewMessage::Filter(filter) => views.filter = filter,
            ViewMessage::KanbanBy(by) => views.kanban_by = by,
            ViewMessage::CalendarMode(mode) => views.calendar = mode,
            ViewMessage::CalendarShift(0) => views.anchor = chrono::Local::now().date_naive(),
            ViewMessage::CalendarShift(delta) => {
                let anchor = views.anchor;
                views.anchor = match views.calendar {
                    CalendarMode::Month => {
                        let months = Months::new(delta.unsigned_abs());
                        if delta < 0 {
                            anchor.checked_sub_months(months)
                        } else {
                            anchor.checked_add_months(months)
                        }
                    }
                    CalendarMode::Week => {
                        let days = Days::new(7 * u64::from(delta.unsigned_abs()));
                        if delta < 0 {
                            anchor.checked_sub_days(days)
                        } else {
                            anchor.checked_add_days(days)
                        }
                    }
                }
                .unwrap_or(anchor);
            }
            ViewMessage::Toggle { path, line, text } => {
                self.task_request(TaskRequest::Toggle { path, line, text });
            }
            ViewMessage::DragStart(dragged) => {
                views.dragged = Some(dragged);
                views.hover = None;
            }
            ViewMessage::Hover(target) => views.hover = Some(target),
            ViewMessage::Unhover(target) => {
                if views.hover.as_ref() == Some(&target) {
                    views.hover = None;
                }
            }
        }
    }

    /// Puštění karty: na jiném sloupci nebo dni ji přesune, jinak je to klik (otevře poznámku).
    /// Vrací `false`, když se žádná karta netáhla.
    pub(super) fn view_pointer_released(&mut self) -> bool {
        let Some(dragged) = self.views.dragged.take() else {
            return false;
        };
        let target = self.views.hover.take();
        let Some(target) = target.filter(|t| Some(t) != dragged.from.as_ref()) else {
            self.task_request(TaskRequest::Open {
                path: dragged.path,
                line: dragged.line,
            });
            return true;
        };
        let Some(workspace) = &mut self.workspace else {
            return true;
        };
        let settings = self.editor.tasks().clone();
        let today = chrono::Local::now().date_naive();
        let (path, line, text) = (&dragged.path, dragged.line, &dragged.text);
        let result = match &target {
            DropTarget::Status(symbol) => {
                let options = settings.toggle_options(today);
                workspace.edit_task_in_file(path, line, text, &mut self.editor, |body| {
                    samar_md::set_task_status(body, *symbol, &settings.statuses, &options)
                })
            }
            DropTarget::Tag(to) => {
                let from = match &dragged.from {
                    Some(DropTarget::Tag(from)) => from.clone(),
                    _ => None,
                };
                workspace.edit_task_in_file(path, line, text, &mut self.editor, |body| {
                    samar_md::retag_task_line(body, from.as_deref(), to.as_deref())
                })
            }
            DropTarget::Heading(heading) => {
                let missing = format!("Nadpis „{heading}“ v poznámce úkolu není.");
                workspace.edit_file(path, &mut self.editor, |content| {
                    samar_md::move_task_to_heading(content, line, heading)
                        .map(Some)
                        .ok_or(missing)
                })
            }
            DropTarget::Day(day) => {
                workspace.edit_task_in_file(path, line, text, &mut self.editor, |body| {
                    samar_md::edit_task_line(body, |fields| {
                        fields.due = Some(day.format(DATE_FORMAT).to_string());
                        true
                    })
                })
            }
        };
        self.notice = result.err();
        true
    }

    /// Úkoly vybrané filtrem pohledu (bez „neúkolů“), seřazené dotazem.
    fn filtered_tasks(&self) -> Result<Vec<&IndexedTask>, String> {
        let settings = self.editor.tasks();
        let context = Context {
            today: chrono::Local::now().date_naive(),
            file: None,
            statuses: &settings.statuses,
        };
        let source = self.views.filter.replace(';', "\n");
        let query = TaskQuery::parse(&source, &context);
        if let Some(error) = query.errors.first() {
            return Err(error.clone());
        }
        let all = &self.tasks.all;
        Ok(query
            .run(all, &context)
            .groups
            .iter()
            .flat_map(|g| g.tasks.iter().map(|i| &all[*i]))
            .filter(|t| settings.statuses.kind(t.status) != StatusKind::NonTask)
            .collect())
    }

    /// Celý tab „Úkoly“: přepínač pohledů, filtr a obsah.
    pub(crate) fn tasks_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        if !self.module_on(super::modules::TASK_VIEWS) {
            return container(self.label("Modul Pohledy na úkoly je vypnutý.", colors.muted))
                .padding(12)
                .into();
        }
        let msg = |m: ViewMessage| Message::View(m);
        let mut kinds = row![].spacing(12).align_y(iced::Alignment::Center);
        for kind in ViewKind::ALL {
            if kind == ViewKind::Time && !self.module_on(super::modules::TIME) {
                continue;
            }
            kinds = kinds.push(self.small_link(
                kind.label(),
                self.views.kind == kind,
                msg(ViewMessage::Kind(kind)),
            ));
        }
        let filter = text_input("Filtr (dotaz Tasks, pokyny oddělené ;)", &self.views.filter)
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([3, 6])
            .on_input(move |v| msg(ViewMessage::Filter(v)));
        let mut header = column![
            row![
                text("Úkoly")
                    .font(self.ui_font.font)
                    .size(self.theme.font.size * 1.4)
                    .color(style::color(colors.accent)),
                Space::new().width(Length::Fixed(24.0)),
                kinds,
            ]
            .align_y(iced::Alignment::Center),
        ]
        .spacing(8);
        if !matches!(self.views.kind, ViewKind::Agenda | ViewKind::Time) {
            // Popisek: předvyplněný dotaz je v angličtině pluginu Tasks (UX-38).
            header = header.push(
                row![
                    text("Dotaz (syntaxe pluginu Tasks, např. not done; due before tomorrow)")
                        .font(self.ui_font.font)
                        .size(style::small_size(self.theme.font.size))
                        .color(style::color(colors.fg)),
                ]
                .spacing(6),
            );
            header = header.push(filter);
        }
        let body = match self.filtered_tasks() {
            _ if self.views.kind == ViewKind::Time && self.module_on(super::modules::TIME) => {
                self.time_view()
            }
            Err(error) if self.views.kind != ViewKind::Agenda => {
                self.label(format!("Chyba filtru: {error}"), colors.error)
            }
            result => {
                let tasks = result.unwrap_or_default();
                match self.views.kind {
                    ViewKind::List => self.list_view(),
                    ViewKind::Kanban => self.kanban_view(&tasks),
                    ViewKind::Calendar => self.calendar_view(&tasks),
                    ViewKind::Agenda => self.agenda_view(),
                    ViewKind::Time => self.list_view(),
                }
            }
        };
        container(column![header, body].spacing(12))
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Malé textové tlačítko.
    pub(super) fn small_link<'a>(
        &self,
        label: &str,
        active: bool,
        message: Message,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        button(
            text(label.to_owned())
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding([2, 0])
        .on_press(message)
        .style(move |_, status| style::flat_button(&theme, active, status))
        .into()
    }

    /// Karta úkolu: zaškrtávátko, text a pod ním tlumeně datum a poznámka. Text jde přetáhnout,
    /// klik bez přesunu otevře poznámku na řádku úkolu.
    fn task_card<'a>(
        &self,
        task: &'a IndexedTask,
        from: Option<DropTarget>,
        compact: bool,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let kind = self.editor.tasks().statuses.kind(task.status);
        let toggle = Message::View(ViewMessage::Toggle {
            path: task.path.clone(),
            line: task.line,
            text: task.title.clone(),
        });
        let theme = self.theme.clone();
        let check = checkbox(kind == StatusKind::Done)
            .size(size * 0.9)
            .style(move |_, status| style::checkbox(&theme, status))
            .on_toggle(move |_| toggle.clone());
        let mut meta: Vec<String> = Vec::new();
        if let Some(due) = &task.due {
            meta.push(format!("📅 {due}"));
        } else if let Some(scheduled) = &task.scheduled {
            meta.push(format!("⏳ {scheduled}"));
        }
        if task.recurrence.is_some() {
            meta.push("🔁".to_owned());
        }
        meta.push(stem_of(&task.path).to_owned());
        let title_color = if kind.is_open() {
            colors.fg
        } else {
            colors.muted
        };
        let title = text(task.title.clone())
            .font(self.ui_font.font)
            .color(style::color(title_color));
        // V měsíci je karta jen jeden řádek menším písmem.
        let title = if compact {
            title.size(size * 0.85).wrapping(text::Wrapping::None)
        } else {
            title.size(size)
        };
        let mut content = column![title];
        if !compact {
            content = content.push(
                text(meta.join(" · "))
                    .font(self.ui_font.font)
                    .size(style::small_size(size))
                    .color(style::color(colors.muted)),
            );
        }
        let dragged = Dragged {
            path: task.path.clone(),
            line: task.line,
            text: task.title.clone(),
            from,
        };
        let border = style::color(colors.border);
        let timing = self.module_on(super::modules::TIME);
        let tracked = self.is_tracked(&task.path, &task.title);
        let track = self.small_link(
            if tracked { "■" } else { "⏱" },
            tracked,
            Message::Time(super::time::TimeMessage::Track {
                note: task.path.clone(),
                task: task.title.clone(),
            }),
        );
        let mut line = row![
            check,
            mouse_area(content.width(Length::Fill))
                .on_press(Message::View(ViewMessage::DragStart(dragged)))
                .interaction(iced::mouse::Interaction::Grab),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Start);
        // Měření času jen se zapnutým modulem Čas.
        if timing {
            line = line.push(track);
        }
        container(line)
            .padding([4, 6])
            .width(Length::Fill)
            .style(move |_| container::Style {
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 3.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Cíl pro puštění karty: zvýrazní se, když nad ním je ukazatel s tahanou kartou.
    fn drop_zone<'a>(
        &self,
        target: DropTarget,
        content: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let active = self.views.dragged.is_some() && self.views.hover.as_ref() == Some(&target);
        let accent = style::color(self.theme.colors.accent);
        mouse_area(
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: if active {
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
        .on_enter(Message::View(ViewMessage::Hover(target.clone())))
        .on_exit(Message::View(ViewMessage::Unhover(target)))
        .into()
    }

    fn scroll<'a>(&self, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let base = self.theme();
        scrollable(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status))
            .into()
    }

    /// Seznam: výsledek filtru seskupený podle pokynů `group by` (jinak bez skupin).
    fn list_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let settings = self.editor.tasks();
        let context = Context {
            today: chrono::Local::now().date_naive(),
            file: None,
            statuses: &settings.statuses,
        };
        let query = TaskQuery::parse(&self.views.filter.replace(';', "\n"), &context);
        let all = &self.tasks.all;
        let result = query.run(all, &context);
        let mut list = column![].spacing(4);
        let mut previous: Vec<String> = Vec::new();
        for group in &result.groups {
            let common = previous
                .iter()
                .zip(&group.names)
                .take_while(|(a, b)| a == b)
                .count();
            for (level, name) in group.names.iter().enumerate().skip(common) {
                list = list.push(
                    row![
                        Space::new().width(Length::Fixed(16.0 * level as f32)),
                        self.label(name.clone(), colors.accent)
                    ]
                    .padding([6, 0]),
                );
            }
            previous.clone_from(&group.names);
            for index in &group.tasks {
                list = list.push(self.task_card(&all[*index], None, false));
            }
        }
        list = list.push(self.label(format!("Úkolů: {}", result.total), colors.muted));
        // Pravý okraj, aby tlačítko ⏱ nezakrýval posuvník.
        self.scroll(list.max_width(900).padding(iced::Padding::ZERO.right(14)))
    }

    /// Kanban: sloupce podle stavu, tagu nebo nadpisu; karty jde přetáhnout mezi sloupci.
    fn kanban_view<'a>(&'a self, tasks: &[&'a IndexedTask]) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let by = self.views.kanban_by;
        let mut switch = row![self.label("Sloupce:", colors.muted)]
            .spacing(10)
            .align_y(iced::Alignment::Center);
        for option in KanbanBy::ALL {
            switch = switch.push(self.small_link(
                option.label(),
                by == option,
                Message::View(ViewMessage::KanbanBy(option)),
            ));
        }
        // Sloupce: u stavů pevné pořadí (k udělání, rozpracováno, hotovo, zrušeno + další
        // stavy, které úkoly mají), jinak podle výskytu, seřazené.
        let statuses = &self.editor.tasks().statuses;
        let mut columns: Vec<DropTarget> = match by {
            KanbanBy::Status => vec![
                DropTarget::Status(' '),
                DropTarget::Status('/'),
                DropTarget::Status('x'),
                DropTarget::Status('-'),
            ],
            _ => Vec::new(),
        };
        for task in tasks {
            for column in columns_of(task, by) {
                if !columns.contains(&column) {
                    columns.push(column);
                }
            }
        }
        if by != KanbanBy::Status {
            columns.sort_by_key(|c| match c {
                DropTarget::Tag(Some(t)) | DropTarget::Heading(t) => {
                    (t.is_empty(), samar_query::tasks::collate(t))
                }
                _ => (true, String::new()),
            });
        }
        let mut board = row![].spacing(10);
        for target in columns {
            let title = match &target {
                DropTarget::Status(symbol) => {
                    let status = statuses.get(*symbol);
                    // Jen název stavu; syntaxi `[ ]` ukazuje tooltip karty, ne hlavička (UX-30).
                    status.name.clone()
                }
                DropTarget::Tag(Some(tag)) => format!("#{tag}"),
                DropTarget::Tag(None) => "(bez tagu)".to_owned(),
                DropTarget::Heading(heading) if heading.is_empty() => "(bez nadpisu)".to_owned(),
                DropTarget::Heading(heading) => heading.clone(),
                DropTarget::Day(day) => day.to_string(),
            };
            let cards: Vec<&IndexedTask> = tasks
                .iter()
                .copied()
                .filter(|t| columns_of(t, by).contains(&target))
                .collect();
            let mut column_body =
                column![self.label(format!("{title} · {}", cards.len()), colors.accent)].spacing(6);
            for task in cards {
                column_body = column_body.push(self.task_card(task, Some(target.clone()), false));
            }
            board = board.push(
                container(self.drop_zone(target, self.scroll(column_body.padding(6))))
                    .width(Length::Fixed(260.0))
                    .height(Length::Fill),
            );
        }
        let theme = self.theme.clone();
        let base = self.theme();
        column![
            switch,
            scrollable(board)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::default()
                ))
                .height(Length::Fill)
                .style(move |_, status| style::scroll(&theme, &base, status)),
        ]
        .spacing(8)
        .into()
    }

    /// Kalendář: měsíc (mřížka 6 × 7) nebo týden (7 sloupců); úkol je u svého termínu (jinak
    /// naplánování, jinak začátku). Přetažení na jiný den změní termín.
    fn calendar_view<'a>(&'a self, tasks: &[&'a IndexedTask]) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let msg = |m: ViewMessage| Message::View(m);
        let mode = self.views.calendar;
        let anchor = self.views.anchor;
        let today = chrono::Local::now().date_naive();
        let (first, weeks) = match mode {
            CalendarMode::Month => {
                let month_start = anchor.with_day(1).unwrap_or(anchor);
                (month_start.week(Weekday::Mon).first_day(), 6)
            }
            CalendarMode::Week => (anchor.week(Weekday::Mon).first_day(), 1),
        };
        let title = match mode {
            CalendarMode::Month => {
                format!("{} {}", MONTHS[anchor.month0() as usize], anchor.year())
            }
            CalendarMode::Week => {
                let last = first.checked_add_days(Days::new(6)).unwrap_or(first);
                format!(
                    "{} – {}",
                    first.format("%-d. %-m."),
                    last.format("%-d. %-m. %Y")
                )
            }
        };
        let header = row![
            self.small_link(
                "Měsíc",
                mode == CalendarMode::Month,
                msg(ViewMessage::CalendarMode(CalendarMode::Month))
            ),
            self.small_link(
                "Týden",
                mode == CalendarMode::Week,
                msg(ViewMessage::CalendarMode(CalendarMode::Week))
            ),
            Space::new().width(Length::Fixed(16.0)),
            self.with_tip(
                self.small_link("‹", false, msg(ViewMessage::CalendarShift(-1))),
                "Předchozí období".to_owned(),
            ),
            self.small_link("Dnes", false, msg(ViewMessage::CalendarShift(0))),
            self.with_tip(
                self.small_link("›", false, msg(ViewMessage::CalendarShift(1))),
                "Další období".to_owned(),
            ),
            Space::new().width(Length::Fixed(16.0)),
            self.label(title, colors.accent),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let mut names = row![].spacing(4);
        for name in WEEKDAYS {
            names = names.push(
                container(self.label(name, colors.muted))
                    .width(Length::Fill)
                    .align_x(iced::Alignment::Center),
            );
        }
        let mut grid = column![names].spacing(4);
        for week in 0..weeks {
            let mut cells = row![].spacing(4).height(Length::Fill);
            for weekday in 0..7u64 {
                let Some(day) = first.checked_add_days(Days::new(week * 7 + weekday)) else {
                    continue;
                };
                let outside = mode == CalendarMode::Month && day.month() != anchor.month();
                let number_color = if day == today {
                    colors.accent
                } else if outside {
                    colors.muted
                } else {
                    colors.fg
                };
                let mut cell = column![self.label(day.day().to_string(), number_color)].spacing(3);
                let compact = mode == CalendarMode::Month;
                for task in tasks.iter().filter(|t| task_date(t) == Some(day)) {
                    cell = cell.push(self.task_card(task, Some(DropTarget::Day(day)), compact));
                }
                let border = style::color(if day == today {
                    colors.accent
                } else {
                    colors.border
                });
                cells = cells.push(
                    container(self.drop_zone(DropTarget::Day(day), self.scroll(cell.padding(4))))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            border: iced::Border {
                                color: border,
                                width: 1.0,
                                radius: 2.0.into(),
                            },
                            ..container::Style::default()
                        }),
                );
            }
            grid = grid.push(cells);
        }
        let undated = tasks.iter().filter(|t| task_date(t).is_none()).count();
        column![
            header,
            grid.height(Length::Fill),
            self.label(
                format!("Bez data: {undated} úkolů (jen v seznamu a kanbanu)"),
                colors.muted
            ),
        ]
        .spacing(8)
        .into()
    }

    /// Agenda otevřených úkolů: po termínu, dnes, zítra a příštích 7 dní.
    fn agenda_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let statuses = &self.editor.tasks().statuses;
        let today = chrono::Local::now().date_naive();
        let tomorrow = today.succ_opt().unwrap_or(today);
        let week_end = today.checked_add_days(Days::new(7)).unwrap_or(today);
        let mut open: Vec<(&IndexedTask, NaiveDate)> = self
            .tasks
            .all
            .iter()
            .filter(|t| statuses.kind(t.status).is_open())
            .filter_map(|t| Some((t, agenda_date(t, today)?)))
            .collect();
        open.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.priority.cmp(&a.0.priority)));
        // Do které sekce den patří: 0 po termínu, 1 dnes, 2 zítra, 3 příštích 7 dní.
        let section = |day: NaiveDate| match day {
            d if d < today => Some(0),
            d if d == today => Some(1),
            d if d == tomorrow => Some(2),
            d if d <= week_end => Some(3),
            _ => None,
        };
        let names = ["Po termínu", "Dnes", "Zítra", "Příštích 7 dní"];
        let mut list = column![].spacing(4).max_width(900);
        for (index, name) in names.into_iter().enumerate() {
            let items: Vec<_> = open
                .iter()
                .filter(|(_, d)| section(*d) == Some(index))
                .collect();
            let tone = if name == "Po termínu" && !items.is_empty() {
                colors.warning
            } else {
                colors.accent
            };
            list = list.push(
                container(self.label(format!("{name} · {}", items.len()), tone)).padding([6, 0]),
            );
            if items.is_empty() {
                list = list.push(self.label("Nic.", colors.muted));
            }
            for (task, _) in items {
                list = list.push(self.task_card(task, None, false));
            }
        }
        self.scroll(list.padding(iced::Padding::ZERO.right(14)))
    }
}

const WEEKDAYS: [&str; 7] = ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"];
const MONTHS: [&str; 12] = [
    "Leden",
    "Únor",
    "Březen",
    "Duben",
    "Květen",
    "Červen",
    "Červenec",
    "Srpen",
    "Září",
    "Říjen",
    "Listopad",
    "Prosinec",
];

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::app::tests::{app, vault_dir};

    /// Úkoly poznámky jako z indexu.
    fn indexed(dir: &tempfile::TempDir, path: &str) -> Vec<IndexedTask> {
        let text = std::fs::read_to_string(dir.path().join(path)).expect("poznámka");
        samar_md::parse(&text)
            .tasks
            .iter()
            .map(|t| IndexedTask {
                path: path.to_owned(),
                line: t.line,
                depth: t.depth,
                parent: None,
                status: t.status,
                title: t.title.clone(),
                text: t.text.clone(),
                due: t.due.clone(),
                scheduled: t.scheduled.clone(),
                start: t.start.clone(),
                created: t.created.clone(),
                done: t.done.clone(),
                cancelled: t.cancelled.clone(),
                priority: t.priority.map(|p| p as u8),
                recurrence: t.recurrence.clone(),
                id: t.id.clone(),
                depends_on: t.dependencies(),
                heading: t.heading.clone(),
            })
            .collect()
    }

    fn drag(app: &mut Samar, task: &IndexedTask, from: Option<DropTarget>, to: DropTarget) {
        app.view_message(ViewMessage::DragStart(Dragged {
            path: task.path.clone(),
            line: task.line,
            text: task.title.clone(),
            from,
        }));
        app.view_message(ViewMessage::Hover(to));
        assert!(app.view_pointer_released());
    }

    #[test]
    fn dragging_cards_changes_status_tag_due_and_heading() {
        let dir = vault_dir(&[(
            "a.md",
            "# A\n- [ ] Úkol #x 📅 2026-11-20\n\n# B\n- [ ] Jiný\n",
        )]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_tasks_view();
        assert_eq!(
            app.workspace
                .as_ref()
                .and_then(|ws| ws.tabs().active_path()),
            Some(crate::workspace::TASKS_VIEW)
        );
        let read = || std::fs::read_to_string(dir.path().join("a.md")).expect("poznámka");

        app.tasks.all = Arc::new(indexed(&dir, "a.md"));
        let task = app.tasks.all[0].clone();
        drag(
            &mut app,
            &task,
            Some(DropTarget::Status(' ')),
            DropTarget::Status('/'),
        );
        assert!(read().contains("- [/] Úkol #x"), "{}", read());

        app.tasks.all = Arc::new(indexed(&dir, "a.md"));
        let task = app.tasks.all[0].clone();
        drag(
            &mut app,
            &task,
            Some(DropTarget::Tag(Some("x".into()))),
            DropTarget::Tag(Some("y".into())),
        );
        assert!(read().contains("- [/] Úkol #y 📅 2026-11-20"), "{}", read());

        // Po změně souboru se úkoly znovu načtou z indexu (tady ručně).
        app.tasks.all = Arc::new(indexed(&dir, "a.md"));
        let task = app.tasks.all[0].clone();
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).expect("datum");
        drag(&mut app, &task, None, DropTarget::Day(day));
        assert!(read().contains("📅 2026-12-01"), "{}", read());

        app.tasks.all = Arc::new(indexed(&dir, "a.md"));
        let task = app.tasks.all[0].clone();
        drag(&mut app, &task, None, DropTarget::Heading("B".into()));
        assert_eq!(
            read(),
            "# A\n\n# B\n- [ ] Jiný\n- [/] Úkol #y 📅 2026-12-01\n"
        );

        // Puštění bez cíle je klik: otevře poznámku na řádku úkolu.
        app.tasks.all = Arc::new(indexed(&dir, "a.md"));
        let task = app.tasks.all[1].clone();
        app.view_message(ViewMessage::DragStart(Dragged {
            path: task.path.clone(),
            line: task.line,
            text: task.title.clone(),
            from: None,
        }));
        assert!(app.view_pointer_released());
        assert_eq!(app.editor.cursor_line(), 4);
        assert!(!app.view_pointer_released());
    }

    #[test]
    fn filter_errors_and_calendar_navigation() {
        let mut app = app();
        app.view_message(ViewMessage::Filter("nesmysl".into()));
        assert!(app.filtered_tasks().is_err());
        app.view_message(ViewMessage::Filter("not done; sort by due".into()));
        assert!(app.filtered_tasks().is_ok());
        app.views.anchor = NaiveDate::from_ymd_opt(2026, 1, 31).expect("datum");
        app.view_message(ViewMessage::CalendarShift(1));
        assert_eq!(app.views.anchor.to_string(), "2026-02-28");
        app.view_message(ViewMessage::CalendarMode(CalendarMode::Week));
        app.view_message(ViewMessage::CalendarShift(-1));
        assert_eq!(app.views.anchor.to_string(), "2026-02-21");
        assert_eq!(
            columns_of(
                &IndexedTask {
                    text: "a #p #q".into(),
                    ..indexed_blank()
                },
                KanbanBy::Tag
            ),
            [
                DropTarget::Tag(Some("p".into())),
                DropTarget::Tag(Some("q".into()))
            ]
        );
    }

    #[test]
    fn agenda_uses_due_then_scheduled_and_ignores_start() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 12).expect("datum");
        let task = |due: Option<&str>, scheduled: Option<&str>, start: Option<&str>| IndexedTask {
            due: due.map(str::to_owned),
            scheduled: scheduled.map(str::to_owned),
            start: start.map(str::to_owned),
            ..indexed_blank()
        };
        let day = |d: &str| NaiveDate::parse_from_str(d, DATE_FORMAT).ok();
        assert_eq!(
            agenda_date(&task(Some("2026-11-01"), None, None), today),
            day("2026-11-01")
        );
        assert_eq!(
            agenda_date(&task(None, Some("2026-11-01"), None), today),
            Some(today)
        );
        assert_eq!(
            agenda_date(&task(None, Some("2026-11-20"), None), today),
            day("2026-11-20")
        );
        assert_eq!(
            agenda_date(&task(None, None, Some("2026-11-01")), today),
            None
        );
    }

    fn indexed_blank() -> IndexedTask {
        IndexedTask {
            path: String::new(),
            line: 0,
            depth: 0,
            parent: None,
            status: ' ',
            title: String::new(),
            text: String::new(),
            due: None,
            scheduled: None,
            start: None,
            created: None,
            done: None,
            cancelled: None,
            priority: None,
            recurrence: None,
            id: None,
            depends_on: Vec::new(),
            heading: None,
        }
    }
}
