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

/// Kterým dnem začíná týden v kalendářích.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
    Saturday,
}

impl WeekStart {
    /// Podle hodnoty v nastavení (`monday`, `sunday`, `saturday`); neznámá = pondělí.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "sunday" => Self::Sunday,
            "saturday" => Self::Saturday,
            _ => Self::Monday,
        }
    }

    /// O kolik dní před pondělím týden začíná.
    fn lead(self) -> usize {
        match self {
            Self::Monday => 0,
            Self::Sunday => 1,
            Self::Saturday => 2,
        }
    }

    /// Kolikátý den týdne je `date` (0–6).
    pub fn index(self, date: Date) -> usize {
        let monday = usize::from(date.weekday().to_monday_zero_offset().unsigned_abs());
        (monday + self.lead()) % 7
    }

    /// První den týdne, ve kterém leží `date`.
    pub fn first(self, date: Date) -> Date {
        let back = i64::try_from(self.index(date)).unwrap_or(0);
        add_days(date, -back).unwrap_or(date)
    }

    /// Pondělí týdne, který začíná dnem `first`: podle něj je číslo týdne (ISO).
    pub fn monday_of(self, first: Date) -> Date {
        let lead = i64::try_from(self.lead()).unwrap_or(0);
        add_days(first, lead).unwrap_or(first)
    }

    /// Zkratky dnů v pořadí týdne.
    pub fn names(self) -> [&'static str; 7] {
        let mut names = ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"];
        names.rotate_right(self.lead());
        names
    }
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
    fn a_week_can_start_on_sunday_or_saturday() {
        // Neděle 15. 11. 2026.
        let sunday = date(2026, 11, 15);
        assert_eq!(WeekStart::Monday.first(sunday), date(2026, 11, 9));
        assert_eq!(WeekStart::Sunday.first(sunday), sunday);
        assert_eq!(WeekStart::Saturday.first(sunday), date(2026, 11, 14));
        for start in [WeekStart::Monday, WeekStart::Sunday, WeekStart::Saturday] {
            let first = start.first(sunday);
            assert_eq!(start.index(first), 0);
            assert_eq!(start.names()[start.index(sunday)], "Ne");
            assert_eq!(
                start.monday_of(first).weekday(),
                jiff::civil::Weekday::Monday
            );
        }
        assert_eq!(WeekStart::Sunday.names()[0], "Ne");
        assert_eq!(WeekStart::Saturday.names()[..2], ["So", "Ne"]);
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
