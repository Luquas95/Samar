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

fn segments(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments(rest, &path[skip..])),
        Some((first, rest)) => match path.split_first() {
            Some((name, tail)) => {
                segment(first.as_bytes(), name.as_bytes()) && segments(rest, tail)
            }
            None => false,
        },
    }
}

/// Shoda jednoho segmentu; `*` a `?` pracují po bajtech, což pro UTF-8 vzory stačí, protože
/// `?` je jediná věc, která by mohla rozdělit znak (a ten se u vícebajtových znaků nehodí).
fn segment(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|skip| segment(rest, &name[skip..])),
        Some((b'?', rest)) => name
            .split_first()
            .is_some_and(|(_, tail)| segment(rest, tail)),
        Some((byte, rest)) => name
            .split_first()
            .is_some_and(|(first, tail)| first == byte && segment(rest, tail)),
    }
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
    fn empty_pattern_matches_nothing_and_is_case_sensitive() {
        assert!(!matches("", "a.md"));
        assert!(!matches("a.md", "A.md"));
        assert!(matches("/Archiv/*.md", "Archiv/a.md"));
    }
}
