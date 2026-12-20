//! Obrázky SVG z vaultu (`![[logo.svg]]`): bezpečné vykreslení do pixelů přes `resvg`.
//!
//! SVG je cizí obsah, proto se vykresluje bez přístupu ven:
//!
//! - skripty, animace ani odkazy `resvg` neprovádí (SVG je pro něj jen kresba);
//! - `<image>` smí jen vložená rastrová data (`data:image/png;base64,…`); odkaz na soubor nebo
//!   adresu (`file:`, `http:`, relativní cesta) se zahodí, takže SVG nic nenačte z disku ani sítě;
//! - písma jsou jen vestavěná (Liberation Sans), systémová ani webová se nenačítají;
//! - velikost souboru i výsledku je omezená (ochrana před zahlcením).

use std::fmt;
use std::sync::Arc;

use resvg::usvg::{ImageHrefResolver, ImageKind, Options, Tree};

use crate::mermaid::{FONT_FAMILY, fontdb, unpremultiply};

/// Největší soubor SVG, který se vykreslí (bajty).
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Nejdelší strana výsledku v pixelech.
const MAX_SIDE: f32 = 4096.0;

/// Vykreslený obrázek: přirozená velikost v bodech a nepředmultiplikované RGBA pixely
/// (`pixel_width` × `pixel_height`, podle `scale` větší než přirozená velikost).
#[derive(Debug, Clone, PartialEq)]
pub struct SvgImage {
    pub width: f32,
    pub height: f32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub rgba: Vec<u8>,
}

/// Chyba vykreslení SVG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgError(pub String);

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SvgError {}

/// Volby `usvg` bez přístupu k souborům a síti (viz popis modulu).
fn options() -> Options<'static> {
    Options {
        resources_dir: None,
        fontdb: fontdb(),
        font_family: FONT_FAMILY.to_owned(),
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|mime: &str, data: Arc<Vec<u8>>, _: &Options| match mime {
                "image/png" => Some(ImageKind::PNG(data)),
                "image/jpg" | "image/jpeg" => Some(ImageKind::JPEG(data)),
                "image/gif" => Some(ImageKind::GIF(data)),
                "image/webp" => Some(ImageKind::WEBP(data)),
                // Vnořené SVG ani neznámý typ se nevkládá.
                _ => None,
            }),
            resolve_string: Box::new(|_: &str, _: &Options| None),
        },
        ..Options::default()
    }
}

fn parse(data: &[u8]) -> Result<Tree, SvgError> {
    if data.len() > MAX_BYTES {
        return Err(SvgError("obrázek SVG je příliš velký".to_owned()));
    }
    Tree::from_data(data, &options()).map_err(|e| SvgError(format!("neplatné SVG: {e}")))
}

/// Přirozená velikost obrázku v bodech (podle `width`/`height`, jinak `viewBox`).
pub fn size(data: &[u8]) -> Result<(f32, f32), SvgError> {
    let tree = parse(data)?;
    Ok((tree.size().width(), tree.size().height()))
}

/// Vykreslí SVG do pixelů; `scale` je počet pixelů na bod (HiDPI, ostrost při zvětšení).
/// Nejdelší strana výsledku je nejvýš 4096 px.
pub fn rasterize(data: &[u8], scale: f32) -> Result<SvgImage, SvgError> {
    let tree = parse(data)?;
    let (width, height) = (tree.size().width(), tree.size().height());
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return Err(SvgError("SVG nemá rozměry".to_owned()));
    }
    let scale = scale.max(0.25).min(MAX_SIDE / width.max(height));
    let pixel_width = (width * scale).ceil().max(1.0) as u32;
    let pixel_height = (height * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixel_width, pixel_height)
        .ok_or_else(|| SvgError("neplatný rozměr obrázku".to_owned()))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(SvgImage {
        width,
        height,
        pixel_width,
        pixel_height,
        rgba: unpremultiply(pixmap.data()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
        <rect width="20" height="10" fill="#00ff00"/></svg>"##;

    fn pixel(image: &SvgImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * image.pixel_width + x) * 4) as usize;
        [
            image.rgba[i],
            image.rgba[i + 1],
            image.rgba[i + 2],
            image.rgba[i + 3],
        ]
    }

    #[test]
    fn renders_at_natural_size_times_scale() {
        let image = rasterize(SQUARE.as_bytes(), 2.0).unwrap();
        assert_eq!((image.width, image.height), (20.0, 10.0));
        assert_eq!((image.pixel_width, image.pixel_height), (40, 20));
        assert_eq!(pixel(&image, 5, 5), [0, 255, 0, 255]);
        assert_eq!(size(SQUARE.as_bytes()).unwrap(), (20.0, 10.0));
    }

    #[test]
    fn huge_drawings_are_capped_and_garbage_is_an_error() {
        let big = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="50000"/>"#;
        let image = rasterize(big.as_bytes(), 2.0).unwrap();
        assert_eq!((image.pixel_width, image.pixel_height), (4096, 2048));
        assert!(rasterize(b"neni svg", 1.0).is_err());
        assert!(rasterize(&vec![b' '; MAX_BYTES + 1], 1.0).is_err());
    }

    #[test]
    fn the_fixture_logo_renders() {
        let logo = include_bytes!("../../../fixtures/vault/Přílohy/samar.svg");
        let image = rasterize(logo, 1.0).unwrap();
        assert!(image.width > 0.0 && image.height > 0.0);
        assert!(
            image.rgba.chunks(4).any(|px| px[3] > 0),
            "logo není prázdné"
        );
    }

    #[test]
    fn external_files_and_addresses_are_never_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("tajne.png");
        image_png(&png);
        // Absolutní cesta, `file:` i adresa: nic z toho se nenačte, obrázek zůstane průhledný.
        for href in [
            png.to_string_lossy().into_owned(),
            format!("file://{}", png.to_string_lossy()),
            "https://example.com/a.png".to_owned(),
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="{href}"/></svg>"#
            );
            let image = rasterize(svg.as_bytes(), 1.0).unwrap();
            assert!(
                image.rgba.chunks(4).all(|px| px[3] == 0),
                "načetlo se {href}"
            );
        }
        // Vložená data (`data:`) se vykreslí.
        let data = std::fs::read(&png).unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="data:image/png;base64,{}"/></svg>"#,
            base64(&data)
        );
        let image = rasterize(svg.as_bytes(), 1.0).unwrap();
        assert!(image.rgba.chunks(4).any(|px| px[3] > 0));
    }

    /// Neprůhledné PNG 4×4 (červené), zapsané bez knihovny obrázků.
    fn image_png(path: &std::path::Path) {
        let mut pixmap = resvg::tiny_skia::Pixmap::new(4, 4).unwrap();
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        pixmap.save_png(path).unwrap();
    }

    fn base64(data: &[u8]) -> String {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(ABC[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
}
