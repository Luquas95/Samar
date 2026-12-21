//! Vykreslení diagramů Mermaid a vzorců LaTeX do PNG (`samar-render`). Volat na pozadí.

use samar_render::math::{MathStyle, render_math_png};
use samar_render::mermaid::{Theme, render_png};

use crate::dto::DiagramThemeDto;
use crate::error::{ErrorCode, FfiError, FfiResult};

/// Měřítko (pixely na bod, typicky `displayMetrics.density`): kladné a rozumně malé.
fn check_scale(scale: f32) -> FfiResult<f32> {
    if scale.is_finite() && scale > 0.0 && scale <= 8.0 {
        Ok(scale)
    } else {
        Err(FfiError::invalid(format!(
            "Neplatné měřítko {scale} (0–8)."
        )))
    }
}

/// Světlé téma diagramů (bílé pozadí, tmavý text), protějšek `Theme::amoled()`.
/// Barvy odpovídají světlému tématu aplikace (`ui/theme/Color.kt`).
fn light_theme() -> Theme {
    Theme {
        text: [0x1F, 0x1F, 0x1F],
        muted: [0x6A, 0x6A, 0x6A],
        line: [0x1F, 0x1F, 0x1F],
        node_fill: [0xFF, 0xFF, 0xFF],
        node_stroke: [0x1F, 0x1F, 0x1F],
        accent: [0x00, 0x6E, 0x00],
        cluster_stroke: [0x6A, 0x6A, 0x6A],
        background: [0xFF, 0xFF, 0xFF],
        palette: vec![
            [0x00, 0x6E, 0x00],
            [0x8A, 0x62, 0x00],
            [0x1E, 0x4F, 0xA0],
            [0xB0, 0x00, 0x20],
            [0x6A, 0x3F, 0xA0],
            [0xB0, 0x5A, 0x00],
            [0x00, 0x6E, 0x6E],
            [0xA0, 0x3F, 0x80],
        ],
        ..Theme::amoled()
    }
}

/// RGB z ARGB z Kotlinu.
fn rgb(argb: i32) -> [u8; 3] {
    let [_, r, g, b] = argb.to_be_bytes();
    [r, g, b]
}

/// Téma diagramů z barev tématu aplikace. Čáry a obrysy mají barvu textu, skupiny tlumenou,
/// výplň uzlů barvu pozadí (jako `Theme::amoled()`, které z palety AMOLED vyjde stejně).
/// Barvy řad jsou z tmavé nebo světlé sady; první řada má barvu textu (tmavé) nebo zvýraznění.
pub(crate) fn theme_of(colors: &DiagramThemeDto) -> Theme {
    let base = if colors.dark {
        Theme::amoled()
    } else {
        light_theme()
    };
    let text = rgb(colors.text);
    let mut palette = base.palette.clone();
    if let Some(first) = palette.first_mut() {
        *first = if colors.dark {
            text
        } else {
            rgb(colors.accent)
        };
    }
    Theme {
        text,
        muted: rgb(colors.muted),
        line: text,
        node_fill: rgb(colors.background),
        node_stroke: text,
        accent: rgb(colors.accent),
        cluster_stroke: rgb(colors.muted),
        background: rgb(colors.background),
        palette,
        ..base
    }
}

/// `renderMermaid()`: PNG diagramu v barvách tématu aplikace.
pub fn mermaid(source: &str, colors: &DiagramThemeDto, scale: f32) -> FfiResult<Vec<u8>> {
    let scale = check_scale(scale)?;
    render_png(source, &theme_of(colors), scale)
        .map_err(|error| FfiError::new(ErrorCode::Render, error.to_string()))
}

/// `renderMath()`: PNG vzorce. `color` je ARGB z Kotlinu (`Color.toArgb()`), průhlednost se
/// ignoruje; pozadí je průhledné.
pub fn math(
    latex: &str,
    display: bool,
    font_size: f32,
    color: i32,
    scale: f32,
) -> FfiResult<Vec<u8>> {
    let scale = check_scale(scale)?;
    if !(font_size.is_finite() && font_size > 0.0 && font_size <= 200.0) {
        return Err(FfiError::invalid(format!(
            "Neplatná velikost písma {font_size}."
        )));
    }
    let [_, r, g, b] = color.to_be_bytes();
    let style = MathStyle {
        display,
        size: font_size,
        color: [r, g, b],
    };
    render_math_png(latex, style, scale)
        .map(|(png, _, _)| png)
        .map_err(|error| FfiError::new(ErrorCode::Render, error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG";

    /// Paleta AMOLED z Kotlinu (`AmoledPalette`).
    const AMOLED: DiagramThemeDto = DiagramThemeDto {
        dark: true,
        background: 0xFF00_0000_u32 as i32,
        text: 0xFF00_AA00_u32 as i32,
        muted: 0xFF00_7700_u32 as i32,
        accent: 0xFF00_FF00_u32 as i32,
    };

    /// Paleta Default z Kotlinu (`DefaultPalette`).
    const DEFAULT: DiagramThemeDto = DiagramThemeDto {
        dark: false,
        background: 0xFFFB_F7F0_u32 as i32,
        text: 0xFF4A_4038_u32 as i32,
        muted: 0xFF8F_8272_u32 as i32,
        accent: 0xFFC2_552D_u32 as i32,
    };

    #[test]
    fn amoled_colors_give_the_unchanged_amoled_theme() {
        assert_eq!(theme_of(&AMOLED), Theme::amoled());
        let light = theme_of(&DEFAULT);
        assert_eq!(light.background, [0xFB, 0xF7, 0xF0]);
        assert_eq!(light.accent, [0xC2, 0x55, 0x2D]);
        assert_eq!(light.palette.first(), Some(&[0xC2, 0x55, 0x2D]));
    }

    #[test]
    fn diagrams_and_formulas_render_to_png() {
        let png = mermaid("graph TD\nA-->B", &AMOLED, 1.0).expect("diagram");
        assert!(png.starts_with(PNG));
        assert!(
            mermaid("graph TD\nA-->B", &DEFAULT, 1.0)
                .expect("světlý")
                .starts_with(PNG)
        );
        let formula = math("x^2", false, 16.0, 0xFF00AA00_u32 as i32, 1.0).expect("vzorec");
        assert!(formula.starts_with(PNG));
        assert!(mermaid("graph TD\nA-->B", &AMOLED, 0.0).is_err());
        assert_eq!(
            mermaid("neznamy", &AMOLED, 1.0).map_err(|e| e.code).err(),
            Some(ErrorCode::Render)
        );
    }
}
