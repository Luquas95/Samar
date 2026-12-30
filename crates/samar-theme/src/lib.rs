//! Načítání tématu z theme.toml a vestavěná témata (Default, Dark, Ocean, X, UFO, AMOLED).
//!
//! Crate nezná žádný UI framework: barvy jsou prosté RGBA bajty a o převod do konkrétního
//! frameworku se stará `samar-app`. Formát souboru je popsán v interním dokumentu Design, témata jako
//! data (paleta rolí, volitelné efekty a skin: sada ikon sekcí a ilustrace) v ADR 0057.

mod color;
mod palettes;
mod skin;
mod tags;
mod watch;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{fs, io};

use serde::Deserialize;

pub use color::{ParseColorError, Rgba};
pub use palettes::{PRESETS, preset_colors, preset_effects, preset_skin};
pub use skin::{ArtSlot, IconSet, Illustrations, SectionIcon, Skin};
pub use tags::{MIN_CONTRAST, contrast_ratio, ensure_contrast, luminance, tag_color};
pub use watch::{ThemeWatcher, watch};

/// Chyba při načtení nebo sledování tématu. Text má na prvním řádku celou českou větu pro
/// uživatele, pod ní technické podrobnosti.
#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("Motiv se nepodařilo načíst: soubor theme.toml nejde přečíst.\n{path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error(
        "Motiv se nepodařilo načíst: chyba v theme.toml{}.\n{}",
        .line.map(|line| format!(" na řádku {line}")).unwrap_or_default(),
        .source.to_string().trim_end()
    )]
    Parse {
        /// Řádek chyby (od 1), když ho parser zná.
        line: Option<usize>,
        source: toml::de::Error,
    },
    #[error("Změny v theme.toml se samy neprojeví: soubor nejde sledovat.\n{0}")]
    Watch(#[from] notify::Error),
}

/// Barvy rozhraní podle rolí (tabulka `[colors]`). Názvy rolí jsou stejné na počítači
/// i na Androidu (ADR 0057).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Colors {
    /// Pozadí: editor, okolí obsahu.
    pub bg: Rgba,
    /// Lišty: taby, stavový řádek, lišta úprav.
    pub bars: Rgba,
    /// Plochy: levý panel, dlaždice, dialogy, bubliny.
    pub surface: Rgba,
    /// Linky: oddělovače a rámečky.
    pub border: Rgba,
    /// Běžný text.
    pub fg: Rgba,
    /// Nadpisy a názvy.
    pub heading: Rgba,
    /// Tlumený text: cesty, data, počty.
    pub muted: Rgba,
    /// Zvýraznění: aktivní prvek, kurzor, odkazy.
    pub accent: Rgba,
    /// Text a ikony na ploše barvy `accent`.
    pub on_accent: Rgba,
    /// Podbarvení aktivního řádku a základ barvy výběru textu ([`Colors::text_selection`]).
    pub selection: Rgba,
    pub warning: Rgba,
    pub error: Rgba,
}

impl Default for Colors {
    fn default() -> Self {
        palettes::default_colors()
    }
}

impl Colors {
    /// Barva podle názvu role z `[colors]` (`accent`, `bg`…).
    pub fn by_name(&self, role: &str) -> Option<Rgba> {
        Some(match role {
            "bg" => self.bg,
            "bars" => self.bars,
            "surface" => self.surface,
            "border" => self.border,
            "fg" => self.fg,
            "heading" => self.heading,
            "muted" => self.muted,
            "accent" => self.accent,
            "on_accent" => self.on_accent,
            "selection" => self.selection,
            "warning" => self.warning,
            "error" => self.error,
            _ => return None,
        })
    }

    /// Prolnutí dvou palet: `t` = 0 je `self`, 1 je `other`.
    pub fn blend(&self, other: &Self, t: f32) -> Self {
        let mix = |a: Rgba, b: Rgba| a.mix(b, t);
        Self {
            bg: mix(self.bg, other.bg),
            bars: mix(self.bars, other.bars),
            surface: mix(self.surface, other.surface),
            border: mix(self.border, other.border),
            fg: mix(self.fg, other.fg),
            heading: mix(self.heading, other.heading),
            muted: mix(self.muted, other.muted),
            accent: mix(self.accent, other.accent),
            on_accent: mix(self.on_accent, other.on_accent),
            selection: mix(self.selection, other.selection),
            warning: mix(self.warning, other.warning),
            error: mix(self.error, other.error),
        }
    }

    /// Podbarvení a písmo výběru v editoru. Podbarvení je `selection` posunutá k barvě
    /// zvýraznění, dokud nemá proti pozadí kontrast aspoň [`MIN_SELECTION_CONTRAST`]; písmo je
    /// barva nadpisů, případně jiná, která je na něm čitelná.
    pub fn text_selection(&self) -> (Rgba, Rgba) {
        let fill = selection_steps(self)
            .find(|fill| contrast_ratio(*fill, self.bg) >= MIN_SELECTION_CONTRAST)
            .unwrap_or_else(|| ensure_contrast(self.accent, self.bg, MIN_SELECTION_CONTRAST));
        let text = [
            self.fg,
            self.heading,
            self.on_accent,
            Rgba::hex(0xFFFFFF),
            Rgba::hex(0),
        ]
        .into_iter()
        .find(|text| contrast_ratio(*text, fill) >= MIN_CONTRAST)
        .unwrap_or(self.heading);
        (fill, text)
    }

    /// Podbarvení výběru v textových polích. Písmo v nich barvu nemění (Iced to neumí), proto
    /// je výběr co nejvýraznější, na jakém má `fg` ještě kontrast aspoň [`MIN_CONTRAST`].
    pub fn field_selection(&self) -> Rgba {
        let mut best = self.selection;
        for fill in selection_steps(self) {
            if contrast_ratio(self.fg, fill) < MIN_CONTRAST {
                continue;
            }
            if contrast_ratio(fill, self.bg) > contrast_ratio(best, self.bg) {
                best = fill;
            }
            if contrast_ratio(best, self.bg) >= MIN_SELECTION_CONTRAST {
                break;
            }
        }
        best
    }

    /// Je téma tmavé (pozadí tmavší než střední šedá)?
    pub fn is_dark(&self) -> bool {
        luminance(self.bg) < 0.18
    }
}

/// Nejmenší kontrast výběru textu proti pozadí (WCAG 2.x, prvky rozhraní).
pub const MIN_SELECTION_CONTRAST: f32 = 3.0;

/// Barvy od `selection` k barvě zvýraznění po 2 %.
fn selection_steps(colors: &Colors) -> impl Iterator<Item = Rgba> {
    let (from, to) = (colors.selection, colors.accent);
    (0..=50).map(move |step| from.mix(to, step as f32 * 0.02))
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

/// Výchozí písmo rozhraní i textu (přibalené v aplikaci, licence OFL 1.1).
pub const DEFAULT_FONT: &str = "Figtree";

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
            ui: DEFAULT_FONT.into(),
            editor: DEFAULT_FONT.into(),
            size: 13.0,
        }
    }
}

/// Volitelné efekty tématu (tabulka `[effects]`). Všechny vypne volba „Omezit animace“
/// kromě statické záře (ADR 0057).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// Záře barvy `accent` kolem aktivních a hlavních prvků.
    pub glow: bool,
    /// Záře aktivního prvku pomalu „dýchá“.
    pub breathe: bool,
    /// Tažný paprsek: kužel světla pod ikonou sekce při najetí a otevření panelu.
    pub beam: bool,
    /// Hvězdné pozadí v prázdných plochách, pomalu poblikává.
    pub stars: bool,
    /// Ilustrace talíře se pomalu vznáší (pár pixelů nahoru a dolů).
    pub float: bool,
}

/// Celé téma. Chybějící hodnoty v `theme.toml` se doplní z tématu Default.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub colors: Colors,
    pub highlight: Highlight,
    pub font: FontSettings,
    pub effects: Effects,
    /// Sada ikon sekcí a ilustrace (jen UFO).
    pub skin: Skin,
}

/// Má systém tmavý vzhled? Řídí předvolbu `system` (Podle systému); nastavuje ho aplikace
/// po zjištění vzhledu systému, výchozí je světlý.
static SYSTEM_DARK: AtomicBool = AtomicBool::new(false);

/// Nastaví, jaký vzhled má systém (pro předvolbu `system`).
pub fn set_system_dark(dark: bool) {
    SYSTEM_DARK.store(dark, Ordering::Relaxed);
}

/// Vzhled systému, jak ho naposledy nastavila aplikace.
pub fn system_dark() -> bool {
    SYSTEM_DARK.load(Ordering::Relaxed)
}

impl Theme {
    /// Černo-zelené AMOLED téma (dřívější výchozí vzhled, barvy se nemění).
    pub fn amoled() -> Self {
        Self::preset("amoled").unwrap_or_default()
    }

    /// Vestavěné téma podle názvu předvolby (`default`, `dark`, `ocean`, `x`, `ufo`,
    /// `amoled`, `system`; `light` je starší název pro `default`).
    pub fn preset(name: &str) -> Option<Self> {
        let colors = preset_colors(name)?;
        Some(Self {
            colors,
            effects: preset_effects(name),
            skin: preset_skin(name),
            ..Self::default()
        })
    }

    /// Prolnutí dvou témat (přepnutí tématu): barvy se mísí, písmo, efekty a skin jsou
    /// z `other`.
    pub fn blend(&self, other: &Self, t: f32) -> Self {
        Self {
            colors: self.colors.blend(&other.colors, t),
            highlight: other.highlight.clone(),
            font: other.font.clone(),
            effects: other.effects,
            skin: other.skin,
        }
    }

    /// Načte téma z textu ve formátu `theme.toml`. Klíč `preset` vybere výchozí barvy
    /// (bez něj `default`); hodnoty v souboru je přepíšou.
    pub fn from_toml(source: &str) -> Result<Self, ThemeError> {
        Self::parse(source).map_err(|error| ThemeError::Parse {
            line: error.span().map(|span| {
                let before = source.bytes().take(span.start);
                let line = before.filter(|byte| *byte == b'\n').count() + 1;
                // Chyba na samém konci souboru patří k poslednímu řádku, ne za něj.
                line.min(source.lines().count().max(1))
            }),
            source: error,
        })
    }

    fn parse(source: &str) -> Result<Self, toml::de::Error> {
        // Sloučená tabulka už neví, kde v souboru hodnota byla; místo chyby najde nové čtení.
        Self::from_table(toml::from_str(source)?)
            .map_err(|error| toml::from_str::<Self>(source).err().unwrap_or(error))
    }

    fn from_table(mut table: toml::Table) -> Result<Self, toml::de::Error> {
        let preset = table
            .remove("preset")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "default".to_owned());
        if let Some(base) = palettes::preset_source(&preset) {
            let mut merged: toml::Table = toml::from_str(&base)?;
            merge(&mut merged, table);
            table = merged;
        }
        toml::Value::Table(table).try_into()
    }

    /// Načte téma ze souboru; chybějící soubor je chyba (viz [`Theme::load_or_default`]).
    pub fn load(path: &Path) -> Result<Self, ThemeError> {
        let source = fs::read_to_string(path).map_err(|source| ThemeError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::from_toml(&source)
    }

    /// Načte téma vaultu `own` přes společné téma všech vaultů `shared` (viz [`inherited`]).
    /// Chybějící soubor je prázdný, chyba v kterémkoli z nich se ohlásí.
    pub fn load_layered(shared: Option<&Path>, own: &Path) -> Result<Self, ThemeError> {
        let read = |path: &Path| match fs::read_to_string(path) {
            Ok(source) => {
                // Samostatné čtení ukáže chybu i s řádkem.
                Self::from_toml(&source)?;
                toml::from_str::<toml::Table>(&source)
                    .map_err(|source| ThemeError::Parse { line: None, source })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
            Err(source) => Err(ThemeError::Read {
                path: path.to_owned(),
                source,
            }),
        };
        let own_table = read(own)?;
        let table = match shared.filter(|shared| *shared != own) {
            Some(shared) => {
                let mut table = inherited(&read(shared)?, &own_table);
                merge(&mut table, own_table);
                table
            }
            None => own_table,
        };
        Self::from_table(table).map_err(|source| ThemeError::Parse { line: None, source })
    }

    /// Jako [`Theme::load`], ale neexistující soubor vrátí výchozí téma (Default).
    pub fn load_or_default(path: &Path) -> Result<Self, ThemeError> {
        match Self::load(path) {
            Err(ThemeError::Read { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Ok(Self::default())
            }
            result => result,
        }
    }
}

/// Tabulky, které patří k motivu (`preset`): doladí jeho vzhled a k jinému motivu nemusí sedět.
const PRESET_TABLES: [&str; 3] = ["colors", "effects", "skin"];

/// Co ze společného `theme.toml` platí ve vaultu s vlastním `theme.toml`. Vybral-li si vault
/// vlastní motiv, společné barvy, efekty a skin se nepoužijí: patří ke společnému motivu.
/// Písmo a barvy zvýraznění na motivu nezávisí a platí dál.
pub fn inherited(shared: &toml::Table, own: &toml::Table) -> toml::Table {
    let mut table = shared.clone();
    if own.contains_key("preset") {
        table.remove("preset");
        for name in PRESET_TABLES {
            table.remove(name);
        }
    }
    table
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
        let ocean = Theme::from_toml("preset = \"ocean\"\n").unwrap();
        assert_eq!(ocean.colors.bg, Rgba::rgb(0x0a, 0x1b, 0x26));
        let custom =
            Theme::from_toml("preset = \"ocean\"\n[colors]\naccent = \"#123456\"\n").unwrap();
        assert_eq!(custom.colors.accent, Rgba::rgb(0x12, 0x34, 0x56));
        assert_eq!(custom.colors.bg, Rgba::rgb(0x0a, 0x1b, 0x26));
        assert_eq!(
            Theme::from_toml("preset = \"amoled\"").unwrap(),
            Theme::amoled()
        );
        // Starší název světlého tématu.
        assert_eq!(
            Theme::from_toml("preset = \"light\"").unwrap(),
            Theme::default()
        );
    }

    #[test]
    fn a_vault_theme_overrides_the_shared_one() {
        let dir = std::env::temp_dir().join(format!("samar-theme-layers-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (shared, own) = (dir.join("shared.toml"), dir.join("own.toml"));
        let _ = (fs::remove_file(&shared), fs::remove_file(&own));
        let load = || Theme::load_layered(Some(&shared), &own);
        assert_eq!(load().unwrap(), Theme::default());
        fs::write(
            &shared,
            "preset = \"ocean\"\n[colors]\naccent = \"#112233\"\n[font]\nsize = 16\n",
        )
        .unwrap();
        let accent = Rgba::rgb(0x11, 0x22, 0x33);
        assert_eq!(load().unwrap().colors.accent, accent);
        // Vlastní barva vaultu, zbytek ze společného.
        fs::write(&own, "[colors]\nbg = \"#000001\"\n").unwrap();
        let theme = load().unwrap();
        assert_eq!((theme.colors.accent, theme.font.size), (accent, 16.0));
        assert_eq!(theme.colors.bg, Rgba::rgb(0, 0, 1));
        assert_eq!(theme.colors.fg, preset_colors("ocean").unwrap().fg);
        // Vlastní motiv vaultu: společné barvy k němu nepatří, písmo ano.
        fs::write(&own, "preset = \"dark\"\n").unwrap();
        let theme = load().unwrap();
        assert_eq!(theme.colors, preset_colors("dark").unwrap());
        assert_eq!(theme.font.size, 16.0);
        fs::write(&shared, "[colors\n").unwrap();
        assert!(load().is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_theme_is_the_default_preset() {
        let theme = Theme::default();
        assert_eq!(theme.colors.bg, Rgba::rgb(0xfb, 0xf7, 0xf0));
        assert_eq!(theme.colors.accent, Rgba::rgb(0xc2, 0x55, 0x2d));
        assert_eq!(theme.font.ui, "Figtree");
        assert_eq!(theme.font.size, 13.0);
        assert_eq!(Theme::from_toml("").unwrap(), theme);
        assert_eq!(Theme::preset("default"), Some(theme));
    }

    #[test]
    fn amoled_keeps_its_colors() {
        let theme = Theme::amoled();
        assert_eq!(theme.colors.bg, Rgba::rgb(0, 0, 0));
        assert_eq!(theme.colors.fg, Rgba::rgb(0x00, 0xaa, 0x00));
        assert_eq!(theme.colors.accent, Rgba::rgb(0x00, 0xff, 0x00));
        assert_eq!(theme.colors.border, Rgba::rgb(0x0f, 0x2a, 0x0f));
        // Tlumený text je světlejší kvůli kontrastu (UX-27), ostatní barvy zůstaly.
        assert_eq!(theme.colors.muted, Rgba::rgb(0x00, 0x8f, 0x00));
        assert!(contrast_ratio(theme.colors.muted, theme.colors.bg) >= MIN_CONTRAST);
        assert_eq!(theme.colors.warning, Rgba::rgb(0xf9, 0xe2, 0xaf));
        assert_eq!(theme.colors.error, Rgba::rgb(0xf3, 0x8b, 0xa8));
        assert_eq!(theme.colors.selection, Rgba::rgb(0x00, 0x33, 0x00));
        // Nové role AMOLED nemění vzhled: plochy a lišty jsou černé, nadpisy jako dřív.
        assert_eq!(theme.colors.bars, theme.colors.bg);
        assert_eq!(theme.colors.surface, theme.colors.bg);
        assert_eq!(theme.colors.heading, theme.colors.accent);
        assert_eq!(theme.colors.on_accent, theme.colors.bg);
        assert_eq!(theme.effects, Effects::default());
    }

    #[test]
    fn design_doc_example_parses() {
        let source = r##"
            preset = "default"

            [colors]
            bg        = "#FBF7F0"
            bars      = "#F3ECE0"
            surface   = "#FFFFFF"
            border    = "#E2D8C7"
            fg        = "#4A4038"
            heading   = "#2B2622"
            muted     = "#736959"
            accent    = "#C2552D"
            on_accent = "#FFF8F0"
            selection = "#F6E3D6"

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
            ui     = "Figtree"
            editor = "Figtree"
            size   = 13

            [effects]
            glow    = false
            breathe = false
            beam    = false
            stars   = false
        "##;
        assert_eq!(Theme::from_toml(source).unwrap(), Theme::default());
    }

    #[test]
    fn missing_values_fall_back_to_the_preset() {
        let theme = Theme::from_toml("preset = \"dark\"\n[colors]\nfg = \"#112233\"\n").unwrap();
        assert_eq!(theme.colors.fg, Rgba::rgb(0x11, 0x22, 0x33));
        assert_eq!(theme.colors.bg, Rgba::rgb(0x0b, 0x0f, 0x0e));
        assert_eq!(theme.font, FontSettings::default());
    }

    #[test]
    fn ufo_has_effects_and_others_do_not() {
        let ufo = Theme::from_toml("preset = \"ufo\"").unwrap();
        assert!(ufo.effects.glow && ufo.effects.beam && ufo.effects.stars && ufo.effects.breathe);
        assert!(ufo.effects.float);
        let off = Theme::from_toml("preset = \"ufo\"\n[effects]\nstars = false\n").unwrap();
        assert!(!off.effects.stars && off.effects.glow);
        for name in ["default", "dark", "ocean", "x", "amoled"] {
            assert_eq!(
                Theme::preset(name).unwrap().effects,
                Effects::default(),
                "{name}"
            );
        }
    }

    #[test]
    fn only_ufo_has_a_skin_and_the_file_can_switch_it_off() {
        let ufo = Theme::from_toml("preset = \"ufo\"").unwrap();
        assert_eq!(ufo.skin.icons, IconSet::Space);
        assert_eq!(ufo.skin.illustrations, Illustrations::Ufo);
        let plain =
            Theme::from_toml("preset = \"ufo\"\n[skin]\nillustrations = \"none\"\n").unwrap();
        assert_eq!(plain.skin.illustrations, Illustrations::None);
        assert_eq!(plain.skin.icons, IconSet::Space);
        let dark = Theme::from_toml("preset = \"dark\"\n[skin]\nicons = \"space\"\n").unwrap();
        assert_eq!(dark.skin.icons, IconSet::Space);
        for name in ["default", "dark", "ocean", "x", "amoled", "system"] {
            assert_eq!(Theme::preset(name).unwrap().skin, Skin::default(), "{name}");
        }
        assert!(Theme::from_toml("[skin]\nicons = \"neznámá\"\n").is_err());
        assert_eq!(
            Theme::default().blend(&ufo, 0.1).skin,
            ufo.skin,
            "skin se při prolnutí nemísí"
        );
    }

    #[test]
    fn system_preset_follows_the_system_appearance() {
        set_system_dark(true);
        let dark = Theme::from_toml("preset = \"system\"").unwrap();
        set_system_dark(false);
        let light = Theme::from_toml("preset = \"system\"").unwrap();
        assert_eq!(dark.colors, Theme::preset("dark").unwrap().colors);
        assert_eq!(light.colors, Theme::default().colors);
    }

    #[test]
    fn blending_mixes_colors_from_one_theme_to_the_other() {
        let from = Theme::amoled();
        let to = Theme::default();
        assert_eq!(from.blend(&to, 0.0).colors, from.colors);
        assert_eq!(from.blend(&to, 1.0).colors, to.colors);
        let half = from.blend(&to, 0.5).colors.bg;
        assert!(half.r > 0x70 && half.r < 0x80, "{half:?}");
        assert_eq!(from.blend(&to, 0.3).font, to.font);
    }

    #[test]
    fn empty_file_is_default_theme() {
        assert_eq!(Theme::from_toml("").unwrap(), Theme::default());
    }

    #[test]
    fn invalid_color_is_an_error() {
        let err = Theme::from_toml("[colors]\nfg = \"zelená\"\n").unwrap_err();
        assert!(
            matches!(err, ThemeError::Parse { line: Some(2), .. }),
            "{err}"
        );
    }

    #[test]
    fn a_broken_file_is_one_czech_sentence_with_the_line_and_details_below() {
        for (source, line) in [
            ("[colors\n", 1),
            ("preset = \"ufo\"\n\n[colors]\nfg = = 1\n", 4),
            ("preset = \"ufo\"\n[font]\nsize = \"velké\"\n", 3),
        ] {
            let error = Theme::from_toml(source).unwrap_err().to_string();
            let (sentence, details) = error.split_once('\n').unwrap();
            assert_eq!(
                sentence,
                format!("Motiv se nepodařilo načíst: chyba v theme.toml na řádku {line}.")
            );
            assert!(!details.trim().is_empty());
        }
    }

    #[test]
    fn missing_file_loads_default_only_via_load_or_default() {
        let path = std::env::temp_dir().join("samar-theme-test-does-not-exist.toml");
        assert!(matches!(Theme::load(&path), Err(ThemeError::Read { .. })));
        assert_eq!(Theme::load_or_default(&path).unwrap(), Theme::default());
    }
}
