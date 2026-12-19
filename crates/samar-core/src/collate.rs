//! Řazení názvů pro uživatele podle české abecedy (strom, seznamy poznámek, složek a šablon).
//!
//! Malá vlastní obdoba české kolace CLDR bez ICU:
//!
//! - velikost písmen ani diakritika rozhodují až při jinak shodných názvech (`a` < `á` < `b`),
//! - `č`, `ř`, `š`, `ž` jsou samostatná písmena za `c`, `r`, `s`, `z` a `ch` je písmeno za `h`,
//! - čísla se řadí podle hodnoty (`Poznámka 2` < `Poznámka 10`),
//! - mezery a interpunkce jsou před číslicemi a ty před písmeny,
//! - při úplné shodě rozhodne velké písmeno před malým (jako `caseFirst upper` v CLDR) a nakonec
//!   kódové body, takže pořadí je vždy úplné a stálé.
//!
//! Přípona `.md` se při porovnání ignoruje (poznámky se uživateli ukazují bez ní).

use std::cmp::Ordering;

use crate::fuzzy::fold;

/// Jedna jednotka názvu na první (hlavní) úrovni porovnání.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    /// Mezera, interpunkce a jiné znaky; řadí se před čísly a písmeny.
    Other(char),
    /// Číslo bez úvodních nul: počet číslic a číslice, takže `2` < `10`.
    Number(usize, String),
    /// Písmeno jako základní písmeno a pořadí za ním (`č` = `c` + 1, `ch` = `h` + 1).
    Letter(char, u8),
}

/// Klíč pro řazení názvu podle české abecedy, viz [`compare_names`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameKey {
    primary: Vec<Unit>,
    /// Diakritika písmen (0 = bez ní), rozhoduje až při shodě hlavní úrovně.
    secondary: Vec<u32>,
    /// Velikost písmen (0 = velké, 1 = malé nebo bez velikosti).
    tertiary: Vec<u8>,
    raw: String,
}

/// Klíč pro řazení názvu `name` podle české abecedy.
pub fn name_key(name: &str) -> NameKey {
    let stem = strip_md(name);
    let mut key = NameKey {
        primary: Vec::new(),
        secondary: Vec::new(),
        tertiary: Vec::new(),
        raw: name.to_owned(),
    };
    let mut chars = stem.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::from(c);
            while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                digits.push(digit);
            }
            let significant = digits.trim_start_matches('0');
            key.primary
                .push(Unit::Number(significant.len(), significant.to_owned()));
            key.secondary.push(0);
            key.tertiary.push(1);
            continue;
        }
        let lower = c.to_lowercase().next().unwrap_or(c);
        key.tertiary.push(u8::from(lower == c));
        let mut accent = 0;
        let unit = match lower {
            'c' if chars.next_if(|next| matches!(next, 'h' | 'H')).is_some() => {
                Unit::Letter('h', 1)
            }
            'č' => Unit::Letter('c', 1),
            'ř' => Unit::Letter('r', 1),
            'š' => Unit::Letter('s', 1),
            'ž' => Unit::Letter('z', 1),
            _ if lower.is_alphabetic() => {
                let base = fold(lower);
                if base != lower {
                    accent = u32::from(lower);
                }
                Unit::Letter(base, 0)
            }
            _ => Unit::Other(c),
        };
        key.primary.push(unit);
        key.secondary.push(accent);
    }
    key
}

/// Porovná dva názvy podle české abecedy (viz popis modulu).
pub fn compare_names(a: &str, b: &str) -> Ordering {
    name_key(a).cmp(&name_key(b))
}

/// Klíč pro řazení cesty (`Složka/Poznámka.md`) po částech, takže složka je hned před svým
/// obsahem a části se porovnávají jako názvy ([`compare_names`]).
pub fn path_key(path: &str) -> Vec<NameKey> {
    path.split('/').map(name_key).collect()
}

/// Porovná dvě cesty po částech podle české abecedy.
pub fn compare_paths(a: &str, b: &str) -> Ordering {
    path_key(a).cmp(&path_key(b))
}

fn strip_md(name: &str) -> &str {
    let cut = name.len().saturating_sub(3);
    match name.get(cut..) {
        Some(ext) if cut > 0 && ext.eq_ignore_ascii_case(".md") => &name[..cut],
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        names.sort_by(|a, b| compare_names(a, b));
        names
    }

    #[test]
    fn czech_letters_follow_their_base_letter() {
        assert_eq!(
            sorted(&[
                "Základy", "Šablony", "Velke", "Úkoly", "Údržba", "Sešit", "Žába"
            ]),
            [
                "Sešit", "Šablony", "Údržba", "Úkoly", "Velke", "Základy", "Žába"
            ]
        );
        assert_eq!(sorted(&["čtvrtek", "cz", "dům"]), ["cz", "čtvrtek", "dům"]);
        assert_eq!(sorted(&["řeka", "rz", "s"]), ["rz", "řeka", "s"]);
    }

    #[test]
    fn ch_is_a_letter_after_h() {
        assert_eq!(
            sorted(&["chata", "hrad", "ihned", "cesta"]),
            ["cesta", "hrad", "chata", "ihned"]
        );
        assert_eq!(sorted(&["Chyba", "hz"]), ["hz", "Chyba"]);
    }

    #[test]
    fn other_accents_and_case_only_break_ties() {
        assert_eq!(sorted(&["áb", "ac", "ab"]), ["ab", "áb", "ac"]);
        assert_eq!(sorted(&["b", "A", "a", "B"]), ["A", "a", "B", "b"]);
        assert_eq!(sorted(&["Ěx", "ex", "ez"]), ["ex", "Ěx", "ez"]);
    }

    #[test]
    fn numbers_sort_by_value() {
        assert_eq!(
            sorted(&["Poznámka 10", "Poznámka 2", "Poznámka 1"]),
            ["Poznámka 1", "Poznámka 2", "Poznámka 10"]
        );
        assert_eq!(sorted(&["2026-12", "2026-W51"]), ["2026-12", "2026-W51"]);
    }

    #[test]
    fn the_md_extension_and_spaces_sort_like_the_shown_name() {
        assert_eq!(sorted(&["Ab c.md", "Ab.md"]), ["Ab.md", "Ab c.md"]);
        assert_eq!(compare_names("a.md", "a.md"), Ordering::Equal);
        assert_ne!(compare_names("a.md", "a"), Ordering::Equal);
    }

    #[test]
    fn paths_compare_part_by_part() {
        let mut paths = vec!["A b.md", "A/z.md", "Č.md", "B/a.md"];
        paths.sort_by(|a, b| compare_paths(a, b));
        assert_eq!(paths, ["A/z.md", "A b.md", "B/a.md", "Č.md"]);
    }
}
