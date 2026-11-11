//! Blok obsahu ` ```toc ` (pluginy Table of Contents a Automatic Table of Contents): volby bloku
//! a položky z nadpisů poznámky.
//!
//! ````markdown
//! ```toc
//! title: Obsah
//! minLevel: 2
//! maxLevel: 3
//! style: nestedOrderedList
//! ```
//! ````

/// Volby bloku `toc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocOptions {
    /// Titulek nad seznamem.
    pub title: Option<String>,
    /// Nejmenší a největší úroveň nadpisu (1–6).
    pub min_level: u8,
    pub max_level: u8,
    /// Číslovaný seznam (`style: nestedOrderedList`).
    pub ordered: bool,
}

impl Default for TocOptions {
    fn default() -> Self {
        Self {
            title: None,
            min_level: 1,
            max_level: 6,
            ordered: false,
        }
    }
}

impl TocOptions {
    /// Volby z řádků bloku (`klíč: hodnota`); neznámé klíče a neplatné hodnoty se ignorují.
    /// `maxLevel: 0` znamená bez omezení.
    pub fn parse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut options = Self::default();
        for line in lines {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_matches('"').trim();
            let level = || value.parse::<u8>().ok();
            match key.trim().to_ascii_lowercase().as_str() {
                "title" if !value.is_empty() => options.title = Some(value.to_owned()),
                "minlevel" => {
                    if let Some(level) = level().filter(|l| (1..=6).contains(l)) {
                        options.min_level = level;
                    }
                }
                "maxlevel" => match level() {
                    Some(0) => options.max_level = 6,
                    Some(level @ 1..=6) => options.max_level = level,
                    _ => {}
                },
                "style" => options.ordered = value.eq_ignore_ascii_case("nestedOrderedList"),
                _ => {}
            }
        }
        options
    }
}

/// Položka obsahu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocItem {
    /// Řádek nadpisu v poznámce.
    pub line: usize,
    /// Zanoření od nejvyšší úrovně v obsahu (0 = nejvyšší).
    pub depth: usize,
    /// Text položky; u číslovaného seznamu s číslem (`2.`).
    pub text: String,
}

/// Položky obsahu z nadpisů `(řádek, úroveň, text)` v pořadí poznámky.
pub fn toc_items(headings: &[(usize, u8, String)], options: &TocOptions) -> Vec<TocItem> {
    let included: Vec<&(usize, u8, String)> = headings
        .iter()
        .filter(|(_, level, _)| (options.min_level..=options.max_level).contains(level))
        .collect();
    let top = included
        .iter()
        .map(|(_, level, _)| *level)
        .min()
        .unwrap_or(1);
    // Číslování na každé úrovni zanoření; hlubší úroveň se po vyšší položce vynuluje.
    let mut counters = [0usize; 6];
    included
        .into_iter()
        .map(|(line, level, text)| {
            let depth = usize::from(level - top);
            let text = if options.ordered {
                counters[depth] += 1;
                counters[depth + 1..].fill(0);
                format!("{}. {text}", counters[depth])
            } else {
                text.clone()
            };
            TocItem {
                line: *line,
                depth,
                text,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headings() -> Vec<(usize, u8, String)> {
        vec![
            (0, 1, "Titul".into()),
            (3, 2, "Úvod".into()),
            (5, 3, "Detail".into()),
            (8, 2, "Závěr".into()),
            (9, 4, "Hluboko".into()),
        ]
    }

    #[test]
    fn options_are_read_from_the_block() {
        let options = TocOptions::parse(["title: Obsah", "minLevel: 2", "maxLevel: 3", "x"]);
        assert_eq!(options.title.as_deref(), Some("Obsah"));
        assert_eq!((options.min_level, options.max_level), (2, 3));
        assert!(!options.ordered);
        let options = TocOptions::parse(["maxLevel: 0", "minLevel: 9", "style: nestedOrderedList"]);
        assert_eq!((options.min_level, options.max_level), (1, 6));
        assert!(options.ordered);
    }

    #[test]
    fn items_are_filtered_nested_and_numbered() {
        let options = TocOptions::parse(["minLevel: 2", "maxLevel: 3"]);
        let items = toc_items(&headings(), &options);
        let shown: Vec<(usize, usize, &str)> = items
            .iter()
            .map(|i| (i.line, i.depth, i.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            vec![(3, 0, "Úvod"), (5, 1, "Detail"), (8, 0, "Závěr")]
        );

        let options = TocOptions::parse(["style: nestedOrderedList", "minLevel: 2"]);
        let texts: Vec<String> = toc_items(&headings(), &options)
            .into_iter()
            .map(|i| i.text)
            .collect();
        assert_eq!(
            texts,
            vec!["1. Úvod", "1. Detail", "2. Závěr", "1. Hluboko"]
        );
    }
}
