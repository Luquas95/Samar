//! Obrázky z vaultu a diagramy pro PDF: SVG a diagramy jako křivky (`vector`), když to jejich
//! obsah dovolí, jinak jako rastr.

use krilla::Document;
use krilla::geom::Size;
use krilla::image::Image;
use krilla::page::PageSettings;

use super::flow::{PAGE_HEIGHT, PAGE_WIDTH, TEXT_HEIGHT, TEXT_WIDTH};
use super::vector::Drawing;
use crate::export::{self, paper_theme};
use crate::{mermaid, svg};

/// Hustota, ve které se vykreslí SVG a diagramy, které nejdou převést na křivky (bodů na palec vůči velikosti na stránce).
const DPI: f32 = 300.0;
/// Nejvíc pixelů obrázku; větší by při dekódování zabral přes 400 MB paměti.
const MAX_PIXELS: u64 = 100_000_000;
/// 1 px CSS (šířka z `![[obr.png|300]]`, rozměr SVG a diagramu) v bodech.
const PX: f32 = 0.75;

/// Obsah obrázku.
#[derive(Debug)]
pub(super) enum Art {
    Raster(Image),
    Vector(Drawing),
}

/// Obrázek s velikostí na stránce v bodech.
#[derive(Debug)]
pub(super) struct Picture {
    pub(super) art: Art,
    /// Otočení z fotoaparátu (EXIF 1–8), 1 = beze změny.
    pub(super) turn: u8,
    pub(super) width: f32,
    pub(super) height: f32,
    /// Popis pro čtečky.
    pub(super) alt: String,
}

/// Zmenší rozměr, aby se vešel na stránku; poměr stran zůstane.
fn fit(width: f32, height: f32) -> Option<(f32, f32)> {
    let valid = width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0;
    let scale = (TEXT_WIDTH / width).min(TEXT_HEIGHT / height).min(1.0);
    valid.then(|| ((width * scale).max(0.1), (height * scale).max(0.1)))
}

/// Obrázek z vaultu; `width` je šířka v pixelech z popisku. `None`, když se nedá načíst.
pub(super) fn from_vault(source: export::Image, width: Option<u32>, alt: &str) -> Option<Picture> {
    let wanted = width.map(|width| width as f32 * PX);
    let is_svg = source.extension == "svg";
    let (art, turn, natural) = if is_svg {
        let tree = svg::parse(&source.bytes).ok()?;
        let (w, h) = (tree.size().width(), tree.size().height());
        let (shown, _) = fit(wanted.unwrap_or(w * PX), h / w * wanted.unwrap_or(w * PX))?;
        let art = match Drawing::new(&tree) {
            Some(drawing) => Art::Vector(drawing),
            None => {
                let raster = svg::rasterize_tree(&tree, shown / 72.0 * DPI / w).ok()?;
                let (width, height) = (raster.pixel_width, raster.pixel_height);
                Art::Raster(Image::from_rgba8(raster.rgba, width, height))
            }
        };
        (art, 1, (w * PX, h * PX))
    } else {
        let (image, turn) = raster(source.bytes)?;
        let (w, h) = image.size();
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return None;
        }
        // Přirozená velikost je 72 pixelů na palec.
        let size = if turn >= 5 { (h, w) } else { (w, h) };
        (Art::Raster(image), turn, (size.0 as f32, size.1 as f32))
    };
    let wanted = wanted.unwrap_or(natural.0);
    let (width, height) = fit(wanted, natural.1 / natural.0 * wanted)?;
    Some(Picture {
        art,
        turn,
        width,
        height,
        alt: alt.to_owned(),
    })
}

/// Rastrový obrázek podle obsahu, ne podle přípony (ta u stažených souborů často nesedí).
fn raster(bytes: Vec<u8>) -> Option<(Image, u8)> {
    let turn = if bytes.starts_with(&[0xff, 0xd8]) {
        exif_turn(&bytes).unwrap_or(1)
    } else {
        1
    };
    let image = if bytes.starts_with(&[0xff, 0xd8]) {
        Image::from_jpeg(bytes.into(), false)
    } else if bytes.starts_with(b"GIF8") {
        Image::from_gif(bytes.into(), false)
    } else if bytes.starts_with(b"RIFF") {
        Image::from_webp(bytes.into(), false)
    } else {
        Image::from_png(bytes.into(), false)
    };
    Some((image.ok()?, turn))
}

/// Otočení fotky z EXIF (značka 0x0112 v prvním adresáři); `None`, když v JPEG není.
fn exif_turn(jpeg: &[u8]) -> Option<u8> {
    let mut at = 2;
    let tiff = loop {
        let header = jpeg.get(at..at + 4)?;
        let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
        // Za začátkem obrazových dat (SOS) už metadata nejsou.
        if header[0] != 0xff || header[1] == 0xda || length < 2 {
            return None;
        }
        let body = jpeg.get(at + 4..at + 2 + length)?;
        if header[1] == 0xe1
            && let Some(tiff) = body.strip_prefix(b"Exif\0\0")
        {
            break tiff;
        }
        at += 2 + length;
    };
    let little = tiff.starts_with(b"II");
    let short = |at: usize| {
        let bytes = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let long = |at: usize| {
        let (a, b) = (u32::from(short(at)?), u32::from(short(at + 2)?));
        usize::try_from(if little { b << 16 | a } else { a << 16 | b }).ok()
    };
    let directory = long(4)?;
    let entries = usize::from(short(directory)?);
    let turn = (0..entries)
        .map(|index| directory + 2 + index * 12)
        .take_while(|entry| *entry < tiff.len())
        .find(|entry| short(*entry) == Some(0x0112))
        .and_then(|entry| short(entry + 8))?;
    u8::try_from(turn)
        .ok()
        .filter(|turn| (1..=8).contains(turn))
}

/// Diagram mermaid; `None`, když se nepodařil (v PDF zůstane zdroj).
pub(super) fn diagram(source: &str) -> Option<Picture> {
    let theme = paper_theme();
    let diagram = mermaid::render_svg(source, &theme).ok()?;
    let (width, height) = fit(diagram.width * PX, diagram.height * PX)?;
    let tree = mermaid::tree(&diagram.svg).ok()?;
    let art = match Drawing::new(&tree) {
        Some(drawing) => Art::Vector(drawing),
        None => {
            let scale = width / 72.0 * DPI / diagram.width;
            let png = mermaid::render_png(source, &theme, scale).ok()?;
            Art::Raster(Image::from_png(png.into(), false).ok()?)
        }
    };
    Some(Picture {
        art,
        turn: 1,
        width,
        height,
        alt: "Diagram".to_owned(),
    })
}

impl Picture {
    /// Dá se obrázek celý dekódovat? `krilla` čte při vložení jen hlavičku a poškozená data
    /// ohlásí až při dokončení PDF, kde by shodila celý export. Křivky se nedekódují.
    pub(super) fn is_readable(&self) -> bool {
        let Art::Raster(image) = &self.art else {
            return true;
        };
        let mut document = Document::new();
        let settings = PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT);
        let (Some(settings), Some(size)) = (settings, Size::from_wh(1.0, 1.0)) else {
            return false;
        };
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        surface.draw_image(image.clone(), size);
        surface.finish();
        page.finish();
        document.finish().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hlavička JPEG s EXIF, kde je otočení `turn`.
    fn jpeg(turn: u8, little: bool) -> Vec<u8> {
        let mut tiff: Vec<u8> = if little {
            b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec()
        } else {
            b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec()
        };
        tiff.extend(if little {
            [turn, 0, 0, 0]
        } else {
            [0, turn, 0, 0]
        });
        let mut out = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xe1, 0];
        out.push(u8::try_from(tiff.len() + 8).expect("délka"));
        out.extend(b"Exif\0\0");
        out.extend(tiff);
        out
    }

    #[test]
    fn photo_orientation_is_read_from_exif() {
        assert_eq!(exif_turn(&jpeg(6, true)), Some(6));
        assert_eq!(exif_turn(&jpeg(8, false)), Some(8));
        assert_eq!(exif_turn(&jpeg(9, false)), None, "neplatná hodnota");
        for length in 0..jpeg(6, true).len() - 3 {
            assert_eq!(exif_turn(&jpeg(6, true)[..length]), None, "{length}");
        }
    }

    #[test]
    fn size_is_limited_by_the_page_and_keeps_the_ratio() {
        assert_eq!(fit(100.0, 50.0), Some((100.0, 50.0)));
        assert_eq!(fit(TEXT_WIDTH * 2.0, 100.0), Some((TEXT_WIDTH, 50.0)));
        let (width, height) = fit(100.0, TEXT_HEIGHT * 10.0).expect("rozměr");
        assert!((width - 10.0).abs() < 0.01 && (height - TEXT_HEIGHT).abs() < 0.01);
        assert_eq!(fit(0.0, 1.0), None);
        assert_eq!(fit(f32::NAN, 1.0), None);
    }
}
