//! Písma vzorců: písma KaTeXu a záložní New Computer Modern pro znaky, které v nich nejsou.
//!
//! Písmena s diakritikou RaTeX rozkládá na písmeno a akcent (z `ď` a `ť` by byl háček nad
//! písmenem) a mimo písma KaTeXu nerozlišuje tučný řez a kurzívu. Takové znaky proto
//! [`encode`] ještě před rozborem převede do soukromé roviny Unicode i s řezem: RaTeX je bere
//! jako neznámé znaky, změří je podle záložního písma a při kreslení se převedou zpět.

use std::borrow::Cow;

use ratex_font::{Mode, font_and_metric_for_mathematical_alphanumeric, get_symbol};
use ratex_layout::FallbackGlyphMetrics;
use ratex_parser::unicode_sup_sub::unicode_sub_sup;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use unicode_normalization::char::decompose_canonical;

/// Matematický řez; jako jediný základní řez New Computer Modern není pod GPL. Nemá azbuku,
/// tu doplní ostatní řezy.
pub(crate) static REGULAR: &[u8] = include_bytes!("../../assets/fonts/NewCMMath-Book.otf");
static BOLD: &[u8] = include_bytes!("../../assets/fonts/NewCM10-Bold.otf");
static ITALIC: &[u8] = include_bytes!("../../assets/fonts/NewCM10-Italic.otf");

/// Písma KaTeXu, ve kterých se hledá znak, který není v písmu určeném sazbou.
const KATEX: [&str; 4] = [
    "Main-Regular",
    "Math-Italic",
    "AMS-Regular",
    "Size1-Regular",
];

/// Začátek soukromé roviny, kam se kódují znaky záložního písma.
const PRIVATE: u32 = 0xF_0000;
/// Kolik kódů má v soukromé rovině jeden řez.
const FACE_SPAN: u32 = 0x4000;

/// Řez záložního písma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Face {
    Regular,
    Bold,
    Italic,
}

const FACES: [Face; 3] = [Face::Regular, Face::Bold, Face::Italic];

impl Face {
    fn data(self) -> &'static [u8] {
        match self {
            Self::Regular => REGULAR,
            Self::Bold => BOLD,
            Self::Italic => ITALIC,
        }
    }
}

/// Glyf v konkrétním písmu.
pub(super) struct Glyph {
    pub(super) data: &'static [u8],
    pub(super) id: GlyphId,
    font: FontRef<'static>,
}

impl Glyph {
    fn new(data: &'static [u8], ch: char) -> Option<Self> {
        let font = FontRef::new(data).ok()?;
        let id = font.charmap().map(ch).filter(|id| id.to_u32() != 0)?;
        Some(Self { data, id, font })
    }

    /// Míry glyfu v em.
    pub(super) fn metrics(&self) -> FallbackGlyphMetrics {
        let metrics = self
            .font
            .glyph_metrics(Size::new(1.0), LocationRef::default());
        let bounds = metrics.bounds(self.id).unwrap_or_default();
        FallbackGlyphMetrics {
            width: metrics.advance_width(self.id).unwrap_or(0.5).into(),
            height: bounds.y_max.max(0.0).into(),
            depth: (-bounds.y_min).max(0.0).into(),
        }
    }

    /// Obkreslí glyf o velikosti 1 em; `false`, když v písmu obrys chybí.
    pub(super) fn outline(&self, pen: &mut impl OutlinePen) -> bool {
        let settings = DrawSettings::unhinted(Size::new(1.0), LocationRef::default());
        self.font
            .outline_glyphs()
            .get(self.id)
            .is_some_and(|glyph| glyph.draw(settings, pen).is_ok())
    }
}

fn katex(font: &str, ch: char) -> Option<Glyph> {
    match ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{font}.ttf"))? {
        Cow::Borrowed(data) => Glyph::new(data, ch),
        Cow::Owned(_) => None,
    }
}

/// Glyf znaku v záložním písmu; řez podle [`encode`], a když v něm znak není, kterýkoli jiný.
pub(super) fn fallback(ch: char) -> Option<Glyph> {
    let (face, ch) = decode(ch).unwrap_or((Face::Regular, ch));
    std::iter::once(face)
        .chain(FACES)
        .find_map(|face| Glyph::new(face.data(), ch))
}

/// Glyf, kterým se nakreslí znak vysázený písmem KaTeXu `font`.
pub(super) fn find(font: &str, ch: char) -> Option<Glyph> {
    if decode(ch).is_some() {
        return fallback(ch);
    }
    // Matematickou abecedu (U+1D400…) mají písma KaTeXu pod obyčejnými písmeny.
    let alphanumeric = || {
        let (font, base) = font_and_metric_for_mathematical_alphanumeric(ch.into())?;
        katex(font.as_str(), char::from_u32(base)?)
    };
    katex(font, ch)
        .or_else(alphanumeric)
        .or_else(|| KATEX.iter().find_map(|font| katex(font, ch)))
        .or_else(|| fallback(ch))
}

/// Převede do soukromé roviny znak, který má nakreslit záložní písmo v řezu `face`; ostatní
/// znaky vrací beze změny.
pub(super) fn encode(ch: char, face: Face) -> char {
    if ch.is_ascii() || u32::from(ch) >= FACE_SPAN {
        return ch;
    }
    let mut parts = 0;
    decompose_canonical(ch, |_| parts += 1);
    let accented = ch.is_alphabetic() && parts > 1;
    // Horní a dolní indexy (`²`) a znaky, které RaTeX zná, mají v sazbě vlastní význam.
    let foreign = || {
        !ch.is_whitespace()
            && unicode_sub_sup(ch).is_none()
            && [Mode::Math, Mode::Text]
                .iter()
                .all(|mode| get_symbol(ch.encode_utf8(&mut [0; 4]), *mode).is_none())
    };
    let wanted = accented || (face != Face::Regular && foreign());
    if !wanted || fallback(ch).is_none() {
        return ch;
    }
    char::from_u32(PRIVATE + face as u32 * FACE_SPAN + u32::from(ch)).unwrap_or(ch)
}

/// Řez a znak zakódovaný funkcí [`encode`].
fn decode(ch: char) -> Option<(Face, char)> {
    let code = u32::from(ch).checked_sub(PRIVATE)?;
    let face = *FACES.get(usize::try_from(code / FACE_SPAN).ok()?)?;
    Some((face, char::from_u32(code % FACE_SPAN)?))
}

/// Je znak v rovině, kterou obsazuje [`encode`]?
pub(super) fn is_private(ch: char) -> bool {
    u32::from(ch) >= PRIVATE
}

/// Znak, jak ho napsal uživatel.
pub(super) fn original(ch: char) -> char {
    decode(ch).map_or(ch, |(_, ch)| ch)
}

/// Text (hlášení chyby) se znaky, jak je napsal uživatel.
pub(super) fn readable(text: &str) -> String {
    text.chars().map(original).collect()
}
