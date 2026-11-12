//! Formát data a času ve stylu moment.js (jako šablony a denní poznámky v Obsidianu):
//! `YYYY-MM-DD`, `dddd D. MMMM`, `[W]WW`, text v hranatých závorkách se nepřekládá.

use chrono::{Datelike, NaiveDateTime, Timelike};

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
/// Měsíce ve 2. pádě („12. listopadu“), použijí se, když formátu předchází den.
const MONTHS_GENITIVE: [&str; 12] = [
    "ledna",
    "února",
    "března",
    "dubna",
    "května",
    "června",
    "července",
    "srpna",
    "září",
    "října",
    "listopadu",
    "prosince",
];
const MONTHS_SHORT: [&str; 12] = [
    "led", "úno", "bře", "dub", "kvě", "čvn", "čvc", "srp", "zář", "říj", "lis", "pro",
];
/// Dny od neděle (jako moment.js: `d` = 0 je neděle).
const DAYS: [&str; 7] = [
    "neděle",
    "pondělí",
    "úterý",
    "středa",
    "čtvrtek",
    "pátek",
    "sobota",
];
const DAYS_SHORT: [&str; 7] = ["ne", "po", "út", "st", "čt", "pá", "so"];

/// Tokeny od nejdelšího, aby `MMMM` vyhrálo nad `MM`.
const TOKENS: [&str; 30] = [
    "YYYY", "GGGG", "gggg", "MMMM", "dddd", "DDDD", "MMM", "ddd", "DDD", "YY", "GG", "gg", "MM",
    "DD", "dd", "WW", "ww", "HH", "hh", "mm", "ss", "Do", "M", "D", "d", "W", "w", "H", "h", "Q",
];

/// Naformátuje datum a čas podle formátu moment.js. Neznámé znaky zůstanou, text
/// v `[hranatých závorkách]` se vypíše bez závorek. Další tokeny: `m`, `s`, `A`, `a`, `E`, `X`.
pub fn format_date(when: NaiveDateTime, format: &str) -> String {
    let mut out = String::new();
    let mut rest = format;
    let mut day_seen = false;
    while let Some(c) = rest.chars().next() {
        if c == '[' {
            let end = rest.find(']').unwrap_or(rest.len());
            out.push_str(&rest[1..end]);
            rest = rest.get(end + 1..).unwrap_or("");
            continue;
        }
        let token = TOKENS.iter().find(|t| rest.starts_with(**t)).copied();
        let token = token.or(match c {
            'm' => Some("m"),
            's' => Some("s"),
            'A' => Some("A"),
            'a' => Some("a"),
            'E' => Some("E"),
            'X' => Some("X"),
            _ => None,
        });
        let Some(token) = token else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        out.push_str(&token_value(when, token, day_seen));
        if matches!(token, "D" | "DD" | "Do") {
            day_seen = true;
        }
        rest = &rest[token.len()..];
    }
    out
}

fn token_value(when: NaiveDateTime, token: &str, day_seen: bool) -> String {
    let month = when.month0() as usize;
    let weekday = when.weekday().num_days_from_sunday() as usize;
    let iso = when.iso_week();
    let hour12 = match when.hour() % 12 {
        0 => 12,
        hour => hour,
    };
    match token {
        "YYYY" => format!("{:04}", when.year()),
        "YY" => format!("{:02}", when.year().rem_euclid(100)),
        "GGGG" | "gggg" => format!("{:04}", iso.year()),
        "GG" | "gg" => format!("{:02}", iso.year().rem_euclid(100)),
        "Q" => (month / 3 + 1).to_string(),
        "MMMM" if day_seen => MONTHS_GENITIVE[month].to_owned(),
        "MMMM" => MONTHS[month].to_owned(),
        "MMM" => MONTHS_SHORT[month].to_owned(),
        "MM" => format!("{:02}", when.month()),
        "M" => when.month().to_string(),
        "DDDD" => format!("{:03}", when.ordinal()),
        "DDD" => when.ordinal().to_string(),
        "DD" => format!("{:02}", when.day()),
        "D" => when.day().to_string(),
        "Do" => format!("{}.", when.day()),
        "dddd" => DAYS[weekday].to_owned(),
        "ddd" | "dd" => DAYS_SHORT[weekday].to_owned(),
        "d" => weekday.to_string(),
        "E" => when.weekday().number_from_monday().to_string(),
        "WW" | "ww" => format!("{:02}", iso.week()),
        "W" | "w" => iso.week().to_string(),
        "HH" => format!("{:02}", when.hour()),
        "H" => when.hour().to_string(),
        "hh" => format!("{hour12:02}"),
        "h" => hour12.to_string(),
        "mm" => format!("{:02}", when.minute()),
        "m" => when.minute().to_string(),
        "ss" => format!("{:02}", when.second()),
        "s" => when.second().to_string(),
        "A" => if when.hour() < 12 { "AM" } else { "PM" }.to_owned(),
        "a" => if when.hour() < 12 { "am" } else { "pm" }.to_owned(),
        "X" => when.and_utc().timestamp().to_string(),
        _ => token.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .and_then(|date| date.and_hms_opt(h, min, 5))
            .unwrap()
    }

    #[test]
    fn numeric_tokens() {
        let when = at(2026, 1, 5, 9, 7);
        assert_eq!(format_date(when, "YYYY-MM-DD"), "2026-01-05");
        assert_eq!(format_date(when, "D.M.YY"), "5.1.26");
        assert_eq!(format_date(when, "HH:mm:ss"), "09:07:05");
        assert_eq!(format_date(when, "H:m:s"), "9:7:5");
        assert_eq!(format_date(at(2026, 1, 5, 0, 0), "h A"), "12 AM");
        assert_eq!(format_date(at(2026, 1, 5, 15, 0), "hh a"), "03 pm");
        assert_eq!(format_date(when, "DDDD Q"), "005 1");
    }

    #[test]
    fn names_weeks_and_literals() {
        let when = at(2026, 11, 12, 10, 0);
        assert_eq!(
            format_date(when, "dddd D. MMMM YYYY"),
            "čtvrtek 12. listopadu 2026"
        );
        assert_eq!(format_date(when, "MMMM YYYY"), "listopad 2026");
        assert_eq!(format_date(when, "ddd MMM"), "čt lis");
        assert_eq!(format_date(when, "d E"), "4 4");
        assert_eq!(format_date(when, "GGGG-[W]WW"), "2026-W46");
        assert_eq!(format_date(when, "[Týden] w"), "Týden 46");
        // ISO týden přes přelom roku.
        assert_eq!(format_date(at(2027, 1, 1, 0, 0), "GGGG-[W]WW"), "2026-W53");
        assert_eq!(format_date(when, "YYYY/MM/[den] Do"), "2026/11/den 12.");
    }
}
