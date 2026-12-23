//! Datumové výrazy v dotazu: `2026-11-01`, `today`, `tomorrow`, `in two weeks`, `3 days ago`,
//! `next week`, `this month`, `next monday`, rozsah `2026-11-01 2026-11-30`. Výsledek je
//! rozsah dní (u jednoho dne začátek = konec).

use jiff::civil::{Date, Weekday};

/// Rozsah dní včetně obou konců.
pub type Span = (Date, Date);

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
        ("monday", Weekday::Monday),
        ("tuesday", Weekday::Tuesday),
        ("wednesday", Weekday::Wednesday),
        ("thursday", Weekday::Thursday),
        ("friday", Weekday::Friday),
        ("saturday", Weekday::Saturday),
        ("sunday", Weekday::Sunday),
    ];
    (word.len() >= 3)
        .then(|| DAYS.iter().find(|(name, _)| name.starts_with(word)))
        .flatten()
        .map(|(_, day)| *day)
}

fn shift(day: Date, amount: u64, unit: &str, forward: bool) -> Option<Date> {
    let unit = unit.trim_end_matches('s');
    let amount = i64::try_from(amount).ok()?;
    let amount = if forward { amount } else { -amount };
    let span = match unit {
        "day" => jiff::Span::new().try_days(amount),
        "week" => jiff::Span::new().try_days(amount.checked_mul(7)?),
        "month" => jiff::Span::new().try_months(amount),
        "year" => jiff::Span::new().try_months(amount.checked_mul(12)?),
        _ => return None,
    };
    // Posun o měsíce zkrátí den na konec kratšího měsíce (31. 1. + 1 měsíc = 28. 2.).
    day.checked_add(span.ok()?).ok()
}

fn period(day: Date, unit: &str) -> Option<Span> {
    match unit.trim_end_matches('s') {
        "week" => {
            let offset = jiff::Span::new().try_days(day.weekday().to_monday_zero_offset());
            let monday = day.checked_sub(offset.ok()?).ok()?;
            let sunday = monday
                .checked_add(jiff::Span::new().try_days(6).ok()?)
                .ok()?;
            Some((monday, sunday))
        }
        "month" => Some((day.first_of_month(), day.last_of_month())),
        "year" => Some((day.first_of_year(), day.last_of_year())),
        _ => None,
    }
}

/// Datum `RRRR-MM-DD`.
fn ymd(text: &str) -> Option<Date> {
    Date::strptime("%Y-%m-%d", text).ok()
}

/// Rozebere datumový výraz (malými písmeny) vůči dnešku.
pub fn parse_date(text: &str, today: Date) -> Option<Span> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let single = |day: Date| Some((day, day));
    match words.as_slice() {
        [date] if date.len() == 10 => single(ymd(date)?),
        [from, to] if from.len() == 10 && to.len() == 10 => {
            let from = ymd(from)?;
            let to = ymd(to)?;
            Some((from.min(to), from.max(to)))
        }
        ["today"] => single(today),
        ["tomorrow"] => single(today.tomorrow().ok()?),
        ["yesterday"] => single(today.yesterday().ok()?),
        ["in", n, unit] => single(shift(today, number(n)?, unit, true)?),
        [n, unit, "ago"] => single(shift(today, number(n)?, unit, false)?),
        ["this", unit] => period(today, unit),
        ["next", unit] => match weekday(unit) {
            Some(day) => {
                let mut next = today.tomorrow().ok()?;
                while next.weekday() != day {
                    next = next.tomorrow().ok()?;
                }
                single(next)
            }
            None => period(shift(today, 1, unit, true)?, unit),
        },
        ["last", unit] => match weekday(unit) {
            Some(day) => {
                let mut last = today.yesterday().ok()?;
                while last.weekday() != day {
                    last = last.yesterday().ok()?;
                }
                single(last)
            }
            None => period(shift(today, 1, unit, false)?, unit),
        },
        _ => None,
    }
}
