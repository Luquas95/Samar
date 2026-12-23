//! Opakování úkolu `🔁 every …` v syntaxi pluginu Tasks: `every day`, `every 3 days`,
//! `every weekday`, `every week on Monday, Friday`, `every Tuesday`, `every month on the 1st`,
//! `every month on the last`, `every month on the 2nd Tuesday`, `every year on January 5`,
//! s volitelným `when done` (počítá se od data dokončení, ne od termínu).

use jiff::Span;
use jiff::civil::{Date, Weekday};

/// Pravidlo opakování.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recurrence {
    pub every: u32,
    pub unit: Unit,
    /// Další výskyt se počítá od dne dokončení.
    pub when_done: bool,
}

/// Jednotka opakování a případné upřesnění dne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unit {
    Day,
    /// Pondělí až pátek.
    Weekday,
    /// Týdně; prázdný seznam = stejný den v týdnu jako výchozí datum.
    Week(Vec<Weekday>),
    Month(MonthDay),
    /// Ročně; `Some((měsíc, den))` = v daný den roku.
    Year(Option<(u32, u32)>),
}

/// Den v měsíci u měsíčního opakování.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthDay {
    /// Stejný den jako výchozí datum.
    Same,
    /// Konkrétní den (1–31; v kratším měsíci poslední den).
    Day(u32),
    /// Poslední den měsíce.
    Last,
    /// N-tý (1–5) nebo poslední (`None`) daný den v týdnu.
    Weekday(Option<u32>, Weekday),
}

impl Recurrence {
    /// Rozebere text za `🔁`; `None`, není-li to platné pravidlo.
    pub fn parse(text: &str) -> Option<Self> {
        let lower = text.trim().to_lowercase().replace(',', " , ");
        let mut words: Vec<&str> = lower.split_whitespace().collect();
        let when_done = words.ends_with(&["when", "done"]);
        if when_done {
            words.truncate(words.len() - 2);
        }
        let mut rest = words.strip_prefix(&["every"])?;
        let mut every = 1;
        if let Some((first, tail)) = rest.split_first()
            && let Ok(n) = first.parse::<u32>()
        {
            every = n;
            rest = tail;
        } else if rest.first() == Some(&"other") {
            every = 2;
            rest = &rest[1..];
        }
        if every == 0 {
            return None;
        }
        let (unit_word, spec) = rest.split_first()?;
        let spec = match spec {
            ["on", tail @ ..] => tail,
            [] => &[],
            _ => return None,
        };
        let unit = match unit_word.trim_end_matches('s') {
            "day" if spec.is_empty() => Unit::Day,
            "weekday" if spec.is_empty() && every == 1 => Unit::Weekday,
            "week" => Unit::Week(weekdays(spec)?),
            "month" => Unit::Month(month_day(spec)?),
            "year" => Unit::Year(year_day(spec)?),
            _ => {
                // `every Monday`, `every Monday and Friday`.
                let days = weekdays(rest)?;
                if days.is_empty() {
                    return None;
                }
                Unit::Week(days)
            }
        };
        Some(Self {
            every,
            unit,
            when_done,
        })
    }

    /// Další výskyt po datu `base`.
    pub fn next(&self, base: Date) -> Option<Date> {
        let every = self.every;
        match &self.unit {
            Unit::Day => add_days(base, i64::from(every)),
            Unit::Weekday => {
                let mut day = base.tomorrow().ok()?;
                while matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
                    day = day.tomorrow().ok()?;
                }
                Some(day)
            }
            Unit::Week(days) if days.is_empty() => add_days(base, 7 * i64::from(every)),
            Unit::Week(days) => {
                let monday = add_days(base, -i64::from(base.weekday().to_monday_zero_offset()))?;
                let in_week = |start: Date, after: Option<Date>| {
                    (0..7)
                        .filter_map(|n| add_days(start, n))
                        .find(|d| days.contains(&d.weekday()) && after.is_none_or(|a| *d > a))
                };
                in_week(monday, Some(base)).or_else(|| {
                    let next = add_days(monday, 7 * i64::from(every))?;
                    in_week(next, None)
                })
            }
            Unit::Month(day) => {
                let first = base.first_of_month();
                let candidate = |month_start: Date| match day {
                    MonthDay::Same => clamp_day(month_start, base.day().unsigned_abs().into()),
                    MonthDay::Day(n) => clamp_day(month_start, *n),
                    MonthDay::Last => last_day(month_start),
                    MonthDay::Weekday(nth, weekday) => nth_weekday(month_start, *nth, *weekday),
                };
                if !matches!(day, MonthDay::Same)
                    && let Some(this) = candidate(first)
                    && this > base
                {
                    return Some(this);
                }
                let mut month = first;
                // Měsíc bez pátého úterý se přeskočí.
                for _ in 0..12 {
                    month = add_months(month, i64::from(every))?;
                    if let Some(found) = candidate(month) {
                        return Some(found);
                    }
                }
                None
            }
            Unit::Year(None) => add_months(base, 12 * i64::from(every)),
            Unit::Year(Some((month, day))) => {
                let in_year = |year: i64| {
                    let year = i16::try_from(year).ok()?;
                    let month = i8::try_from(*month).ok()?;
                    Date::new(year, month, 1)
                        .ok()
                        .and_then(|m| clamp_day(m, *day))
                };
                match in_year(base.year().into()) {
                    Some(this) if this > base => Some(this),
                    _ => in_year(i64::from(base.year()) + i64::from(every)),
                }
            }
        }
    }
}

/// Posun o dny; `None` mimo rozsah dat.
fn add_days(date: Date, days: i64) -> Option<Date> {
    date.checked_add(Span::new().try_days(days).ok()?).ok()
}

/// Posun o měsíce; den za koncem cílového měsíce se zkrátí na poslední den (31. 1. + 1 = 28. 2.).
fn add_months(date: Date, months: i64) -> Option<Date> {
    date.checked_add(Span::new().try_months(months).ok()?).ok()
}

fn clamp_day(month_start: Date, day: u32) -> Option<Date> {
    let last = month_start.days_in_month().unsigned_abs();
    let day = i8::try_from(day.min(u32::from(last))).ok()?;
    month_start.with().day(day).build().ok()
}

fn last_day(month_start: Date) -> Option<Date> {
    Some(month_start.last_of_month())
}

fn nth_weekday(month_start: Date, nth: Option<u32>, weekday: Weekday) -> Option<Date> {
    match nth {
        Some(n) => month_start
            .nth_weekday_of_month(i8::try_from(n).ok().filter(|n| *n > 0)?, weekday)
            .ok(),
        None => {
            let mut day = last_day(month_start)?;
            while day.weekday() != weekday {
                day = day.yesterday().ok()?;
            }
            Some(day)
        }
    }
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word.get(..3)? {
        "mon" => Weekday::Monday,
        "tue" => Weekday::Tuesday,
        "wed" => Weekday::Wednesday,
        "thu" => Weekday::Thursday,
        "fri" => Weekday::Friday,
        "sat" => Weekday::Saturday,
        "sun" => Weekday::Sunday,
        _ => return None,
    })
}

/// Seznam dnů v týdnu oddělený čárkami a `and`; prázdný vstup = prázdný seznam.
fn weekdays(words: &[&str]) -> Option<Vec<Weekday>> {
    let mut days = Vec::new();
    for word in words {
        if matches!(*word, "," | "and") {
            continue;
        }
        let day = weekday(word)?;
        if !days.contains(&day) {
            days.push(day);
        }
    }
    Some(days)
}

/// Řadová číslovka `1st`, `2nd`, `15th`, `22`.
fn ordinal(word: &str) -> Option<u32> {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let n: u32 = digits.parse().ok()?;
    (1..=31).contains(&n).then_some(n)
}

fn month_day(words: &[&str]) -> Option<MonthDay> {
    let words = words.strip_prefix(&["the"]).unwrap_or(words);
    Some(match words {
        [] => MonthDay::Same,
        ["last"] => MonthDay::Last,
        ["last", day] => MonthDay::Weekday(None, weekday(day)?),
        [n] => MonthDay::Day(ordinal(n)?),
        [n, day] => {
            let n = ordinal(n).filter(|n| *n <= 5)?;
            MonthDay::Weekday(Some(n), weekday(day)?)
        }
        _ => return None,
    })
}

fn year_day(words: &[&str]) -> Option<Option<(u32, u32)>> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    match words {
        [] => Some(None),
        [month, day] => {
            let m = MONTHS.iter().position(|m| month.starts_with(m))?;
            let m = u32::try_from(m).ok()? + 1;
            Some(Some((m, ordinal(day)?)))
        }
        _ => None,
    }
}
