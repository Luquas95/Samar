//! Jednoduché vzory cest pro pravidla v `config.toml`: `*` (cokoli v rámci jedné složky),
//! `**` (libovolně složek) a `?` (jeden znak). Cesty mají oddělovač `/`, velikost písmen se rozlišuje.

/// Odpovídá `path` (relativní cesta s `/`) vzoru `pattern`? Vzor bez `/` se porovnává jen
/// s názvem souboru, takže `*.log.md` platí v kterékoli složce.
pub fn matches(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim().trim_start_matches('/');
    if pattern.is_empty() {
        return false;
    }
    if pattern.contains('/') {
        let pattern: Vec<&str> = pattern.split('/').collect();
        let path: Vec<&str> = path.split('/').collect();
        segments(&pattern, &path)
    } else {
        let name = path.rsplit('/').next().unwrap_or(path);
        segment(pattern.as_bytes(), name.as_bytes())
    }
}

/// Shoda po složkách; `**` zastupuje libovolný počet složek (i nula).
fn segments(pattern: &[&str], path: &[&str]) -> bool {
    wildcard(
        pattern,
        path,
        |p| *p == "**",
        |p, name| segment(p.as_bytes(), name.as_bytes()),
    )
}

/// Shoda jednoho segmentu; `*` zastupuje libovolný počet bajtů, `?` jeden bajt (pro znaky
/// mimo ASCII se `?` nehodí, ostatní znaky se porovnávají přesně).
fn segment(pattern: &[u8], name: &[u8]) -> bool {
    wildcard(pattern, name, |p| *p == b'*', |p, n| *p == b'?' || p == n)
}

/// Porovnání se zástupnými prvky v lineárním čase (jediný zpětný bod na poslední hvězdičce),
/// takže vzor s mnoha hvězdičkami nemůže způsobit exponenciální zpětné vracení.
fn wildcard<P, T>(
    pattern: &[P],
    text: &[T],
    is_star: impl Fn(&P) -> bool,
    same: impl Fn(&P, &T) -> bool,
) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && is_star(&pattern[p]) {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && same(&pattern[p], &text[t]) {
            p += 1;
            t += 1;
        } else if let Some((star_p, star_t)) = star {
            p = star_p + 1;
            t = star_t + 1;
            star = Some((star_p, star_t + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(is_star)
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn pattern_without_slash_matches_the_file_name_anywhere() {
        assert!(matches("*.log.md", "a.log.md"));
        assert!(matches("*.log.md", "Projekty/x/a.log.md"));
        assert!(!matches("*.log.md", "Projekty/log.md.txt"));
        assert!(matches("README.md", "Dok/README.md"));
    }

    #[test]
    fn star_stays_in_one_folder_and_double_star_crosses_folders() {
        assert!(matches("Archiv/*.md", "Archiv/a.md"));
        assert!(!matches("Archiv/*.md", "Archiv/2020/a.md"));
        assert!(matches("Archiv/**/*.md", "Archiv/2020/a.md"));
        assert!(matches("Archiv/**/*.md", "Archiv/a.md"));
        assert!(matches("**/Denní/*.md", "Denní/2026.md"));
        assert!(matches("**/Denní/*.md", "A/B/Denní/2026.md"));
    }

    #[test]
    fn question_mark_matches_one_ascii_character() {
        assert!(matches("ch?p.md", "chap.md"));
        assert!(!matches("ch?p.md", "chp.md"));
    }

    #[test]
    fn many_wildcards_do_not_blow_up() {
        let pattern = format!("{}b.md", "*a".repeat(40));
        assert!(!matches(&pattern, &format!("{}.md", "a".repeat(200))));
        let deep = format!("{}x.md", "**/a/".repeat(30));
        assert!(!matches(&deep, &format!("{}.md", "a/".repeat(100))));
    }

    #[test]
    fn empty_pattern_matches_nothing_and_is_case_sensitive() {
        assert!(!matches("", "a.md"));
        assert!(!matches("a.md", "A.md"));
        assert!(matches("/Archiv/*.md", "Archiv/a.md"));
    }
}
