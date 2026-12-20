//! Obrázky v Live Preview: dohledání souboru, zjištění rozměrů z hlavičky a velikost na obrazovce.
//!
//! Rastrový obrázek se nedekóduje při sazbě: stačí rozměry z hlavičky souboru (`image_dimensions`),
//! pixely načte renderer líně podle [`Handle`] a drží je ve vlastní cache. SVG se vykreslí do pixelů
//! na pozadí (`samar_render::svg`, cizí soubor nesmí zdržet vlákno UI); do té doby zůstane řádek
//! zdrojem a po dokončení se sazba přepočítá ([`svg_generation`]). Pixely SVG drží cache
//! načtených obrázků nejvýš do [`SVG_CACHE_BYTES`], nejstarší se zahodí.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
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
/// SVG, které nešlo vykreslit (nad limity, poškozené), se zkusí znovu nejdřív po této době.
const SVG_RETRY_AFTER: Duration = Duration::from_secs(30);
/// Nejvíc bajtů pixelů SVG v paměti: vykreslené v cache plus rezervace rozpracovaných
/// ([`SVG_JOB_BYTES`] na každé). Jeden obrázek má nejvýš 4096² × 4 = 64 MiB.
const SVG_CACHE_BYTES: usize = 384 * 1024 * 1024;
/// Rezervace paměti pro jedno rozpracované SVG: nejhorší případ, bitmapa 64 MiB a její
/// nepředmultiplikovaná kopie.
const SVG_JOB_BYTES: usize = 2 * 4096 * 4096 * 4;
/// Nejvíc SVG vykreslovaných najednou; ostatní čekají ve frontě.
const SVG_WORKERS: usize = 2;

/// SVG, která se právě vykreslují na pozadí.
static SVG_PENDING: AtomicUsize = AtomicUsize::new(0);
/// Počet dokončených vykreslení SVG; změna znamená, že se má sazba přepočítat.
static SVG_GENERATION: AtomicUsize = AtomicUsize::new(0);
/// Paměť rezervovaná pro rozpracovaná SVG (bajty).
static SVG_RESERVED: AtomicUsize = AtomicUsize::new(0);
/// Fronta SVG čekajících na vykreslení a počet běžících pracovních vláken.
static SVG_QUEUE: Mutex<SvgQueue> = Mutex::new(SvgQueue {
    jobs: VecDeque::new(),
    workers: 0,
});

/// Vykreslení SVG do pixelů (v testech jde podstrčit jiné).
type Render = fn(&Path) -> Result<LoadedImage, String>;

struct SvgJob {
    inner: Arc<Inner>,
    target: String,
    path: PathBuf,
    render: Render,
}

struct SvgQueue {
    jobs: VecDeque<SvgJob>,
    workers: usize,
}

fn svg_queue() -> std::sync::MutexGuard<'static, SvgQueue> {
    SVG_QUEUE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Dokončení úlohy SVG i při panice nebo zahození (`Drop`): sníží čítač rozpracovaných,
/// vrátí rezervaci paměti a položku, která nedoběhla, nechá jako neúspěch (obrázek zůstane
/// zdrojem), aby navždy „nečekala“.
struct JobGuard {
    inner: Arc<Inner>,
    target: String,
    reserved: usize,
    finished: bool,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.finished {
            eprintln!(
                "Obrázek {} se nezobrazí: vykreslení SVG selhalo",
                self.target
            );
            let mut cache = self
                .inner
                .cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.insert(self.target.clone(), Cached::new(None, 0, SVG_RETRY_AFTER));
        }
        SVG_RESERVED.fetch_sub(self.reserved, Ordering::Relaxed);
        SVG_GENERATION.fetch_add(1, Ordering::Relaxed);
        SVG_PENDING.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Pracovní vlákno: bere úlohy z fronty, dokud nějaké jsou.
fn svg_worker() {
    loop {
        let job = {
            let mut queue = svg_queue();
            match queue.jobs.pop_front() {
                Some(job) => job,
                None => {
                    queue.workers -= 1;
                    return;
                }
            }
        };
        // Panika v úloze nesmí ukončit vlákno: fronta by se zastavila.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_svg_job(job)));
    }
}

fn run_svg_job(job: SvgJob) {
    SVG_RESERVED.fetch_add(SVG_JOB_BYTES, Ordering::Relaxed);
    let mut guard = JobGuard {
        inner: Arc::clone(&job.inner),
        target: job.target.clone(),
        reserved: SVG_JOB_BYTES,
        finished: false,
    };
    // Rozpracovaná bitmapa se do rozpočtu započítá před vykreslením: cache uvolní místo.
    {
        let mut cache = job
            .inner
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        trim_svg_cache(&mut cache, "", SVG_RESERVED.load(Ordering::Relaxed));
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (job.render)(&job.path)))
        .unwrap_or_else(|_| Err("vykreslení SVG selhalo".to_owned()));
    if let Err(error) = &result {
        eprintln!("Obrázek {} se nezobrazí: {error}", job.target);
    }
    let image = result.ok();
    // Pixely jsou SVG_SCALE× větší než body, nejvýš 4096 na stranu.
    let pixels = |side: u32| (side as f32 * SVG_SCALE).min(4096.0) as usize;
    let bytes = image
        .as_ref()
        .map_or(0, |image| pixels(image.width) * pixels(image.height) * 4);
    let mut cache = job
        .inner
        .cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.insert(
        job.target.clone(),
        Cached::new(image, bytes, SVG_RETRY_AFTER),
    );
    let reserved = SVG_RESERVED
        .load(Ordering::Relaxed)
        .saturating_sub(SVG_JOB_BYTES);
    trim_svg_cache(&mut cache, &job.target, reserved);
    guard.finished = true;
}

/// Vykresluje se nějaké SVG? Editor se pak překresluje, dokud neskončí.
pub fn svg_busy() -> bool {
    SVG_PENDING.load(Ordering::Relaxed) > 0
}

/// Počet dokončených vykreslení SVG (viz `remote::generation`).
pub fn svg_generation() -> usize {
    SVG_GENERATION.load(Ordering::Relaxed)
}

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
    /// Bajty pixelů SVG (rastr drží renderer, tady 0).
    bytes: usize,
    /// SVG se vykresluje na pozadí.
    pending: bool,
    /// Za jak dlouho zkusit neúspěch znovu.
    retry: Duration,
}

impl Cached {
    fn new(image: Option<LoadedImage>, bytes: usize, retry: Duration) -> Self {
        Self {
            image,
            at: Instant::now(),
            bytes,
            pending: false,
            retry,
        }
    }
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
            && (cached.image.is_some() || cached.pending || cached.at.elapsed() < cached.retry)
        {
            return cached.image.clone();
        }
        let path = (self.inner.resolve)(target);
        if let Some(path) = path.as_ref().filter(|path| is_svg(path)) {
            let mut entry = Cached::new(None, 0, SVG_RETRY_AFTER);
            entry.pending = true;
            cache.insert(target.to_owned(), entry);
            drop(cache);
            self.render_svg_in_background(target.to_owned(), path.clone());
            return None;
        }
        let image = path.and_then(load_raster);
        cache.insert(
            target.to_owned(),
            Cached::new(image.clone(), 0, RETRY_AFTER),
        );
        image
    }

    /// Zařadí SVG do fronty vykreslení na pozadí (nejvýš [`SVG_WORKERS`] najednou), výsledek
    /// přijde do cache (bezpečnostní revize PR #294).
    fn render_svg_in_background(&self, target: String, path: PathBuf) {
        self.queue_svg(target, path, load_svg);
    }

    fn queue_svg(&self, target: String, path: PathBuf, render: Render) {
        SVG_PENDING.fetch_add(1, Ordering::Relaxed);
        let mut queue = svg_queue();
        queue.jobs.push_back(SvgJob {
            inner: Arc::clone(&self.inner),
            target,
            path,
            render,
        });
        if queue.workers >= SVG_WORKERS {
            return;
        }
        queue.workers += 1;
        let spawned = std::thread::Builder::new()
            .name("samar-svg".to_owned())
            .spawn(svg_worker);
        if spawned.is_err() {
            queue.workers -= 1;
            if queue.workers == 0 {
                // Bez vlákna by úlohy čekaly navždy: zůstanou zdrojem.
                for job in queue.jobs.drain(..) {
                    drop(JobGuard {
                        inner: job.inner,
                        target: job.target,
                        reserved: 0,
                        finished: false,
                    });
                }
            }
        }
    }
}

/// Zahodí nejstarší vykreslená SVG, dokud jejich pixely spolu s rezervací `reserved` pro
/// rozpracovaná SVG nepřesahují [`SVG_CACHE_BYTES`]; právě vložené `keep` zůstane.
fn trim_svg_cache(cache: &mut HashMap<String, Cached>, keep: &str, reserved: usize) {
    let mut total: usize = cache.values().map(|cached| cached.bytes).sum::<usize>() + reserved;
    while total > SVG_CACHE_BYTES {
        let oldest = cache
            .iter()
            .filter(|(key, cached)| cached.bytes > 0 && key.as_str() != keep)
            .min_by_key(|(_, cached)| cached.at)
            .map(|(key, _)| key.clone());
        let Some(key) = oldest else {
            break;
        };
        if let Some(removed) = cache.remove(&key) {
            total -= removed.bytes;
        }
    }
}

fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
}

/// Pixely na bod u SVG: ostré i na HiDPI a po zvětšení textu.
const SVG_SCALE: f32 = 2.0;

/// Vykreslí SVG do pixelů přes `samar_render::svg` (bez přístupu k jiným souborům a síti,
/// s limity velikosti a počtu prvků). Chyba je česká hláška.
fn load_svg(path: &Path) -> Result<LoadedImage, String> {
    let len = std::fs::metadata(path).map_err(samar_core::io_text)?.len();
    if len > samar_render::svg::MAX_BYTES as u64 {
        return Err("obrázek SVG je příliš velký (víc než 5 MB)".to_owned());
    }
    let data = std::fs::read(path).map_err(samar_core::io_text)?;
    let image = samar_render::svg::rasterize(&data, SVG_SCALE).map_err(|e| e.to_string())?;
    Ok(LoadedImage {
        handle: Handle::from_rgba(image.pixel_width, image.pixel_height, image.rgba),
        width: (image.width.ceil() as u32).max(1),
        height: (image.height.ceil() as u32).max(1),
    })
}

/// Načte rastrový obrázek jen podle hlavičky souboru (pixely načte renderer líně).
fn load_raster(path: PathBuf) -> Option<LoadedImage> {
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
        // SVG se kreslí na pozadí: první dotaz vrátí hned `None`.
        assert!(loader.get("logo.SVG").is_none());
        let image = wait_for(&loader, "logo.SVG").expect("SVG");
        assert_eq!((image.width, image.height), (30, 12));
        // Poškozené SVG zůstane zdrojem.
        std::fs::write(&path, "<svg").unwrap();
        loader.inner.cache.lock().unwrap().clear();
        assert!(wait_for(&loader, "logo.SVG").is_none());
    }

    /// Počká, až SVG na pozadí doběhne, a vrátí výsledek z cache.
    fn wait_for(loader: &ImageLoader, target: &str) -> Option<LoadedImage> {
        let _ = loader.get(target);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let done = loader
                .inner
                .cache
                .lock()
                .unwrap()
                .get(target)
                .is_some_and(|cached| !cached.pending);
            if done || Instant::now() > deadline {
                return loader.get(target);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_huge_svg_never_blocks_the_caller() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bomba.svg");
        let mut svg =
            String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">"#);
        for _ in 0..60_000 {
            svg.push_str("<rect width='1' height='1'/>");
        }
        svg.push_str("</svg>");
        std::fs::write(&path, svg).unwrap();
        let target = path.clone();
        let loader = ImageLoader::new(move |_| Some(target.clone()));
        let start = Instant::now();
        assert!(loader.get("bomba.svg").is_none());
        assert!(
            start.elapsed() < Duration::from_millis(50),
            "{:?}",
            start.elapsed()
        );
        // Nad limitem prvků zůstane zdrojem a krátce se nezkouší znovu.
        assert!(wait_for(&loader, "bomba.svg").is_none());
        assert!(!loader.inner.cache.lock().unwrap()["bomba.svg"].pending);
    }

    fn panics(_: &Path) -> Result<LoadedImage, String> {
        panic!("zkouška paniky při vykreslení SVG")
    }

    fn slow(_: &Path) -> Result<LoadedImage, String> {
        std::thread::sleep(Duration::from_millis(20));
        Err("pomalé".to_owned())
    }

    fn pending_entry(loader: &ImageLoader, target: &str) {
        let mut entry = Cached::new(None, 0, SVG_RETRY_AFTER);
        entry.pending = true;
        loader
            .inner
            .cache
            .lock()
            .unwrap()
            .insert(target.to_owned(), entry);
    }

    fn wait_done(loader: &ImageLoader, targets: &[String]) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let cache = loader.inner.cache.lock().unwrap();
            if targets
                .iter()
                .all(|t| cache.get(t).is_some_and(|c| !c.pending))
            {
                return;
            }
            drop(cache);
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("SVG se nedokreslila");
    }

    #[test]
    fn a_panicking_render_leaves_the_source_and_never_hangs() {
        let loader = ImageLoader::new(|_| None);
        pending_entry(&loader, "panika.svg");
        loader.queue_svg("panika.svg".into(), PathBuf::from("panika.svg"), panics);
        wait_done(&loader, &["panika.svg".to_owned()]);
        let cache = loader.inner.cache.lock().unwrap();
        assert!(cache["panika.svg"].image.is_none());
        drop(cache);
        // Fronta po panice dál běží.
        pending_entry(&loader, "dalsi.svg");
        loader.queue_svg("dalsi.svg".into(), PathBuf::from("dalsi.svg"), slow);
        wait_done(&loader, &["dalsi.svg".to_owned()]);
    }

    #[test]
    fn many_svgs_share_a_bounded_queue() {
        let loader = ImageLoader::new(|_| None);
        let targets: Vec<String> = (0..40).map(|i| format!("q{i}.svg")).collect();
        for target in &targets {
            pending_entry(&loader, target);
            loader.queue_svg(target.clone(), PathBuf::from(target), slow);
            assert!(svg_queue().workers <= SVG_WORKERS);
        }
        wait_done(&loader, &targets);
        assert!(svg_queue().workers <= SVG_WORKERS);
    }

    #[test]
    fn the_svg_cache_drops_the_oldest_pixels_over_its_budget() {
        let mut cache = HashMap::new();
        let base = Instant::now();
        for (i, key) in ["a", "b", "c"].iter().enumerate() {
            let mut entry = Cached::new(Some(loaded(1, 1)), SVG_CACHE_BYTES / 2, SVG_RETRY_AFTER);
            entry.at = base + Duration::from_secs(i as u64);
            cache.insert((*key).to_owned(), entry);
        }
        cache.insert(
            "rastr".to_owned(),
            Cached::new(Some(loaded(1, 1)), 0, RETRY_AFTER),
        );
        trim_svg_cache(&mut cache, "a", 0);
        // „a“ je právě vložené, zahodí se nejstarší z ostatních („b“); rastr zůstává.
        assert!(cache.contains_key("a") && cache.contains_key("c") && cache.contains_key("rastr"));
        assert!(!cache.contains_key("b"));
        // Rezervace rozpracovaných SVG se počítá do rozpočtu: uvolní místo i po „c“.
        trim_svg_cache(&mut cache, "a", SVG_JOB_BYTES * 2);
        assert!(cache.contains_key("a") && !cache.contains_key("c"));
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
