//! Vestavěná témata jako data: paleta rolí (`Colors`) a volitelné efekty (`Effects`).
//! Hodnoty jsou ze zadání issue #300 (tlumený text posunutý tak, aby měl kontrast aspoň
//! 4,5 : 1 proti pozadí, lištám i plochám); varování a chyba se dopočítají z výchozích barev
//! tak, aby měly proti pozadí kontrast aspoň 4,5 : 1 (ADR 0057).

use crate::{
    Colors, Effects, IconSet, Illustrations, MIN_CONTRAST, Rgba, Skin, ensure_contrast, system_dark,
};

/// Předvolby tématu pro `preset` v `theme.toml` a volbu Téma v Nastavení: hodnota a popisek.
/// Pořadí je pořadí ve výběru. Starší `light` se čte jako `default`, ve výběru není.
pub const PRESETS: &[(&str, &str)] = &[
    ("default", "Default"),
    ("dark", "Dark"),
    ("ocean", "Ocean"),
    ("x", "X"),
    ("ufo", "UFO"),
    ("amoled", "AMOLED"),
    ("system", "Podle systému"),
];

/// Paleta v pořadí rolí `bg, bars, surface, border, fg, heading, muted, accent, on_accent,
/// selection`.
type Palette = [u32; 10];

const DEFAULT: Palette = [
    0xFBF7F0, 0xF3ECE0, 0xFFFFFF, 0xE2D8C7, 0x4A4038, 0x2B2622, 0x736959, 0xC2552D, 0xFFF8F0,
    0xF6E3D6,
];
const DARK: Palette = [
    0x0B0F0E, 0x111816, 0x111816, 0x1F2A26, 0xB7C4BE, 0xE9F2EE, 0x74857D, 0x3DDC97, 0x04140D,
    0x14261F,
];
const OCEAN: Palette = [
    0x0A1B26, 0x0F2633, 0x0F2633, 0x1D3C4C, 0xB4CBD6, 0xEAF6FA, 0x72919F, 0x35C6D9, 0x03202A,
    0x133645,
];
const X: Palette = [
    0x000000, 0x151515, 0x1B1B1B, 0x2E2E2E, 0xC6C6C6, 0xFFFFFF, 0x8A8A8A, 0xFF9000, 0x000000,
    0x2B1F0A,
];
const UFO: Palette = [
    0x07060F, 0x0C0A1A, 0x110E24, 0x2A2452, 0xBDB8E0, 0xF2F0FF, 0x7F79AE, 0xA6FF3D, 0x0B1500,
    0x221B47,
];

/// Výchozí barvy varování a chyby, ze kterých se dopočítá čitelná varianta pro pozadí.
const WARNING_ON_DARK: Rgba = Rgba::hex(0xF9E2AF);
const ERROR_ON_DARK: Rgba = Rgba::hex(0xF38BA8);
const WARNING_ON_LIGHT: Rgba = Rgba::hex(0xB45309);
const ERROR_ON_LIGHT: Rgba = Rgba::hex(0xB91C1C);

fn colors(palette: Palette) -> Colors {
    let [
        bg,
        bars,
        surface,
        border,
        fg,
        heading,
        muted,
        accent,
        on_accent,
        selection,
    ] = palette.map(Rgba::hex);
    let dark = crate::luminance(bg) < 0.18;
    let (warning, error) = if dark {
        (WARNING_ON_DARK, ERROR_ON_DARK)
    } else {
        (WARNING_ON_LIGHT, ERROR_ON_LIGHT)
    };
    Colors {
        bg,
        bars,
        surface,
        border,
        fg,
        heading,
        muted,
        accent,
        on_accent,
        selection,
        warning: ensure_contrast(warning, bg, MIN_CONTRAST),
        error: ensure_contrast(error, bg, MIN_CONTRAST),
    }
}

/// Paleta tématu Default (výchozí).
pub(crate) fn default_colors() -> Colors {
    colors(DEFAULT)
}

/// AMOLED: dřívější výchozí téma, barvy beze změny. Nové role nemění vzhled: lišty a plochy
/// jsou černé, nadpisy mají barvu zvýraznění jako dřív. Jediná změna je tlumený text: dřívější
/// `#007700` měl na černé kontrast jen 3,64 : 1, `#008F00` má 4,9 : 1 (WCAG AA, #288 UX-27).
fn amoled() -> Colors {
    let bg = Rgba::hex(0x000000);
    let accent = Rgba::hex(0x00FF00);
    Colors {
        bg,
        bars: bg,
        surface: bg,
        border: Rgba::hex(0x0F2A0F),
        fg: Rgba::hex(0x00AA00),
        heading: accent,
        muted: Rgba::hex(0x008F00),
        accent,
        on_accent: bg,
        selection: Rgba::hex(0x003300),
        warning: Rgba::hex(0xF9E2AF),
        error: Rgba::hex(0xF38BA8),
    }
}

/// Barvy předvolby; `system` podle vzhledu systému (světlý = Default, tmavý = Dark).
pub fn preset_colors(name: &str) -> Option<Colors> {
    Some(match name.trim() {
        "default" | "light" => colors(DEFAULT),
        "dark" => colors(DARK),
        "ocean" => colors(OCEAN),
        "x" => colors(X),
        "ufo" => colors(UFO),
        "amoled" => amoled(),
        "system" if system_dark() => colors(DARK),
        "system" => colors(DEFAULT),
        _ => return None,
    })
}

/// Efekty předvolby: jen UFO má záři, tažný paprsek a hvězdy.
pub fn preset_effects(name: &str) -> Effects {
    if name.trim() == "ufo" {
        Effects {
            glow: true,
            breathe: true,
            beam: true,
            stars: true,
            float: true,
        }
    } else {
        Effects::default()
    }
}

/// Skin předvolby: jen UFO má vesmírné ikony sekcí a ilustrace.
pub fn preset_skin(name: &str) -> Skin {
    if name.trim() == "ufo" {
        Skin {
            icons: IconSet::Space,
            illustrations: Illustrations::Ufo,
        }
    } else {
        Skin::default()
    }
}

/// Předvolba jako text `theme.toml` (barvy a efekty), do kterého se vloží hodnoty ze souboru.
pub(crate) fn preset_source(name: &str) -> Option<String> {
    let c = preset_colors(name)?;
    let e = preset_effects(name);
    let s = preset_skin(name);
    Some(format!(
        "[colors]\nbg = \"{}\"\nbars = \"{}\"\nsurface = \"{}\"\nborder = \"{}\"\nfg = \"{}\"\n\
         heading = \"{}\"\nmuted = \"{}\"\naccent = \"{}\"\non_accent = \"{}\"\n\
         selection = \"{}\"\nwarning = \"{}\"\nerror = \"{}\"\n\
         [effects]\nglow = {}\nbreathe = {}\nbeam = {}\nstars = {}\nfloat = {}\n\
         [skin]\nicons = \"{}\"\nillustrations = \"{}\"\n",
        c.bg,
        c.bars,
        c.surface,
        c.border,
        c.fg,
        c.heading,
        c.muted,
        c.accent,
        c.on_accent,
        c.selection,
        c.warning,
        c.error,
        e.glow,
        e.breathe,
        e.beam,
        e.stars,
        e.float,
        s.icons.name(),
        s.illustrations.name(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast_ratio;

    #[test]
    fn warning_and_error_are_readable_on_every_preset() {
        for (name, _) in PRESETS {
            let c = preset_colors(name).unwrap();
            assert!(
                contrast_ratio(c.warning, c.bg) >= MIN_CONTRAST,
                "varování v {name}"
            );
            assert!(
                contrast_ratio(c.error, c.bg) >= MIN_CONTRAST,
                "chyba v {name}"
            );
        }
    }

    #[test]
    fn muted_text_is_readable_on_every_background_of_every_preset() {
        for (name, _) in PRESETS {
            let c = preset_colors(name).unwrap();
            for under in [c.bg, c.bars, c.surface] {
                let ratio = contrast_ratio(c.muted, under);
                assert!(
                    ratio >= MIN_CONTRAST,
                    "{name}: na {under} jen {ratio:.2} : 1"
                );
            }
        }
    }

    #[test]
    fn selected_text_stands_out_and_stays_readable_on_every_preset() {
        for (name, _) in PRESETS {
            let c = preset_colors(name).unwrap();
            let (fill, text) = c.text_selection();
            let edge = contrast_ratio(fill, c.bg);
            assert!(
                edge >= crate::MIN_SELECTION_CONTRAST,
                "{name}: výběr {fill} má proti pozadí jen {edge:.2} : 1"
            );
            let ratio = contrast_ratio(text, fill);
            assert!(
                ratio >= MIN_CONTRAST,
                "{name}: text na výběru jen {ratio:.2} : 1"
            );
            // Pole mají jedinou barvu písma, čitelnost má přednost. AMOLED je na hranici už se
            // základní barvou výběru, tam výraznější být nemůže.
            let field = c.field_selection();
            assert!(contrast_ratio(c.fg, field) >= MIN_CONTRAST, "{name}");
            assert!(
                contrast_ratio(field, c.bg) >= contrast_ratio(c.selection, c.bg),
                "{name}"
            );
        }
    }

    #[test]
    fn palettes_match_the_issue_table() {
        let ocean = preset_colors("ocean").unwrap();
        assert_eq!(ocean.bars, Rgba::hex(0x0F2633));
        assert_eq!(ocean.heading, Rgba::hex(0xEAF6FA));
        assert_eq!(ocean.on_accent, Rgba::hex(0x03202A));
        let x = preset_colors("x").unwrap();
        assert_eq!(x.surface, Rgba::hex(0x1B1B1B));
        assert_eq!(x.accent, Rgba::hex(0xFF9000));
        let ufo = preset_colors("ufo").unwrap();
        assert_eq!(ufo.selection, Rgba::hex(0x221B47));
        assert!(preset_colors("neexistuje").is_none());
    }

    #[test]
    fn every_listed_preset_resolves_and_parses() {
        for (name, label) in PRESETS {
            assert!(!label.is_empty());
            let source = preset_source(name).unwrap();
            let table: toml::Table = toml::from_str(&source).unwrap();
            assert!(table.contains_key("colors"), "{name}");
        }
    }
}
