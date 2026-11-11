//! Opakování úkolu `🔁 every …` v syntaxi pluginu Tasks: `every day`, `every 3 days`,
//! `every weekday`, `every week on Monday, Friday`, `every Tuesday`, `every month on the 1st`,
//! `every month on the last`, `every month on the 2nd Tuesday`, `every year on January 5`,
//! s volitelným `when done` (počítá se od data dokončení, ne od termínu).

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};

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
    pub fn next(&self, base: NaiveDate) -> Option<NaiveDate> {
        let every = self.every;
        match &self.unit {
            Unit::Day => base.checked_add_days(Days::new(u64::from(every))),
            Unit::Weekday => {
                let mut day = base.succ_opt()?;
                while matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
                    day = day.succ_opt()?;
                }
                Some(day)
            }
            Unit::Week(days) if days.is_empty() => {
                base.checked_add_days(Days::new(7 * u64::from(every)))
            }
            Unit::Week(days) => {
                let monday = base.week(Weekday::Mon).first_day();
                let in_week = |start: NaiveDate, after: Option<NaiveDate>| {
                    (0..7)
                        .filter_map(|n| start.checked_add_days(Days::new(n)))
                        .find(|d| days.contains(&d.weekday()) && after.is_none_or(|a| *d > a))
                };
                in_week(monday, Some(base)).or_else(|| {
                    let next = monday.checked_add_days(Days::new(7 * u64::from(every)))?;
                    in_week(next, None)
                })
            }
            Unit::Month(day) => {
                let first = base.with_day(1)?;
                let candidate = |month_start: NaiveDate| match day {
                    MonthDay::Same => clamp_day(month_start, base.day()),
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
                    month = month.checked_add_months(Months::new(every))?;
                    if let Some(found) = candidate(month) {
                        return Some(found);
                    }
                }
                None
            }
            Unit::Year(None) => base.checked_add_months(Months::new(12 * every)),
            Unit::Year(Some((month, day))) => {
                let in_year = |year: i32| {
                    NaiveDate::from_ymd_opt(year, *month, 1).and_then(|m| clamp_day(m, *day))
                };
                match in_year(base.year()) {
                    Some(this) if this > base => Some(this),
                    _ => in_year(base.year() + i32::try_from(every).ok()?),
                }
            }
        }
    }
}

fn clamp_day(month_start: NaiveDate, day: u32) -> Option<NaiveDate> {
    let last = last_day(month_start)?;
    month_start.with_day(day.min(last.day()))
}

fn last_day(month_start: NaiveDate) -> Option<NaiveDate> {
    month_start.checked_add_months(Months::new(1))?.pred_opt()
}

fn nth_weekday(month_start: NaiveDate, nth: Option<u32>, weekday: Weekday) -> Option<NaiveDate> {
    match nth {
        Some(n) => {
            let found = NaiveDate::from_weekday_of_month_opt(
                month_start.year(),
                month_start.month(),
                weekday,
                u8::try_from(n).ok()?,
            )?;
            Some(found)
        }
        None => {
            let mut day = last_day(month_start)?;
            while day.weekday() != weekday {
                day = day.pred_opt()?;
            }
            Some(day)
        }
    }
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word.get(..3)? {
        "mon" => Weekday::Mon,
        "tue" => Weekday::Tue,
        "wed" => Weekday::Wed,
        "thu" => Weekday::Thu,
        "fri" => Weekday::Fri,
        "sat" => Weekday::Sat,
        "sun" => Weekday::Sun,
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
