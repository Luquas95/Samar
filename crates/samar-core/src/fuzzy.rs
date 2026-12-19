//! Fuzzy hledání: dotaz se musí vyskytovat v kandidátovi jako podposloupnost znaků. Velikost
//! písmen a diakritika se ignorují („uvod“ najde „Úvod“). Shody na začátku slov, vedle sebe
//! a v názvu souboru (za posledním `/`) mají vyšší skóre.

/// Shoda dotazu s kandidátem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Čím vyšší, tím lepší shoda.
    pub score: i32,
    /// Indexy znaků (ne bajtů) kandidáta, které dotaz trefil.
    pub positions: Vec<usize>,
}

const CONSECUTIVE_BONUS: i32 = 8;
const BOUNDARY_BONUS: i32 = 6;
const FILENAME_BONUS: i32 = 3;
const GAP_PENALTY: i32 = 1;
/// Zlomek skóre za délku kandidáta: kratší kandidát je při stejné shodě lepší.
const LENGTH_PENALTY_DIV: i32 = 8;

const FOLD: &[(&str, char)] = &[
    ("áàâäãåāą", 'a'),
    ("čćç", 'c'),
    ("ďđ", 'd'),
    ("éèêëěēę", 'e'),
    ("íìîïī", 'i'),
    ("ľĺł", 'l'),
    ("ňńñ", 'n'),
    ("óòôöõőøō", 'o'),
    ("řŕ", 'r'),
    ("šśş", 's'),
    ("ťţ", 't'),
    ("úùûüůűū", 'u'),
    ("ýÿ", 'y'),
    ("žźż", 'z'),
];

/// Znak bez velikosti písmen a diakritiky (vždy jeden znak, aby indexy zůstaly stejné).
pub(crate) fn fold(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    FOLD.iter()
        .find(|(from, _)| from.contains(lower))
        .map_or(lower, |(_, to)| *to)
}

/// Text bez velikosti písmen a diakritiky (znak po znaku, takže má stejný počet znaků).
pub fn fold_text(text: &str) -> String {
    text.chars().map(fold).collect()
}

fn is_boundary(prev: Option<char>) -> bool {
    prev.is_none_or(|c| matches!(c, '/' | '-' | '_' | '.' | ' ' | '(' | '['))
}

/// Najde nejlepší shodu `query` v `candidate`; prázdný dotaz se shoduje se vším (skóre 0).
pub fn fuzzy_match(query: &str, candidate: &str) -> Option<Match> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold)
        .collect();
    if query.is_empty() {
        return Some(Match {
            score: 0,
            positions: Vec::new(),
        });
    }
    let original: Vec<char> = candidate.chars().collect();
    let folded: Vec<char> = original.iter().copied().map(fold).collect();

    // Rychlé zamítnutí: dotaz musí být podposloupnost.
    let mut next = query.iter();
    let mut want = next.next();
    for c in &folded {
        if want == Some(c) {
            want = next.next();
        }
    }
    if want.is_some() {
        return None;
    }

    let filename_start = original
        .iter()
        .rposition(|&c| c == '/')
        .map_or(0, |index| index + 1);
    let bonus = |j: usize| {
        let mut bonus = 1;
        if is_boundary(j.checked_sub(1).map(|p| original[p])) {
            bonus += BOUNDARY_BONUS;
        }
        if j >= filename_start {
            bonus += FILENAME_BONUS;
        }
        bonus
    };

    let (rows, cols) = (query.len(), folded.len());
    // `score[i][j]`: nejlepší skóre, když `query[i]` trefí `folded[j]`; `from[i][j]` je předchozí j.
    let mut score = vec![vec![None::<i32>; cols]; rows];
    let mut from = vec![vec![0usize; cols]; rows];
    for i in 0..rows {
        // Nejlepší skóre řádku i-1 s odstupem alespoň jedna mezera, ztlumené za každou mezeru.
        let mut carry: Option<(i32, usize)> = None;
        for j in 0..cols {
            if i > 0 {
                carry = carry.map(|(s, k)| (s - GAP_PENALTY, k));
                if j >= 2
                    && let Some(s) = score[i - 1][j - 2]
                    && carry.is_none_or(|(best, _)| s > best)
                {
                    carry = Some((s, j - 2));
                }
            }
            if folded[j] != query[i] {
                continue;
            }
            if i == 0 {
                score[0][j] = Some(bonus(j));
                continue;
            }
            let consecutive = j
                .checked_sub(1)
                .and_then(|k| score[i - 1][k])
                .map(|s| (s + CONSECUTIVE_BONUS, j - 1));
            let best = [consecutive, carry]
                .into_iter()
                .flatten()
                .max_by_key(|(s, _)| *s);
            if let Some((s, k)) = best {
                score[i][j] = Some(s + bonus(j));
                from[i][j] = k;
            }
        }
    }

    let (end, best) = (0..cols)
        .filter_map(|j| score[rows - 1][j].map(|s| (j, s)))
        .max_by_key(|&(j, s)| (s, std::cmp::Reverse(j)))?;
    let mut positions = vec![0; rows];
    let mut j = end;
    for i in (0..rows).rev() {
        positions[i] = j;
        j = from[i][j];
    }
    let length_penalty = i32::try_from(cols).unwrap_or(i32::MAX) / LENGTH_PENALTY_DIV;
    Some(Match {
        score: best - length_penalty,
        positions,
    })
}

/// Seřadí `items` podle shody s `query` (nejlepší první, při shodě skóre podle pořadí na vstupu)
/// a vrátí nejvýše `limit` nalezených. `text` vybere z položky řetězec, ve kterém se hledá.
pub fn rank<T>(
    query: &str,
    items: impl IntoIterator<Item = T>,
    text: impl Fn(&T) -> &str,
    limit: usize,
) -> Vec<(T, Match)> {
    let mut found: Vec<(T, Match)> = items
        .into_iter()
        .filter_map(|item| fuzzy_match(query, text(&item)).map(|m| (item, m)))
        .collect();
    found.sort_by_key(|(_, m)| std::cmp::Reverse(m.score));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(query: &str, candidate: &str) -> Option<i32> {
        fuzzy_match(query, candidate).map(|m| m.score)
    }

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(score("", "cokoli"), Some(0));
        assert_eq!(score("  ", ""), Some(0));
    }

    #[test]
    fn query_must_be_a_subsequence() {
        assert!(fuzzy_match("abc", "a-b-c").is_some());
        assert!(fuzzy_match("acb", "abc").is_none());
        assert!(fuzzy_match("x", "abc").is_none());
        assert!(fuzzy_match("abcd", "abc").is_none());
    }

    #[test]
    fn ignores_case_and_diacritics() {
        let m = fuzzy_match("uvod", "Projekty/Úvod.md").unwrap();
        assert_eq!(m.positions, [9, 10, 11, 12]);
        assert!(fuzzy_match("ŘÍZENÍ", "rizeni.md").is_some());
        assert!(fuzzy_match("zlutoucky", "Žluťoučký kůň").is_some());
    }

    #[test]
    fn positions_count_characters_not_bytes() {
        let m = fuzzy_match("kun", "Žluťoučký kůň").unwrap();
        assert_eq!(m.positions, [10, 11, 12]);
    }

    #[test]
    fn consecutive_and_word_start_matches_win() {
        assert!(score("not", "notes.md") > score("not", "a-n-o-t.md"));
        assert!(score("pl", "plan.md") > score("pl", "apple.md"));
        assert!(score("zz", "zz-top.md") > score("zz", "azbz.md"));
    }

    #[test]
    fn filename_beats_directory() {
        assert!(score("kod", "Kód/jine.md") < score("kod", "jine/Kód.md"));
    }

    #[test]
    fn shorter_candidate_wins_on_same_match() {
        assert!(score("a", "a.md") > score("a", "a-hodne-dlouhy-nazev-poznamky.md"));
    }

    #[test]
    fn picks_best_alignment_not_leftmost() {
        // „ab“ má zleva k dispozici a…b přes mezeru, ale lepší je souvislé „ab“ na konci.
        let m = fuzzy_match("ab", "a-x-ab").unwrap();
        assert_eq!(m.positions, [4, 5]);
    }

    #[test]
    fn rank_sorts_and_limits() {
        let items = ["zzz.md", "readme.md", "notes/read.md", "ahoj.md"];
        let ranked = rank("read", items, |s| s, 10);
        let names: Vec<&str> = ranked.iter().map(|(s, _)| *s).collect();
        assert_eq!(names, ["readme.md", "notes/read.md"]);
        assert_eq!(rank("", items, |s| s, 2).len(), 2);
    }
}
