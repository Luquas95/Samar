//! Obrázky diagramů mermaid pro kreslení: diagram se vykreslí jednou v barvách tématu a obrázek
//! se drží v cache, aby se textura nenahrávala při každém překreslení.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::Color;
use iced::widget::image::Handle;
use samar_render::mermaid::{self, Theme};

use super::syntax::diagram_theme;
use super::widget::Colors;

/// Kolikrát jemněji než na obrazovce se diagram vykresluje (ostrost na HiDPI).
const SCALE: f32 = 2.0;
/// Nejvíc obrázků v cache; při přetečení se vyprázdní.
const LIMIT: usize = 64;

type Key = (String, u32, u32, Vec<u8>);

fn rgb(color: Color) -> [u8; 3] {
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

/// Téma diagramu z barev editoru: čáry a text v barvě textu, popisky tlumeně, zvýraznění barvou
/// úkolů a pozadí pod popisky hran jako pozadí editoru.
pub(crate) fn theme_of(colors: &Colors, font: f32) -> Theme {
    let text = rgb(colors.text);
    let background = rgb(colors.background);
    Theme {
        text,
        muted: rgb(colors.muted),
        line: text,
        node_fill: background,
        node_stroke: text,
        accent: rgb(colors.task),
        cluster_stroke: rgb(colors.muted),
        background,
        ..diagram_theme(font)
    }
}

/// Obrázek diagramu pro zobrazení na šířku `width` bodů, nebo `None`, když se nedá vykreslit.
pub(super) fn diagram_handle(
    source: &str,
    font: f32,
    width: f32,
    colors: &Colors,
) -> Option<Handle> {
    static CACHE: OnceLock<Mutex<HashMap<Key, Option<Handle>>>> = OnceLock::new();
    let theme = theme_of(colors, font);
    let mut palette: Vec<u8> = [theme.text, theme.muted, theme.accent, theme.background]
        .into_iter()
        .flatten()
        .collect();
    palette.extend(theme.palette.iter().flatten());
    let key = (
        source.to_owned(),
        font.to_bits(),
        width.round().max(1.0) as u32,
        palette,
    );
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(known) = cache.lock().ok().and_then(|cache| cache.get(&key).cloned()) {
        return known;
    }
    // Diagram zmenšený do šířky okna se vykreslí v odpovídajícím měřítku, aby zůstal ostrý.
    let natural = mermaid::measure(source, &theme).map_or(width, |(w, _)| w);
    let scale = SCALE * (width / natural.max(1.0)).min(1.0);
    let handle = mermaid::render_image(source, &theme, scale)
        .ok()
        .map(|image| Handle::from_rgba(image.width, image.height, image.rgba));
    if let Ok(mut cache) = cache.lock() {
        if cache.len() >= LIMIT {
            cache.clear();
        }
        cache.insert(key, handle.clone());
    }
    handle
}
