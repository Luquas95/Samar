//! Dialog úkolu: vytvoření nového úkolu nebo úprava úkolu na řádku kurzoru. Pole odpovídají
//! syntaxi Tasks (popis, stav, priorita, opakování, data, ID, závislosti); data se dají
//! napsat (`RRRR-MM-DD`) nebo vybrat v kalendáři. Uložení zapíše řádek jako jednu úpravu
//! editoru (`samar_md::TaskFields::render`). Odložení a změna priority bez dialogu jsou
//! příkazy v paletě (`task-postpone-*`, `task-priority-*`).

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use iced::widget::{
    Space, button, column, container, mouse_area, pick_list, row, text, text_input,
};
use iced::{Element, Length};
use samar_md::{Priority, Recurrence, TaskFields, TaskStatus};

use super::{Message, Samar};
use crate::style;

const DATE_FORMAT: &str = "%Y-%m-%d";

/// Datum v dialogu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DateSlot {
    Due,
    Scheduled,
    Start,
    Created,
    Done,
    Cancelled,
}

impl DateSlot {
    const ALL: [Self; 6] = [
        Self::Due,
        Self::Scheduled,
        Self::Start,
        Self::Created,
        Self::Done,
        Self::Cancelled,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Due => "📅 Termín",
            Self::Scheduled => "⏳ Naplánováno",
            Self::Start => "🛫 Začátek",
            Self::Created => "➕ Vytvořeno",
            Self::Done => "✅ Hotovo",
            Self::Cancelled => "❌ Zrušeno",
        }
    }

    fn get(self, fields: &TaskFields) -> &Option<String> {
        match self {
            Self::Due => &fields.due,
            Self::Scheduled => &fields.scheduled,
            Self::Start => &fields.start,
            Self::Created => &fields.created,
            Self::Done => &fields.done,
            Self::Cancelled => &fields.cancelled,
        }
    }

    fn get_mut(self, fields: &mut TaskFields) -> &mut Option<String> {
        match self {
            Self::Due => &mut fields.due,
            Self::Scheduled => &mut fields.scheduled,
            Self::Start => &mut fields.start,
            Self::Created => &mut fields.created,
            Self::Done => &mut fields.done,
            Self::Cancelled => &mut fields.cancelled,
        }
    }
}

/// Volba priority v rozbalovacím seznamu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PriorityChoice(Option<Priority>);

impl std::fmt::Display for PriorityChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Some(Priority::Highest) => "🔺 Nejvyšší",
            Some(Priority::High) => "⏫ Vysoká",
            Some(Priority::Medium) => "🔼 Střední",
            None => "Žádná",
            Some(Priority::Low) => "🔽 Nízká",
            Some(Priority::Lowest) => "⏬ Nejnižší",
        })
    }
}

const PRIORITIES: [PriorityChoice; 6] = [
    PriorityChoice(Some(Priority::Highest)),
    PriorityChoice(Some(Priority::High)),
    PriorityChoice(Some(Priority::Medium)),
    PriorityChoice(None),
    PriorityChoice(Some(Priority::Low)),
    PriorityChoice(Some(Priority::Lowest)),
];

/// Volba stavu v rozbalovacím seznamu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StatusChoice(TaskStatus);

impl std::fmt::Display for StatusChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.0.symbol, self.0.name)
    }
}

/// Zpráva dialogu.
#[derive(Debug, Clone)]
pub(crate) enum DialogMessage {
    Description(String),
    Status(StatusChoice),
    Priority(PriorityChoice),
    Recurrence(String),
    Id(String),
    Depends(String),
    Date(DateSlot, String),
    /// Ukáže nebo skryje kalendář u data.
    Pick(DateSlot),
    /// Den vybraný v kalendáři (nebo rychlou volbou).
    PickDay(DateSlot, NaiveDate),
    /// Posun kalendáře o měsíce.
    Month(i32),
    Clear(DateSlot),
    Save,
    Cancel,
}

/// Otevřený dialog.
#[derive(Debug, Clone)]
pub(crate) struct TaskDialog {
    /// Řádek upravovaného úkolu; `None` = nový úkol za řádkem `anchor`.
    line: Option<usize>,
    anchor: usize,
    prefix: String,
    fields: TaskFields,
    depends: String,
    picking: Option<DateSlot>,
    /// První den měsíce v kalendáři.
    month: NaiveDate,
    error: Option<String>,
}

pub(crate) fn description_id() -> iced::widget::Id {
    iced::widget::Id::new("task-dialog-description")
}

fn first_of_month(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

impl TaskDialog {
    /// Dialog pro úkol na řádku `line` s textem `text`, jinak pro nový úkol za ním. Nový úkol
    /// převezme odsazení a odrážku řádku, je-li to položka seznamu.
    pub fn open(line: usize, text: &str, today: NaiveDate) -> Self {
        let month = first_of_month(today);
        match TaskFields::from_line(text) {
            Some((prefix, fields)) => Self {
                line: Some(line),
                anchor: line,
                depends: fields.depends_on.join(", "),
                prefix,
                fields,
                picking: None,
                month,
                error: None,
            },
            None => {
                let indent: String = text.chars().take_while(|c| c.is_whitespace()).collect();
                Self {
                    line: None,
                    anchor: line,
                    prefix: format!("{indent}- ["),
                    fields: TaskFields::default(),
                    depends: String::new(),
                    picking: None,
                    month,
                    error: None,
                }
            }
        }
    }

    /// Text úkolu po uložení, nebo chyba (neplatné datum či opakování, prázdný popis).
    fn render(&self) -> Result<String, String> {
        if self.fields.description.trim().is_empty() {
            return Err("Úkol potřebuje popis.".to_owned());
        }
        for slot in DateSlot::ALL {
            if let Some(value) = slot.get(&self.fields).as_deref().map(str::trim)
                && !value.is_empty()
                && NaiveDate::parse_from_str(value, DATE_FORMAT).is_err()
            {
                return Err(format!(
                    "{}: „{value}“ není datum RRRR-MM-DD.",
                    slot.label()
                ));
            }
        }
        if let Some(rule) = self.fields.recurrence.as_deref().map(str::trim)
            && !rule.is_empty()
            && Recurrence::parse(rule).is_none()
        {
            return Err(format!(
                "Opakování „{rule}“ neznám (např. every week, every month on the 1st)."
            ));
        }
        let mut fields = self.fields.clone();
        fields.depends_on = samar_md::dependencies(&self.depends);
        Ok(fields.render(&self.prefix))
    }

    /// Zpracuje zprávu; vrací `Some(text)` při uložení (text řádku úkolu).
    fn update(&mut self, message: DialogMessage) -> Option<String> {
        let blank = |value: String| (!value.trim().is_empty()).then_some(value);
        match message {
            DialogMessage::Description(value) => self.fields.description = value,
            DialogMessage::Status(choice) => self.fields.status = choice.0.symbol,
            DialogMessage::Priority(choice) => self.fields.priority = choice.0,
            DialogMessage::Recurrence(value) => self.fields.recurrence = blank(value),
            DialogMessage::Id(value) => self.fields.id = blank(value),
            DialogMessage::Depends(value) => self.depends = value,
            DialogMessage::Date(slot, value) => *slot.get_mut(&mut self.fields) = blank(value),
            DialogMessage::Pick(slot) => {
                self.picking = (self.picking != Some(slot)).then_some(slot);
                if let Some(day) = slot
                    .get(&self.fields)
                    .as_deref()
                    .and_then(|d| NaiveDate::parse_from_str(d, DATE_FORMAT).ok())
                {
                    self.month = first_of_month(day);
                }
            }
            DialogMessage::PickDay(slot, day) => {
                *slot.get_mut(&mut self.fields) = Some(day.format(DATE_FORMAT).to_string());
                self.picking = None;
            }
            DialogMessage::Month(delta) => {
                let months = Months::new(delta.unsigned_abs());
                let moved = if delta < 0 {
                    self.month.checked_sub_months(months)
                } else {
                    self.month.checked_add_months(months)
                };
                self.month = moved.unwrap_or(self.month);
            }
            DialogMessage::Clear(slot) => *slot.get_mut(&mut self.fields) = None,
            DialogMessage::Save => match self.render() {
                Ok(text) => return Some(text),
                Err(error) => self.error = Some(error),
            },
            DialogMessage::Cancel => {}
        }
        None
    }
}

const WEEKDAYS: [&str; 7] = ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"];
const MONTHS: [&str; 12] = [
    "leden",
    "únor",
    "březen",
    "duben",
    "květen",
    "červen",
    "červenec",
    "srpen",
    "září",
    "říjen",
    "listopad",
    "prosinec",
];

impl Samar {
    /// Otevře dialog pro úkol na řádku kurzoru (nebo nový úkol za ním).
    pub(super) fn open_task_dialog(&mut self) {
        if !self.editor.is_editable() || self.workspace.is_none() {
            return;
        }
        let line = self.editor.cursor_line();
        let text = self.editor.line_text(line);
        let text = text.trim_end_matches('\r');
        self.overlay = None;
        self.task_dialog = Some(TaskDialog::open(
            line,
            text,
            chrono::Local::now().date_naive(),
        ));
    }

    pub(super) fn task_dialog_message(&mut self, message: DialogMessage) {
        let Some(dialog) = &mut self.task_dialog else {
            return;
        };
        if matches!(message, DialogMessage::Cancel) {
            self.task_dialog = None;
            return;
        }
        let Some(text) = dialog.update(message) else {
            return;
        };
        let (line, anchor) = (dialog.line, dialog.anchor);
        self.task_dialog = None;
        let revision = self.editor.editor().revision();
        match line {
            Some(line) => {
                self.editor
                    .replace_line(line, |_| Some(text.clone()), false, true);
            }
            // Prázdný řádek se nahradí, jinak se úkol vloží pod něj.
            None if self.editor.line_text(anchor).trim().is_empty() => {
                self.editor
                    .replace_line(anchor, |_| Some(text.clone()), false, true);
            }
            None => self.editor.insert_line_after(anchor, &text),
        }
        if self.editor.editor().revision() != revision {
            self.touch_autosave();
        }
    }

    pub(crate) fn task_dialog_view<'a>(&'a self, dialog: &'a TaskDialog) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let msg = |m: DialogMessage| Message::TaskDialog(m);
        let input = |placeholder: &str, value: &str| {
            text_input(placeholder, value)
                .font(font)
                .size(size)
                .padding([3, 6])
        };
        let field = |label: &'a str, content: Element<'a, Message>| -> Element<'a, Message> {
            row![
                container(self.label(label, colors.muted)).width(Length::Fixed(130.0)),
                content
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into()
        };

        let title = if dialog.line.is_some() {
            "Upravit úkol"
        } else {
            "Nový úkol"
        };
        let mut body = column![self.label(title, colors.accent)].spacing(6);
        body = body.push(field(
            "Popis",
            input("Co je potřeba udělat", &dialog.fields.description)
                .id(description_id())
                .on_input(move |v| msg(DialogMessage::Description(v)))
                .on_submit(msg(DialogMessage::Save))
                .into(),
        ));
        let statuses: Vec<StatusChoice> = self
            .editor
            .tasks()
            .statuses
            .all()
            .iter()
            .filter(|s| s.symbol != 'X')
            .cloned()
            .map(StatusChoice)
            .collect();
        let current = StatusChoice(self.editor.tasks().statuses.get(dialog.fields.status));
        body = body.push(field(
            "Stav",
            pick_list(statuses, Some(current), move |c| {
                msg(DialogMessage::Status(c))
            })
            .font(font)
            .text_size(size)
            .padding([2, 6])
            .into(),
        ));
        body = body.push(field(
            "Priorita",
            pick_list(
                PRIORITIES,
                Some(PriorityChoice(dialog.fields.priority)),
                move |c| msg(DialogMessage::Priority(c)),
            )
            .font(font)
            .text_size(size)
            .padding([2, 6])
            .into(),
        ));
        let recurrence = dialog.fields.recurrence.clone().unwrap_or_default();
        let rule_hint = match recurrence.trim() {
            "" => String::new(),
            rule => match Recurrence::parse(rule) {
                Some(_) => "✓".to_owned(),
                None => "neznámé pravidlo".to_owned(),
            },
        };
        body = body.push(field(
            "🔁 Opakování",
            row![
                input("every week, every month on the 1st…", &recurrence)
                    .on_input(move |v| msg(DialogMessage::Recurrence(v)))
                    .on_submit(msg(DialogMessage::Save)),
                self.label(rule_hint, colors.muted),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
        ));
        let today = chrono::Local::now().date_naive();
        for slot in DateSlot::ALL {
            let value = slot.get(&dialog.fields).clone().unwrap_or_default();
            body = body.push(field(
                slot.label(),
                row![
                    input("RRRR-MM-DD", &value)
                        .width(Length::Fixed(140.0))
                        .on_input(move |v| msg(DialogMessage::Date(slot, v)))
                        .on_submit(msg(DialogMessage::Save)),
                    self.link_small(
                        "Kalendář",
                        dialog.picking == Some(slot),
                        msg(DialogMessage::Pick(slot))
                    ),
                    self.link_small("Dnes", false, msg(DialogMessage::PickDay(slot, today))),
                    self.link_small(
                        "Zítra",
                        false,
                        msg(DialogMessage::PickDay(
                            slot,
                            today.succ_opt().unwrap_or(today)
                        )),
                    ),
                    self.link_small("×", false, msg(DialogMessage::Clear(slot))),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
            ));
            if dialog.picking == Some(slot) {
                body = body.push(row![
                    Space::new().width(Length::Fixed(138.0)),
                    self.calendar(dialog, slot, today)
                ]);
            }
        }
        body = body.push(field(
            "🆔 ID",
            input(
                "např. abc123",
                dialog.fields.id.as_deref().unwrap_or_default(),
            )
            .on_input(move |v| msg(DialogMessage::Id(v)))
            .on_submit(msg(DialogMessage::Save))
            .into(),
        ));
        body = body.push(field(
            "⛔ Závisí na",
            input("ID úkolů oddělená čárkou", &dialog.depends)
                .on_input(move |v| msg(DialogMessage::Depends(v)))
                .on_submit(msg(DialogMessage::Save))
                .into(),
        ));
        if let Some(error) = &dialog.error {
            body = body.push(self.label(error.clone(), colors.error));
        }
        body = body.push(
            row![
                self.link_small("Uložit", true, msg(DialogMessage::Save)),
                self.link_small("Zrušit", false, msg(DialogMessage::Cancel)),
            ]
            .spacing(16),
        );

        let border = style::color(colors.border);
        let background = style::color(colors.bg);
        let panel = container(body)
            .padding(14)
            .width(Length::Fixed(640.0))
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(background)),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            });
        mouse_area(
            container(mouse_area(panel).on_press(Message::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([60, 0])
                .align_x(iced::Alignment::Center),
        )
        .on_press(msg(DialogMessage::Cancel))
        .into()
    }

    /// Měsíční kalendář pro výběr dne: hlavička s posunem měsíců a mřížka dnů od pondělí.
    fn calendar<'a>(
        &'a self,
        dialog: &'a TaskDialog,
        slot: DateSlot,
        today: NaiveDate,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let msg = |m: DialogMessage| Message::TaskDialog(m);
        let month = dialog.month;
        let selected = slot
            .get(&dialog.fields)
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, DATE_FORMAT).ok());
        let name = MONTHS[month.month0() as usize];
        // Velké písmeno jako v ostatních kalendářích (UX-30).
        let mut chars = name.chars();
        let name: String = chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
        let mut grid = column![
            row![
                self.with_tip(
                    self.link_small("‹", false, msg(DialogMessage::Month(-1))),
                    samar_core::tips::MONTH_PREVIOUS.label.to_owned(),
                ),
                container(self.label(format!("{name} {}", month.year()), colors.accent))
                    .width(Length::Fixed(160.0))
                    .align_x(iced::Alignment::Center),
                self.with_tip(
                    self.link_small("›", false, msg(DialogMessage::Month(1))),
                    samar_core::tips::MONTH_NEXT.label.to_owned(),
                ),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
        ]
        .spacing(2);
        let mut header = row![].spacing(2);
        for day in WEEKDAYS {
            header = header.push(
                container(self.label(day, colors.muted))
                    .width(Length::Fixed(32.0))
                    .align_x(iced::Alignment::Center),
            );
        }
        grid = grid.push(header);
        let start = month.week(Weekday::Mon).first_day();
        for week in 0..6u64 {
            let mut cells = row![].spacing(2);
            for weekday in 0..7u64 {
                let Some(day) = start.checked_add_days(Days::new(week * 7 + weekday)) else {
                    continue;
                };
                let color = if Some(day) == selected {
                    colors.bg
                } else if day.month() != month.month() {
                    colors.muted
                } else {
                    colors.fg
                };
                let active = Some(day) == selected;
                let is_today = day == today;
                let theme = self.theme.clone();
                cells = cells.push(
                    button(
                        text(day.day().to_string())
                            .font(self.ui_font.font)
                            .size(self.theme.font.size)
                            .color(style::color(color))
                            .width(Length::Fill)
                            .align_x(iced::Alignment::Center),
                    )
                    .width(Length::Fixed(32.0))
                    .padding([2, 0])
                    .on_press(msg(DialogMessage::PickDay(slot, day)))
                    .style(move |_, status| {
                        let mut base = style::flat_button(&theme, active, status);
                        if active {
                            base.background =
                                Some(iced::Background::Color(style::color(theme.colors.accent)));
                        } else if is_today {
                            base.border = iced::Border {
                                color: style::color(theme.colors.accent),
                                width: 1.0,
                                radius: 2.0.into(),
                            };
                        }
                        base
                    }),
                );
            }
            grid = grid.push(cells);
        }
        container(grid).padding([4, 0]).into()
    }

    /// Malé textové tlačítko (bez roztažení na šířku).
    pub(super) fn link_small<'a>(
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 11).expect("datum")
    }

    #[test]
    fn editing_an_existing_task_keeps_prefix_and_fields() {
        let mut dialog = TaskDialog::open(3, "  - [ ] Napsat 📅 2026-11-20 ⛔ a1", today());
        assert_eq!(dialog.depends, "a1");
        dialog.update(DialogMessage::Priority(PriorityChoice(Some(
            Priority::High,
        ))));
        dialog.update(DialogMessage::PickDay(DateSlot::Scheduled, today()));
        dialog.update(DialogMessage::Depends("a1, b2".into()));
        assert_eq!(
            dialog.update(DialogMessage::Save).as_deref(),
            Some("  - [ ] Napsat ⛔ a1,b2 ⏫ ⏳ 2026-11-11 📅 2026-11-20")
        );
    }

    #[test]
    fn new_task_validation_and_calendar_navigation() {
        let mut dialog = TaskDialog::open(0, "\tobyčejný text", today());
        assert_eq!(dialog.line, None);
        assert_eq!(dialog.update(DialogMessage::Save), None);
        assert!(dialog.error.is_some());
        dialog.update(DialogMessage::Description("Zavolat".into()));
        dialog.update(DialogMessage::Date(DateSlot::Due, "zítra".into()));
        assert_eq!(dialog.update(DialogMessage::Save), None);
        dialog.update(DialogMessage::Clear(DateSlot::Due));
        dialog.update(DialogMessage::Recurrence("každý den".into()));
        assert_eq!(dialog.update(DialogMessage::Save), None);
        dialog.update(DialogMessage::Recurrence("every day".into()));
        assert_eq!(
            dialog.update(DialogMessage::Save).as_deref(),
            Some("\t- [ ] Zavolat 🔁 every day")
        );
        dialog.update(DialogMessage::Month(-11));
        assert_eq!(
            dialog.month,
            NaiveDate::from_ymd_opt(2025, 12, 1).expect("datum")
        );
        dialog.update(DialogMessage::Pick(DateSlot::Start));
        assert_eq!(dialog.picking, Some(DateSlot::Start));
        dialog.update(DialogMessage::Pick(DateSlot::Start));
        assert_eq!(dialog.picking, None);
    }
}
