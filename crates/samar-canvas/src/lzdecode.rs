//! Dekódování LZ-String (`compressToBase64`) s horní mezí výstupu.
//!
//! Plugin Excalidraw ukládá kresbu tímto formátem. Hotová knihovna `lz-str` výstup neomezuje
//! a z malého vstupu jde vyrobit výstup o řadu větší (slovník roste s každou frází), proto se
//! čte vlastním dekodérem, který po překročení meze skončí. Správnost se ověřuje proti `lz-str`.

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";

/// Fráze slovníku: znak připojený k jiné frázi.
struct Phrase {
    parent: Option<usize>,
    unit: u16,
    first: u16,
    len: usize,
}

struct Bits {
    values: Vec<u8>,
    index: usize,
    mask: u8,
}

impl Bits {
    fn read(&mut self, count: u32) -> Option<u32> {
        let mut result = 0;
        for power in 0..count {
            let value = *self.values.get(self.index)?;
            if value & self.mask != 0 {
                result |= 1 << power;
            }
            self.mask >>= 1;
            if self.mask == 0 {
                self.mask = 32;
                self.index += 1;
            }
        }
        Some(result)
    }
}

/// Rozbalí text z `compressToBase64`; `None` při poškozených datech nebo výstupu nad `max_units`
/// znaků UTF-16.
pub(crate) fn decompress_base64(input: &str, max_units: usize) -> Option<Vec<u16>> {
    let values: Vec<u8> = input
        .bytes()
        .take_while(|b| *b != b'=')
        .map(|b| ALPHABET.iter().position(|a| *a == b).map(|p| p as u8))
        .collect::<Option<_>>()?;
    let mut bits = Bits {
        values,
        index: 0,
        mask: 32,
    };
    // Indexy 0–2 jsou řídicí kódy, fráze začínají na 3.
    let mut dictionary: Vec<Phrase> = (0..3)
        .map(|_| Phrase {
            parent: None,
            unit: 0,
            first: 0,
            len: 0,
        })
        .collect();
    let literal = |code: u32, bits: &mut Bits| -> Option<u16> {
        match code {
            0 => Some(bits.read(8)? as u16),
            1 => Some(bits.read(16)? as u16),
            _ => None,
        }
    };
    let first = bits.read(2)?;
    let unit = literal(first, &mut bits)?;
    dictionary.push(Phrase {
        parent: None,
        unit,
        first: unit,
        len: 1,
    });
    let mut out: Vec<u16> = vec![unit];
    let mut previous = 3;
    let (mut enlarge_in, mut num_bits) = (4u32, 3u32);
    loop {
        let mut code = bits.read(num_bits)? as usize;
        match code {
            0 | 1 => {
                let unit = literal(code as u32, &mut bits)?;
                dictionary.push(Phrase {
                    parent: None,
                    unit,
                    first: unit,
                    len: 1,
                });
                code = dictionary.len() - 1;
                enlarge_in -= 1;
            }
            2 => return Some(out),
            _ => {}
        }
        if enlarge_in == 0 {
            enlarge_in = 1 << num_bits;
            num_bits += 1;
        }
        let (prev_first, prev_len) = (dictionary[previous].first, dictionary[previous].len);
        let entry = if code < dictionary.len() {
            // Nová fráze: předchozí + první znak právě přečtené.
            let unit = dictionary[code].first;
            dictionary.push(Phrase {
                parent: Some(previous),
                unit,
                first: prev_first,
                len: prev_len + 1,
            });
            code
        } else if code == dictionary.len() {
            // Fráze, která se právě vytváří: předchozí + její první znak.
            dictionary.push(Phrase {
                parent: Some(previous),
                unit: prev_first,
                first: prev_first,
                len: prev_len + 1,
            });
            code
        } else {
            return None;
        };
        let length = dictionary[entry].len;
        if length == 0 || out.len().checked_add(length)? > max_units {
            return None;
        }
        let start = out.len();
        out.resize(start + length, 0);
        let mut at = Some(entry);
        let mut slot = start + length;
        while let Some(index) = at {
            slot -= 1;
            out[slot] = dictionary[index].unit;
            at = dictionary[index].parent;
        }
        previous = entry;
        enlarge_in -= 1;
        if enlarge_in == 0 {
            enlarge_in = 1 << num_bits;
            num_bits += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(text: &str) -> Option<String> {
        String::from_utf16(&decompress_base64(
            &lz_str::compress_to_base64(text),
            1 << 24,
        )?)
        .ok()
    }

    #[test]
    fn matches_the_reference_implementation() {
        for text in [
            "a",
            "Hello World",
            "žluťoučký kůň úpěl ďábelské ódy 🙂",
            &"abcabcabc".repeat(500),
            &"a".repeat(10_000),
            &r#"{"type":"excalidraw","elements":[{"id":"x","type":"rectangle"}]}"#.repeat(40),
        ] {
            assert_eq!(decode(text).as_deref(), Some(text));
        }
    }

    #[test]
    fn rejects_output_above_the_limit() {
        // 200 tisíc znaků se stlačí na pár set kódů; limit musí rozbalení zastavit.
        let bomb = lz_str::compress_to_base64(&"a".repeat(200_000));
        assert!(bomb.len() < 2_000);
        assert!(decompress_base64(&bomb, 50_000).is_none());
        assert_eq!(
            decompress_base64(&bomb, 200_000).map(|v| v.len()),
            Some(200_000)
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(decompress_base64("!!!", 100).is_none());
        assert!(decompress_base64("", 100).is_none());
        assert!(decompress_base64("BIUw", 100).is_none());
        // Kód odkazující za slovník.
        assert!(decompress_base64("AAAAAAAAAAAAAAAA", 100).is_none());
    }
}
