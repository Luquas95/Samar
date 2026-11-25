//! Minimální čtečka ZIP (jen čtení, metody „uloženo“ a „deflate“) pro EPUB.

use std::io::Read;

use crate::ReaderError;

struct Entry {
    name: String,
    method: u16,
    compressed: usize,
    size: usize,
    offset: usize,
}

/// Archiv ZIP načtený v paměti.
pub(crate) struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn broken() -> ReaderError {
    ReaderError("Archiv ZIP je poškozený.".into())
}

impl<'a> Zip<'a> {
    pub(crate) fn open(data: &'a [u8]) -> Result<Self, ReaderError> {
        // Konec centrálního adresáře: podpis 0x06054b50 v posledních 64 kB.
        let from = data.len().saturating_sub(22 + 65_535);
        let eocd = (from..data.len().saturating_sub(21))
            .rev()
            .find(|&i| u32_at(data, i) == Some(0x0605_4b50))
            .ok_or_else(|| ReaderError("Soubor není archiv ZIP.".into()))?;
        let count = u16_at(data, eocd + 10).ok_or_else(broken)? as usize;
        let mut at = u32_at(data, eocd + 16).ok_or_else(broken)? as usize;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if u32_at(data, at) != Some(0x0201_4b50) {
                return Err(broken());
            }
            let method = u16_at(data, at + 10).ok_or_else(broken)?;
            let compressed = u32_at(data, at + 20).ok_or_else(broken)? as usize;
            let size = u32_at(data, at + 24).ok_or_else(broken)? as usize;
            let name_len = u16_at(data, at + 28).ok_or_else(broken)? as usize;
            let extra_len = u16_at(data, at + 30).ok_or_else(broken)? as usize;
            let comment_len = u16_at(data, at + 32).ok_or_else(broken)? as usize;
            let offset = u32_at(data, at + 42).ok_or_else(broken)? as usize;
            let name = data.get(at + 46..at + 46 + name_len).ok_or_else(broken)?;
            entries.push(Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                method,
                compressed,
                size,
                offset,
            });
            at += 46 + name_len + extra_len + comment_len;
        }
        Ok(Self { data, entries })
    }

    /// Obsah souboru `name` (rozbalený). Příliš velké soubory (nad 64 MB) se odmítnou.
    pub(crate) fn read(&self, name: &str) -> Result<Vec<u8>, ReaderError> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| ReaderError(format!("V archivu chybí soubor „{name}“.")))?;
        if entry.size > 64 * 1024 * 1024 {
            return Err(ReaderError(format!("Soubor „{name}“ je příliš velký.")));
        }
        if u32_at(self.data, entry.offset) != Some(0x0403_4b50) {
            return Err(broken());
        }
        let name_len = u16_at(self.data, entry.offset + 26).ok_or_else(broken)? as usize;
        let extra_len = u16_at(self.data, entry.offset + 28).ok_or_else(broken)? as usize;
        let start = entry.offset + 30 + name_len + extra_len;
        let raw = self
            .data
            .get(start..start + entry.compressed)
            .ok_or_else(broken)?;
        match entry.method {
            0 => Ok(raw.to_vec()),
            8 => {
                let mut out = Vec::with_capacity(entry.size);
                flate2::read::DeflateDecoder::new(raw)
                    .take(entry.size as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| ReaderError(format!("Soubor „{name}“ se nepodařilo rozbalit.")))?;
                Ok(out)
            }
            other => Err(ReaderError(format!(
                "Archiv používá nepodporovanou kompresi ({other})."
            ))),
        }
    }
}

/// Sestaví ZIP z dvojic (název, obsah) bez komprese; pro testy.
#[cfg(test)]
pub(crate) fn build(files: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
    use std::io::Write;
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content) in files {
        let (method, body) = if deflate {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(content).expect("zápis");
            (8u16, encoder.finish().expect("komprese"))
        } else {
            (0u16, content.to_vec())
        };
        let offset = out.len() as u32;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0, 0, 0]);
        out.extend(method.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend((body.len() as u32).to_le_bytes());
        out.extend((content.len() as u32).to_le_bytes());
        out.extend((name.len() as u16).to_le_bytes());
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(&body);

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 0, 20, 0, 0, 0]);
        central.extend(method.to_le_bytes());
        central.extend([0u8; 8]);
        central.extend((body.len() as u32).to_le_bytes());
        central.extend((content.len() as u32).to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let central_at = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(central_at.to_le_bytes());
    out.extend([0u8; 2]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stored_and_deflated_files() {
        for deflate in [false, true] {
            let data = build(
                &[
                    ("a.txt", b"ahoj"),
                    ("dir/b.txt", "druhý soubor ".repeat(50).as_bytes()),
                ],
                deflate,
            );
            let zip = Zip::open(&data).expect("platný");
            assert_eq!(zip.read("a.txt").expect("a"), b"ahoj");
            assert_eq!(
                zip.read("dir/b.txt").expect("b").len(),
                "druhý soubor ".repeat(50).len()
            );
            assert!(zip.read("c.txt").is_err());
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(Zip::open(b"nejsem zip").is_err());
        assert!(Zip::open(&[]).is_err());
        let mut data = build(&[("a", b"x")], false);
        let last = data.len() - 4;
        data[last] = 0xff; // offset centrálního adresáře mimo soubor
        assert!(Zip::open(&data).is_err());
    }
}
