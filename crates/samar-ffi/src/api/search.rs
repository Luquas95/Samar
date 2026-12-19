//! Rychlé přepínání (fuzzy podle cesty) a fulltext (FTS5 v indexu).

use crate::dto::{SearchHitDto, SwitchHit};
use crate::error::FfiResult;
use crate::handle::{VaultState, lock};

/// Název poznámky bez složek a přípony.
pub(crate) fn title_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md")
        .or_else(|| name.strip_suffix(".MD"))
        .unwrap_or(name)
        .to_owned()
}

/// Indexy znaků → pozice v UTF-16.
fn char_positions_to_utf16(text: &str, positions: &[usize]) -> Vec<usize> {
    let starts: Vec<usize> = text
        .chars()
        .scan(0, |unit, c| {
            let start = *unit;
            *unit += c.len_utf16();
            Some(start)
        })
        .collect();
    positions
        .iter()
        .filter_map(|index| starts.get(*index).copied())
        .collect()
}

/// `quickSwitch()`: poznámky podle fuzzy shody s cestou, nejlepší první. Prázdný dotaz dá
/// prázdný seznam (nedávné poznámky si drží Kotlin).
pub fn quick_switch(state: &VaultState, query: &str, limit: usize) -> FfiResult<Vec<SwitchHit>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let notes = state.vault.list_notes()?;
    Ok(samar_core::rank(query, notes, |path| path.as_str(), limit)
        .into_iter()
        .map(|(path, found)| SwitchHit {
            title: title_of(&path),
            positions: char_positions_to_utf16(&path, &found.positions),
            score: found.score,
            path,
        })
        .collect())
}

/// `search()`: fulltext přes názvy a obsah (předpony slov, bez diakritiky; při málo shodách
/// i překlepy).
/// Poznámky smazané mimo aplikaci (index je ještě nesrovnal) se nevrací a z indexu se rovnou
/// odstraní; pak se hledá znovu, aby se doplnil počet výsledků.
pub fn search(state: &VaultState, query: &str, limit: usize) -> FfiResult<Vec<SearchHitDto>> {
    let mut index = lock(&state.index);
    let mut hits = index.search(query, limit)?;
    let missing: Vec<String> = hits
        .iter()
        .filter(|hit| !state.vault.root().join(&hit.path).is_file())
        .map(|hit| hit.path.clone())
        .collect();
    if !missing.is_empty() {
        for path in &missing {
            let _ = index.remove_file(path);
        }
        hits = index.search(query, limit)?;
        hits.retain(|hit| !missing.contains(&hit.path));
    }
    drop(index);
    Ok(hits
        .into_iter()
        .map(|hit| SearchHitDto {
            path: hit.path,
            title: hit.title,
            snippet: hit.snippet,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn the_switcher_finds_notes_by_path() {
        let vault = TestVault::new(&[("Projekty/Úvod.md", ""), ("Jiné.md", "")]);
        let hits = quick_switch(&vault.state, "uvod", 10).expect("hledání");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "Projekty/Úvod.md");
        assert_eq!(hits[0].title, "Úvod");
        assert_eq!(hits[0].positions, [9, 10, 11, 12]);
        assert!(
            quick_switch(&vault.state, " ", 10)
                .expect("prázdný")
                .is_empty()
        );
    }

    #[test]
    fn fulltext_finds_words_in_notes() {
        let vault = TestVault::new(&[("a.md", "Kočka leze dírou"), ("b.md", "pes")]);
        crate::api::vault::sync_index(&vault.state, false).expect("index");
        let hits = search(&vault.state, "kocka", 10).expect("fulltext");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "a.md");
    }

    #[test]
    fn notes_deleted_outside_the_app_are_not_found() {
        let vault = TestVault::new(&[("a.md", "kočka"), ("b.md", "kočka")]);
        crate::api::vault::sync_index(&vault.state, false).expect("index");
        std::fs::remove_file(vault.path("a.md")).expect("smazání mimo aplikaci");
        let hits = search(&vault.state, "kocka", 10).expect("fulltext");
        let paths: Vec<&str> = hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["b.md"]);
        // Z indexu zmizela i natrvalo.
        assert_eq!(search(&vault.state, "kocka", 10).expect("znovu").len(), 1);
    }
}
