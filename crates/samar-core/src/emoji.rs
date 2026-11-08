//! Vyhledávání emoji podle krátkého názvu (`:smile:`) nebo anglického popisu. Data jsou
//! z crate `emojis` (Unicode CLDR a gemoji), takže nabídka funguje bez sítě.

/// Jedno emoji z nabídky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiHit {
    /// Samotný znak (nebo sekvence).
    pub emoji: &'static str,
    /// Hlavní krátký název bez dvojteček (`smile`); u emoji bez něj anglický popis.
    pub shortcode: String,
    /// Anglický popis (`grinning face with smiling eyes`).
    pub name: &'static str,
}

/// Emoji bez variant odstínů pleti.
fn base_emoji() -> impl Iterator<Item = &'static emojis::Emoji> {
    emojis::iter().filter(|emoji| {
        emoji
            .skin_tone()
            .is_none_or(|tone| tone == emojis::SkinTone::Default)
    })
}

fn hit(emoji: &'static emojis::Emoji) -> EmojiHit {
    EmojiHit {
        emoji: emoji.as_str(),
        shortcode: emoji
            .shortcode()
            .map_or_else(|| emoji.name().replace(' ', "_"), str::to_owned),
        name: emoji.name(),
    }
}

/// Emoji, jejichž krátký název nebo popis odpovídá dotazu; nejlepší shody první. Dotaz se
/// bere bez velikosti písmen, mezera a `_` platí za totéž. Prázdný dotaz vrátí první emoji
/// v pořadí Unicode (obličeje).
pub fn search_emoji(query: &str, limit: usize) -> Vec<EmojiHit> {
    let query: String = query
        .trim()
        .trim_matches(':')
        .to_lowercase()
        .replace(' ', "_");
    if query.is_empty() {
        return base_emoji().take(limit).map(hit).collect();
    }
    let mut scored: Vec<(u8, usize, &'static emojis::Emoji)> = Vec::new();
    for emoji in base_emoji() {
        let name = emoji.name().to_lowercase().replace(' ', "_");
        let score = emoji
            .shortcodes()
            .map(|code| {
                let code = code.to_lowercase();
                if code == query {
                    0
                } else if code.starts_with(&query) {
                    1
                } else if code.contains(&query) {
                    3
                } else {
                    u8::MAX
                }
            })
            .min()
            .unwrap_or(u8::MAX)
            .min(if name == query {
                0
            } else if name.starts_with(&query) {
                2
            } else if name.contains(&query) {
                4
            } else {
                u8::MAX
            });
        if score != u8::MAX {
            // Při stejné shodě je napřed emoji s kratším názvem (`smile` před `smiley_cat`).
            let length = emoji.shortcode().map_or(name.len(), str::len);
            scored.push((score, length, emoji));
        }
    }
    scored.sort_by_key(|(score, length, _)| (*score, *length));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, emoji)| hit(emoji))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_shortcode_comes_first() {
        let hits = search_emoji("smile", 10);
        assert_eq!(hits[0].shortcode, "smile");
        assert_eq!(hits[0].emoji, "😄");
    }

    #[test]
    fn shorter_names_win_among_prefix_matches() {
        let hits = search_emoji("smi", 20);
        let position = |code: &str| hits.iter().position(|h| h.shortcode == code);
        assert!(position("smile") < position("smiley_cat"));
        assert!(position("smile").is_some());
    }

    #[test]
    fn prefix_and_description_match() {
        assert!(search_emoji("thumbsu", 5).iter().any(|h| h.emoji == "👍"));
        assert!(
            search_emoji("red heart", 5)
                .iter()
                .any(|h| h.emoji == "❤\u{fe0f}")
        );
    }

    #[test]
    fn colons_case_and_underscores_are_ignored() {
        assert_eq!(search_emoji(":SMILE:", 3), search_emoji("smile", 3));
        assert_eq!(search_emoji("red_heart", 3), search_emoji("red heart", 3));
    }

    #[test]
    fn limit_is_respected_and_nonsense_is_empty() {
        assert_eq!(search_emoji("face", 4).len(), 4);
        assert!(search_emoji("zzzqqqxxx", 4).is_empty());
        assert_eq!(search_emoji("", 7).len(), 7);
    }

    #[test]
    fn skin_tone_variants_are_not_listed_separately() {
        let hits = search_emoji("thumbs up", 20);
        assert!(hits.iter().all(|h| !h.emoji.contains('\u{1f3fb}')));
    }
}
