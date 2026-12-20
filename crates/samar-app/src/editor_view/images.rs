//! Obrázky v Live Preview: dohledání souboru, zjištění rozměrů z hlavičky a velikost na obrazovce.
//!
//! Rastrový obrázek se nedekóduje při sazbě: stačí rozměry z hlavičky souboru (`image_dimensions`),
//! pixely načte renderer líně podle [`Handle`] a drží je ve vlastní cache. SVG se vykreslí do pixelů
//! hned (`samar_render::svg`), výsledek drží cache načtených obrázků.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::Size;
use iced::widget::image::Handle;
use samar_md::ImageEmbed;

/// Chybějící obrázek se hledá znovu nejdřív po této době (soubor mohl mezitím přibýt).
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// Nejvyšší výška obrázku jako část výšky editoru, aby se vešel celý na obrazovku.
const MAX_HEIGHT_FACTOR: f32 = 0.8;
/// Mezera pod obrázkem v bodech.
pub(super) const GAP: f32 = 6.0;

/// Načtený obrázek: uchycení pro renderer a rozměry v pixelech.
#[derive(Debug, Clone)]
pub struct LoadedImage {
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
}

struct Cached {
    image: Option<LoadedImage>,
    at: Instant,
}

type Resolver = Box<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

struct Inner {
    resolve: Resolver,
    cache: Mutex<HashMap<String, Cached>>,
}

/// Hledá a drží obrázky poznámek. Sdílí se mezi editory (klonování je levné).
#[derive(Clone)]
pub struct ImageLoader {
    inner: Arc<Inner>,
}

impl fmt::Debug for ImageLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageLoader").finish_non_exhaustive()
    }
}

impl ImageLoader {
    /// `resolve` převede cíl z poznámky na soubor (viz `Vault::find_file`).
    pub fn new(resolve: impl Fn(&str) -> Option<PathBuf> + Send + Sync + 'static) -> Self {
        Self {
            inner: Arc::new(Inner {
                resolve: Box::new(resolve),
                cache: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Obrázek pro cíl, nebo `None`, když soubor chybí nebo není čitelný obrázek.
    pub fn get(&self, target: &str) -> Option<LoadedImage> {
        // Obrázek z internetu drží vlastní cache (`remote`); dokud se stahuje, nic se nepamatuje.
        if super::remote::is_remote(target) {
            let path = super::remote::fetch(target)?;
            let (width, height) = ::image::image_dimensions(&path).ok()?;
            return (width > 0 && height > 0).then(|| LoadedImage {
                handle: Handle::from_path(path),
                width,
                height,
            });
        }
        let mut cache = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(cached) = cache.get(target)
            && (cached.image.is_some() || cached.at.elapsed() < RETRY_AFTER)
        {
            return cached.image.clone();
        }
        let image = (self.inner.resolve)(target).and_then(load);
        cache.insert(
            target.to_owned(),
            Cached {
                image: image.clone(),
                at: Instant::now(),
            },
        );
        image
    }
}

/// Pixely na bod u SVG: ostré i na HiDPI a po zvětšení textu.
const SVG_SCALE: f32 = 2.0;

/// Načte obrázek ze souboru. Rastr jen podle hlavičky (pixely načte renderer líně), SVG se hned
/// vykreslí do pixelů přes `samar_render::svg` (bez přístupu k jiným souborům a síti).
fn load(path: PathBuf) -> Option<LoadedImage> {
    let svg = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
    if svg {
        let len = std::fs::metadata(&path).ok()?.len();
        if len > samar_render::svg::MAX_BYTES as u64 {
            return None;
        }
        let data = std::fs::read(&path).ok()?;
        let image = samar_render::svg::rasterize(&data, SVG_SCALE).ok()?;
        return Some(LoadedImage {
            handle: Handle::from_rgba(image.pixel_width, image.pixel_height, image.rgba),
            width: (image.width.ceil() as u32).max(1),
            height: (image.height.ceil() as u32).max(1),
        });
    }
    let (width, height) = ::image::image_dimensions(&path).ok()?;
    (width > 0 && height > 0).then(|| LoadedImage {
        handle: Handle::from_path(path),
        width,
        height,
    })
}

/// Velikost obrázku na obrazovce: požadovaná šířka a výška z embedu (`|300`, `|300x200`), jinak
/// přirozená; nikdy větší než šířka a 80 % výšky editoru, poměr stran zůstává.
pub fn display_size(embed: &ImageEmbed, image: &LoadedImage, view: Size) -> Size {
    let (natural_w, natural_h) = (image.width as f32, image.height as f32);
    let (mut width, mut height) = match (embed.width, embed.height) {
        (Some(w), Some(h)) => (w as f32, h as f32),
        (Some(w), None) => (w as f32, w as f32 * natural_h / natural_w),
        (None, Some(h)) => (h as f32 * natural_w / natural_h, h as f32),
        (None, None) => (natural_w, natural_h),
    };
    let scale = (view.width / width)
        .min(view.height * MAX_HEIGHT_FACTOR / height)
        .min(1.0);
    width *= scale;
    height *= scale;
    Size::new(width.max(1.0), height.max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(width: u32, height: u32) -> LoadedImage {
        LoadedImage {
            handle: Handle::from_rgba(1, 1, vec![0, 0, 0, 0]),
            width,
            height,
        }
    }

    fn embed(width: Option<u32>, height: Option<u32>) -> ImageEmbed {
        ImageEmbed {
            target: "a.png".into(),
            width,
            height,
        }
    }

    #[test]
    fn natural_size_is_kept_when_it_fits_and_shrinks_to_the_view_otherwise() {
        let view = Size::new(800.0, 1000.0);
        assert_eq!(
            display_size(&embed(None, None), &loaded(200, 100), view),
            Size::new(200.0, 100.0)
        );
        assert_eq!(
            display_size(&embed(None, None), &loaded(1600, 400), view),
            Size::new(800.0, 200.0)
        );
        // Vysoký obrázek se vejde na výšku editoru.
        assert_eq!(
            display_size(&embed(None, None), &loaded(100, 2000), view),
            Size::new(40.0, 800.0)
        );
    }

    #[test]
    fn requested_width_or_height_scales_and_keeps_the_aspect_ratio() {
        let view = Size::new(800.0, 1000.0);
        assert_eq!(
            display_size(&embed(Some(300), None), &loaded(600, 300), view),
            Size::new(300.0, 150.0)
        );
        assert_eq!(
            display_size(&embed(None, Some(50)), &loaded(600, 300), view),
            Size::new(100.0, 50.0)
        );
        assert_eq!(
            display_size(&embed(Some(120), Some(80)), &loaded(600, 300), view),
            Size::new(120.0, 80.0)
        );
    }

    #[test]
    fn svg_images_are_rendered_at_their_natural_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.SVG");
        std::fs::write(
            &path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="12"><rect width="30" height="12"/></svg>"#,
        )
        .unwrap();
        let target = path.clone();
        let loader = ImageLoader::new(move |_| Some(target.clone()));
        let image = loader.get("logo.SVG").expect("SVG");
        assert_eq!((image.width, image.height), (30, 12));
        // Poškozené SVG zůstane zdrojem.
        std::fs::write(&path, "<svg").unwrap();
        loader.inner.cache.lock().unwrap().clear();
        assert!(loader.get("logo.SVG").is_none());
    }

    #[test]
    fn missing_files_are_retried_later_and_found_files_are_cached() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        let calls = Arc::new(Mutex::new(0));
        let counter = Arc::clone(&calls);
        let target = path.clone();
        let loader = ImageLoader::new(move |_| {
            *counter.lock().unwrap() += 1;
            target.is_file().then(|| target.clone())
        });
        assert!(loader.get("a.png").is_none());
        assert!(loader.get("a.png").is_none());
        assert_eq!(*calls.lock().unwrap(), 1, "neúspěch se krátce pamatuje");

        ::image::RgbaImage::new(4, 3).save(&path).unwrap();
        loader.inner.cache.lock().unwrap().clear();
        let found = loader.get("a.png").expect("obrázek");
        assert_eq!((found.width, found.height), (4, 3));
        assert!(loader.get("a.png").is_some());
        assert_eq!(
            *calls.lock().unwrap(),
            2,
            "nalezený obrázek se drží v cache"
        );
    }
}
