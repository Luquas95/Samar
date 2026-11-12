//! Denní, týdenní a měsíční poznámky (modul `daily-notes`) a kalendář v pravém panelu
//! (modul `calendar`). Cesta poznámky je složka + datum ve formátu moment.js, nová poznámka
//! vzniká ze šablony (`[daily-notes] template`).

use std::collections::HashSet;

use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, Weekday};
use iced::widget::{button, column, container, row, text};
use iced::{Element, Length, Task};
use samar_core::{Period, PeriodicNotes};

use super::templates::TemplateTarget;
use super::{Message, Samar};
use crate::style;

const WEEKDAYS: [&str; 7] = ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DailyMessage {
    /// Otevře (nebo založí) poznámku období, do kterého patří den.
    Open(Period, NaiveDate),
    /// Totéž pro dnešek (příkazy `daily-note`, `weekly-note`, `monthly-note`).
    OpenCurrent(Period),
    /// Posun kalendáře o měsíce.
    Month(i32),
    /// Kalendář na aktuální měsíc.
    Today,
}

/// Stav kalendáře: zobrazený měsíc a které poznámky v něm existují.
#[derive(Debug, Default)]
pub(crate) struct Calendar {
    /// První den zobrazeného měsíce (`None` = aktuální měsíc).
    month: Option<NaiveDate>,
    days: HashSet<NaiveDate>,
    /// Pondělí týdnů s týdenní poznámkou.
    weeks: HashSet<NaiveDate>,
    month_note: bool,
}

/// První den období, do kterého patří `date` (týden začíná pondělím).
pub(crate) fn period_start(period: Period, date: NaiveDate) -> NaiveDate {
    match period {
        Period::Day => date,
        Period::Week => date.week(Weekday::Mon).first_day(),
        Period::Month => date.with_day(1).unwrap_or(date),
    }
}

/// Cesta poznámky období od kořene vaultu (`Denní/2026-11-12.md`).
pub(crate) fn periodic_path(notes: &PeriodicNotes, period: Period, date: NaiveDate) -> String {
    let start = period_start(period, date).and_time(NaiveTime::MIN);
    let name = samar_template::format_date(start, &notes.format);
    let name = name.trim_matches('/');
    if notes.folder.is_empty() {
        format!("{name}.md")
    } else {
        format!("{}/{name}.md", notes.folder)
    }
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Prvních 42 dnů mřížky měsíce (od pondělí týdne s prvním dnem).
fn grid_days(month: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let start = month.week(Weekday::Mon).first_day();
    (0..42u64).filter_map(move |offset| start.checked_add_days(Days::new(offset)))
}

impl Samar {
    pub(super) fn daily_message(&mut self, message: DailyMessage) -> Task<Message> {
        match message {
            DailyMessage::Open(period, date) => return self.open_periodic(period, date),
            DailyMessage::OpenCurrent(period) => return self.open_periodic(period, today()),
            DailyMessage::Month(delta) => {
                let month = self.calendar_month();
                let moved = if delta >= 0 {
                    month.checked_add_months(Months::new(delta.unsigned_abs()))
                } else {
                    month.checked_sub_months(Months::new(delta.unsigned_abs()))
                };
                self.calendar.month = moved.or(Some(month));
                self.refresh_calendar();
            }
            DailyMessage::Today => {
                self.calendar.month = None;
                self.refresh_calendar();
            }
        }
        Task::none()
    }

    fn calendar_month(&self) -> NaiveDate {
        self.calendar
            .month
            .unwrap_or_else(|| period_start(Period::Month, today()))
    }

    /// Otevře poznámku období; neexistuje-li, založí ji a vyplní šablonou (je-li nastavená
    /// a modul Šablony zapnutý). Šablona dostane datum začátku období a aktuální čas.
    pub(super) fn open_periodic(&mut self, period: Period, date: NaiveDate) -> Task<Message> {
        let Some(workspace) = &mut self.workspace else {
            return Task::none();
        };
        let notes = workspace.periodic(period);
        let path = periodic_path(&notes, period, date);
        if workspace.note_exists(&path) {
            self.open_note(&path);
            return Task::none();
        }
        if let Err(error) = workspace.create_note_at(&path) {
            self.notice = Some(error);
            return Task::none();
        }
        self.open_note(&path);
        self.refresh_calendar();
        match notes.template {
            Some(template) if self.module_on(super::modules::TEMPLATES) => {
                let now = period_start(period, date).and_time(chrono::Local::now().time());
                self.start_template(&template, TemplateTarget::NewNote(path), now)
            }
            _ => Task::none(),
        }
    }

    /// Přepočítá, které poznámky zobrazeného měsíce existují (jen když je kalendář vidět).
    pub(super) fn refresh_calendar(&mut self) {
        if self.panel_tab != super::bars::PanelTab::Calendar {
            return;
        }
        let month = self.calendar_month();
        let Some(workspace) = &self.workspace else {
            return;
        };
        let day_notes = workspace.periodic(Period::Day);
        let week_notes = workspace.periodic(Period::Week);
        let month_notes = workspace.periodic(Period::Month);
        let days = grid_days(month)
            .filter(|day| workspace.note_exists(&periodic_path(&day_notes, Period::Day, *day)))
            .collect();
        let weeks = grid_days(month)
            .step_by(7)
            .filter(|day| workspace.note_exists(&periodic_path(&week_notes, Period::Week, *day)))
            .collect();
        let month_note = workspace.note_exists(&periodic_path(&month_notes, Period::Month, month));
        self.calendar.days = days;
        self.calendar.weeks = weeks;
        self.calendar.month_note = month_note;
    }

    /// Kalendář denních poznámek: měsíc (klik = měsíční poznámka), čísla týdnů (týdenní)
    /// a dny (denní). Den s poznámkou je zvýrazněný, dnešek orámovaný, otevřená poznámka plná.
    pub(crate) fn daily_calendar_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let msg = Message::Daily;
        let month = self.calendar_month();
        let today = today();
        let open_note = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned());
        let day_notes = self.workspace.as_ref().map(|ws| ws.periodic(Period::Day));
        let selected = |day: NaiveDate| {
            day_notes
                .as_ref()
                .zip(open_note.as_deref())
                .is_some_and(|(notes, open)| periodic_path(notes, Period::Day, day) == open)
        };

        let cell = |label: String,
                    color: samar_theme::Rgba,
                    active: bool,
                    framed: bool,
                    message: Message|
         -> Element<'_, Message> {
            let theme = self.theme.clone();
            button(
                text(label)
                    .font(self.ui_font.font)
                    .size(size * 0.9)
                    .color(style::color(color))
                    .width(Length::Fill)
                    .align_x(iced::Alignment::Center),
            )
            .width(Length::FillPortion(1))
            .padding([2, 0])
            .on_press(message)
            .style(move |_, status| {
                let mut base = style::flat_button(&theme, active, status);
                if active {
                    base.background =
                        Some(iced::Background::Color(style::color(theme.colors.accent)));
                } else if framed {
                    base.border = iced::Border {
                        color: style::color(theme.colors.accent),
                        width: 1.0,
                        radius: 2.0.into(),
                    };
                }
                base
            })
            .into()
        };

        let title = samar_template::format_date(month.and_time(NaiveTime::MIN), "MMMM YYYY");
        let title_color = if self.calendar.month_note {
            colors.accent
        } else {
            colors.fg
        };
        let mut body = column![
            row![
                self.link_small("‹", false, msg(DailyMessage::Month(-1))),
                cell(
                    title,
                    title_color,
                    false,
                    false,
                    msg(DailyMessage::Open(Period::Month, month))
                ),
                self.link_small("›", false, msg(DailyMessage::Month(1))),
                self.link_small("Dnes", false, msg(DailyMessage::Today)),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
        ]
        .spacing(2);

        let mut header = row![].spacing(2);
        for name in std::iter::once("Týd").chain(WEEKDAYS) {
            header = header.push(
                container(
                    text(name)
                        .size(size * 0.8)
                        .color(style::color(colors.muted)),
                )
                .width(Length::FillPortion(1))
                .align_x(iced::Alignment::Center),
            );
        }
        body = body.push(header);

        let days: Vec<NaiveDate> = grid_days(month).collect();
        for week in days.chunks(7) {
            let Some(monday) = week.first().copied() else {
                continue;
            };
            let week_color = if self.calendar.weeks.contains(&monday) {
                colors.accent
            } else {
                colors.muted
            };
            let mut cells = row![cell(
                monday.iso_week().week().to_string(),
                week_color,
                false,
                false,
                msg(DailyMessage::Open(Period::Week, monday)),
            )]
            .spacing(2);
            for day in week {
                let active = selected(*day);
                let color = if active {
                    colors.bg
                } else if self.calendar.days.contains(day) {
                    colors.accent
                } else if day.month() != month.month() {
                    colors.muted
                } else {
                    colors.fg
                };
                // Den s poznámkou má tečku (barva sama v zeleném tématu nestačí).
                let label = if self.calendar.days.contains(day) {
                    format!("{}•", day.day())
                } else {
                    day.day().to_string()
                };
                cells = cells.push(cell(
                    label,
                    color,
                    active,
                    *day == today,
                    msg(DailyMessage::Open(Period::Day, *day)),
                ));
            }
            body = body.push(cells);
        }
        body = body.push(
            text("Klik na den, číslo týdne nebo měsíc otevře (nebo založí) jeho poznámku.")
                .size(size * 0.8)
                .color(style::color(colors.muted)),
        );
        body.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::bars::PanelTab;
    use crate::app::tests::{app, vault_dir};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn paths_use_the_period_start_and_format() {
        let notes = |folder: &str, format: &str| PeriodicNotes {
            folder: folder.into(),
            format: format.into(),
            template: None,
        };
        let day = date(2026, 11, 12);
        assert_eq!(
            periodic_path(&notes("", "YYYY-MM-DD"), Period::Day, day),
            "2026-11-12.md"
        );
        assert_eq!(
            periodic_path(&notes("Deník", "YYYY/MM/D. M."), Period::Day, day),
            "Deník/2026/11/12. 11..md"
        );
        assert_eq!(
            periodic_path(&notes("Týdny", "GGGG-[W]WW"), Period::Week, day),
            "Týdny/2026-W46.md"
        );
        assert_eq!(period_start(Period::Week, day), date(2026, 11, 9));
        assert_eq!(
            periodic_path(&notes("", "YYYY-MM"), Period::Month, day),
            "2026-11.md"
        );
        // Týden přes přelom roku patří do ISO roku pondělí.
        assert_eq!(
            periodic_path(&notes("", "GGGG-[W]WW"), Period::Week, date(2027, 1, 3)),
            "2026-W53.md"
        );
    }

    #[test]
    fn opening_a_day_creates_it_from_the_template_or_opens_the_existing_one() {
        let dir = vault_dir(&[
            (
                ".samar/config.toml",
                "[daily-notes]\nfolder = \"Denní\"\ntemplate = \"den\"\n",
            ),
            (
                ".samar/templates/den.md",
                "# {{date:dddd D. MMMM}}\n{{cursor}}",
            ),
            ("Denní/2026-10-23.md", "hotová\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::Daily(DailyMessage::Open(
            Period::Day,
            date(2026, 11, 12),
        )));
        let created = dir.path().join("Denní/2026-11-12.md");
        assert_eq!(
            std::fs::read_to_string(&created).unwrap(),
            "# čtvrtek 12. listopadu\n"
        );
        assert_eq!(app.editor.cursor_line(), 1);

        let _ = app.update(Message::Daily(DailyMessage::Open(
            Period::Day,
            date(2026, 10, 23),
        )));
        assert_eq!(app.editor.editor().text(), "hotová\n");

        // Týdenní poznámka bez šablony je prázdná, dnešní příkaz založí dnešek.
        let _ = app.update(Message::Daily(DailyMessage::Open(
            Period::Week,
            date(2026, 11, 12),
        )));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("2026-W46.md")).unwrap(),
            ""
        );
        let _ = app.update(Message::Daily(DailyMessage::OpenCurrent(Period::Day)));
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        assert!(dir.path().join(format!("Denní/{today}.md")).is_file());
    }

    #[test]
    fn calendar_marks_existing_notes_and_moves_between_months() {
        let dir = vault_dir(&[
            (".samar/config.toml", "[daily-notes]\nfolder = \"Denní\"\n"),
            ("Denní/2026-10-23.md", ""),
            ("2026-10.md", ""),
            ("2026-W43.md", ""),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::PanelTab(PanelTab::Calendar));
        let now = period_start(Period::Month, today());
        let months = (now.year() - 2026) * 12 + now.month() as i32 - 10;
        let _ = app.update(Message::Daily(DailyMessage::Month(-months)));
        assert_eq!(app.calendar_month(), date(2026, 10, 1));
        assert!(app.calendar.days.contains(&date(2026, 10, 23)));
        assert_eq!(app.calendar.days.len(), 1);
        assert!(app.calendar.month_note);
        assert!(app.calendar.weeks.contains(&date(2026, 10, 19)));
        let _ = app.update(Message::Daily(DailyMessage::Month(1)));
        assert!(app.calendar.days.is_empty() && !app.calendar.month_note);
        let _ = app.update(Message::Daily(DailyMessage::Today));
        assert_eq!(app.calendar_month(), now);
    }
}
