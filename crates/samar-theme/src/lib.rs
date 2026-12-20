//! Načítání tématu z theme.toml a výchozí AMOLED téma.
//!
//! Crate nezná žádný UI framework: barvy jsou prosté RGBA bajty a o převod do konkrétního
//! frameworku se stará `samar-app`. Formát souboru je popsán v `docs/DESIGN.md`.

mod color;
mod tags;
mod watch;

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;

pub use color::{ParseColorError, Rgba};
pub use tags::{MIN_CONTRAST, contrast_ratio, ensure_contrast, luminance, tag_color};
pub use watch::{ThemeWatcher, watch};

/// Chyba při načtení nebo sledování tématu.
#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("soubor tématu {path} nejde přečíst: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("neplatné téma: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("sledování souboru tématu selhalo: {0}")]
    Watch(#[from] notify::Error),
}

/// Základní barvy rozhraní (tabulka `[colors]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub bg: Rgba,
    pub fg: Rgba,
    pub accent: Rgba,
    pub border: Rgba,
    pub muted: Rgba,
    pub warning: Rgba,
    pub error: Rgba,
    pub selection: Rgba,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            bg: Rgba::rgb(0x00, 0x00, 0x00),
            fg: Rgba::rgb(0x00, 0xaa, 0x00),
            accent: Rgba::rgb(0x00, 0xff, 0x00),
            border: Rgba::rgb(0x0f, 0x2a, 0x0f),
            muted: Rgba::rgb(0x00, 0x77, 0x00),
            warning: Rgba::rgb(0xf9, 0xe2, 0xaf),
            error: Rgba::rgb(0xf3, 0x8b, 0xa8),
            selection: Rgba::rgb(0x00, 0x33, 0x00),
        }
    }
}

/// Barvy zvýraznění textu (tabulka `[highlight]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Highlight {
    pub pink: Rgba,
    pub red: Rgba,
    pub orange: Rgba,
    pub yellow: Rgba,
    pub green: Rgba,
    pub cyan: Rgba,
    pub blue: Rgba,
    pub purple: Rgba,
    pub grey: Rgba,
}

impl Default for Highlight {
    fn default() -> Self {
        Self {
            pink: Rgba::new(0xff, 0xb8, 0xeb, 0xa6),
            red: Rgba::new(0xff, 0x55, 0x82, 0xa6),
            orange: Rgba::new(0xff, 0xb8, 0x6c, 0xa6),
            yellow: Rgba::new(0xff, 0xf3, 0xa3, 0xa6),
            green: Rgba::new(0xbb, 0xfa, 0xbb, 0xa6),
            cyan: Rgba::new(0xab, 0xf7, 0xf7, 0xa6),
            blue: Rgba::new(0xad, 0xcc, 0xff, 0xa6),
            purple: Rgba::new(0xd2, 0xb3, 0xff, 0xa6),
            grey: Rgba::new(0xca, 0xcf, 0xd9, 0xa6),
        }
    }
}

/// Názvy barev zvýraznění na klávesách Ctrl+Alt+1 až 4 (barvy jako v Highlightru).
pub const HIGHLIGHT_SLOTS: [&str; 4] = ["green", "orange", "red", "purple"];

impl Highlight {
    /// Barva podle názvu z `[highlight]` (`green`, `red`…).
    pub fn by_name(&self, name: &str) -> Option<Rgba> {
        Some(match name {
            "pink" => self.pink,
            "red" => self.red,
            "orange" => self.orange,
            "yellow" => self.yellow,
            "green" => self.green,
            "cyan" => self.cyan,
            "blue" => self.blue,
            "purple" => self.purple,
            "grey" | "gray" => self.grey,
            _ => return None,
        })
    }

    /// Všechny barvy s názvy v pořadí tabulky.
    pub fn all(&self) -> [(&'static str, Rgba); 9] {
        [
            ("pink", self.pink),
            ("red", self.red),
            ("orange", self.orange),
            ("yellow", self.yellow),
            ("green", self.green),
            ("cyan", self.cyan),
            ("blue", self.blue),
            ("purple", self.purple),
            ("grey", self.grey),
        ]
    }
}

/// Fonty a jejich velikost (tabulka `[font]`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct FontSettings {
    pub ui: String,
    pub editor: String,
    pub size: f32,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            ui: "Liberation Sans".into(),
            editor: "Liberation Sans".into(),
            size: 13.0,
        }
    }
}

/// Celé téma. Chybějící hodnoty v `theme.toml` se doplní z výchozího AMOLED tématu.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub colors: Colors,
    pub highlight: Highlight,
    pub font: FontSettings,
}

impl Theme {
    /// Výchozí černo-zelené AMOLED téma.
    pub fn amoled() -> Self {
        Self::default()
    }

    /// Načte téma z textu ve formátu `theme.toml`. Klíč `preset` (`amoled`, `light`) vybere
    /// výchozí barvy; hodnoty v souboru je přepíšou.
    pub fn from_toml(source: &str) -> Result<Self, ThemeError> {
        let mut table: toml::Table = toml::from_str(source)?;
        let preset = table
            .remove("preset")
            .and_then(|value| value.as_str().map(str::to_owned));
        if let Some(base) = preset.as_deref().and_then(preset_source) {
            let mut merged: toml::Table = toml::from_str(base)?;
            merge(&mut merged, table);
            table = merged;
        }
        Ok(toml::Value::Table(table).try_into()?)
    }

    /// Načte téma ze souboru; chybějící soubor je chyba (viz [`Theme::load_or_default`]).
    pub fn load(path: &Path) -> Result<Self, ThemeError> {
        let source = fs::read_to_string(path).map_err(|source| ThemeError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::from_toml(&source)
    }

    /// Jako [`Theme::load`], ale neexistující soubor vrátí výchozí téma.
    pub fn load_or_default(path: &Path) -> Result<Self, ThemeError> {
        match Self::load(path) {
            Err(ThemeError::Read { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Ok(Self::amoled())
            }
            result => result,
        }
    }
}

/// Předvolby tématu pro `preset` v `theme.toml`: hodnota a popisek.
pub const PRESETS: &[(&str, &str)] = &[("amoled", "AMOLED (černá a zelená)"), ("light", "Světlé")];

/// Barvy předvolby jako text `theme.toml`; `amoled` je výchozí téma, nic nemění.
fn preset_source(name: &str) -> Option<&'static str> {
    match name.trim() {
        "amoled" => Some(""),
        "light" => Some(
            "[colors]\n\
             bg = \"#ffffff\"\n\
             fg = \"#1f1f1f\"\n\
             accent = \"#006e00\"\n\
             border = \"#d4d4d4\"\n\
             muted = \"#6a6a6a\"\n\
             warning = \"#8a6200\"\n\
             error = \"#b00020\"\n\
             selection = \"#cfe8cf\"\n",
        ),
        _ => None,
    }
}

/// Vloží `overlay` do `base`; vnořené tabulky se slučují po klíčích.
fn merge(base: &mut toml::Table, overlay: toml::Table) {
    for (key, value) in overlay {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(inner)), toml::Value::Table(more)) => merge(inner, more),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

/// Výchozí umístění uživatelského tématu: `$XDG_CONFIG_HOME/samar/theme.toml`
/// (případně `~/.config/samar/theme.toml`). Téma konkrétního vaultu přibude s fází 1.1.
pub fn default_path() -> Option<PathBuf> {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config_dir.join("samar").join("theme.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_supplies_colors_and_the_file_overrides_them() {
        let light = Theme::from_toml("preset = \"light\"\n").unwrap();
        assert_eq!(light.colors.bg, Rgba::rgb(0xff, 0xff, 0xff));
        let custom =
            Theme::from_toml("preset = \"light\"\n[colors]\naccent = \"#123456\"\n").unwrap();
        assert_eq!(custom.colors.accent, Rgba::rgb(0x12, 0x34, 0x56));
        assert_eq!(custom.colors.bg, Rgba::rgb(0xff, 0xff, 0xff));
        assert_eq!(
            Theme::from_toml("preset = \"amoled\"").unwrap(),
            Theme::amoled()
        );
    }

    #[test]
    fn default_theme_matches_design_doc() {
        let theme = Theme::amoled();
        assert_eq!(theme.colors.bg, Rgba::rgb(0, 0, 0));
        assert_eq!(theme.colors.fg, Rgba::rgb(0x00, 0xaa, 0x00));
        assert_eq!(theme.colors.accent, Rgba::rgb(0x00, 0xff, 0x00));
        assert_eq!(theme.font.size, 13.0);
    }

    #[test]
    fn design_doc_example_parses_to_default_theme() {
        let source = r##"
            [colors]
            bg        = "#000000"
            fg        = "#00aa00"
            accent    = "#00ff00"
            border    = "#0f2a0f"
            muted     = "#007700"
            warning   = "#f9e2af"
            error     = "#f38ba8"
            selection = "#003300"

            [highlight]
            pink   = "#FFB8EBA6"
            red    = "#FF5582A6"
            orange = "#FFB86CA6"
            yellow = "#FFF3A3A6"
            green  = "#BBFABBA6"
            cyan   = "#ABF7F7A6"
            blue   = "#ADCCFFA6"
            purple = "#D2B3FFA6"
            grey   = "#CACFD9A6"

            [font]
            ui     = "Liberation Sans"
            editor = "Liberation Sans"
            size   = 13
        "##;
        assert_eq!(Theme::from_toml(source).unwrap(), Theme::amoled());
    }

    #[test]
    fn missing_values_fall_back_to_defaults() {
        let theme = Theme::from_toml("[colors]\nfg = \"#112233\"\n").unwrap();
        assert_eq!(theme.colors.fg, Rgba::rgb(0x11, 0x22, 0x33));
        assert_eq!(theme.colors.bg, Colors::default().bg);
        assert_eq!(theme.font, FontSettings::default());
    }

    #[test]
    fn empty_file_is_default_theme() {
        assert_eq!(Theme::from_toml("").unwrap(), Theme::amoled());
    }

    #[test]
    fn invalid_color_is_an_error() {
        let err = Theme::from_toml("[colors]\nfg = \"zelená\"\n").unwrap_err();
        assert!(matches!(err, ThemeError::Parse(_)), "{err}");
    }

    #[test]
    fn missing_file_loads_default_only_via_load_or_default() {
        let path = std::env::temp_dir().join("samar-theme-test-does-not-exist.toml");
        assert!(matches!(Theme::load(&path), Err(ThemeError::Read { .. })));
        assert_eq!(Theme::load_or_default(&path).unwrap(), Theme::amoled());
    }
}
