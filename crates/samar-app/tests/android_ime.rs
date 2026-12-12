//! Převod stavu IME z GameActivity na commit a preedit (úprava winitu ve `vendor/winit`, ADR 0042).
//! Modul nezávisí na Androidu, proto se testuje tady na desktopu.

#[allow(dead_code)]
#[path = "../../../vendor/winit/src/platform_impl/android/ime.rs"]
mod ime;

use ime::{split, utf16_to_byte};

#[test]
fn text_without_composing_region_is_committed_whole() {
    let update = split("ahoj ", (5, 5), None);
    assert_eq!(update.commit, "ahoj ");
    assert_eq!(update.preedit, "");
    assert_eq!(update.preedit_cursor, None);
    assert!(update.resets_state());
}

#[test]
fn composing_word_stays_in_preedit() {
    // Klávesnice skládá slovo „pří“, kurzor je na jeho konci.
    let update = split("pří", (3, 3), Some((0, 3)));
    assert_eq!(update.commit, "");
    assert_eq!(update.preedit, "pří");
    assert_eq!(update.preedit_cursor, Some(("pří".len(), "pří".len())));
    assert_eq!(update.selection_utf16, (3, 3));
    assert_eq!(update.preedit_len_utf16, 3);
    assert!(!update.resets_state(), "beze změny se stav IME nepřepisuje");
}

#[test]
fn text_before_composing_region_is_committed() {
    // Po mezeře klávesnice potvrdí „dobrý “ a začne skládat „den“.
    let update = split("dobrý den", (9, 9), Some((6, 9)));
    assert_eq!(update.commit, "dobrý ");
    assert_eq!(update.preedit, "den");
    assert_eq!(update.preedit_cursor, Some((3, 3)));
    assert_eq!(update.selection_utf16, (3, 3));
    assert!(update.resets_state());
}

#[test]
fn indices_are_utf16_units() {
    // Emoji mimo základní rovinu zabírá dvě jednotky UTF-16 a čtyři bajty UTF-8.
    let text = "😀ěš";
    assert_eq!(utf16_to_byte(text, 2), 4);
    assert_eq!(utf16_to_byte(text, 3), 6);
    // Index uprostřed náhradního páru se posune za celý znak, za koncem se omezí.
    assert_eq!(utf16_to_byte(text, 1), 4);
    assert_eq!(utf16_to_byte(text, 99), text.len());

    let update = split(text, (4, 4), Some((2, 4)));
    assert_eq!(update.commit, "😀");
    assert_eq!(update.preedit, "ěš");
    assert_eq!(update.preedit_cursor, Some((4, 4)));
    assert_eq!(update.selection_utf16, (2, 2));
}

#[test]
fn reversed_and_out_of_range_spans_are_normalized() {
    let update = split("abc", (9, 0), Some((3, 1)));
    assert_eq!(update.commit, "a");
    assert_eq!(update.preedit, "bc");
    assert_eq!(update.preedit_cursor, Some((0, 2)));

    // Prázdný skládaný úsek znamená, že se nic neskládá.
    let update = split("abc", (3, 3), Some((2, 2)));
    assert_eq!(update.commit, "abc");
    assert_eq!(update.preedit, "");
}
