//! Nativní renderer mermaid (ADR 0007, 0034): vlastní parser a layout v Rustu, výstup je SVG,
//! který se podle potřeby vykreslí do obrázku (`resvg`). Žádný prohlížeč ani JavaScript.
//!
//! Podporované typy: `flowchart`/`graph`, `sequenceDiagram`, `classDiagram`, `erDiagram`,
//! `C4Context`/`C4Container`/`C4Component`, `architecture-beta`, `stateDiagram`, `pie`, `gantt`,
//! `timeline` a `mindmap`.
//! Ostatní typy vrací [`MermaidError::Unsupported`] a editor je ukáže jako zdroj.

mod architecture;
mod c4;
mod class;
mod edges;
mod er;
mod flowchart;
mod gantt;
mod layout;
mod mindmap;
mod pie;
mod sequence;
mod source;
mod state;
mod svg;
mod text;
mod timeline;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, OnceLock};

pub use svg::{Anchor, PathCmd, Prim, Pt, Rgb, Scene, Style};

/// Barvy a písmo diagramů; bere se z tématu aplikace (AMOLED: černé pozadí, zelená).
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Běžný text.
    pub text: Rgb,
    /// Méně důležitý text (popisky vztahů, poznámky).
    pub muted: Rgb,
    /// Čáry a šipky.
    pub line: Rgb,
    /// Výplň uzlů (na AMOLEDu černá).
    pub node_fill: Rgb,
    /// Obrys uzlů.
    pub node_stroke: Rgb,
    /// Zvýraznění (aktivní prvky, hlavičky).
    pub accent: Rgb,
    /// Obrys skupin a hranic.
    pub cluster_stroke: Rgb,
    /// Pozadí pod popisky hran; stejné jako pozadí editoru.
    pub background: Rgb,
    /// Barvy řad (výseče koláče, hranice C4…).
    pub palette: Vec<Rgb>,
    /// Velikost písma v bodech.
    pub font_size: f32,
}

impl Theme {
    /// Výchozí AMOLED téma (interní dokument Design).
    pub fn amoled() -> Self {
        Self {
            text: [0, 170, 0],
            muted: [0, 119, 0],
            line: [0, 170, 0],
            node_fill: [0, 0, 0],
            node_stroke: [0, 170, 0],
            accent: [0, 255, 0],
            cluster_stroke: [0, 119, 0],
            background: [0, 0, 0],
            palette: vec![
                [0, 170, 0],
                [249, 226, 175],
                [137, 180, 250],
                [243, 139, 168],
                [203, 166, 247],
                [250, 179, 135],
                [148, 226, 213],
                [245, 194, 231],
            ],
            font_size: 14.0,
        }
    }

    /// Barva řady podle pořadí.
    pub(crate) fn series(&self, i: usize) -> Rgb {
        self.palette
            .get(i % self.palette.len().max(1))
            .copied()
            .unwrap_or(self.accent)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::amoled()
    }
}

/// Proč se diagram nedal vykreslit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MermaidError {
    /// Typ diagramu se zatím nepodporuje.
    Unsupported(String),
    /// Chyba v syntaxi nebo prázdný diagram.
    Syntax(String),
    /// Chyba při převodu SVG na obrázek.
    Raster(String),
}

impl fmt::Display for MermaidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(kind) => write!(f, "nepodporovaný typ diagramu: {kind}"),
            Self::Syntax(msg) => write!(f, "chyba v diagramu: {msg}"),
            Self::Raster(msg) => write!(f, "vykreslení selhalo: {msg}"),
        }
    }
}

impl std::error::Error for MermaidError {}

/// Typ diagramu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Flowchart,
    Sequence,
    Class,
    Er,
    C4,
    Architecture,
    State,
    Pie,
    Gantt,
    Timeline,
    Mindmap,
}

/// Hotový diagram jako SVG.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagram {
    /// Diagram jako SVG (export).
    pub svg: String,
    pub width: f32,
    pub height: f32,
    /// Prvky diagramu; z nich kreslí editor (Iced canvas).
    pub scene: Scene,
}

/// Vykreslený diagram: nepředmultiplikované RGBA pixely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Největší zdroj diagramu (bajty) a počet jeho řádků; větší se nevykreslí (ochrana před zahlcením).
const MAX_SOURCE_BYTES: usize = 200_000;
const MAX_LINES: usize = 2_000;
/// Nejhlubší vnoření podgrafů, složených stavů a skupin.
pub(crate) const MAX_NESTING: usize = 16;

/// Výška řádku textu jako násobek velikosti písma.
pub const LINE_FACTOR: f32 = text::LINE_FACTOR;

/// Okraj kolem diagramu v bodech.
pub(crate) const MARGIN: f32 = 12.0;

/// Typ diagramu podle prvního řádku (po odstranění konfigurace a komentářů).
pub fn kind(source: &str) -> Option<Kind> {
    let parsed = source::Source::parse(source);
    kind_of(parsed.lines.first()?)
}

fn kind_of(first: &str) -> Option<Kind> {
    let word = first
        .split(|c: char| c.is_whitespace() || c == ';')
        .next()
        .unwrap_or("");
    Some(match word {
        "flowchart" | "flowchart-elk" | "graph" => Kind::Flowchart,
        "sequenceDiagram" => Kind::Sequence,
        "classDiagram" | "classDiagram-v2" => Kind::Class,
        "erDiagram" => Kind::Er,
        "C4Context" | "C4Container" | "C4Component" | "C4Dynamic" | "C4Deployment" => Kind::C4,
        "architecture-beta" | "architecture" => Kind::Architecture,
        "stateDiagram" | "stateDiagram-v2" => Kind::State,
        "pie" => Kind::Pie,
        "gantt" => Kind::Gantt,
        "timeline" => Kind::Timeline,
        "mindmap" => Kind::Mindmap,
        _ => return None,
    })
}

/// Zda se typ diagramu umí vykreslit nativně.
pub fn is_supported(source: &str) -> bool {
    kind(source).is_some()
}

/// Vykreslí diagram do SVG.
pub fn render_svg(source: &str, theme: &Theme) -> Result<Diagram, MermaidError> {
    let parsed = source::Source::parse(source);
    if source.len() > MAX_SOURCE_BYTES || parsed.lines.len() > MAX_LINES {
        return Err(MermaidError::Syntax("diagram je příliš velký".to_owned()));
    }
    let first = parsed
        .lines
        .first()
        .ok_or_else(|| MermaidError::Syntax("prázdný diagram".to_owned()))?;
    let kind = kind_of(first).ok_or_else(|| {
        MermaidError::Unsupported(first.split_whitespace().next().unwrap_or("").to_owned())
    })?;
    let theme = parsed.themed(theme);
    match kind {
        Kind::Flowchart => flowchart::render(&parsed, &theme),
        Kind::Sequence => sequence::render(&parsed, &theme),
        Kind::Class => class::render(&parsed, &theme),
        Kind::Er => er::render(&parsed, &theme),
        Kind::C4 => c4::render(&parsed, &theme),
        Kind::Architecture => architecture::render(&parsed, &theme),
        Kind::State => state::render(&parsed, &theme),
        Kind::Pie => pie::render(&parsed, &theme),
        Kind::Gantt => gantt::render(&parsed, &theme),
        Kind::Timeline => timeline::render(&parsed, &theme),
        Kind::Mindmap => mindmap::render(&parsed, &theme),
    }
}

/// Rozměr diagramu v bodech (šířka, výška); výsledek se pamatuje, protože výšku bloku potřebuje
/// sazba editoru při každém přepočtu.
pub fn measure(source: &str, theme: &Theme) -> Option<(f32, f32)> {
    type Key = (String, Vec<u8>);
    type Cache = Mutex<HashMap<Key, Option<(f32, f32)>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = (source.to_owned(), theme_key(theme));
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(known) = cache.lock().ok().and_then(|c| c.get(&key).copied()) {
        return known;
    }
    let size = render_svg(source, theme)
        .ok()
        .map(|diagram| (diagram.width, diagram.height));
    if let Ok(mut cache) = cache.lock() {
        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert(key, size);
    }
    size
}

fn theme_key(theme: &Theme) -> Vec<u8> {
    let mut key = Vec::new();
    for c in [
        theme.text,
        theme.muted,
        theme.line,
        theme.node_fill,
        theme.node_stroke,
        theme.accent,
        theme.cluster_stroke,
        theme.background,
    ] {
        key.extend(c);
    }
    key.extend(theme.font_size.to_bits().to_le_bytes());
    key.extend(theme.palette.iter().flatten());
    key
}

/// Písma pro `resvg`: jen vestavěné Liberation Sans, žádné systémové (stejné všude, rychlé).
/// Načtou se, až je první text potřebuje, a pak se sdílí.
pub(crate) fn fonts() -> &'static resvg::usvg::FontdbResolver {
    static FONTS: OnceLock<resvg::usvg::FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(|| {
        resvg::usvg::FontdbResolver::new(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_font_data(text::REGULAR_BYTES.to_vec());
            db.load_font_data(text::BOLD_BYTES.to_vec());
            db.set_sans_serif_family(text::FAMILY);
            db.set_serif_family(text::FAMILY);
            db
        })
    })
}

/// Rodina vestavěného písma (pro SVG z vaultu).
pub(crate) const FONT_FAMILY: &str = text::FAMILY;

/// Strom `usvg` z [`Diagram::svg`] s vestavěnými písmy.
pub(crate) fn tree(svg: &str) -> Result<resvg::usvg::Tree, MermaidError> {
    let options = resvg::usvg::Options {
        font_family: text::FAMILY.to_owned(),
        ..resvg::usvg::Options::default()
    };
    let resolvers = resvg::usvg::Resolvers {
        font: fonts(),
        ..resvg::usvg::Resolvers::default()
    };
    resvg::usvg::Tree::from_str(svg, &options, &resolvers)
        .map_err(|e| MermaidError::Raster(e.to_string()))
}

fn pixmap(svg: &str, scale: f32) -> Result<resvg::tiny_skia::Pixmap, MermaidError> {
    let tree = tree(svg)?;
    let scale = scale.max(0.25);
    let size = tree.size();
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| MermaidError::Raster("neplatný rozměr obrázku".to_owned()))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

/// Vykreslí diagram do obrázku. `scale` je počet pixelů na bod (HiDPI).
pub fn render_image(source: &str, theme: &Theme, scale: f32) -> Result<DiagramImage, MermaidError> {
    let diagram = render_svg(source, theme)?;
    let pixmap = pixmap(&diagram.svg, scale)?;
    Ok(DiagramImage {
        width: pixmap.width(),
        height: pixmap.height(),
        rgba: unpremultiply(pixmap.data()),
    })
}

/// Vykreslí diagram do PNG (export).
pub fn render_png(source: &str, theme: &Theme, scale: f32) -> Result<Vec<u8>, MermaidError> {
    let diagram = render_svg(source, theme)?;
    pixmap(&diagram.svg, scale)?
        .encode_png()
        .map_err(|e| MermaidError::Raster(e.to_string()))
}

/// Předmultiplikované RGBA z `tiny-skia` na obyčejné.
pub(crate) fn unpremultiply(data: &[u8]) -> Vec<u8> {
    data.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|px| {
            let a = u16::from(px[3]);
            if a == 0 || a == 255 {
                [px[0], px[1], px[2], px[3]]
            } else {
                let un = |c: u8| ((u16::from(c) * 255 + a / 2) / a).min(255) as u8;
                [un(px[0]), un(px[1]), un(px[2]), px[3]]
            }
        })
        .collect()
}

/// Regulární výraz ze vzoru známého při překladu. Neplatný vzor (chyba v kódu, hlídají ji testy
/// parserů) nic nenajde a nic nenahradí, místo aby aplikace spadla.
#[derive(Debug)]
pub(crate) struct Pattern(Option<regex::Regex>);

impl Pattern {
    pub(crate) fn new(pattern: &str) -> Self {
        Self(regex::Regex::new(pattern).ok())
    }

    pub(crate) fn captures<'t>(&self, text: &'t str) -> Option<regex::Captures<'t>> {
        self.0.as_ref()?.captures(text)
    }

    pub(crate) fn replace_all<'t>(&self, text: &'t str, with: &str) -> Cow<'t, str> {
        match &self.0 {
            Some(re) => re.replace_all(text, with),
            None => Cow::Borrowed(text),
        }
    }
}

/// Dokončení SVG z plátna: rozměr podle ohraničení obsahu plus okraj.
pub(crate) fn finish(canvas: svg::Canvas, min: Pt, max: Pt) -> Diagram {
    let width = (max.x - min.x + 2.0 * MARGIN).max(1.0);
    let height = (max.y - min.y + 2.0 * MARGIN).max(1.0);
    let scene = canvas.finish(width, height, MARGIN - min.x, MARGIN - min.y);
    Diagram {
        svg: scene.to_svg(),
        width,
        height,
        scene,
    }
}

#[cfg(test)]
mod tests;
