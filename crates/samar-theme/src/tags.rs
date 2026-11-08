//! Barvy tagů: stabilní barva z názvu, vnořené tagy míchají barvy svých úrovní a výsledek
//! má dost kontrastu proti pozadí (WCAG AA, 4,5 : 1 pro běžný text).

use crate::Rgba;

/// Minimální poměr kontrastu textu proti pozadí podle WCAG AA.
pub const MIN_CONTRAST: f32 = 4.5;

/// Relativní jas barvy podle WCAG (alfa se ignoruje).
pub fn luminance(color: Rgba) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// Poměr kontrastu dvou barev, od 1 (stejné) do 21 (černá proti bílé).
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    let (light, dark) = if a > b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}

/// Posune barvu k bílé (na tmavém pozadí) nebo k černé (na světlém), dokud proti `background`
/// nemá kontrast alespoň `minimum`. Barva s dostatečným kontrastem zůstane beze změny.
pub fn ensure_contrast(color: Rgba, background: Rgba, minimum: f32) -> Rgba {
    if contrast_ratio(color, background) >= minimum {
        return color;
    }
    let target = if luminance(background) < 0.5 { 255 } else { 0 };
    let mix = |from: u8, amount: f32| {
        let to = f32::from(target);
        (f32::from(from) + (to - f32::from(from)) * amount).round() as u8
    };
    // Krok po 5 %; v nejhorším případě skončí na bílé či černé, která má kontrast nejvyšší.
    for step in 1..=20 {
        let amount = step as f32 * 0.05;
        let candidate = Rgba::new(
            mix(color.r, amount),
            mix(color.g, amount),
            mix(color.b, amount),
            color.a,
        );
        if contrast_ratio(candidate, background) >= minimum {
            return candidate;
        }
    }
    Rgba::new(target, target, target, color.a)
}

/// Stabilní 32bitový otisk řetězce (FNV-1a); na rozdíl od `DefaultHasher` se mezi verzemi
/// Rustu nemění, takže tag má stále stejnou barvu.
fn fingerprint(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// HSL (odstín ve stupních, sytost a světlost 0–1) na RGB.
fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let segment = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (segment % 2.0 - 1.0).abs());
    let (r, g, b) = match segment as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    [r + m, g + m, b + m]
}

/// Barva jedné úrovně tagu podle otisku cesty až po tuto úroveň.
fn level_color(path: &str) -> [f32; 3] {
    let hash = fingerprint(path);
    let hue = (hash % 360) as f32;
    // Sytost a světlost se mírně mění, aby sousední odstíny nesplývaly.
    let saturation = 0.55 + ((hash >> 9) % 30) as f32 / 100.0;
    let lightness = 0.60 + ((hash >> 16) % 12) as f32 / 100.0;
    from_hsl(hue, saturation, lightness)
}

/// Barva tagu `projekt/podtag` (bez `#`). Každá úroveň má barvu z otisku své cesty
/// (`projekt`, `projekt/podtag`…); vnořený tag míchá barvy všech úrovní, hlubší úrovně mají
/// větší váhu, takže sourozenci jednoho rodiče jsou si podobní, ale rozeznatelní. Výsledek má
/// kontrast alespoň [`MIN_CONTRAST`] proti `background`.
pub fn tag_color(name: &str, background: Rgba) -> Rgba {
    let mut path = String::new();
    let mut sum = [0.0_f32; 3];
    let mut weights = 0.0_f32;
    for (depth, part) in name.split('/').filter(|part| !part.is_empty()).enumerate() {
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(&part.to_lowercase());
        let weight = (depth + 1) as f32;
        let color = level_color(&path);
        for (total, channel) in sum.iter_mut().zip(color) {
            *total += channel * weight;
        }
        weights += weight;
    }
    if weights == 0.0 {
        return ensure_contrast(Rgba::rgb(0xff, 0xff, 0xff), background, MIN_CONTRAST);
    }
    let channel = |value: f32| ((value / weights).clamp(0.0, 1.0) * 255.0).round() as u8;
    let mixed = Rgba::rgb(channel(sum[0]), channel(sum[1]), channel(sum[2]));
    ensure_contrast(mixed, background, MIN_CONTRAST)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgba = Rgba::rgb(0, 0, 0);
    const WHITE: Rgba = Rgba::rgb(255, 255, 255);

    #[test]
    fn contrast_of_black_and_white_is_21() {
        assert!((contrast_ratio(BLACK, WHITE) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(WHITE, WHITE) - 1.0).abs() < 0.001);
        assert_eq!(contrast_ratio(BLACK, WHITE), contrast_ratio(WHITE, BLACK));
    }

    #[test]
    fn ensure_contrast_keeps_good_colors_and_lifts_bad_ones() {
        let good = Rgba::rgb(0x00, 0xff, 0x00);
        assert_eq!(ensure_contrast(good, BLACK, MIN_CONTRAST), good);
        let dark = Rgba::rgb(0x10, 0x10, 0x60);
        let lifted = ensure_contrast(dark, BLACK, MIN_CONTRAST);
        assert!(contrast_ratio(lifted, BLACK) >= MIN_CONTRAST);
        // Na světlém pozadí se barva ztmavuje.
        let pale = Rgba::rgb(0xf0, 0xf0, 0x90);
        let darkened = ensure_contrast(pale, WHITE, MIN_CONTRAST);
        assert!(contrast_ratio(darkened, WHITE) >= MIN_CONTRAST);
        assert!(luminance(darkened) < luminance(pale));
    }

    #[test]
    fn tag_color_is_stable_and_case_insensitive() {
        assert_eq!(tag_color("projekt", BLACK), tag_color("projekt", BLACK));
        assert_eq!(tag_color("Projekt", BLACK), tag_color("projekt", BLACK));
        assert_ne!(tag_color("projekt", BLACK), tag_color("stav", BLACK));
    }

    #[test]
    fn every_tag_passes_wcag_aa_on_dark_and_light_backgrounds() {
        let names = [
            "a",
            "projekt",
            "stav/aktivni",
            "stav/hotovo",
            "vnořený/tag/hluboko",
            "čeština",
            "x_y-z",
            "test/formatovani",
        ];
        for background in [BLACK, WHITE, Rgba::rgb(0x1e, 0x1e, 0x2e)] {
            for name in names {
                let color = tag_color(name, background);
                assert!(
                    contrast_ratio(color, background) >= MIN_CONTRAST,
                    "{name}: {color:?} na {background:?}"
                );
            }
        }
    }

    #[test]
    fn nested_tags_mix_the_colors_of_their_levels() {
        let parent = tag_color("stav", BLACK);
        let first = tag_color("stav/aktivni", BLACK);
        let second = tag_color("stav/hotovo", BLACK);
        // Sourozenci i rodič mají různé barvy, protože každá úroveň přidává svůj odstín.
        assert_ne!(first, second);
        assert_ne!(first, parent);
        assert_ne!(second, parent);
        // Hlubší tag s toutéž cestou je jiný než tag, který má jen poslední úroveň.
        assert_ne!(
            tag_color("stav/aktivni", BLACK),
            tag_color("aktivni", BLACK)
        );
    }

    #[test]
    fn empty_name_is_still_readable() {
        assert!(contrast_ratio(tag_color("", BLACK), BLACK) >= MIN_CONTRAST);
        assert!(contrast_ratio(tag_color("/", WHITE), WHITE) >= MIN_CONTRAST);
    }
}
