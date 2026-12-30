//! České tvary podstatných jmen podle počtu, společné pro desktop i Android.

/// Tvar podle počtu bez čísla: 1 slovo, 2–4 slova, 0 a 5+ slov.
pub fn plural_form<'a>(count: usize, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match count {
        1 => one,
        2..=4 => few,
        _ => many,
    }
}

/// Počet i s tvarem: „3 slova“.
pub fn plural(count: usize, one: &str, few: &str, many: &str) -> String {
    format!("{count} {}", plural_form(count, one, few, many))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn czech_plurals() {
        assert_eq!(plural(0, "slovo", "slova", "slov"), "0 slov");
        assert_eq!(plural(1, "slovo", "slova", "slov"), "1 slovo");
        assert_eq!(plural(3, "slovo", "slova", "slov"), "3 slova");
        assert_eq!(plural(5, "slovo", "slova", "slov"), "5 slov");
        assert_eq!(plural(22, "znak", "znaky", "znaků"), "22 znaků");
        assert_eq!(plural_form(2, "den", "dny", "dní"), "dny");
    }
}
