//! Převody pozic a dat mezi Rustem a Kotlinem.
//!
//! Rust počítá pozice v textu v bajtech UTF-8, Kotlin (`String`, `TextFieldValue`) v jednotkách
//! UTF-16. **Všechny pozice, které jdou přes hranici, jsou v UTF-16** (kontrakt, interní dokument FFI);
//! převádí se jen tady. Řádky se číslují od 0.

use chrono::{NaiveDate, NaiveDateTime};

use crate::error::{FfiError, FfiResult};

/// Pozice v UTF-16 pro bajtovou pozici `byte` v `text` (mimo text = délka textu).
pub fn utf16_at(text: &str, byte: usize) -> usize {
    let mut end = byte.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].encode_utf16().count()
}

/// Bajtová pozice pro pozici `unit` v UTF-16. Pozice uprostřed náhradního páru se zaokrouhlí
/// dolů na začátek znaku; pozice za koncem dá délku textu.
pub fn byte_at(text: &str, unit: usize) -> usize {
    let mut units = 0;
    for (index, c) in text.char_indices() {
        let next = units + c.len_utf16();
        if next > unit {
            return index;
        }
        units = next;
    }
    text.len()
}

/// Převodník pro mnoho pozic v jednom textu (zvýraznění): pamatuje si poslední místo, takže
/// vzestupné dotazy jsou lineární v délce textu.
#[derive(Debug)]
pub struct Utf16Cursor<'a> {
    text: &'a str,
    byte: usize,
    unit: usize,
}

impl<'a> Utf16Cursor<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            byte: 0,
            unit: 0,
        }
    }

    /// Pozice v UTF-16 pro bajtovou pozici `byte`. Dotazy by měly jít vzestupně; menší pozice
    /// se spočítá od začátku.
    pub fn at(&mut self, byte: usize) -> usize {
        let byte = byte.min(self.text.len());
        if byte < self.byte {
            self.byte = 0;
            self.unit = 0;
        }
        let mut end = byte;
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        self.unit += self.text[self.byte..end].encode_utf16().count();
        self.byte = end;
        self.unit
    }
}

/// Datum `YYYY-MM-DD` z Kotlinu (dnešek posílá Kotlin, jádro nečte hodiny systému).
pub fn parse_date(text: &str) -> FfiResult<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| FfiError::invalid(format!("Neplatné datum „{text}“ (čekám RRRR-MM-DD).")))
}

/// Datum a čas `YYYY-MM-DDTHH:MM:SS` z Kotlinu (místní čas zařízení).
pub fn parse_datetime(text: &str) -> FfiResult<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%dT%H:%M:%S").map_err(|_| {
        FfiError::invalid(format!(
            "Neplatný čas „{text}“ (čekám RRRR-MM-DDTHH:MM:SS)."
        ))
    })
}

/// Bajtový rozsah řádku `line` (bez konce řádku) v `text`; `None` za koncem textu.
pub fn line_range(text: &str, line: usize) -> Option<std::ops::Range<usize>> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let end = text[start..].find('\n').map_or(text.len(), |n| start + n);
    let end = if text[start..end].ends_with('\r') {
        end - 1
    } else {
        end
    };
    Some(start..end)
}

/// Číslo řádku (od 0) bajtové pozice `byte`.
pub fn line_of(text: &str, byte: usize) -> usize {
    let end = byte.min(text.len());
    text.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_convert_between_utf8_and_utf16() {
        // „č“ má 2 bajty a 1 jednotku UTF-16, emoji 4 bajty a 2 jednotky.
        let text = "ač😀b";
        assert_eq!(utf16_at(text, 0), 0);
        assert_eq!(utf16_at(text, 3), 2);
        assert_eq!(utf16_at(text, 7), 4);
        assert_eq!(utf16_at(text, 8), 5);
        assert_eq!(byte_at(text, 2), 3);
        assert_eq!(byte_at(text, 4), 7);
        assert_eq!(byte_at(text, 3), 3, "uprostřed páru dolů na začátek emoji");
        assert_eq!(byte_at(text, 99), text.len());
        let mut cursor = Utf16Cursor::new(text);
        assert_eq!(cursor.at(3), 2);
        assert_eq!(cursor.at(8), 5);
        assert_eq!(cursor.at(1), 1);
    }

    #[test]
    fn dates_come_in_iso_format() {
        assert!(parse_date("2026-12-17").is_ok());
        assert!(parse_date("17. 12. 2026").is_err());
        assert!(parse_datetime("2026-12-17T14:05:00").is_ok());
        assert!(parse_datetime("2026-12-17").is_err());
    }

    #[test]
    fn lines_are_found_by_number() {
        let text = "a\r\nbč\nc";
        assert_eq!(line_range(text, 0), Some(0..1));
        assert_eq!(line_range(text, 1), Some(3..6));
        assert_eq!(line_range(text, 2), Some(7..8));
        assert_eq!(line_range(text, 3), None);
        assert_eq!(line_of(text, 4), 1);
    }
}
