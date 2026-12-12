//! Ikona okna: logo Samaru (kapka nad vlnkami, `assets/logo/`) jako PNG vložené do binárky.
//! PNG se generuje z SVG skriptem `assets/logo/export.sh`.

use iced::window::{self, Icon};

/// 64 px stačí pro panel i přepínač oken; větší ikony bere spouštěč z `hicolor`.
const PNG: &[u8] = include_bytes!("../../../assets/logo/png/samar-64.png");

/// RGBA pixely a rozměry ikony.
fn decode() -> Option<(Vec<u8>, u32, u32)> {
    let image = ::image::load_from_memory_with_format(PNG, ::image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Some((image.into_raw(), width, height))
}

pub fn window_icon() -> Option<Icon> {
    let (rgba, width, height) = decode()?;
    window::icon::from_rgba(rgba, width, height).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_valid_for_the_window_system() {
        assert!(window_icon().is_some());
    }

    #[test]
    fn icon_is_the_logo_on_a_transparent_background() {
        let (rgba, width, height) = decode().expect("PNG ikony");
        assert_eq!((width, height), (64, 64));
        // Roh je průhledný, uprostřed kapky je neprůhledná modrá.
        assert_eq!(rgba[3], 0);
        let center = ((32 * width + 32) * 4) as usize;
        let [r, g, b, a] = [0, 1, 2, 3].map(|i| rgba[center + i]);
        assert_eq!(a, 255);
        assert!(b > r && b > g, "střed kapky má být modrý: {r} {g} {b}");
    }
}
