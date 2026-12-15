//! Kódování textu poznámky na disku (#212, ADR 0043). Editor, parser i index pracují s textem
//! bez BOM a s konci řádků `\n`; při uložení se vrátí původní podoba souboru.

/// Značka pořadí bajtů UTF-8, kterou některé editory (Poznámkový blok) píšou na začátek.
const BOM: char = '\u{feff}';

/// Podoba souboru, kterou je potřeba zachovat při uložení.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextFormat {
    /// Soubor začínal BOM.
    pub bom: bool,
    /// Konce řádků jsou `\r\n` (Windows).
    pub crlf: bool,
}

impl TextFormat {
    /// Text pro editor: bez BOM, `\r\n` převedené na `\n`, a podoba souboru. Soubor se smíšenými
    /// konci řádků platí za CRLF, má-li `\r\n` aspoň tolik jako samotných `\n`.
    pub fn decode(raw: &str) -> (String, Self) {
        let (bom, rest) = match raw.strip_prefix(BOM) {
            Some(rest) => (true, rest),
            None => (false, raw),
        };
        let crlf_count = rest.matches("\r\n").count();
        let lf_count = rest.matches('\n').count() - crlf_count;
        let crlf = crlf_count > 0 && crlf_count >= lf_count;
        let text = if crlf_count > 0 {
            rest.replace("\r\n", "\n")
        } else {
            rest.to_owned()
        };
        (text, Self { bom, crlf })
    }

    /// Text editoru v podobě souboru: původní konce řádků a BOM.
    pub fn encode(self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 3);
        if self.bom {
            out.push(BOM);
        }
        if self.crlf {
            out.push_str(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
        } else {
            out.push_str(text);
        }
        out
    }
}

/// Text poznámky pro parser a index (bez BOM, konce řádků `\n`).
pub fn normalized(raw: &str) -> String {
    TextFormat::decode(raw).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_and_bom_round_trip() {
        let raw = "\u{feff}---\r\ntags: [a]\r\n---\r\n# Nadpis\r\n";
        let (text, format) = TextFormat::decode(raw);
        assert_eq!(text, "---\ntags: [a]\n---\n# Nadpis\n");
        assert_eq!(
            format,
            TextFormat {
                bom: true,
                crlf: true
            }
        );
        assert_eq!(format.encode(&text), raw);
        assert_eq!(format.encode("a\nb"), "\u{feff}a\r\nb");
    }

    #[test]
    fn plain_files_stay_untouched_and_mixed_follow_the_majority() {
        let (text, format) = TextFormat::decode("a\nb\n");
        assert_eq!((text.as_str(), format), ("a\nb\n", TextFormat::default()));
        let (text, format) = TextFormat::decode("a\r\nb\r\nc\n");
        assert_eq!(text, "a\nb\nc\n");
        assert!(format.crlf);
        let (_, format) = TextFormat::decode("a\nb\nc\r\n");
        assert!(!format.crlf);
        // Samotné \r (starý Mac) zůstane, nic se z něj neodhaduje.
        assert_eq!(normalized("a\rb"), "a\rb");
    }
}
