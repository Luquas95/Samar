use std::str::FromStr;

use serde::Deserialize;

/// Barva v sRGB s alfa kanálem, 8 bitů na kanál.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 0xff)
    }

    /// Barva ze zápisu `0xRRGGBB` (palety vestavěných témat).
    pub const fn hex(value: u32) -> Self {
        Self::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }

    /// Lineární smíšení po kanálech: `t` = 0 je `self`, 1 je `other` (mimo rozsah se ořízne).
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let channel =
            |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self::new(
            channel(self.r, other.r),
            channel(self.g, other.g),
            channel(self.b, other.b),
            channel(self.a, other.a),
        )
    }
}

/// Zápis `#rrggbb`, s průhledností `#rrggbbaa` (jako v `theme.toml`).
impl std::fmt::Display for Rgba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)?;
        if self.a != 0xff {
            write!(f, "{:02x}", self.a)?;
        }
        Ok(())
    }
}

/// Barva není ve tvaru `#RRGGBB` nebo `#RRGGBBAA`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("neplatná barva „{0}“, čekám #RRGGBB nebo #RRGGBBAA")]
pub struct ParseColorError(String);

impl FromStr for Rgba {
    type Err = ParseColorError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || ParseColorError(text.to_owned());
        let hex = text.strip_prefix('#').ok_or_else(invalid)?;
        if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| invalid());
        Ok(Self {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: if hex.len() == 8 { byte(6)? } else { 0xff },
        })
    }
}

impl TryFrom<String> for Rgba {
    type Error = ParseColorError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rgb_and_rgba() {
        assert_eq!("#00ff00".parse(), Ok(Rgba::rgb(0, 0xff, 0)));
        assert_eq!("#FFB8EBA6".parse(), Ok(Rgba::new(0xff, 0xb8, 0xeb, 0xa6)));
    }

    #[test]
    fn hex_display_and_mixing() {
        assert_eq!(Rgba::hex(0x0a1b26), Rgba::rgb(0x0a, 0x1b, 0x26));
        assert_eq!(Rgba::hex(0x0a1b26).to_string(), "#0a1b26");
        assert_eq!(Rgba::new(1, 2, 3, 4).to_string(), "#01020304");
        let black = Rgba::rgb(0, 0, 0);
        let white = Rgba::rgb(255, 255, 255);
        assert_eq!(black.mix(white, 0.0), black);
        assert_eq!(black.mix(white, 1.0), white);
        assert_eq!(black.mix(white, 0.5), Rgba::rgb(128, 128, 128));
        assert_eq!(black.mix(white, 7.0), white);
        assert_eq!(black.mix(white, f32::NAN), white);
    }

    #[test]
    fn rejects_malformed_colors() {
        for text in [
            "",
            "#",
            "00ff00",
            "#0f0",
            "#00ff0",
            "#00ff000",
            "#gg0000",
            "#+0ff00",
            "#ěščřžý",
        ] {
            assert!(text.parse::<Rgba>().is_err(), "{text:?} měla selhat");
        }
    }
}
