//! Barvy: `#rgb`, `#rrggbb`, `#rrggbbaa`, názvy z formátů a předvolby JSON Canvas.

/// Barva RGBA po bajtech.
pub type Rgba = [u8; 4];

/// Přečte barvu zapsanou textem; `transparent`, prázdný text a neznámé hodnoty dají `None`.
pub fn parse(text: &str) -> Option<Rgba> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        return hex_color(hex);
    }
    match text.to_ascii_lowercase().as_str() {
        "black" => Some([0, 0, 0, 255]),
        "white" => Some([255, 255, 255, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 128, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        "yellow" => Some([255, 255, 0, 255]),
        "orange" => Some([255, 165, 0, 255]),
        "purple" => Some([128, 0, 128, 255]),
        "gray" | "grey" => Some([128, 128, 128, 255]),
        _ => None,
    }
}

fn hex_color(hex: &str) -> Option<Rgba> {
    let digit = |c: char| c.to_digit(16).map(|d| d as u8);
    let digits: Vec<u8> = hex.chars().map(digit).collect::<Option<_>>()?;
    match digits.len() {
        3 => Some([digits[0] * 17, digits[1] * 17, digits[2] * 17, 255]),
        6 | 8 => {
            let byte = |i: usize| digits[i] * 16 + digits[i + 1];
            Some([
                byte(0),
                byte(2),
                byte(4),
                if digits.len() == 8 { byte(6) } else { 255 },
            ])
        }
        _ => None,
    }
}

/// Barva z JSON Canvas: číslo předvolby `1`–`6` (červená, oranžová, žlutá, zelená, azurová,
/// fialová), nebo hex.
pub fn canvas_color(text: &str) -> Option<Rgba> {
    match text.trim() {
        "1" => Some([0xfb, 0x46, 0x4c, 255]),
        "2" => Some([0xe9, 0x97, 0x3f, 255]),
        "3" => Some([0xe0, 0xde, 0x71, 255]),
        "4" => Some([0x44, 0xcf, 0x6e, 255]),
        "5" => Some([0x53, 0xdf, 0xdd, 255]),
        "6" => Some([0xa8, 0x82, 0xff, 255]),
        other => parse(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_names() {
        assert_eq!(parse("#1e1e1e"), Some([30, 30, 30, 255]));
        assert_eq!(parse("#fff"), Some([255, 255, 255, 255]));
        assert_eq!(parse("#11223344"), Some([0x11, 0x22, 0x33, 0x44]));
        assert_eq!(parse("red"), Some([255, 0, 0, 255]));
        assert_eq!(parse("transparent"), None);
        assert_eq!(parse("#12"), None);
        assert_eq!(parse("#gggggg"), None);
    }

    #[test]
    fn canvas_presets_map_to_colors() {
        assert_eq!(canvas_color("4"), Some([0x44, 0xcf, 0x6e, 255]));
        assert_eq!(canvas_color("#000000"), Some([0, 0, 0, 255]));
        assert_eq!(canvas_color("7"), None);
    }
}
