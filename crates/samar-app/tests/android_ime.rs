//! Převod stavu IME z GameActivity na commit, preedit a mazání (úprava winitu ve `vendor/winit`,
//! ADR 0042). Modul nezávisí na Androidu, proto se testuje tady na desktopu.

#[allow(dead_code)]
#[path = "../../../vendor/winit/src/platform_impl/android/ime.rs"]
mod ime;

use ime::{RESET_LEN, update, utf16_to_byte};

#[test]
fn composing_word_stays_in_preedit() {
    // Klávesnice skládá slovo „pří“, kurzor je na jeho konci.
    let step = update("", "pří", (3, 3), Some((0, 3)));
    assert_eq!(step.delete, 0);
    assert_eq!(step.commit, "");
    assert_eq!(step.preedit, "pří");
    assert_eq!(step.preedit_cursor, Some(("pří".len(), "pří".len())));
    assert_eq!(step.committed, "");
}

#[test]
fn finished_word_is_committed_once() {
    // Mezera potvrdí „dobrý “, další stav už obsahuje i rozepsané „d“.
    let step = update("", "dobrý ", (6, 6), None);
    assert_eq!((step.delete, step.commit.as_str()), (0, "dobrý "));
    assert_eq!(step.committed, "dobrý ");

    let step = update(&step.committed, "dobrý d", (7, 7), Some((6, 7)));
    assert_eq!((step.delete, step.commit.as_str()), (0, ""));
    assert_eq!(step.preedit, "d");
}

#[test]
fn backspace_in_committed_text_deletes_characters() {
    let step = update("ahoj ", "ahoj", (4, 4), None);
    assert_eq!((step.delete, step.commit.as_str()), (1, ""));
}

#[test]
fn recomposing_previous_word_moves_it_back_to_preedit() {
    // Backspace za mezerou: Gboard smaže mezeru a slovo „ahoj“ znovu označí jako skládané.
    let step = update("ahoj ", "ahoj", (4, 4), Some((0, 4)));
    assert_eq!((step.delete, step.commit.as_str()), (5, ""));
    assert_eq!(step.preedit, "ahoj");
    assert_eq!(step.committed, "");
}

#[test]
fn autocorrect_replaces_committed_word() {
    // Oprava nahradí poslední slovo: smaže se odlišný konec a vloží nový.
    let step = update("je tu chiba ", "je tu chyba ", (12, 12), None);
    assert_eq!((step.delete, step.commit.as_str()), (4, "yba "));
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

    let step = update("", text, (4, 4), Some((2, 4)));
    assert_eq!(step.commit, "😀");
    assert_eq!(step.preedit, "ěš");
    assert_eq!(step.preedit_cursor, Some((4, 4)));
}

#[test]
fn deletion_counts_characters_not_bytes() {
    let step = update("čaj 😀", "čaj ", (4, 4), None);
    assert_eq!((step.delete, step.commit.as_str()), (1, ""));
}

#[test]
fn reversed_and_out_of_range_spans_are_normalized() {
    let step = update("", "abc", (9, 0), Some((3, 1)));
    assert_eq!(step.commit, "a");
    assert_eq!(step.preedit, "bc");
    assert_eq!(step.preedit_cursor, Some((0, 2)));

    // Prázdný skládaný úsek znamená, že se nic neskládá.
    let step = update("", "abc", (3, 3), Some((2, 2)));
    assert_eq!(step.commit, "abc");
    assert_eq!(step.preedit, "");
}

#[test]
fn long_buffer_is_reset_only_without_composition() {
    let long = "a".repeat(RESET_LEN + 1);
    assert!(update("", &long, (0, 0), None).should_reset());
    let composing = format!("{long}b");
    assert!(!update("", &composing, (0, 0), Some((RESET_LEN + 1, RESET_LEN + 2))).should_reset());
}

#[test]
fn field_without_preedit_gets_composed_text_at_once() {
    // Jednořádkové pole (bez skládaného úseku): každé písmeno jde hned jako hotový text.
    let step = update("", "P", (1, 1), None);
    assert_eq!((step.delete, step.commit.as_str()), (0, "P"));
    let step = update(&step.committed, "PD", (2, 2), None);
    assert_eq!((step.delete, step.commit.as_str()), (0, "D"));
    // Klávesnice slovo opraví: smaže se rozdíl a vloží oprava.
    let step = update(&step.committed, "PDF ", (4, 4), None);
    assert_eq!((step.delete, step.commit.as_str()), (0, "F "));
    let step = update("teh", "the ", (4, 4), None);
    assert_eq!((step.delete, step.commit.as_str()), (2, "he "));
    assert_eq!(step.preedit, "");
}
