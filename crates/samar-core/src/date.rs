//! Pomocné funkce pro kalendářní data (`jiff::civil`): posuny bez paniky na hranici rozsahu,
//! pondělí týdne a datum ve tvaru `RRRR-MM-DD`.

use jiff::Span;
use jiff::civil::Date;

/// Formát data v poznámkách, frontmatteru a názvech souborů.
pub const DATE_FORMAT: &str = "%Y-%m-%d";

/// Posun o `days` dní (i záporně); `None` mimo rozsah dat.
pub fn add_days(date: Date, days: i64) -> Option<Date> {
    date.checked_add(Span::new().try_days(days).ok()?).ok()
}

/// Posun o `months` měsíců (i záporně); den za koncem cílového měsíce se zkrátí na jeho
/// poslední den (31. 1. + 1 měsíc = 28. 2.). `None` mimo rozsah dat.
pub fn add_months(date: Date, months: i64) -> Option<Date> {
    date.checked_add(Span::new().try_months(months).ok()?).ok()
}

/// Pondělí týdne (ISO, pondělí až neděle), ve kterém leží `date`.
pub fn monday(date: Date) -> Date {
    add_days(date, -i64::from(date.weekday().to_monday_zero_offset())).unwrap_or(date)
}

/// Datum `RRRR-MM-DD`; `None`, není-li platné.
pub fn parse_date(text: &str) -> Option<Date> {
    Date::strptime(DATE_FORMAT, text).ok()
}

/// Datum jako `RRRR-MM-DD`.
pub fn format_date(date: Date) -> String {
    date.strftime(DATE_FORMAT).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn shifts_clamp_to_month_end_and_stop_at_range() {
        assert_eq!(add_days(date(2026, 12, 31), 1), Some(date(2027, 1, 1)));
        assert_eq!(add_days(date(2026, 3, 1), -1), Some(date(2026, 2, 28)));
        assert_eq!(add_months(date(2026, 1, 31), 1), Some(date(2026, 2, 28)));
        assert_eq!(add_months(date(2028, 1, 31), 1), Some(date(2028, 2, 29)));
        assert_eq!(add_months(date(2026, 3, 31), -1), Some(date(2026, 2, 28)));
        assert_eq!(add_months(date(2026, 5, 31), 12), Some(date(2027, 5, 31)));
        assert_eq!(add_days(Date::MAX, 1), None);
        assert_eq!(add_days(date(2026, 1, 1), i64::MAX), None);
        assert_eq!(add_months(date(2026, 1, 1), i64::MIN), None);
    }

    #[test]
    fn monday_of_week() {
        // Čtvrtek 12. 11. 2026, neděle 15. 11. a pondělí 16. 11.
        assert_eq!(monday(date(2026, 11, 12)), date(2026, 11, 9));
        assert_eq!(monday(date(2026, 11, 15)), date(2026, 11, 9));
        assert_eq!(monday(date(2026, 11, 16)), date(2026, 11, 16));
        // Přes přelom roku.
        assert_eq!(monday(date(2027, 1, 1)), date(2026, 12, 28));
    }

    #[test]
    fn parses_like_before() {
        assert_eq!(parse_date("2026-01-05"), Some(date(2026, 1, 5)));
        // Bez úvodních nul (chrono je přijímalo také).
        assert_eq!(parse_date("2026-1-5"), Some(date(2026, 1, 5)));
        assert_eq!(parse_date("2026-02-30"), None);
        assert_eq!(parse_date("2026-13-01"), None);
        assert_eq!(parse_date("2026-01-05x"), None);
        assert_eq!(parse_date("2026-01-05 "), None);
        assert_eq!(parse_date("dnes"), None);
        assert_eq!(parse_date(""), None);
        assert_eq!(format_date(date(2026, 1, 5)), "2026-01-05");
        assert_eq!(format_date(date(987, 1, 5)), "0987-01-05");
    }
}
