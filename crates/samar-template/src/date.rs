//! Formát data a času ve stylu moment.js (jako šablony a denní poznámky v Obsidianu):
//! `YYYY-MM-DD`, `dddd D. MMMM`, `[W]WW`, text v hranatých závorkách se nepřekládá.

use jiff::civil::DateTime;
use jiff::tz::TimeZone;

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
pub fn format_date(when: DateTime, format: &str) -> String {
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

/// Unixový čas (sekundy od 1970-01-01 00:00 UTC), čas bere jako UTC; zlomky sekund se
/// zaokrouhlují dolů.
fn unix_seconds(when: DateTime) -> Option<i64> {
    let stamp = when.to_zoned_datetime(TimeZone::UTC).ok()?.timestamp();
    Some(stamp.as_second() - i64::from(stamp.subsec_nanosecond() < 0))
}

fn token_value(when: DateTime, token: &str, day_seen: bool) -> String {
    let month = usize::from(when.month().unsigned_abs()) - 1;
    let weekday = usize::from(when.weekday().to_sunday_zero_offset().unsigned_abs());
    let iso = when.date().iso_week_date();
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
        "DDDD" => format!("{:03}", when.day_of_year()),
        "DDD" => when.day_of_year().to_string(),
        "DD" => format!("{:02}", when.day()),
        "D" => when.day().to_string(),
        "Do" => format!("{}.", when.day()),
        "dddd" => DAYS[weekday].to_owned(),
        "ddd" | "dd" => DAYS_SHORT[weekday].to_owned(),
        "d" => weekday.to_string(),
        "E" => when.weekday().to_monday_one_offset().to_string(),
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
        "X" => unix_seconds(when).map_or_else(String::new, |s| s.to_string()),
        _ => token.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn at(y: i16, m: i8, d: i8, h: i8, min: i8) -> DateTime {
        date(y, m, d).at(h, min, 5, 0)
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
        assert_eq!(
            format_date(at(2026, 12, 31, 12, 0), "DDD Q h a"),
            "365 4 12 pm"
        );
        assert_eq!(format_date(at(2028, 12, 31, 23, 0), "DDD"), "366");
    }

    #[test]
    fn unix_time_counts_the_time_as_utc_and_rounds_down() {
        assert_eq!(format_date(at(2026, 1, 5, 9, 7), "X"), "1767604025");
        assert_eq!(format_date(date(1970, 1, 1).at(0, 0, 0, 0), "X"), "0");
        // Před rokem 1970 se zlomek sekundy zaokrouhlí dolů (jako dřív `chrono::timestamp`).
        let before = date(1969, 12, 31).at(23, 59, 59, 500_000_000);
        assert_eq!(format_date(before, "X"), "-1");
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
