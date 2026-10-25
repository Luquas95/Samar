//! Hledání a nahrazování v textu: prostý text nebo regulární výraz, bez ohledu na velikost
//! písmen a po celých slovech. Pozice jsou indexy znaků, stejně jako ve zbytku crate.

use std::ops::Range;

use regex::{NoExpand, Regex, RegexBuilder};

/// Volby hledání.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// Dotaz je regulární výraz (jinak doslovný text).
    pub regex: bool,
    /// Rozlišovat velikost písmen.
    pub case_sensitive: bool,
    /// Shoda jen na celých slovech.
    pub whole_word: bool,
}

/// Neplatný regulární výraz (text chyby pro uživatele).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchError(pub String);

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Přeložený dotaz.
#[derive(Debug, Clone)]
pub struct Search {
    regex: Regex,
    options: SearchOptions,
}

impl Search {
    /// Přeloží dotaz; prázdný dotaz nic nehledá (`Ok(None)`).
    pub fn new(query: &str, options: SearchOptions) -> Result<Option<Self>, SearchError> {
        if query.is_empty() {
            return Ok(None);
        }
        let mut pattern = if options.regex {
            query.to_owned()
        } else {
            regex::escape(query)
        };
        if options.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!options.case_sensitive)
            .multi_line(true)
            .size_limit(1 << 22)
            .build()
            .map_err(|error| SearchError(first_line(&error.to_string())))?;
        Ok(Some(Self { regex, options }))
    }

    /// Všechny neprázdné shody jako rozsahy znaků, vzestupně.
    pub fn find_all(&self, text: &str) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let (mut byte, mut chars) = (0, 0);
        for m in self.regex.find_iter(text) {
            if m.is_empty() {
                continue;
            }
            chars += text[byte..m.start()].chars().count();
            let length = m.as_str().chars().count();
            found.push(chars..chars + length);
            chars += length;
            byte = m.end();
        }
        found
    }

    /// Co by shodu na `range` nahradilo: v regulárním výrazu se rozvinou `$1`, `${název}`.
    pub fn replacement(&self, text: &str, range: Range<usize>, template: &str) -> String {
        let start = byte_of(text, range.start);
        let end = byte_of(text, range.end);
        if !self.options.regex {
            return template.to_owned();
        }
        match self.regex.captures_at(text, start) {
            Some(captures)
                if captures
                    .get(0)
                    .is_some_and(|m| m.start() == start && m.end() == end) =>
            {
                let mut out = String::new();
                captures.expand(template, &mut out);
                out
            }
            _ => template.to_owned(),
        }
    }

    /// Nahradí všechny shody; vrací nový text a počet nahrazení.
    pub fn replace_all(&self, text: &str, template: &str) -> (String, usize) {
        let count = self.regex.find_iter(text).filter(|m| !m.is_empty()).count();
        let replaced = if self.options.regex {
            self.regex.replace_all(text, template)
        } else {
            self.regex.replace_all(text, NoExpand(template))
        };
        (replaced.into_owned(), count)
    }
}

fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| byte)
}

fn first_line(message: &str) -> String {
    message
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(message)
        .trim()
        .trim_start_matches("error: ")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: usize, end: usize) -> Range<usize> {
        start..end
    }

    fn search(query: &str, options: SearchOptions) -> Search {
        Search::new(query, options).unwrap().unwrap()
    }

    #[test]
    fn plain_search_is_literal_and_ignores_case_by_default() {
        let s = search("a.b", SearchOptions::default());
        assert_eq!(s.find_all("A.B a.b axb"), [0..3, 4..7]);
        let cs = search(
            "a.b",
            SearchOptions {
                case_sensitive: true,
                ..Default::default()
            },
        );
        assert_eq!(cs.find_all("A.B a.b"), vec![range(4, 7)]);
    }

    #[test]
    fn positions_are_character_indices() {
        let s = search("kůň", SearchOptions::default());
        assert_eq!(s.find_all("žluťoučký kůň a Kůň"), [10..13, 16..19]);
    }

    #[test]
    fn whole_word_and_regex_modes() {
        let w = search(
            "rok",
            SearchOptions {
                whole_word: true,
                ..Default::default()
            },
        );
        assert_eq!(w.find_all("rok roky vrok rok"), [0..3, 14..17]);
        let r = search(
            r"\d+",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
        );
        assert_eq!(r.find_all("a 12 b 345"), [2..4, 7..10]);
        let lines = search(
            "^- ",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
        );
        assert_eq!(lines.find_all("- a\nb\n- c"), [0..2, 6..8]);
    }

    #[test]
    fn empty_query_matches_nothing_and_bad_regex_is_an_error() {
        assert!(Search::new("", SearchOptions::default()).unwrap().is_none());
        let error = Search::new(
            "(",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(!error.0.is_empty());
        // Doslovný dotaz se závorkou je v pořádku.
        assert!(
            Search::new("(", SearchOptions::default())
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn empty_matches_are_skipped() {
        let s = search(
            "x*",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
        );
        assert_eq!(s.find_all("axxb"), vec![range(1, 3)]);
    }

    #[test]
    fn replace_all_expands_groups_only_in_regex_mode() {
        let r = search(
            r"(\w+)@(\w+)",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
        );
        assert_eq!(r.replace_all("a@b c@d", "$2:$1"), ("b:a d:c".to_owned(), 2));
        let p = search("a", SearchOptions::default());
        assert_eq!(p.replace_all("aAa", "$1"), ("$1$1$1".to_owned(), 3));
    }

    #[test]
    fn replacement_of_a_single_match_expands_its_groups() {
        let r = search(
            r"(\d)-(\d)",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
        );
        let text = "1-2 3-4";
        let found = r.find_all(text);
        assert_eq!(r.replacement(text, found[1].clone(), "$2/$1"), "4/3");
        let p = search("a", SearchOptions::default());
        assert_eq!(p.replacement("aa", 1..2, "$1"), "$1");
    }
}
