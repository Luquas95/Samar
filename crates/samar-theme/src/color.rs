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
