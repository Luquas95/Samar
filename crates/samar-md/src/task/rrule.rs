//! Převod opakování úkolu na pravidlo `RRULE` z iCalendar (RFC 5545) a zpět, pro výměnu úkolů
//! s kalendářovou službou. Umí jen tvary, které zná [`Recurrence`]; jiné pravidlo ze služby
//! (`COUNT`, `UNTIL`, `BYSETPOS`, víc dnů v měsíci…) vrátí `None` a volající ho nechá být.

use std::fmt::Write as _;

use jiff::civil::Weekday;

use super::{MonthDay, Recurrence, Unit};

const DAYS: [(Weekday, &str, &str); 7] = [
    (Weekday::Monday, "MO", "Monday"),
    (Weekday::Tuesday, "TU", "Tuesday"),
    (Weekday::Wednesday, "WE", "Wednesday"),
    (Weekday::Thursday, "TH", "Thursday"),
    (Weekday::Friday, "FR", "Friday"),
    (Weekday::Saturday, "SA", "Saturday"),
    (Weekday::Sunday, "SU", "Sunday"),
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const WORKDAYS: [Weekday; 5] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
];

fn code(day: Weekday) -> &'static str {
    DAYS.iter().find(|d| d.0 == day).map_or("MO", |d| d.1)
}

fn name(day: Weekday) -> &'static str {
    DAYS.iter().find(|d| d.0 == day).map_or("Monday", |d| d.2)
}

fn from_code(code: &str) -> Option<Weekday> {
    DAYS.iter().find(|d| d.1 == code).map(|d| d.0)
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

impl Recurrence {
    /// Hodnota `RRULE` (bez názvu vlastnosti). `None` u opakování `when done`, které se počítá
    /// ode dne dokončení a v `RRULE` protějšek nemá.
    pub fn to_rrule(&self) -> Option<String> {
        if self.when_done {
            return None;
        }
        let (freq, extra) = match &self.unit {
            Unit::Day => ("DAILY", String::new()),
            Unit::Weekday => ("WEEKLY", ";BYDAY=MO,TU,WE,TH,FR".to_owned()),
            Unit::Week(days) if days.is_empty() => ("WEEKLY", String::new()),
            Unit::Week(days) => {
                let list: Vec<&str> = days.iter().map(|d| code(*d)).collect();
                ("WEEKLY", format!(";BYDAY={}", list.join(",")))
            }
            Unit::Month(MonthDay::Same) => ("MONTHLY", String::new()),
            Unit::Month(MonthDay::Day(n)) => ("MONTHLY", format!(";BYMONTHDAY={n}")),
            Unit::Month(MonthDay::Last) => ("MONTHLY", ";BYMONTHDAY=-1".to_owned()),
            Unit::Month(MonthDay::Weekday(Some(n), day)) => {
                ("MONTHLY", format!(";BYDAY={n}{}", code(*day)))
            }
            Unit::Month(MonthDay::Weekday(None, day)) => {
                ("MONTHLY", format!(";BYDAY=-1{}", code(*day)))
            }
            Unit::Year(None) => ("YEARLY", String::new()),
            Unit::Year(Some((month, day))) => {
                ("YEARLY", format!(";BYMONTH={month};BYMONTHDAY={day}"))
            }
        };
        let mut rule = format!("FREQ={freq}");
        if self.every > 1 {
            let _ = write!(rule, ";INTERVAL={}", self.every);
        }
        rule.push_str(&extra);
        Some(rule)
    }

    /// Opakování z hodnoty `RRULE`; `None`, když ho [`Recurrence`] neumí vyjádřit přesně.
    pub fn from_rrule(rule: &str) -> Option<Self> {
        let mut freq = None;
        let mut every = 1u32;
        let mut by_day: Vec<&str> = Vec::new();
        let mut month_day = None;
        let mut month = None;
        for part in rule.trim().split(';').filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once('=')?;
            match key.to_ascii_uppercase().as_str() {
                "FREQ" => freq = Some(value.to_ascii_uppercase()),
                "INTERVAL" => every = value.parse().ok().filter(|n| *n > 0)?,
                "BYDAY" => by_day = value.split(',').collect(),
                "BYMONTHDAY" => month_day = Some(value.parse::<i32>().ok()?),
                "BYMONTH" => {
                    month = Some(value.parse::<u32>().ok().filter(|m| (1..=12).contains(m))?)
                }
                // Začátek týdne výpočet dalšího výskytu neovlivní.
                "WKST" => {}
                _ => return None,
            }
        }
        let unit = match freq?.as_str() {
            "DAILY" if by_day.is_empty() && month_day.is_none() && month.is_none() => Unit::Day,
            "WEEKLY" if month_day.is_none() && month.is_none() => {
                let mut days = Vec::new();
                for item in by_day {
                    let day = from_code(&item.to_ascii_uppercase())?;
                    if !days.contains(&day) {
                        days.push(day);
                    }
                }
                let workdays = days.len() == 5 && WORKDAYS.iter().all(|d| days.contains(d));
                if workdays && every == 1 {
                    Unit::Weekday
                } else {
                    Unit::Week(days)
                }
            }
            "MONTHLY" if month.is_none() => match (by_day.as_slice(), month_day) {
                ([], None) => Unit::Month(MonthDay::Same),
                ([], Some(-1)) => Unit::Month(MonthDay::Last),
                ([], Some(n)) => {
                    let n = u32::try_from(n).ok().filter(|n| (1..=31).contains(n))?;
                    Unit::Month(MonthDay::Day(n))
                }
                ([item], None) => {
                    let item = item.to_ascii_uppercase();
                    let split = item.len().checked_sub(2)?;
                    let (nth, day) = (item.get(..split)?, from_code(item.get(split..)?)?);
                    let nth = match nth.parse::<i32>().ok()? {
                        -1 => None,
                        n => Some(u32::try_from(n).ok().filter(|n| (1..=5).contains(n))?),
                    };
                    Unit::Month(MonthDay::Weekday(nth, day))
                }
                _ => return None,
            },
            "YEARLY" if by_day.is_empty() => match (month, month_day) {
                (None, None) => Unit::Year(None),
                (Some(month), Some(day)) => {
                    let day = u32::try_from(day).ok().filter(|d| (1..=31).contains(d))?;
                    Unit::Year(Some((month, day)))
                }
                _ => return None,
            },
            _ => return None,
        };
        Some(Self {
            every,
            unit,
            when_done: false,
        })
    }

    /// Text pravidla pro řádek úkolu (za `🔁`), který [`Recurrence::parse`] přečte zpět.
    pub fn text(&self) -> String {
        let n = self.every;
        let counted = |unit: &str| match n {
            1 => format!("every {unit}"),
            _ => format!("every {n} {unit}s"),
        };
        let mut out = match &self.unit {
            Unit::Day => counted("day"),
            Unit::Weekday => "every weekday".to_owned(),
            Unit::Week(days) if days.is_empty() => counted("week"),
            Unit::Week(days) => {
                let list: Vec<&str> = days.iter().map(|d| name(*d)).collect();
                format!("{} on {}", counted("week"), list.join(", "))
            }
            Unit::Month(MonthDay::Same) => counted("month"),
            Unit::Month(MonthDay::Day(day)) => {
                format!("{} on the {}", counted("month"), ordinal(*day))
            }
            Unit::Month(MonthDay::Last) => format!("{} on the last", counted("month")),
            Unit::Month(MonthDay::Weekday(Some(nth), day)) => {
                format!(
                    "{} on the {} {}",
                    counted("month"),
                    ordinal(*nth),
                    name(*day)
                )
            }
            Unit::Month(MonthDay::Weekday(None, day)) => {
                format!("{} on the last {}", counted("month"), name(*day))
            }
            Unit::Year(None) => counted("year"),
            Unit::Year(Some((month, day))) => {
                let month = usize::try_from(*month)
                    .ok()
                    .and_then(|m| MONTHS.get(m.checked_sub(1)?))
                    .copied()
                    .unwrap_or("January");
                format!("{} on {month} {day}", counted("year"))
            }
        };
        if self.when_done {
            out.push_str(" when done");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text pravidla, jeho `RRULE` a text, který z `RRULE` vznikne zpět.
    const PAIRS: [(&str, &str); 14] = [
        ("every day", "FREQ=DAILY"),
        ("every 3 days", "FREQ=DAILY;INTERVAL=3"),
        ("every weekday", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"),
        ("every week", "FREQ=WEEKLY"),
        ("every 2 weeks", "FREQ=WEEKLY;INTERVAL=2"),
        ("every week on Monday, Friday", "FREQ=WEEKLY;BYDAY=MO,FR"),
        ("every month", "FREQ=MONTHLY"),
        ("every month on the 1st", "FREQ=MONTHLY;BYMONTHDAY=1"),
        (
            "every 2 months on the 22nd",
            "FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=22",
        ),
        ("every month on the last", "FREQ=MONTHLY;BYMONTHDAY=-1"),
        ("every month on the 2nd Tuesday", "FREQ=MONTHLY;BYDAY=2TU"),
        ("every month on the last Friday", "FREQ=MONTHLY;BYDAY=-1FR"),
        ("every year", "FREQ=YEARLY"),
        (
            "every year on January 5",
            "FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=5",
        ),
    ];

    #[test]
    fn every_shape_goes_to_rrule_and_back() {
        for (text, rule) in PAIRS {
            let parsed = Recurrence::parse(text).unwrap();
            assert_eq!(parsed.to_rrule().as_deref(), Some(rule), "{text}");
            let back = Recurrence::from_rrule(rule).unwrap();
            assert_eq!(back, parsed, "{rule}");
            assert_eq!(back.text(), text, "{rule}");
        }
    }

    #[test]
    fn short_forms_keep_their_meaning_in_text() {
        let rule = Recurrence::parse("every Tuesday").unwrap();
        assert_eq!(rule.text(), "every week on Tuesday");
        assert_eq!(Recurrence::parse(&rule.text()), Some(rule));
        let other = Recurrence::parse("every other week").unwrap();
        assert_eq!(other.text(), "every 2 weeks");
    }

    #[test]
    fn when_done_has_no_rrule_but_keeps_its_text() {
        let rule = Recurrence::parse("every 2 weeks when done").unwrap();
        assert_eq!(rule.to_rrule(), None);
        assert_eq!(rule.text(), "every 2 weeks when done");
    }

    #[test]
    fn rules_samar_cannot_express_are_refused() {
        for rule in [
            "FREQ=DAILY;COUNT=5",
            "FREQ=WEEKLY;UNTIL=20270101T000000Z",
            "FREQ=MONTHLY;BYDAY=MO,TU",
            "FREQ=MONTHLY;BYDAY=1MO;BYSETPOS=1",
            "FREQ=MONTHLY;BYMONTHDAY=-2",
            "FREQ=YEARLY;BYMONTH=2",
            "FREQ=HOURLY",
            "INTERVAL=2",
            "FREQ=DAILY;INTERVAL=0",
            "nonsense",
        ] {
            assert_eq!(Recurrence::from_rrule(rule), None, "{rule}");
        }
    }

    #[test]
    fn rrule_is_read_regardless_of_case_and_week_start() {
        let rule = Recurrence::from_rrule("freq=weekly;wkst=SU;byday=mo,fr").unwrap();
        assert_eq!(rule.text(), "every week on Monday, Friday");
    }
}
