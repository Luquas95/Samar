//! Měření a zalamování textu popisků. Šířky písmen se berou z vestavěné Liberation Sans, takže
//! rozměry uzlů nezávisí na systému a sedí s tím, co pak vykreslí `resvg`.

use std::sync::OnceLock;

use skrifa::{Font, GlyphId};

/// Vestavěné řezy (stejné jako v aplikaci, licence SIL OFL).
pub(super) const REGULAR_BYTES: &[u8] =
    include_bytes!("../../../samar-app/assets/fonts/LiberationSans-Regular.ttf");
pub(super) const BOLD_BYTES: &[u8] =
    include_bytes!("../../../samar-app/assets/fonts/LiberationSans-Bold.ttf");

/// Rodina písma v SVG.
pub(super) const FAMILY: &str = "Liberation Sans";

/// Výška řádku jako násobek velikosti písma.
pub(super) const LINE_FACTOR: f32 = 1.25;

fn font(bold: bool) -> Option<&'static Font> {
    static REGULAR: OnceLock<Option<Font>> = OnceLock::new();
    static BOLD: OnceLock<Option<Font>> = OnceLock::new();
    if bold {
        BOLD.get_or_init(|| Font::new(BOLD_BYTES, 0)).as_ref()
    } else {
        REGULAR.get_or_init(|| Font::new(REGULAR_BYTES, 0)).as_ref()
    }
}

/// Šířka jednoho řádku textu v bodech. Sčítá jen posuny jednotlivých písmen, bez kerningu.
pub(super) fn width(text: &str, size: f32, bold: bool) -> f32 {
    let Some(font) = font(bold) else {
        return text.chars().count() as f32 * size * 0.55;
    };
    let per_em = f32::from(font.units_per_em().max(1));
    let charmap = font.charmap();
    let metrics = font.glyph_metrics();
    text.chars()
        .map(|c| {
            charmap
                .map_unicode(c)
                // U+FFFF písmo výslovně mapuje na glyf 0, což `skrifa` hlásí jako chybějící znak.
                .or_else(|| (c == '\u{FFFF}').then_some(GlyphId::NOTDEF))
                .map_or(0.55, |glyph| metrics.h_advance(glyph) / per_em)
        })
        .sum::<f32>()
        * size
}

/// Rozdělí popisek na řádky: `<br>`, `<br/>` a skutečné konce řádků; značky a entity se čistí.
pub(super) fn lines(label: &str) -> Vec<String> {
    let mut text = label.replace("\\n", "\n");
    for tag in ["<br/>", "<br />", "<br>", "<BR/>", "<BR>"] {
        text = text.replace(tag, "\n");
    }
    let text = strip_tags(&text);
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("#quot;", "\"")
        .replace("#35;", "#");
    let out: Vec<String> = text.lines().map(|l| l.trim().to_owned()).collect();
    if out.is_empty() {
        vec![String::new()]
    } else {
        out
    }
}

/// Odstraní HTML značky (`<b>`, `<i>`…), ale ponechá `<` v textu typu `a < b`.
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '<' {
            let rest = &text[i + 1..];
            let starts_tag = rest
                .chars()
                .next()
                .is_some_and(|n| n.is_ascii_alphabetic() || n == '/');
            if starts_tag && let Some(end) = rest.find('>') {
                let skip_to = i + 1 + end;
                while chars.peek().is_some_and(|(j, _)| *j <= skip_to) {
                    chars.next();
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// Zalomí řádky na nejvýš `max` bodů (po slovech; příliš dlouhé slovo zůstane celé).
pub(super) fn wrap(lines: &[String], size: f32, bold: bool, max: f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        if width(line, size, bold) <= max {
            out.push(line.clone());
            continue;
        }
        let mut current = String::new();
        for word in line.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if width(&candidate, size, bold) <= max || current.is_empty() {
                current = candidate;
            } else {
                out.push(std::mem::take(&mut current));
                current = word.to_owned();
            }
        }
        out.push(current);
    }
    out
}

/// Rozměr bloku řádků: (šířka nejširšího řádku, celková výška).
pub(super) fn block(lines: &[String], size: f32, bold: bool) -> (f32, f32) {
    let w = lines
        .iter()
        .map(|l| width(l, size, bold))
        .fold(0.0, f32::max);
    (w, lines.len() as f32 * size * LINE_FACTOR)
}

/// Odstraní okolní uvozovky a značky markdownu (`"`text`"`).
pub(super) fn unquote(text: &str) -> String {
    let t = text.trim();
    let t = t
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(t);
    let t = t
        .strip_prefix('`')
        .and_then(|t| t.strip_suffix('`'))
        .unwrap_or(t);
    t.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_grows_with_text_and_size() {
        assert!(width("Samar", 14.0, false) > width("Sam", 14.0, false));
        assert!(width("Samar", 28.0, false) > width("Samar", 14.0, false));
        assert!(width("Samar", 14.0, true) > width("Samar", 14.0, false));
    }

    #[test]
    fn czech_letters_have_a_width() {
        assert!(width("řěščťžýáíé", 14.0, false) > 50.0);
    }

    #[test]
    fn lines_splits_br_and_strips_tags() {
        assert_eq!(lines("a<br/>b<br>c"), ["a", "b", "c"]);
        assert_eq!(lines("<b>tučně</b> text"), ["tučně text"]);
        assert_eq!(lines("a < b"), ["a < b"]);
    }

    #[test]
    fn wrap_breaks_on_words() {
        let wrapped = wrap(
            &["jedno dvě tři čtyři pět šest sedm".to_owned()],
            14.0,
            false,
            80.0,
        );
        assert!(wrapped.len() > 1);
        assert!(wrapped.iter().all(|l| width(l, 14.0, false) <= 80.0));
    }

    #[test]
    fn unquote_removes_quotes_and_backticks() {
        assert_eq!(unquote("\"a b\""), "a b");
        assert_eq!(unquote("\"`a`\""), "a");
        assert_eq!(unquote("`a`"), "a");
    }

    /// Šířky naměřené ještě s `ttf-parser` (#324). Porovnávají se přesně: posuny jsou celá čísla
    /// v jednotkách písma a výpočet v `f32` je stále stejný, takže není důvod k odchylce.
    #[test]
    fn widths_match_values_measured_with_ttf_parser() {
        // (text, velikost, obyčejný řez, tučný řez)
        let expected = [
            ("", 14.0, 0.0, 0.0),
            ("Samar", 14.0, 41.234375, 42.80664),
            ("Samar", 13.0, 38.289063, 39.749023),
            // Dvojice AV a To mají v písmu kerning, měření ho záměrně nepočítá.
            ("AVATAR To", 14.0, 76.24121, 79.32422),
            ("Příliš žluťoučký kůň", 14.0, 121.180664, 133.51953),
            ("Příliš žluťoučký kůň", 13.0, 112.5249, 123.98242),
            ("řěščťžýáíé", 14.0, 65.16016, 69.76074),
            // Znaky, které písmo nemá, mají náhradní šířku 0,55 em.
            ("日本", 14.0, 15.400001, 15.400001),
            ("a日b", 14.0, 23.272264, 24.03789),
            ("\u{1F600}", 14.0, 7.7000003, 7.7000003),
            // Nedefinovaný znak, který tabulka cmap výslovně mapuje na glyf 0 (0,75 em).
            ("\u{FFFF}", 14.0, 10.5, 10.5),
        ];
        for (text, size, regular, bold) in expected {
            assert_eq!(width(text, size, false), regular, "{text:?} {size}");
            assert_eq!(width(text, size, true), bold, "{text:?} {size} tučně");
        }
    }

    /// Počet znaků, které písmo má, a součet jejich šířek v jednotkách písma, opět naměřené
    /// s `ttf-parser`. Písmo mapuje jen znaky do U+FFFF, vyšší roviny není třeba procházet.
    #[test]
    fn all_glyph_advances_match_ttf_parser() {
        for (bold, count, total) in [(false, 2328, 2_514_125.0), (true, 2328, 2_643_253.0)] {
            // Při velikosti 2048 (jednotek na em) je šířka znaku z písma celé číslo, kdežto
            // náhradní šířka je 1126,4.
            let advances: Vec<f64> = ('\0'..='\u{FFFF}')
                .map(|c| f64::from(width(c.encode_utf8(&mut [0; 4]), 2048.0, bold)))
                .filter(|w| w.fract() == 0.0)
                .collect();
            assert_eq!(advances.len(), count, "tučně: {bold}");
            assert_eq!(advances.iter().sum::<f64>(), total, "tučně: {bold}");
        }
    }
}
