//! Počet slov a znaků poznámky pro stavový řádek.

use unicode_segmentation::UnicodeSegmentation;

/// Počty slov a znaků.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextStats {
    /// Slova podle Unicode (UAX #29): čísla a slova s diakritikou, ne interpunkce a značky.
    pub words: usize,
    /// Znaky bez konců řádků.
    pub characters: usize,
}

/// Počty slov a znaků textu `text`; frontmatter na začátku se nepočítá.
pub fn text_stats(text: &str) -> TextStats {
    let body = &text[body_start(text)..];
    TextStats {
        words: body.unicode_words().count(),
        characters: body.chars().filter(|c| !matches!(c, '\n' | '\r')).count(),
    }
}

/// Počty slov a znaků vybraného úseku (bez ohledu na frontmatter).
pub fn selection_stats(text: &str) -> TextStats {
    TextStats {
        words: text.unicode_words().count(),
        characters: text.chars().filter(|c| !matches!(c, '\n' | '\r')).count(),
    }
}

/// Bajt, kde po frontmatteru (`---` … `---`) začíná tělo; bez frontmatteru 0.
fn body_start(text: &str) -> usize {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return 0;
    };
    if first.trim_start_matches('\u{feff}').trim_end() != "---" {
        return 0;
    }
    let mut offset = first.len();
    for line in lines {
        offset += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return offset;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words_and_characters_without_frontmatter() {
        let text = "---\ntags: [a]\n---\nPříliš žluťoučký kůň, 3 krát!\n\n**úpěl** [[ódy]]";
        let stats = text_stats(text);
        assert_eq!(stats.words, 7);
        assert_eq!(
            stats.characters,
            "Příliš žluťoučký kůň, 3 krát!**úpěl** [[ódy]]"
                .chars()
                .count()
        );
    }

    #[test]
    fn unclosed_frontmatter_is_counted_as_text() {
        assert_eq!(text_stats("---\nslovo").words, 1);
        assert_eq!(text_stats("").words, 0);
        assert_eq!(selection_stats("dvě slova").words, 2);
    }
}
