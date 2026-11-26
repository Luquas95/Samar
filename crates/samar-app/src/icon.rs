//! Ikona okna, kreslená v kódu (zelené „S“ v rámečku na černém pozadí), aby nebyl potřeba
//! obrázkový soubor ani dekodér.

use iced::window::{self, Icon};

const SIZE: u32 = 64;
const SCALE: u32 = 7;
const BORDER: u32 = 3;

/// Bitmapa písmene S, 5 × 7 bodů.
const GLYPH: [&str; 7] = [
    ".####", //
    "#....", //
    "#....", //
    ".###.", //
    "....#", //
    "....#", //
    "####.", //
];

const BG: [u8; 4] = [0x00, 0x00, 0x00, 0xff];
const FRAME: [u8; 4] = [0x00, 0x77, 0x00, 0xff];
const INK: [u8; 4] = [0x00, 0xff, 0x00, 0xff];

fn pixels() -> Vec<u8> {
    let glyph_w = GLYPH[0].len() as u32 * SCALE;
    let glyph_h = GLYPH.len() as u32 * SCALE;
    let (left, top) = ((SIZE - glyph_w) / 2, (SIZE - glyph_h) / 2);

    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let on_frame = x < BORDER || y < BORDER || x >= SIZE - BORDER || y >= SIZE - BORDER;
            let on_ink = (left..left + glyph_w).contains(&x)
                && (top..top + glyph_h).contains(&y)
                && GLYPH[((y - top) / SCALE) as usize].as_bytes()[((x - left) / SCALE) as usize]
                    == b'#';
            rgba.extend_from_slice(match (on_ink, on_frame) {
                (true, _) => &INK,
                (_, true) => &FRAME,
                _ => &BG,
            });
        }
    }
    rgba
}

pub fn window_icon() -> Option<Icon> {
    window::icon::from_rgba(pixels(), SIZE, SIZE).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zapíše ikonu zvětšenou na 256 × 256 (pro balíčky): `SAMAR_ICON_OUT=cesta.png cargo test … -- --ignored`.
    #[test]
    #[ignore = "píše soubor s ikonou pro balíčky"]
    fn export_icon_png() {
        let out = std::env::var("SAMAR_ICON_OUT").expect("nastav SAMAR_ICON_OUT");
        let small = ::image::RgbaImage::from_raw(SIZE, SIZE, pixels()).expect("ikona");
        let big =
            ::image::imageops::resize(&small, 256, 256, ::image::imageops::FilterType::Nearest);
        big.save(out).expect("zápis");
    }

    #[test]
    fn icon_is_valid_for_the_window_system() {
        assert!(window_icon().is_some());
    }

    #[test]
    fn icon_has_ink_and_frame() {
        let rgba = pixels();
        assert_eq!(rgba.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(&rgba[..4], &FRAME);
        assert!(rgba.chunks(4).any(|px| px == INK));
    }
}
