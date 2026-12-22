//! Čas: Pomodoro časovač a měření času u úkolů se souhrny za den a týden (TaskNotes).
//!
//! - **Pomodoro:** fáze Práce → krátká přestávka (po každých `long-break-every` pomodorech
//!   dlouhá) → Práce…; délky z `[pomodoro]`. Konec fáze ohlásí stavový řádek a další fáze čeká
//!   na spuštění.
//! - **Měření:** jeden úkol najednou, záznamy v `.samar/timelog.toml` (`samar_core::TimeLog`).
//!   Spouští se ⏱ u karty v pohledech nebo příkazem `task-track` na řádku úkolu.
//! - Obojí ukazuje stavový řádek a pohled „Čas“ v tabu Úkoly. Když něco běží, aplikace tiká
//!   jednou za sekundu.

use std::time::{Duration, Instant};

use chrono::{Days, NaiveDate};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Element, Length};
use samar_core::{PomodoroSettings, format_duration, weekday_index};

use super::{Message, Samar};
use crate::style;

/// Fáze Pomodora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Work,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Work => "Práce",
            Self::ShortBreak => "Krátká přestávka",
            Self::LongBreak => "Dlouhá přestávka",
        }
    }
}

/// Stav Pomodora. Čas běží od `started`; v pauze je zbytek v `left`.
#[derive(Debug, Clone)]
pub(crate) struct Pomodoro {
    settings: PomodoroSettings,
    phase: Phase,
    left: Duration,
    started: Option<Instant>,
    /// Dokončená pomodora (pracovní fáze) od spuštění aplikace.
    completed: u32,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self::new(PomodoroSettings::default())
    }
}

fn minutes(value: u32) -> Duration {
    Duration::from_secs(u64::from(value) * 60)
}

impl Pomodoro {
    pub(crate) fn new(settings: PomodoroSettings) -> Self {
        Self {
            settings,
            phase: Phase::Work,
            left: minutes(settings.work),
            started: None,
            completed: 0,
        }
    }

    /// Nové délky fází; probíhající fáze se nemění, stojící začne znovu s novou délkou.
    pub(crate) fn set_settings(&mut self, settings: PomodoroSettings) {
        let idle = self.is_idle();
        self.settings = settings;
        if idle {
            self.left = self.length(self.phase);
        }
    }

    fn length(&self, phase: Phase) -> Duration {
        minutes(match phase {
            Phase::Work => self.settings.work,
            Phase::ShortBreak => self.settings.short_break,
            Phase::LongBreak => self.settings.long_break,
        })
    }

    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    pub(crate) fn completed(&self) -> u32 {
        self.completed
    }

    pub(crate) fn is_running(&self) -> bool {
        self.started.is_some()
    }

    /// Nic neběží a fáze je celá (výchozí stav).
    pub(crate) fn is_idle(&self) -> bool {
        self.started.is_none() && self.left == self.length(self.phase)
    }

    pub(crate) fn remaining(&self, now: Instant) -> Duration {
        match self.started {
            Some(started) => self
                .left
                .saturating_sub(now.saturating_duration_since(started)),
            None => self.left,
        }
    }

    pub(crate) fn start(&mut self, now: Instant) {
        if self.started.is_none() {
            self.started = Some(now);
        }
    }

    pub(crate) fn pause(&mut self, now: Instant) {
        self.left = self.remaining(now);
        self.started = None;
    }

    /// Zastaví a vrátí aktuální fázi na začátek.
    pub(crate) fn reset(&mut self) {
        self.started = None;
        self.left = self.length(self.phase);
    }

    /// Přejde na další fázi bez započtení pomodora.
    pub(crate) fn skip(&mut self) {
        self.advance(false);
    }

    fn advance(&mut self, finished: bool) {
        self.phase = match self.phase {
            Phase::Work => {
                if finished {
                    self.completed += 1;
                }
                let every = self.settings.long_break_every.max(1);
                if finished && self.completed.is_multiple_of(every) {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::ShortBreak | Phase::LongBreak => Phase::Work,
        };
        self.started = None;
        self.left = self.length(self.phase);
    }

    /// Posune čas; vrací dokončenou fázi, když právě skončila.
    pub(crate) fn tick(&mut self, now: Instant) -> Option<Phase> {
        if self.started.is_none() || !self.remaining(now).is_zero() {
            return None;
        }
        let finished = self.phase;
        self.advance(true);
        Some(finished)
    }
}

/// Zpráva času.
#[derive(Debug, Clone)]
pub(crate) enum TimeMessage {
    PomodoroStart,
    PomodoroPause,
    PomodoroSkip,
    PomodoroReset,
    /// Začne (nebo, měří-li se už, ukončí) měření úkolu.
    Track {
        note: String,
        task: String,
    },
    Stop,
    /// Posun souhrnu o týdny (0 = tento týden).
    Week(i32),
}

/// Stav času v aplikaci.
#[derive(Debug, Clone)]
pub(crate) struct TimeState {
    pub pomodoro: Pomodoro,
    /// Ohlášení konce fáze Pomodora (ve stavovém řádku do dalšího spuštění).
    announcement: Option<String>,
    /// Den, jehož týden ukazuje souhrn.
    week: NaiveDate,
}

impl Default for TimeState {
    fn default() -> Self {
        Self {
            pomodoro: Pomodoro::default(),
            announcement: None,
            week: chrono::Local::now().date_naive(),
        }
    }
}

fn now_local() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

impl Samar {
    /// Běží něco, co potřebuje tikat (Pomodoro nebo měření)?
    pub(super) fn time_running(&self) -> bool {
        if !self.module_on(super::modules::TIME) {
            return false;
        }
        self.time.pomodoro.is_running()
            || self
                .workspace
                .as_ref()
                .and_then(|ws| ws.time_log().ok())
                .is_some_and(|log| log.running().is_some())
    }

    /// Takt: konec fáze Pomodora ohlásí ve stavovém řádku.
    pub(super) fn time_tick(&mut self, now: Instant) {
        if let Some(finished) = self.time.pomodoro.tick(now) {
            let next = self.time.pomodoro.phase();
            let minutes = self.time.pomodoro.remaining(now).as_secs() / 60;
            self.time.announcement = Some(match finished {
                Phase::Work => format!(
                    "🍅 Pomodoro hotové ({}.). Další: {} ({minutes} min).",
                    self.time.pomodoro.completed(),
                    next.label().to_lowercase()
                ),
                _ => format!("Přestávka skončila. Další: práce ({minutes} min)."),
            });
        }
    }

    pub(super) fn time_message(&mut self, message: TimeMessage) {
        let now = Instant::now();
        if matches!(
            message,
            TimeMessage::PomodoroStart | TimeMessage::PomodoroSkip | TimeMessage::PomodoroReset
        ) {
            self.time.announcement = None;
        }
        match message {
            TimeMessage::PomodoroStart => self.time.pomodoro.start(now),
            TimeMessage::PomodoroPause => self.time.pomodoro.pause(now),
            TimeMessage::PomodoroSkip => self.time.pomodoro.skip(),
            TimeMessage::PomodoroReset => self.time.pomodoro.reset(),
            TimeMessage::Track { note, task } => {
                let Some(workspace) = &mut self.workspace else {
                    return;
                };
                let running = workspace
                    .time_log()
                    .ok()
                    .and_then(|log| log.running())
                    .is_some_and(|e| e.note == note && e.task == task.trim());
                let result = workspace.edit_time_log(|log| {
                    if running {
                        log.stop(now_local());
                    } else {
                        log.start(&note, &task, now_local());
                    }
                });
                self.notice = result.err();
            }
            TimeMessage::Stop => {
                if let Some(workspace) = &mut self.workspace {
                    self.notice = workspace
                        .edit_time_log(|log| {
                            log.stop(now_local());
                        })
                        .err();
                }
            }
            TimeMessage::Week(0) => self.time.week = chrono::Local::now().date_naive(),
            TimeMessage::Week(delta) => {
                let days = Days::new(7 * u64::from(delta.unsigned_abs()));
                let week = self.time.week;
                self.time.week = if delta < 0 {
                    week.checked_sub_days(days)
                } else {
                    week.checked_add_days(days)
                }
                .unwrap_or(week);
            }
        }
    }

    /// Měření úkolu na řádku kurzoru (příkaz `task-track`).
    pub(super) fn track_cursor_task(&mut self) {
        let note = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .map(|note| note.relative().to_owned());
        let line = self.editor.line_text(self.editor.cursor_line());
        let task = samar_md::parse(line.trim_start())
            .tasks
            .first()
            .map(|t| t.title.clone());
        match (note, task) {
            (Some(note), Some(task)) => self.time_message(TimeMessage::Track { note, task }),
            _ => self.notice = Some("Na řádku kurzoru není úkol.".to_owned()),
        }
    }

    /// Měří se tento úkol?
    pub(crate) fn is_tracked(&self, note: &str, task: &str) -> bool {
        self.workspace
            .as_ref()
            .and_then(|ws| ws.time_log().ok())
            .and_then(|log| log.running())
            .is_some_and(|e| e.note == note && e.task == task.trim())
    }

    /// Položky stavového řádku: běžící Pomodoro a měření (klik otevře pohled Čas, resp. měření
    /// zastaví).
    pub(crate) fn time_status(&self) -> Vec<Element<'_, Message>> {
        let mut items = Vec::new();
        if !self.module_on(super::modules::TIME) {
            return items;
        }
        if let Some(announcement) = &self.time.announcement {
            items.push(self.status_button(announcement.clone(), Message::OpenTimeView));
        }
        let pomodoro = &self.time.pomodoro;
        if !pomodoro.is_idle() {
            let remaining = pomodoro.remaining(Instant::now()).as_secs();
            let paused = if pomodoro.is_running() { "" } else { " ⏸" };
            items.push(self.status_button(
                format!(
                    "🍅 {} {}{paused}",
                    pomodoro.phase().label(),
                    format_duration(i64::try_from(remaining).unwrap_or(0))
                ),
                Message::OpenTimeView,
            ));
        }
        if let Some(entry) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.time_log().ok())
            .and_then(|log| log.running().cloned())
        {
            let seconds = self
                .workspace
                .as_ref()
                .and_then(|ws| ws.time_log().ok())
                .and_then(|log| log.running_seconds(now_local()))
                .unwrap_or(0);
            items.push(self.status_button(
                format!("⏱ {} {} ■", entry.task, format_duration(seconds)),
                Message::Time(TimeMessage::Stop),
            ));
        }
        items
    }

    fn status_button<'a>(&self, label: String, message: Message) -> Element<'a, Message> {
        let theme = self.theme.clone();
        button(
            text(label)
                .font(self.ui_font.font)
                .size(self.theme.font.size),
        )
        .padding(0)
        .on_press(message)
        .style(move |_, status| style::flat_button(&theme, true, status))
        .into()
    }

    /// Pohled „Čas“: Pomodoro, běžící měření a souhrny za dnešek a týden.
    pub(crate) fn time_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let msg = |m: TimeMessage| Message::Time(m);
        let now = Instant::now();
        let pomodoro = &self.time.pomodoro;
        let remaining = i64::try_from(pomodoro.remaining(now).as_secs()).unwrap_or(0);
        let toggle = if pomodoro.is_running() {
            self.link_small("Pauza", true, msg(TimeMessage::PomodoroPause))
        } else {
            self.link_small("Spustit", true, msg(TimeMessage::PomodoroStart))
        };
        let pomodoro_box = column![
            self.label(
                format!("🍅 Pomodoro · {}", pomodoro.phase().label()),
                colors.accent
            ),
            text(format_duration(remaining))
                .font(self.ui_font.font)
                .size(size * 3.0)
                .color(style::color(if pomodoro.is_running() {
                    colors.fg
                } else {
                    colors.muted
                })),
            row![
                toggle,
                self.link_small("Přeskočit", false, msg(TimeMessage::PomodoroSkip)),
                self.link_small("Znovu", false, msg(TimeMessage::PomodoroReset)),
            ]
            .spacing(16),
            self.label(
                format!("Dokončená pomodora: {}", pomodoro.completed()),
                colors.muted
            ),
        ]
        .spacing(6);

        let mut body = column![pomodoro_box].spacing(18).max_width(900);
        let log = match self.workspace.as_ref().map(|ws| ws.time_log()) {
            Some(Ok(log)) => log,
            Some(Err(error)) => {
                body = body
                    .push(self.label(format!("Záznam času nejde přečíst: {error}"), colors.error));
                return container(body).into();
            }
            None => return container(body).into(),
        };
        let local = now_local();
        let mut tracking = column![self.label("⏱ Měření", colors.accent)].spacing(4);
        match log.running() {
            Some(entry) => {
                let seconds = log.running_seconds(local).unwrap_or(0);
                tracking = tracking.push(
                    row![
                        self.label(
                            format!(
                                "{} · {}",
                                entry.task,
                                samar_query::tasks::stem_of(&entry.note)
                            ),
                            colors.fg
                        ),
                        Space::new().width(Length::Fixed(12.0)),
                        self.label(format_duration(seconds), colors.accent),
                        Space::new().width(Length::Fixed(12.0)),
                        self.link_small("Zastavit", true, msg(TimeMessage::Stop)),
                    ]
                    .align_y(iced::Alignment::Center),
                );
            }
            None => {
                tracking = tracking.push(self.label(
                    "Nic se neměří. Měření spustíš ⏱ u úkolu v pohledech nebo příkazem „Úkol: měřit čas“.",
                    colors.muted,
                ));
            }
        }
        body = body.push(tracking);

        let today = local.date();
        let day = log.day(today, local);
        let total: i64 = day.iter().map(|t| t.seconds).sum();
        let mut today_list =
            column![self.label(format!("Dnes · {}", format_duration(total)), colors.accent)]
                .spacing(4);
        if day.is_empty() {
            today_list = today_list.push(self.label("Dnes nic.", colors.muted));
        }
        for task in &day {
            today_list = today_list.push(self.time_row(&task.task, &task.note, task.seconds));
        }
        body = body.push(today_list);

        let week = log.week(self.time.week, local);
        let last = week
            .monday
            .checked_add_days(Days::new(6))
            .unwrap_or(week.monday);
        let week_total: i64 = week.days.iter().sum();
        let mut week_box = column![
            row![
                self.label(
                    format!(
                        "Týden {} – {} · {}",
                        week.monday.format("%-d. %-m."),
                        last.format("%-d. %-m. %Y"),
                        format_duration(week_total)
                    ),
                    colors.accent
                ),
                Space::new().width(Length::Fixed(16.0)),
                self.with_tip(
                    self.link_small("‹", false, msg(TimeMessage::Week(-1))),
                    "Předchozí týden".to_owned(),
                ),
                self.link_small("Tento", false, msg(TimeMessage::Week(0))),
                self.with_tip(
                    self.link_small("›", false, msg(TimeMessage::Week(1))),
                    "Další týden".to_owned(),
                ),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
        ]
        .spacing(4);
        let mut days = row![].spacing(6);
        for (index, name) in ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"]
            .iter()
            .enumerate()
        {
            let is_today = week
                .monday
                .checked_add_days(Days::new(index as u64))
                .is_some_and(|d| weekday_index(d) == index && d == today);
            days = days.push(
                container(
                    column![
                        self.label(
                            *name,
                            if is_today {
                                colors.accent
                            } else {
                                colors.muted
                            }
                        ),
                        self.label(format_duration(week.days[index]), colors.fg),
                    ]
                    .align_x(iced::Alignment::Center),
                )
                .width(Length::Fixed(72.0)),
            );
        }
        week_box = week_box.push(days);
        for task in &week.tasks {
            week_box = week_box.push(self.time_row(&task.task, &task.note, task.seconds));
        }
        body = body.push(week_box);
        let theme = self.theme.clone();
        let base = self.theme();
        iced::widget::scrollable(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_, status| style::scroll(&theme, &base, status))
            .into()
    }

    fn time_row<'a>(&self, task: &str, note: &str, seconds: i64) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        row![
            container(self.label(task.to_owned(), colors.fg)).width(Length::Fill),
            self.label(samar_query::tasks::stem_of(note).to_owned(), colors.muted),
            container(self.label(format_duration(seconds), colors.fg))
                .width(Length::Fixed(90.0))
                .align_x(iced::Alignment::End),
        ]
        .spacing(12)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PomodoroSettings {
        PomodoroSettings {
            work: 25,
            short_break: 5,
            long_break: 15,
            long_break_every: 2,
        }
    }

    #[test]
    fn pomodoro_runs_pauses_and_cycles_phases() {
        let t0 = Instant::now();
        let mut p = Pomodoro::new(settings());
        assert!(p.is_idle());
        p.start(t0);
        assert_eq!(p.remaining(t0 + Duration::from_secs(60)).as_secs(), 24 * 60);
        p.pause(t0 + Duration::from_secs(60));
        assert!(!p.is_running() && !p.is_idle());
        assert_eq!(
            p.remaining(t0 + Duration::from_secs(600)).as_secs(),
            24 * 60
        );
        p.start(t0 + Duration::from_secs(600));
        assert_eq!(p.tick(t0 + Duration::from_secs(600 + 24 * 60 - 1)), None);
        assert_eq!(
            p.tick(t0 + Duration::from_secs(600 + 24 * 60)),
            Some(Phase::Work)
        );
        assert_eq!(p.phase(), Phase::ShortBreak);
        assert_eq!(p.completed(), 1);
        assert!(!p.is_running());
        // Přestávka → práce → po druhém pomodoru dlouhá přestávka.
        p.skip();
        assert_eq!(p.phase(), Phase::Work);
        let t1 = t0 + Duration::from_secs(5000);
        p.start(t1);
        assert_eq!(p.tick(t1 + minutes(25)), Some(Phase::Work));
        assert_eq!(p.phase(), Phase::LongBreak);
        assert_eq!(p.remaining(t1).as_secs(), 15 * 60);
        // Přeskočení práce pomodoro nezapočítá.
        p.skip();
        p.skip();
        assert_eq!((p.phase(), p.completed()), (Phase::ShortBreak, 2));
        p.start(t1);
        p.reset();
        assert!(p.is_idle());
        p.set_settings(PomodoroSettings {
            short_break: 10,
            ..settings()
        });
        assert_eq!(p.remaining(t1).as_secs(), 600);
    }

    #[test]
    fn tracking_a_task_writes_the_time_log() {
        use crate::app::tests::{app, vault_dir};
        let dir = vault_dir(&[("a.md", "- [ ] Psát zprávu 📅 2026-11-20\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        assert!(!app.time_running());
        app.track_cursor_task();
        assert!(app.is_tracked("a.md", "Psát zprávu"));
        assert!(app.time_running());
        let file = dir.path().join(".samar").join(samar_core::TIMELOG_FILE);
        let text = std::fs::read_to_string(&file).expect("záznam");
        assert!(
            text.contains("task = \"Psát zprávu\"") && !text.contains("end ="),
            "{text}"
        );
        // Druhé spuštění téhož úkolu měření ukončí.
        app.track_cursor_task();
        assert!(!app.is_tracked("a.md", "Psát zprávu"));
        assert!(
            std::fs::read_to_string(&file)
                .expect("záznam")
                .contains("end =")
        );
        app.time_message(TimeMessage::PomodoroStart);
        assert!(app.time_running());
        assert_eq!(app.time_status().len(), 1);
        // Konec fáze se ohlásí ve stavovém řádku, ne jako chyba.
        let later = Instant::now() + Duration::from_secs(26 * 60);
        app.time_tick(later);
        assert!(app.notice.is_none());
        assert!(
            app.time
                .announcement
                .as_deref()
                .is_some_and(|a| a.contains("hotové"))
        );
        assert_eq!(app.time.pomodoro.phase(), Phase::ShortBreak);
        app.time_message(TimeMessage::PomodoroStart);
        assert!(app.time.announcement.is_none());
    }
}
