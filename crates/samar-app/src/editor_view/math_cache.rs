//! Obrázky vzorců pro kreslení: vzorec se vysází jednou a obrázek se drží v cache, aby se textura
//! nenahrávala při každém překreslení.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::Color;
use iced::widget::image::Handle;
use samar_render::math::{MathStyle, render_math};

/// Kolikrát jemněji než na obrazovce se vzorec vykresluje (ostrost na HiDPI).
const SCALE: f32 = 2.0;
/// Nejvíc obrázků v cache; při přetečení se vyprázdní.
const LIMIT: usize = 256;

type Key = (String, bool, u32, [u8; 3]);

fn rgb(color: Color) -> [u8; 3] {
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

/// Obrázek vzorce, nebo `None`, když se vzorec nedá vysázet.
pub(super) fn math_handle(latex: &str, display: bool, size: f32, color: Color) -> Option<Handle> {
    static CACHE: OnceLock<Mutex<HashMap<Key, Option<Handle>>>> = OnceLock::new();
    let color = rgb(color);
    let key = (latex.to_owned(), display, size.to_bits(), color);
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(known) = cache.lock().ok().and_then(|cache| cache.get(&key).cloned()) {
        return known;
    }
    let style = MathStyle {
        display,
        size,
        color,
    };
    let handle = render_math(latex, style, SCALE)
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
