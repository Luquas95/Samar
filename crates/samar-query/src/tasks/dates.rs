//! Datumové výrazy v dotazu: `2026-11-01`, `today`, `tomorrow`, `in two weeks`, `3 days ago`,
//! `next week`, `this month`, `next monday`, rozsah `2026-11-01 2026-11-30`. Výsledek je
//! rozsah dní (u jednoho dne začátek = konec).

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};

/// Rozsah dní včetně obou konců.
pub type Span = (NaiveDate, NaiveDate);

const NUMBERS: [&str; 13] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve",
];

fn number(word: &str) -> Option<u64> {
    word.parse()
        .ok()
        .or_else(|| NUMBERS.iter().position(|n| *n == word).map(|n| n as u64))
        .or_else(|| (word == "a" || word == "an").then_some(1))
}

fn weekday(word: &str) -> Option<Weekday> {
    const DAYS: [(&str, Weekday); 7] = [
        ("monday", Weekday::Mon),
        ("tuesday", Weekday::Tue),
        ("wednesday", Weekday::Wed),
        ("thursday", Weekday::Thu),
        ("friday", Weekday::Fri),
        ("saturday", Weekday::Sat),
        ("sunday", Weekday::Sun),
    ];
    (word.len() >= 3)
        .then(|| DAYS.iter().find(|(name, _)| name.starts_with(word)))
        .flatten()
        .map(|(_, day)| *day)
}

fn shift(day: NaiveDate, amount: u64, unit: &str, forward: bool) -> Option<NaiveDate> {
    let unit = unit.trim_end_matches('s');
    let months = |n: u64| -> Option<Months> { Some(Months::new(u32::try_from(n).ok()?)) };
    match (unit, forward) {
        ("day", true) => day.checked_add_days(Days::new(amount)),
        ("day", false) => day.checked_sub_days(Days::new(amount)),
        ("week", true) => day.checked_add_days(Days::new(amount * 7)),
        ("week", false) => day.checked_sub_days(Days::new(amount * 7)),
        ("month", true) => day.checked_add_months(months(amount)?),
        ("month", false) => day.checked_sub_months(months(amount)?),
        ("year", true) => day.checked_add_months(months(amount * 12)?),
        ("year", false) => day.checked_sub_months(months(amount * 12)?),
        _ => None,
    }
}

fn period(day: NaiveDate, unit: &str) -> Option<Span> {
    match unit.trim_end_matches('s') {
        "week" => {
            let week = day.week(Weekday::Mon);
            Some((week.first_day(), week.last_day()))
        }
        "month" => {
            let first = day.with_day(1)?;
            Some((first, first.checked_add_months(Months::new(1))?.pred_opt()?))
        }
        "year" => Some((
            NaiveDate::from_ymd_opt(day.year(), 1, 1)?,
            NaiveDate::from_ymd_opt(day.year(), 12, 31)?,
        )),
        _ => None,
    }
}

/// Rozebere datumový výraz (malými písmeny) vůči dnešku.
pub fn parse_date(text: &str, today: NaiveDate) -> Option<Span> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let single = |day: NaiveDate| Some((day, day));
    match words.as_slice() {
        [date] if date.len() == 10 => single(NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?),
        [from, to] if from.len() == 10 && to.len() == 10 => {
            let from = NaiveDate::parse_from_str(from, "%Y-%m-%d").ok()?;
            let to = NaiveDate::parse_from_str(to, "%Y-%m-%d").ok()?;
            Some((from.min(to), from.max(to)))
        }
        ["today"] => single(today),
        ["tomorrow"] => single(today.succ_opt()?),
        ["yesterday"] => single(today.pred_opt()?),
        ["in", n, unit] => single(shift(today, number(n)?, unit, true)?),
        [n, unit, "ago"] => single(shift(today, number(n)?, unit, false)?),
        ["this", unit] => period(today, unit),
        ["next", unit] => match weekday(unit) {
            Some(day) => {
                let mut next = today.succ_opt()?;
                while next.weekday() != day {
                    next = next.succ_opt()?;
                }
                single(next)
            }
            None => period(shift(today, 1, unit, true)?, unit),
        },
        ["last", unit] => match weekday(unit) {
            Some(day) => {
                let mut last = today.pred_opt()?;
                while last.weekday() != day {
                    last = last.pred_opt()?;
                }
                single(last)
            }
            None => period(shift(today, 1, unit, false)?, unit),
        },
        _ => None,
    }
}
