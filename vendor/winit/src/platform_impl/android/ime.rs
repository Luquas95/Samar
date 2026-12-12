//! Samar (ADR 0042): převod stavu textu z `GameTextInput` na události IME winitu.
//!
//! GameActivity drží vlastní kopii textu, který klávesnice (IME) upravuje, a po každé změně pošle
//! celý stav: text, výběr a skládaný úsek (composing region). Editor aplikace ale svůj text vlastní
//! sám a od IME potřebuje jen `Ime::Commit` (hotový text) a `Ime::Preedit` (rozepsané slovo).
//!
//! Proto se v IME nechává jen skládaný úsek: text mimo něj se odešle jako commit a stav IME se pak
//! nastaví zpět jen na skládaný úsek (nebo vyprázdní). Modul nezávisí na Androidu, aby šel
//! testovat i na desktopu (`crates/samar-app/tests/android_ime.rs`).
//!
//! Indexy výběru a skládaného úseku jsou v kódových jednotkách UTF-16 (indexy řetězce v Javě).

/// Výsledek zpracování jednoho stavu textu z IME.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImeUpdate {
    /// Hotový text, který se má vložit do editoru (prázdný = nic).
    pub commit: String,
    /// Skládaný úsek (rozepsané slovo), prázdný = žádný.
    pub preedit: String,
    /// Kurzor nebo výběr v `preedit` v bajtech UTF-8, jak ho chce `Ime::Preedit`.
    pub preedit_cursor: Option<(usize, usize)>,
    /// Výběr v novém stavu IME (jen skládaný úsek) v kódových jednotkách UTF-16.
    pub selection_utf16: (usize, usize),
    /// Délka skládaného úseku v kódových jednotkách UTF-16 (nový skládaný úsek je `0..délka`).
    pub preedit_len_utf16: usize,
}

impl ImeUpdate {
    /// Musí se stav IME přepsat? Jen když se z něj odebral hotový text. Jinak by nastavení stavu
    /// vyvolalo další událost se stejným obsahem.
    pub fn resets_state(&self) -> bool {
        !self.commit.is_empty()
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

/// Rozdělí stav IME na hotový text a skládaný úsek.
///
/// `selection` a `compose` jsou v kódových jednotkách UTF-16, mohou být v obráceném pořadí
/// i mimo text (omezí se).
pub fn split(text: &str, selection: (usize, usize), compose: Option<(usize, usize)>) -> ImeUpdate {
    let compose = compose
        .map(|(a, b)| (utf16_to_byte(text, a.min(b)), utf16_to_byte(text, a.max(b))))
        .filter(|(start, end)| start < end);

    let Some((start, end)) = compose else {
        return ImeUpdate {
            commit: text.to_owned(),
            preedit: String::new(),
            preedit_cursor: None,
            selection_utf16: (0, 0),
            preedit_len_utf16: 0,
        };
    };

    let preedit = &text[start..end];
    let mut commit = String::with_capacity(text.len() - preedit.len());
    commit.push_str(&text[..start]);
    commit.push_str(&text[end..]);

    // Výběr relativně ke skládanému úseku, omezený na něj.
    let to_local = |index: usize| utf16_to_byte(text, index).clamp(start, end) - start;
    let (sel_a, sel_b) = (to_local(selection.0), to_local(selection.1));
    let (sel_start, sel_end) = (sel_a.min(sel_b), sel_a.max(sel_b));
    let units = |bytes: usize| preedit[..bytes].encode_utf16().count();

    ImeUpdate {
        preedit_cursor: Some((sel_start, sel_end)),
        selection_utf16: (units(sel_start), units(sel_end)),
        preedit_len_utf16: preedit.encode_utf16().count(),
        preedit: preedit.to_owned(),
        commit,
    }
}
