//! Vykreslení diagramů Mermaid a vzorců LaTeX do PNG (`samar-render`). Volat na pozadí.

use samar_render::math::{MathStyle, render_math_png};
use samar_render::mermaid::{Theme, render_png};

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

/// Světlé téma diagramů (bílé pozadí, tmavě zelený text), protějšek `Theme::amoled()`.
/// Barvy odpovídají světlému tématu aplikace (`ui/theme/Color.kt`).
fn light_theme() -> Theme {
    Theme {
        text: [0x1B, 0x5E, 0x20],
        muted: [0x4F, 0x7A, 0x4F],
        line: [0x1B, 0x5E, 0x20],
        node_fill: [0xFF, 0xFF, 0xFF],
        node_stroke: [0x1B, 0x5E, 0x20],
        accent: [0x00, 0x7A, 0x00],
        cluster_stroke: [0x4F, 0x7A, 0x4F],
        background: [0xFF, 0xFF, 0xFF],
        palette: vec![
            [0x1B, 0x5E, 0x20],
            [0x8A, 0x6D, 0x00],
            [0x1E, 0x4F, 0xA0],
            [0xB3, 0x26, 0x1E],
            [0x6A, 0x3F, 0xA0],
            [0xB0, 0x5A, 0x00],
            [0x00, 0x6E, 0x6E],
            [0xA0, 0x3F, 0x80],
        ],
        ..Theme::amoled()
    }
}

/// `renderMermaid()`: PNG diagramu v tmavém (AMOLED) nebo světlém tématu.
pub fn mermaid(source: &str, dark: bool, scale: f32) -> FfiResult<Vec<u8>> {
    let scale = check_scale(scale)?;
    let theme = if dark { Theme::amoled() } else { light_theme() };
    render_png(source, &theme, scale)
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

    #[test]
    fn diagrams_and_formulas_render_to_png() {
        let png = mermaid("graph TD\nA-->B", true, 1.0).expect("diagram");
        assert!(png.starts_with(PNG));
        assert!(
            mermaid("graph TD\nA-->B", false, 1.0)
                .expect("světlý")
                .starts_with(PNG)
        );
        let formula = math("x^2", false, 16.0, 0xFF00AA00_u32 as i32, 1.0).expect("vzorec");
        assert!(formula.starts_with(PNG));
        assert!(mermaid("graph TD\nA-->B", true, 0.0).is_err());
        assert_eq!(
            mermaid("neznamy", true, 1.0).map_err(|e| e.code).err(),
            Some(ErrorCode::Render)
        );
    }
}
