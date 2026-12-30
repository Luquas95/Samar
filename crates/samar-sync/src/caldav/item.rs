//! Pole úkolu, která se synchronizují, a jejich převod mezi řádkem v poznámce
//! ([`samar_md::TaskFields`]) a položkou `VTODO` ([`Todo`]).

use samar_md::{Priority, Recurrence, StatusKind, TaskFields, TaskStatuses, plain_task_text};
use serde::{Deserialize, Serialize};

use super::ical::{Todo, compact, date_of};

/// Předpona opakování ze služby, které Samar neumí vyjádřit; na řádek úkolu se nezapisuje.
const FOREIGN_RULE: &str = "rrule:";

/// Stav úkolu ve službě.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    #[default]
    Open,
    InProgress,
    Done,
    Cancelled,
}

/// Synchronizovaná pole jednoho úkolu. Data jsou `RRRR-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Item {
    pub summary: String,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
    /// 1 (nejvyšší) až 5 (nejnižší), jako [`Priority`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    /// Text pravidla jako na řádku úkolu, nebo `rrule:…` u pravidla, které Samar neumí.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<String>,
}

fn rank(priority: Priority) -> u8 {
    match priority {
        Priority::Highest => 1,
        Priority::High => 2,
        Priority::Medium => 3,
        Priority::Low => 4,
        Priority::Lowest => 5,
    }
}

fn priority(rank: u8) -> Option<Priority> {
    Some(match rank {
        1 => Priority::Highest,
        2 => Priority::High,
        3 => Priority::Medium,
        4 => Priority::Low,
        5 => Priority::Lowest,
        _ => return None,
    })
}

/// Naše priorita z hodnoty `PRIORITY` (1 nejvyšší, 9 nejnižší, 0 žádná).
fn rank_of_ical(value: u8) -> Option<u8> {
    match value {
        1 => Some(1),
        2..=4 => Some(2),
        5 => Some(3),
        6..=8 => Some(4),
        9 => Some(5),
        _ => None,
    }
}

fn ical_of_rank(rank: u8) -> u8 {
    match rank {
        1 => 1,
        2 => 3,
        3 => 5,
        4 => 7,
        _ => 9,
    }
}

impl Item {
    /// Pole z řádku úkolu; druh stavu určí nastavené stavy úkolů.
    pub fn from_fields(fields: &TaskFields, statuses: &TaskStatuses) -> Self {
        let state = match statuses.kind(fields.status) {
            StatusKind::InProgress => State::InProgress,
            StatusKind::Done => State::Done,
            StatusKind::Cancelled => State::Cancelled,
            StatusKind::Todo | StatusKind::NonTask => State::Open,
        };
        let date = |value: &Option<String>| value.clone().filter(|d| compact(d).is_some());
        Self {
            summary: plain_task_text(&fields.description),
            state,
            due: date(&fields.due),
            start: date(&fields.start),
            scheduled: date(&fields.scheduled),
            done: date(&fields.done).filter(|_| state == State::Done),
            priority: fields.priority.map(rank),
            recurrence: fields.recurrence.as_deref().and_then(one_line),
        }
    }

    /// Zapíše pole na řádek úkolu. Znak stavu se mění jen při změně druhu, aby vlastní stavy
    /// zůstaly; opakování, které Samar neumí, se na řádek nezapisuje.
    pub fn apply_to_fields(&self, fields: &mut TaskFields, statuses: &TaskStatuses) {
        // Text prošel službou nebo stavovým souborem: do poznámky smí jen jako jeden řádek
        // bez značek úkolu, a data jen ve tvaru data.
        let date = |value: &Option<String>| value.clone().filter(|d| compact(d).is_some());
        fields.description = plain_task_text(&self.summary);
        if Self::from_fields(fields, statuses).state != self.state {
            fields.status = match self.state {
                State::Open => ' ',
                State::InProgress => '/',
                State::Done => 'x',
                State::Cancelled => '-',
            };
        }
        fields.due = date(&self.due);
        fields.start = date(&self.start);
        fields.scheduled = date(&self.scheduled);
        match self.state {
            State::Done => {
                if let Some(done) = date(&self.done) {
                    fields.done = Some(done);
                }
            }
            _ => fields.done = None,
        }
        fields.priority = self.priority.and_then(priority);
        match self.recurrence.as_deref() {
            Some(rule) if rule.starts_with(FOREIGN_RULE) => {}
            other => fields.recurrence = other.and_then(one_line),
        }
    }

    /// Pole z položky ve službě.
    pub fn from_todo(todo: &Todo) -> Self {
        let date = |name: &str| todo.get(name).and_then(|p| date_of(&p.value));
        let status = todo.text("STATUS").unwrap_or_default().to_ascii_uppercase();
        let completed = date("COMPLETED");
        let state = match status.trim() {
            "COMPLETED" => State::Done,
            "CANCELLED" => State::Cancelled,
            "IN-PROCESS" => State::InProgress,
            "" if completed.is_some() => State::Done,
            _ => State::Open,
        };
        let dtstart = date("DTSTART");
        let mut scheduled = date("X-SAMAR-SCHEDULED");
        let mut start = dtstart.clone();
        // Bez data začátku nese `DTSTART` plánované datum; změna ve službě se tedy týká jeho.
        match todo.text("X-SAMAR-DTSTART").as_deref().map(str::trim) {
            // Začátek doplněný jen kvůli opakování (kopie termínu) úkolu nepatří.
            Some("DUE") => start = None,
            Some(_) => {
                start = None;
                scheduled = dtstart;
            }
            None => {}
        }
        let recurrence = match todo.text("X-SAMAR-RECURRENCE") {
            Some(text) if one_line(&text).is_some() => one_line(&text),
            _ => todo.get("RRULE").map(|rule| {
                Recurrence::from_rrule(&rule.value).map_or_else(
                    || format!("{FOREIGN_RULE}{}", rule.value.trim()),
                    |known| known.text(),
                )
            }),
        };
        Self {
            summary: plain_task_text(&todo.text("SUMMARY").unwrap_or_default()),
            state,
            due: date("DUE"),
            start,
            scheduled,
            done: completed.filter(|_| state == State::Done),
            priority: todo
                .get("PRIORITY")
                .and_then(|p| p.value.trim().parse().ok())
                .and_then(rank_of_ical),
            recurrence,
        }
    }

    /// Zapíše do položky jen to, co se liší od jejího současného obsahu. `stamp` je čas UTC
    /// (`RRRRMMDDTHHMMSSZ`) pro `LAST-MODIFIED`. Vrací, jestli se položka změnila.
    pub fn apply_to_todo(&self, todo: &mut Todo, stamp: &str) -> bool {
        let before = todo.clone();
        let current = Self::from_todo(todo);
        if current.summary != self.summary {
            todo.set_text("SUMMARY", &self.summary);
        }
        if current.due != self.due {
            set_date(todo, "DUE", self.due.as_deref());
        }
        if current.start != self.start || current.scheduled != self.scheduled {
            match (&self.start, &self.scheduled) {
                (Some(start), _) => {
                    set_date(todo, "DTSTART", Some(start));
                    todo.remove("X-SAMAR-DTSTART");
                }
                (None, Some(scheduled)) => {
                    set_date(todo, "DTSTART", Some(scheduled));
                    todo.set("X-SAMAR-DTSTART", "", "SCHEDULED");
                }
                (None, None) => {
                    todo.remove("DTSTART");
                    todo.remove("X-SAMAR-DTSTART");
                }
            }
            match self.scheduled.as_deref().and_then(compact) {
                Some(day) => todo.set("X-SAMAR-SCHEDULED", "VALUE=DATE", &day),
                None => {
                    todo.remove("X-SAMAR-SCHEDULED");
                }
            }
        }
        if current.state != self.state || current.done != self.done {
            self.write_state(todo, stamp);
        }
        if current.priority != self.priority {
            match self.priority {
                Some(rank) => todo.set("PRIORITY", "", &ical_of_rank(rank).to_string()),
                None => {
                    todo.remove("PRIORITY");
                }
            }
        }
        if current.recurrence != self.recurrence {
            self.write_recurrence(todo);
        }
        anchor_recurrence(todo);
        let changed = *todo != before;
        if changed {
            todo.set("LAST-MODIFIED", "", stamp);
            todo.set("DTSTAMP", "", stamp);
        }
        changed
    }

    fn write_state(&self, todo: &mut Todo, stamp: &str) {
        let status = match self.state {
            State::Open => "NEEDS-ACTION",
            State::InProgress => "IN-PROCESS",
            State::Done => "COMPLETED",
            State::Cancelled => "CANCELLED",
        };
        todo.set("STATUS", "", status);
        if self.state == State::Done {
            // `COMPLETED` musí být čas v UTC; den dokončení bez času se zapíše jako poledne,
            // aby v žádném běžném pásmu nepřeskočil na jiný den.
            let value = self
                .done
                .as_deref()
                .and_then(compact)
                .map_or_else(|| stamp.to_owned(), |day| format!("{day}T120000Z"));
            todo.set("COMPLETED", "", &value);
            todo.set("PERCENT-COMPLETE", "", "100");
        } else {
            todo.remove("COMPLETED");
            todo.remove("PERCENT-COMPLETE");
        }
    }

    fn write_recurrence(&self, todo: &mut Todo) {
        let Some(text) = self.recurrence.as_deref() else {
            todo.remove("RRULE");
            todo.remove("X-SAMAR-RECURRENCE");
            return;
        };
        if text.starts_with(FOREIGN_RULE) {
            return;
        }
        match Recurrence::parse(text).and_then(|rule| rule.to_rrule()) {
            Some(rule) => {
                todo.set("RRULE", "", &rule);
                todo.remove("X-SAMAR-RECURRENCE");
            }
            // `when done` a text, který není platné pravidlo: služba dostane jen tento výskyt.
            None => {
                todo.remove("RRULE");
                todo.set_text("X-SAMAR-RECURRENCE", text);
            }
        }
    }
}

/// Opakování (`RRULE`) musí mít podle RFC 5545 začátek `DTSTART`. Úkol bez data začátku
/// i plánovaného data ho dostane jako kopii termínu se značkou, podle které se při čtení
/// nebere za začátek úkolu; kopie se drží v souladu s termínem a s opakováním i mizí.
fn anchor_recurrence(todo: &mut Todo) {
    let borrowed = todo
        .text("X-SAMAR-DTSTART")
        .is_some_and(|mark| mark.trim() == "DUE");
    let wanted = todo.get("RRULE").is_some() && (borrowed || todo.get("DTSTART").is_none());
    match todo.get("DUE").filter(|_| wanted) {
        Some(due) => {
            if todo.get("DTSTART").as_ref() != Some(&due) {
                todo.set("DTSTART", &due.params, &due.value);
            }
            if !borrowed {
                todo.set("X-SAMAR-DTSTART", "", "DUE");
            }
        }
        None if borrowed => {
            todo.remove("DTSTART");
            todo.remove("X-SAMAR-DTSTART");
        }
        None => {}
    }
}

/// Hodnota pole na jednom řádku bez značek úkolu; `None`, když z ní nic nezbude.
fn one_line(text: &str) -> Option<String> {
    Some(plain_task_text(text)).filter(|t| !t.is_empty())
}

/// Nastaví datum. Má-li vlastnost čas (`DATE-TIME`), přepíše se jen den a čas i pásmo zůstanou.
fn set_date(todo: &mut Todo, name: &str, date: Option<&str>) {
    let Some(day) = date.and_then(compact) else {
        todo.remove(name);
        return;
    };
    match todo.get(name) {
        Some(old) if old.value.len() > 8 && date_of(&old.value).is_some() => {
            let value = format!("{day}{}", &old.value[8..]);
            todo.set(name, &old.params, &value);
        }
        _ => todo.set(name, "VALUE=DATE", &day),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: &str = "20261230T120000Z";

    fn fields(line: &str) -> TaskFields {
        TaskFields::from_line(line).unwrap().1
    }

    fn item(line: &str) -> Item {
        Item::from_fields(&fields(line), &TaskStatuses::default())
    }

    fn sent(line: &str) -> Todo {
        let mut todo = Todo::new("u1", STAMP);
        item(line).apply_to_todo(&mut todo, STAMP);
        todo
    }

    #[test]
    fn a_task_line_becomes_a_todo_with_all_its_fields() {
        let text = sent("- [ ] Zaplatit n\u{e1}jem #domov ⏫ 🔁 every month on the 1st 🛫 2027-01-01 ⏳ 2027-01-03 📅 2027-01-05").render();
        for line in [
            "SUMMARY:Zaplatit n\u{e1}jem #domov",
            "DUE;VALUE=DATE:20270105",
            "DTSTART;VALUE=DATE:20270101",
            "X-SAMAR-SCHEDULED;VALUE=DATE:20270103",
            "PRIORITY:3",
            "RRULE:FREQ=MONTHLY;BYMONTHDAY=1",
            "LAST-MODIFIED:20261230T120000Z",
        ] {
            assert!(text.contains(&format!("{line}\r\n")), "{line}\n{text}");
        }
        assert!(!text.contains("X-SAMAR-DTSTART"));
        // Otevřený úkol je výchozí stav položky, takže se nezapisuje.
        assert!(!text.contains("STATUS"));
    }

    #[test]
    fn what_was_sent_reads_back_the_same() {
        for line in [
            "- [ ] Jen term\u{ed}n 📅 2027-01-05",
            "- [/] Rozd\u{11b}lan\u{e9} 🔽 ⏳ 2027-01-03 📅 2027-01-05",
            "- [x] Hotov\u{e9} 📅 2027-01-05 ✅ 2027-01-04",
            "- [-] Zru\u{161}en\u{e9} 📅 2027-01-05 ❌ 2027-01-04",
            "- [ ] Po dokon\u{10d}en\u{ed} 🔁 every 2 weeks when done 📅 2027-01-05",
            "- [ ] Za\u{10d}\u{e1}tek i pl\u{e1}n stejn\u{fd} den 🛫 2027-01-03 ⏳ 2027-01-03 📅 2027-01-05",
        ] {
            let todo = Todo::parse(&sent(line).render()).unwrap();
            assert_eq!(Item::from_todo(&todo), item(line), "{line}");
        }
    }

    #[test]
    fn a_scheduled_date_without_a_start_is_shown_as_the_start_in_the_service() {
        let mut todo = sent("- [ ] Pl\u{e1}n ⏳ 2027-01-03 📅 2027-01-05");
        let text = todo.render();
        assert!(text.contains("DTSTART;VALUE=DATE:20270103\r\n"));
        assert!(text.contains("X-SAMAR-DTSTART:SCHEDULED\r\n"));
        // Posun začátku ve službě je posun plánovaného data.
        todo.set("DTSTART", "VALUE=DATE", "20270104");
        let read = Item::from_todo(&todo);
        assert_eq!(read.scheduled.as_deref(), Some("2027-01-04"));
        assert_eq!(read.start, None);
    }

    #[test]
    fn a_recurring_task_without_a_start_borrows_it_from_the_due_date() {
        let line = "- [ ] Z\u{e1}lohy 🔁 every week 📅 2027-01-08";
        let mut todo = sent(line);
        let text = todo.render();
        assert!(text.contains("DTSTART;VALUE=DATE:20270108\r\n"), "{text}");
        assert!(text.contains("X-SAMAR-DTSTART:DUE\r\n"));
        assert_eq!(Item::from_todo(&todo), item(line));
        // Posun termínu posune i vypůjčený začátek; bez opakování zmizí.
        item("- [ ] Z\u{e1}lohy 🔁 every week 📅 2027-01-15").apply_to_todo(&mut todo, STAMP);
        assert!(todo.render().contains("DTSTART;VALUE=DATE:20270115\r\n"));
        item("- [ ] Z\u{e1}lohy 📅 2027-01-15").apply_to_todo(&mut todo, STAMP);
        let text = todo.render();
        assert!(
            !text.contains("DTSTART") && !text.contains("RRULE"),
            "{text}"
        );
        // Skutečný začátek se nepřepisuje.
        let own = sent("- [ ] Z\u{e1}lohy 🔁 every week 🛫 2027-01-01 📅 2027-01-08").render();
        assert!(own.contains("DTSTART;VALUE=DATE:20270101\r\n"));
        assert!(!own.contains("X-SAMAR-DTSTART"));
    }

    #[test]
    fn an_unchanged_task_does_not_touch_the_item() {
        let line = "- [ ] Beze zm\u{11b}ny ⏫ 📅 2027-01-05";
        let mut todo = sent(line);
        let before = todo.clone();
        assert!(!item(line).apply_to_todo(&mut todo, "20270101T000000Z"));
        assert_eq!(todo, before);
    }

    #[test]
    fn a_time_set_in_the_service_survives_a_change_of_the_day() {
        let mut todo = Todo::parse(
            "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u1\nSUMMARY:Sch\u{16f}zka\n\
             DUE;TZID=Europe/Prague:20270105T180000\nPRIORITY:2\nEND:VTODO\nEND:VCALENDAR\n",
        )
        .unwrap();
        let mut read = Item::from_todo(&todo);
        assert_eq!(read.due.as_deref(), Some("2027-01-05"));
        assert_eq!(read.priority, Some(2));
        read.due = Some("2027-01-07".to_owned());
        assert!(read.apply_to_todo(&mut todo, STAMP));
        let text = todo.render();
        assert!(text.contains("DUE;TZID=Europe/Prague:20270107T180000\r\n"));
        // Priorita 2 znamená u nás totéž co 3, takže se nepřepisuje.
        assert!(text.contains("PRIORITY:2\r\n"));
    }

    #[test]
    fn completing_writes_the_day_and_reopening_removes_it() {
        let mut todo = sent("- [ ] \u{da}kol 📅 2027-01-05");
        item("- [x] \u{da}kol 📅 2027-01-05 ✅ 2027-01-04").apply_to_todo(&mut todo, STAMP);
        let text = todo.render();
        assert!(text.contains("STATUS:COMPLETED\r\n"));
        assert!(text.contains("COMPLETED:20270104T120000Z\r\n"));
        assert!(text.contains("PERCENT-COMPLETE:100\r\n"));
        item("- [ ] \u{da}kol 📅 2027-01-05").apply_to_todo(&mut todo, STAMP);
        let text = todo.render();
        assert!(text.contains("STATUS:NEEDS-ACTION\r\n"));
        assert!(!text.contains("COMPLETED:"));
        assert!(!text.contains("PERCENT-COMPLETE"));
    }

    #[test]
    fn a_task_completed_in_the_service_without_a_status_is_done() {
        let todo = Todo::parse(
            "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u1\nSUMMARY:A\nCOMPLETED:20270104T090000Z\n\
             END:VTODO\nEND:VCALENDAR\n",
        )
        .unwrap();
        let read = Item::from_todo(&todo);
        assert_eq!(read.state, State::Done);
        assert_eq!(read.done.as_deref(), Some("2027-01-04"));
    }

    #[test]
    fn changes_from_the_service_are_written_to_the_line() {
        let statuses = TaskStatuses::default();
        let mut task = fields("- [ ] Star\u{fd} n\u{e1}zev 🔼 📅 2027-01-05 ^blok");
        let read = Item {
            summary: "Nov\u{fd} n\u{e1}zev".to_owned(),
            state: State::Done,
            due: Some("2027-01-06".to_owned()),
            done: Some("2027-01-04".to_owned()),
            priority: Some(1),
            recurrence: Some("every week".to_owned()),
            ..Item::default()
        };
        read.apply_to_fields(&mut task, &statuses);
        assert_eq!(
            task.render("- ["),
            "- [x] Nov\u{fd} n\u{e1}zev 🔺 🔁 every week 📅 2027-01-06 ✅ 2027-01-04 ^blok"
        );
        assert_eq!(Item::from_fields(&task, &statuses), read);
    }

    #[test]
    fn a_custom_status_of_the_same_kind_keeps_its_character() {
        let statuses = TaskStatuses::default();
        let mut task = fields("- [!] D\u{16f}le\u{17e}it\u{e9} 📅 2027-01-05");
        let mut read = Item::from_fields(&task, &statuses);
        read.due = Some("2027-01-06".to_owned());
        read.apply_to_fields(&mut task, &statuses);
        assert_eq!(task.status, '!');
        assert_eq!(task.due.as_deref(), Some("2027-01-06"));
    }

    #[test]
    fn a_rule_samar_cannot_express_stays_in_the_service_and_off_the_line() {
        let mut todo = Todo::parse(
            "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u1\nSUMMARY:A\nDUE;VALUE=DATE:20270105\n\
             RRULE:FREQ=DAILY;COUNT=5\nEND:VTODO\nEND:VCALENDAR\n",
        )
        .unwrap();
        let read = Item::from_todo(&todo);
        assert_eq!(read.recurrence.as_deref(), Some("rrule:FREQ=DAILY;COUNT=5"));
        let mut task = fields("- [ ] A 🔁 every day 📅 2027-01-05");
        read.apply_to_fields(&mut task, &TaskStatuses::default());
        assert_eq!(task.recurrence.as_deref(), Some("every day"));
        let mut changed = read.clone();
        changed.summary = "B".to_owned();
        changed.apply_to_todo(&mut todo, STAMP);
        assert!(todo.render().contains("RRULE:FREQ=DAILY;COUNT=5\r\n"));
    }

    #[test]
    fn text_from_the_service_cannot_add_lines_or_task_fields_to_a_note() {
        let todo = Todo::parse(
            "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u1\n\
             SUMMARY:N\u{e1}zev\\n- [ ] Podvr\u{17e}en\u{fd} \u{2028}\u{159}\u{e1}dek 📅 2099-01-01 ✅ 2000-01-01 ⏫ ^blok\n\
             X-SAMAR-RECURRENCE:every day\\n# Nadpis 🆔 x\n\
             DUE;VALUE=DATE:20270105\nEND:VTODO\nEND:VCALENDAR\n",
        )
        .unwrap();
        let read = Item::from_todo(&todo);
        assert_eq!(
            read.summary,
            "N\u{e1}zev - [ ] Podvr\u{17e}en\u{fd} \u{159}\u{e1}dek 2099-01-01 2000-01-01"
        );
        assert_eq!(read.recurrence.as_deref(), Some("every day # Nadpis x"));
        let mut task = fields("- [ ] P\u{16f}vodn\u{ed} 📅 2027-01-01");
        read.apply_to_fields(&mut task, &TaskStatuses::default());
        let line = task.render("- [");
        assert!(!line.contains('\n'));
        let (_, back) = TaskFields::from_line(&line).unwrap();
        assert_eq!(back.due.as_deref(), Some("2027-01-05"));
        assert_eq!(back.done, None);
        assert_eq!(back.priority, None);
        assert_eq!(back.block_id, None);
    }

    #[test]
    fn a_stored_item_with_a_broken_date_or_text_is_cleaned_before_writing() {
        let stored = Item {
            summary: "A\nB".to_owned(),
            due: Some("2027-01-05\n- [ ] C".to_owned()),
            ..Item::default()
        };
        let mut task = fields("- [ ] P\u{16f}vodn\u{ed} 📅 2027-01-01");
        stored.apply_to_fields(&mut task, &TaskStatuses::default());
        assert_eq!(task.render("- ["), "- [ ] A B");
    }

    #[test]
    fn an_invalid_date_on_the_line_is_not_sent() {
        let read = item("- [ ] \u{160}patn\u{e9} datum 📅 z\u{ed}tra");
        assert_eq!(read.due, None);
    }

    #[test]
    fn the_state_survives_json() {
        let read = item("- [/] A ⏫ 📅 2027-01-05");
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(
            json,
            r#"{"summary":"A","state":"in-progress","due":"2027-01-05","priority":2}"#
        );
        assert_eq!(serde_json::from_str::<Item>(&json).unwrap(), read);
    }
}
