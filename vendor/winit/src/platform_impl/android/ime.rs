//! Samar (ADR 0042): převod stavu textu z `GameTextInput` na události IME winitu.
//!
//! GameActivity drží vlastní kopii textu, který klávesnice (IME) upravuje, a po každé změně pošle
//! celý stav: text, výběr a skládaný úsek (composing region). Editor aplikace ale svůj text vlastní
//! sám a od IME potřebuje jen `Ime::Commit` (hotový text), `Ime::Preedit` (rozepsané slovo)
//! a mazání.
//!
//! Smyčka událostí si pamatuje text mimo skládaný úsek, který už editor dostal (`committed`).
//! Nový stav se s ním porovná: co v bufferu IME přibylo, jde jako commit, co ubylo (Backspace přes
//! `deleteSurroundingText`, automatická oprava, znovu rozepsané předchozí slovo), jako mazání
//! znaků před kurzorem. Buffer IME se po commitu nemaže: `setState` v GameTextInput restartuje
//! vstup a klávesnice by pak nic neskládala ani nenabízela návrhy.
//!
//! Modul nezávisí na Androidu, aby šel testovat i na desktopu
//! (`crates/samar-app/tests/android_ime.rs`). Indexy výběru a skládaného úseku jsou v kódových
//! jednotkách UTF-16 (indexy řetězce v Javě).

/// Délka textu v bufferu IME (v bajtech UTF-8), po které se buffer vyprázdní, pokud se zrovna nic
/// neskládá. GameTextInput má buffer pevné velikosti a dlouhý text by se jen zbytečně kopíroval.
pub const RESET_LEN: usize = 2000;

/// Co poslat aplikaci po jednom stavu textu z IME.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImeUpdate {
    /// Kolik znaků před kurzorem smazat (Backspace).
    pub delete: usize,
    /// Hotový text, který se má potom vložit (prázdný = nic).
    pub commit: String,
    /// Skládaný úsek (rozepsané slovo), prázdný = žádný.
    pub preedit: String,
    /// Kurzor nebo výběr v `preedit` v bajtech UTF-8, jak ho chce `Ime::Preedit`.
    pub preedit_cursor: Option<(usize, usize)>,
    /// Text mimo skládaný úsek, který po této změně editor má (nový `committed`).
    pub committed: String,
}

impl ImeUpdate {
    /// Má se buffer IME vyprázdnit? Jen když je dlouhý a nic se neskládá.
    pub fn should_reset(&self) -> bool {
        self.preedit.is_empty() && self.committed.len() > RESET_LEN
    }
}

/// Bajtový index v `text` pro index v kódových jednotkách UTF-16. Index za koncem se omezí na
/// délku textu, index uprostřed náhradního páru se posune za celý znak.
pub fn utf16_to_byte(text: &str, index: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units >= index {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

/// Porovná nový stav IME s textem, který už editor dostal (`committed`).
///
/// `selection` a `compose` jsou v kódových jednotkách UTF-16, mohou být v obráceném pořadí
/// i mimo text (omezí se).
pub fn update(
    committed: &str,
    text: &str,
    selection: (usize, usize),
    compose: Option<(usize, usize)>,
) -> ImeUpdate {
    let compose = compose
        .map(|(a, b)| (utf16_to_byte(text, a.min(b)), utf16_to_byte(text, a.max(b))))
        .filter(|(start, end)| start < end);

    let (outside, preedit, preedit_cursor) = match compose {
        Some((start, end)) => {
            let preedit = &text[start..end];
            let mut outside = String::with_capacity(text.len() - preedit.len());
            outside.push_str(&text[..start]);
            outside.push_str(&text[end..]);
            // Výběr relativně ke skládanému úseku, omezený na něj.
            let to_local = |index: usize| utf16_to_byte(text, index).clamp(start, end) - start;
            let (a, b) = (to_local(selection.0), to_local(selection.1));
            (outside, preedit.to_owned(), Some((a.min(b), a.max(b))))
        }
        None => (text.to_owned(), String::new(), None),
    };

    // Společný začátek po celých znacích.
    let common = committed
        .char_indices()
        .zip(outside.chars())
        .find(|((_, old), new)| old != new)
        .map_or_else(|| committed.len().min(outside.len()), |((byte, _), _)| byte);
    let common = if outside.is_char_boundary(common) {
        common
    } else {
        0
    };

    ImeUpdate {
        delete: committed[common..].chars().count(),
        commit: outside[common..].to_owned(),
        preedit,
        preedit_cursor,
        committed: outside,
    }
}
