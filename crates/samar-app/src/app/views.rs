//! Pohledy na úkoly celého vaultu v tabu „Úkoly“: seznam (dotaz v jazyce Tasks), kanban
//! (sloupce podle stavu, tagu nebo nadpisu), kalendář (měsíc a týden) a agenda (po termínu,
//! dnes, zítra, příštích 7 dní). Data jsou úkoly z indexu (`Tasks::all`); úpravy se zapisují
//! přímo do poznámek (`Workspace::edit_task_in_file`) a pohled se obnoví po přeindexování.
//! Karty jde přetáhnout: v kanbanu se změní stav, tag nebo nadpis, v kalendáři termín.

use iced::widget::{
    Space, button, checkbox, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Element, Length};
use jiff::civil::Date;
use samar_core::date::{add_days, add_months};
use samar_index::IndexedTask;
use samar_md::StatusKind;
use samar_query::tasks::{Context, TaskQuery, stem_of, tags_of};

use super::bars::plural;
use super::sidebar::{ellipsize, text_width};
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
            // „Kalendář“ je v aplikaci kalendář denních poznámek.
            Self::Calendar => "Měsíc",
            Self::Agenda => "Agenda",
            Self::Time => "Čas",
        }
    }
}

/// Hotové filtry nad seznamem: popisek a dotaz. „Dnes“ a „Po termínu“ vybírají totéž, co
/// stejnojmenné sekce Agendy ([`agenda_date`]).
const FILTERS: [(&str, &str); 4] = [
    ("Nehotové", "not done"),
    (
        "Dnes",
        "not done; (due today) OR ((scheduled on or before today) AND (no due date))",
    ),
    ("Po termínu", "not done; due before today"),
    ("Vše", ""),
];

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
    Day(Date),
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
    /// Hotový filtr (index do [`FILTERS`]).
    Preset(usize),
    /// Ukáže nebo schová pole vlastního dotazu.
    CustomFilter,
    /// Ukazatel je na kartě úkolu (cesta a řádek), nebo ji opustil.
    Point(String, usize),
    Unpoint(String, usize),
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
    /// Je vidět pole vlastního dotazu?
    custom_filter: bool,
    /// Karta pod ukazatelem (ukáže tlačítko měření času).
    pointed: Option<(String, usize)>,
    kanban_by: KanbanBy,
    calendar: CalendarMode,
    /// Den, podle kterého se ukazuje měsíc nebo týden kalendáře.
    anchor: Date,
    dragged: Option<Dragged>,
    hover: Option<DropTarget>,
}

impl Views {
    /// Přepne na pohled `kind`.
    pub(crate) fn show(&mut self, kind: ViewKind) {
        self.kind = kind;
    }

    /// Výchozí pohled a filtr z nastavení (`tasks.default-view`, `tasks.default-filter`).
    pub(crate) fn start_with(&mut self, view: Option<&str>, filter: Option<&str>) {
        self.kind = match view {
            Some("list") => ViewKind::List,
            Some("kanban") => ViewKind::Kanban,
            Some("month") => ViewKind::Calendar,
            Some("agenda") => ViewKind::Agenda,
            _ => self.kind,
        };
        let index = match filter {
            Some("open") => 0,
            Some("today") => 1,
            Some("overdue") => 2,
            Some("all") => 3,
            _ => return,
        };
        self.filter = FILTERS[index].1.to_owned();
    }

    #[cfg(test)]
    pub(crate) fn shown(&self) -> (ViewKind, &str) {
        (self.kind, &self.filter)
    }
}

impl Default for Views {
    fn default() -> Self {
        Self {
            kind: ViewKind::default(),
            filter: FILTERS[0].1.to_owned(),
            custom_filter: false,
            pointed: None,
            kanban_by: KanbanBy::default(),
            calendar: CalendarMode::default(),
            anchor: crate::clock::today(),
            dragged: None,
            hover: None,
        }
    }
}

const DATE_FORMAT: &str = "%Y-%m-%d";

fn date(value: Option<&str>) -> Option<Date> {
    Date::strptime(DATE_FORMAT, value?).ok()
}

/// Datum úkolu pro kalendář a agendu: termín, jinak naplánování, jinak začátek.
fn task_date(task: &IndexedTask) -> Option<Date> {
    date(task.due.as_deref())
        .or_else(|| date(task.scheduled.as_deref()))
        .or_else(|| date(task.start.as_deref()))
}

/// Den úkolu v agendě: termín, jinak naplánování; naplánovaný úkol v minulosti patří na dnešek
/// (po termínu je jen úkol s termínem). Začátek do agendy nepatří.
fn agenda_date(task: &IndexedTask, today: Date) -> Option<Date> {
    date(task.due.as_deref()).or_else(|| date(task.scheduled.as_deref()).map(|d| d.max(today)))
}

/// Termín otevřeného úkolu už minul?
fn is_overdue(task: &IndexedTask, open: bool, today: Date) -> bool {
    open && date(task.due.as_deref()).is_some_and(|due| due < today)
}

/// Šířky sloupců kanbanu podle počtu karet: prázdné se zúží, ostatní se rozdělí o zbytek.
fn kanban_widths(room: f32, cards: &[usize]) -> Vec<f32> {
    let empty = cards.iter().filter(|count| **count == 0).count();
    let filled = (cards.len() - empty).max(1);
    let gaps = KANBAN_GAP * cards.len().saturating_sub(1) as f32;
    let share = (room - gaps - KANBAN_EMPTY * empty as f32) / filled as f32;
    let share = share.clamp(KANBAN_MIN, KANBAN_MAX);
    cards
        .iter()
        .map(|count| if *count == 0 { KANBAN_EMPTY } else { share })
        .collect()
}

/// Okraje karet ve sloupci; vpravo je místo pro posuvník, aby karty nepřekrýval.
pub(super) const CARDS_PADDING: iced::Padding = iced::Padding {
    top: 6.0,
    right: 14.0,
    bottom: 6.0,
    left: 6.0,
};
/// Mezera mezi sloupci kanbanu, šířka prázdného sloupce a meze sloupce s kartami.
const KANBAN_GAP: f32 = 10.0;
const KANBAN_EMPTY: f32 = 140.0;
const KANBAN_MIN: f32 = 200.0;
const KANBAN_MAX: f32 = 320.0;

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
            ViewMessage::Filter(filter) => {
                views.filter = filter;
                views.custom_filter = true;
            }
            ViewMessage::Preset(index) => {
                if let Some((_, filter)) = FILTERS.get(index) {
                    views.filter = (*filter).to_owned();
                }
            }
            ViewMessage::CustomFilter => views.custom_filter = !views.custom_filter,
            ViewMessage::Point(path, line) => views.pointed = Some((path, line)),
            ViewMessage::Unpoint(path, line) => {
                views.pointed.take_if(|(p, l)| *p == path && *l == line);
            }
            ViewMessage::KanbanBy(by) => views.kanban_by = by,
            ViewMessage::CalendarMode(mode) => views.calendar = mode,
            ViewMessage::CalendarShift(0) => views.anchor = crate::clock::today(),
            ViewMessage::CalendarShift(delta) => {
                let anchor = views.anchor;
                views.anchor = match views.calendar {
                    CalendarMode::Month => add_months(anchor, i64::from(delta)),
                    CalendarMode::Week => add_days(anchor, 7 * i64::from(delta)),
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
        let today = crate::clock::today();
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
                        fields.due = Some(day.strftime(DATE_FORMAT).to_string());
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
            today: crate::clock::today(),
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

    /// Otevřené úkoly s jejich dnem v Agendě, seřazené podle dne a priority. Z tohoto výpočtu
    /// jsou sekce Agendy i počty a seznam widgetu „Úkoly dnes“ na ploše Domů.
    pub(crate) fn agenda_tasks(&self) -> Vec<(&IndexedTask, Date)> {
        let statuses = &self.editor.tasks().statuses;
        let today = crate::clock::today();
        let mut open: Vec<(&IndexedTask, Date)> = self
            .tasks
            .all
            .iter()
            .filter(|t| statuses.kind(t.status).is_open())
            .filter_map(|t| Some((t, agenda_date(t, today)?)))
            .collect();
        open.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.priority.cmp(&a.0.priority)));
        open
    }

    /// Kolik otevřených úkolů je na dnešek a kolik po termínu.
    pub(crate) fn today_counts(&self) -> (usize, usize) {
        let today = crate::clock::today();
        let tasks = self.agenda_tasks();
        let due = tasks.iter().filter(|(_, day)| *day == today).count();
        let overdue = tasks.iter().filter(|(_, day)| *day < today).count();
        (due, overdue)
    }

    /// Hotové filtry jako segmenty a pod „Vlastní dotaz“ pole dotazu. Dotaz, který žádnému
    /// hotovému filtru neodpovídá, je vidět vždy.
    fn filter_bar(&self) -> Element<'_, Message> {
        let msg = |m: ViewMessage| Message::View(m);
        let current = self.views.filter.trim();
        let preset = FILTERS.iter().any(|(_, filter)| *filter == current);
        let open = self.views.custom_filter || !preset;
        let segments = FILTERS
            .iter()
            .enumerate()
            .map(|(index, (label, filter))| {
                (
                    (*label).to_owned(),
                    *filter == current,
                    msg(ViewMessage::Preset(index)),
                    None,
                )
            })
            .collect();
        let mut bar = column![
            row![
                self.segmented(segments),
                self.small_link("Vlastní dotaz", open, msg(ViewMessage::CustomFilter)),
            ]
            .spacing(16)
            .align_y(iced::Alignment::Center)
        ]
        .spacing(6);
        if open {
            // Popisek: dotaz je v angličtině pluginu Tasks (UX-38).
            bar = bar.push(
                text("Syntaxe pluginu Tasks, pokyny oddělené ; (např. not done; due before tomorrow)")
                    .font(self.ui_font.font)
                    .size(style::small_size(self.theme.font.size))
                    .color(style::color(self.theme.colors.fg)),
            );
            let theme = self.theme.clone();
            bar = bar.push(
                text_input("not done; due before tomorrow", &self.views.filter)
                    .font(self.ui_font.font)
                    .size(self.theme.font.size)
                    .padding([3, 6])
                    .style(move |_, status| style::field(&theme, status))
                    .on_input(move |v| msg(ViewMessage::Filter(v))),
            );
        }
        bar.into()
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
            header = header.push(self.filter_bar());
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
    /// klik bez přesunu otevře poznámku na řádku úkolu. `compact` = šířka karty v měsíci: karta
    /// je jeden řádek a název se zkrátí výpustkou.
    fn task_card<'a>(
        &'a self,
        task: &'a IndexedTask,
        from: Option<DropTarget>,
        compact: Option<f32>,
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
        // Údaje karty: každý drží pohromadě, na další řádek přejde celý.
        let mut meta: Vec<(String, samar_theme::Rgba)> = Vec::new();
        if let Some(due) = &task.due {
            if is_overdue(task, kind.is_open(), crate::clock::today()) {
                meta.push((format!("📅 {due}"), colors.error));
                meta.push(("po termínu".to_owned(), colors.error));
            } else {
                meta.push((format!("📅 {due}"), colors.muted));
            }
        } else if let Some(scheduled) = &task.scheduled {
            meta.push((format!("⏳ {scheduled}"), colors.muted));
        }
        // Ikona opakování patří k termínu, bez něj k názvu poznámky: sama by zabrala řádek.
        let mut note = stem_of(&task.path).to_owned();
        if task.recurrence.is_some() {
            match meta.first_mut() {
                Some((date, _)) => date.push_str(" 🔁"),
                None => note = format!("🔁 {note}"),
            }
        }
        let title_color = if kind.is_open() {
            colors.fg
        } else {
            colors.muted
        };
        let timing = self.module_on(super::modules::TIME);
        let tracked = timing && self.is_tracked(&task.path, &task.title);
        let pointed = self
            .views
            .pointed
            .as_ref()
            .is_some_and(|(path, line)| *path == task.path && *line == task.line);
        // Měření času jen se zapnutým modulem Čas; v měsíci až pod ukazatelem (nebo když běží),
        // aby název nepřekrývalo.
        let show_track = timing && (compact.is_none() || pointed || tracked);
        let track_label = if tracked { "■" } else { "⏱" };
        let font = self.ui_font.font;
        let title: Element<'_, Message> = match compact {
            // V měsíci je karta jen jeden řádek menším písmem.
            Some(width) => {
                let small = size * 0.85;
                // Okraje karty, zaškrtávátko a mezera, případně tlačítko měření s mezerou.
                let mut room = width - 12.0 - size * 0.9 - 6.0 - 2.0;
                if show_track {
                    room -= text_width(track_label, font, size) + 6.0;
                }
                let shown = ellipsize(&task.title, font, small, room.max(0.0));
                let short = shown != task.title;
                let label = text(shown)
                    .font(font)
                    .size(small)
                    .color(style::color(title_color))
                    .wrapping(text::Wrapping::None);
                if short {
                    self.with_bubble(label, task.title.clone(), None)
                } else {
                    label.into()
                }
            }
            None => text(task.title.clone())
                .font(font)
                .size(size)
                .color(style::color(title_color))
                .into(),
        };
        let mut content = column![title];
        if compact.is_none() {
            let detail = |content: String, color| {
                text(content)
                    .font(font)
                    .size(style::small_size(size))
                    .color(style::color(color))
            };
            if !meta.is_empty() {
                let mut line = row![].spacing(8);
                for (label, color) in meta {
                    line = line.push(detail(label, color).wrapping(text::Wrapping::None));
                }
                content = content.push(line.wrap().vertical_spacing(2.0));
            }
            content = content.push(detail(note, colors.muted));
        }
        let dragged = Dragged {
            path: task.path.clone(),
            line: task.line,
            text: task.title.clone(),
            from,
        };
        let border = style::color(colors.border);
        let mut line = row![
            check,
            mouse_area(content.width(Length::Fill))
                .on_press(Message::View(ViewMessage::DragStart(dragged)))
                .interaction(iced::mouse::Interaction::Grab),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Start);
        if show_track {
            let track = self.small_link(
                track_label,
                tracked,
                Message::Time(super::time::TimeMessage::Track {
                    note: task.path.clone(),
                    task: task.title.clone(),
                }),
            );
            let tip = if tracked {
                "Zastavit měření času"
            } else {
                "Měřit čas úkolu"
            };
            line = line.push(self.with_tip(track, tip.to_owned()));
        }
        let card = container(line)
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
        mouse_area(card)
            .on_enter(Message::View(ViewMessage::Point(
                task.path.clone(),
                task.line,
            )))
            .on_exit(Message::View(ViewMessage::Unpoint(
                task.path.clone(),
                task.line,
            )))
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
            today: crate::clock::today(),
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
                list = list.push(self.task_card(&all[*index], None, None));
            }
        }
        list = list.push(self.label(plural(result.total, "úkol", "úkoly", "úkolů"), colors.muted));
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
        let tasks = tasks.to_vec();
        let board = iced::widget::responsive(move |size| {
            self.kanban_columns(&columns, &tasks, by, size.width)
        });
        column![switch, board].spacing(8).into()
    }

    /// Sloupce kanbanu vedle sebe v šířce `room`; co se nevejde, jde odrolovat lištou dole.
    fn kanban_columns<'a>(
        &'a self,
        columns: &[DropTarget],
        tasks: &[&'a IndexedTask],
        by: KanbanBy,
        room: f32,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let statuses = &self.editor.tasks().statuses;
        let counts: Vec<usize> = columns
            .iter()
            .map(|target| {
                tasks
                    .iter()
                    .filter(|t| columns_of(t, by).contains(target))
                    .count()
            })
            .collect();
        let mut board = row![].spacing(KANBAN_GAP);
        for (target, width) in columns.iter().zip(kanban_widths(room, &counts)) {
            let target = target.clone();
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
                column_body = column_body.push(self.task_card(task, Some(target.clone()), None));
            }
            board = board.push(
                container(self.drop_zone(target, self.scroll(column_body.padding(CARDS_PADDING))))
                    .width(Length::Fixed(width))
                    .height(Length::Fill),
            );
        }
        let theme = self.theme.clone();
        let base = self.theme();
        let muted = style::color(colors.muted);
        scrollable(board)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::default().spacing(4),
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| {
                // Lišta je vidět i bez najetí: jinak by nebylo poznat, že vpravo něco je.
                let mut style = style::scroll(&theme, &base, status);
                style.horizontal_rail.scroller.background = muted.into();
                style
            })
            .into()
    }

    /// Kalendář: měsíc (mřížka 6 × 7) nebo týden (7 sloupců); úkol je u svého termínu (jinak
    /// naplánování, jinak začátku). Přetažení na jiný den změní termín.
    fn calendar_view<'a>(&'a self, tasks: &[&'a IndexedTask]) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let msg = |m: ViewMessage| Message::View(m);
        let mode = self.views.calendar;
        let anchor = self.views.anchor;
        let (first, weeks) = match mode {
            CalendarMode::Month => (self.week_start.first(anchor.first_of_month()), 6),
            CalendarMode::Week => (self.week_start.first(anchor), 1),
        };
        let title = match mode {
            CalendarMode::Month => {
                format!(
                    "{} {}",
                    MONTHS[anchor.month().unsigned_abs() as usize - 1],
                    anchor.year()
                )
            }
            CalendarMode::Week => {
                let last = add_days(first, 6).unwrap_or(first);
                format!(
                    "{} – {}",
                    first.strftime("%-d. %-m."),
                    last.strftime("%-d. %-m. %Y")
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
        let undated = tasks.iter().filter(|t| task_date(t).is_none()).count();
        let tasks = tasks.to_vec();
        let grid = iced::widget::responsive(move |size| {
            self.calendar_grid(&tasks, first, weeks, size.width)
        });
        column![
            header,
            grid,
            self.label(
                format!(
                    "Bez data: {} (jen v seznamu a kanbanu)",
                    plural(undated, "úkol", "úkoly", "úkolů")
                ),
                colors.muted
            ),
        ]
        .spacing(8)
        .into()
    }

    /// Mřížka dnů kalendáře od prvního dne týdne `first` v šířce `room`.
    fn calendar_grid<'a>(
        &'a self,
        tasks: &[&'a IndexedTask],
        first: Date,
        weeks: i64,
        room: f32,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let mode = self.views.calendar;
        let anchor = self.views.anchor;
        let today = crate::clock::today();
        // Karta v buňce: šířka buňky bez mezer mezi buňkami a vnitřních okrajů.
        let card = ((room - 6.0 * 4.0) / 7.0 - 8.0).max(0.0);
        let mut names = row![].spacing(4);
        for name in self.week_start.names() {
            names = names.push(
                container(self.label(name, colors.muted))
                    .width(Length::Fill)
                    .align_x(iced::Alignment::Center),
            );
        }
        let mut grid = column![names].spacing(4);
        for week in 0..weeks {
            let mut cells = row![].spacing(4).height(Length::Fill);
            for weekday in 0..7 {
                let Some(day) = add_days(first, week * 7 + weekday) else {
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
                let compact = (mode == CalendarMode::Month).then_some(card);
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
        grid.height(Length::Fill).into()
    }

    /// Agenda otevřených úkolů: po termínu, dnes, zítra a příštích 7 dní.
    fn agenda_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let today = crate::clock::today();
        let tomorrow = today.tomorrow().unwrap_or(today);
        let week_end = add_days(today, 7).unwrap_or(today);
        let open = self.agenda_tasks();
        // Do které sekce den patří: 0 po termínu, 1 dnes, 2 zítra, 3 příštích 7 dní.
        let section = |day: Date| match day {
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
                list = list.push(self.task_card(task, None, None));
            }
        }
        self.scroll(list.padding(iced::Padding::ZERO.right(14)))
    }
}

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
        let day = Date::new(2026, 12, 1).expect("datum");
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
        app.views.anchor = Date::new(2026, 1, 31).expect("datum");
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
    fn ready_filters_select_the_same_tasks_as_the_agenda() {
        let mut app = app();
        let today = crate::clock::today();
        let day =
            |shift: i64| add_days(today, shift).map(|day| day.strftime(DATE_FORMAT).to_string());
        let task = |title: &str, status: char, due: Option<String>, scheduled: Option<String>| {
            IndexedTask {
                title: title.to_owned(),
                status,
                due,
                scheduled,
                ..indexed_blank()
            }
        };
        app.tasks.all = Arc::new(vec![
            task("dnes", ' ', day(0), None),
            task("včera", ' ', day(-1), None),
            task("zítra", ' ', day(1), None),
            task("naplánovaný dřív", ' ', None, day(-3)),
            task("naplánovaný dřív, termín zítra", ' ', day(1), day(-3)),
            task("hotový včera", 'x', day(-1), None),
            task("bez data", ' ', None, None),
        ]);
        let mut titles = |preset: usize| -> Vec<String> {
            app.view_message(ViewMessage::Preset(preset));
            let tasks = app.filtered_tasks().expect("dotaz");
            let mut titles: Vec<String> = tasks.iter().map(|t| t.title.clone()).collect();
            titles.sort();
            titles
        };
        assert_eq!(titles(0).len(), 6);
        assert_eq!(titles(1), ["dnes", "naplánovaný dřív"]);
        assert_eq!(titles(2), ["včera"]);
        assert_eq!(titles(3).len(), 7);
        assert_eq!(app.today_counts(), (2, 1));
        assert!(is_overdue(&app.tasks.all[1], true, today));
        assert!(!is_overdue(&app.tasks.all[5], false, today));
        // Hotový filtr pole dotazu neotevře, psaní do něj ho nechá otevřené.
        assert!(!app.views.custom_filter);
        app.view_message(ViewMessage::Filter("not done".into()));
        assert!(app.views.custom_filter);
    }

    #[test]
    fn empty_kanban_columns_are_narrow_and_four_columns_fit() {
        let widths = kanban_widths(900.0, &[5, 0, 3, 0]);
        assert_eq!((widths[1], widths[3]), (KANBAN_EMPTY, KANBAN_EMPTY));
        assert!(widths[0] > KANBAN_EMPTY && widths[0] == widths[2]);
        let total: f32 = widths.iter().sum::<f32>() + 3.0 * KANBAN_GAP;
        assert!(total <= 900.0, "{total}");
        // V úzkém okně sloupce s kartami zůstanou čitelné a zbytek se odroluje.
        assert_eq!(kanban_widths(400.0, &[1, 1, 1, 1]), [KANBAN_MIN; 4]);
        assert!(kanban_widths(400.0, &[]).is_empty());
    }

    #[test]
    fn agenda_uses_due_then_scheduled_and_ignores_start() {
        let today = Date::new(2026, 11, 12).expect("datum");
        let task = |due: Option<&str>, scheduled: Option<&str>, start: Option<&str>| IndexedTask {
            due: due.map(str::to_owned),
            scheduled: scheduled.map(str::to_owned),
            start: start.map(str::to_owned),
            ..indexed_blank()
        };
        let day = |d: &str| Date::strptime(DATE_FORMAT, d).ok();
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
