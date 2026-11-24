//! Dlaždice map OpenStreetMap: cache na disku (`$XDG_CACHE_HOME/samar/tiles`) a stahování na
//! pozadí (ADR 0035).
//!
//! Sítě se aplikace dotkne jen tehdy, když uživatel zapne volbu `map.network`; bez ní se ukazují
//! jen dlaždice, které už leží v cache. Stahuje se nejvýš [`PARALLEL`] dlaždic najednou, každá
//! jen jednou, s identifikací aplikace v `User-Agent` (požadavek provozovatele serveru).
//! Neúspěch se zkouší znovu až po [`RETRY_AFTER`].

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iced::widget::image::Handle;
use samar_render::map::TileId;

/// Nejvíc souběžných stahování.
const PARALLEL: usize = 4;
/// Neúspěšná dlaždice se zkouší znovu nejdřív po této době.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// Největší přijatá dlaždice v bajtech.
const MAX_TILE_BYTES: u64 = 512 * 1024;
/// Časový limit jednoho stahování.
const TIMEOUT: Duration = Duration::from_secs(10);
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Co víme o dlaždici.
#[derive(Debug, Clone)]
pub enum Tile {
    /// Připravená k vykreslení.
    Ready(Handle),
    /// Stahuje se.
    Loading,
    /// Není v cache a síť je vypnutá.
    Offline,
    /// Stažení se nepodařilo (zkusí se znovu později).
    Failed,
}

enum Entry {
    Ready(Handle),
    Loading,
    Failed(Instant),
}

struct Store {
    dir: Mutex<Option<PathBuf>>,
    network: AtomicBool,
    entries: Mutex<HashMap<TileId, Entry>>,
    inflight: AtomicUsize,
}

fn store() -> &'static Arc<Store> {
    static STORE: OnceLock<Arc<Store>> = OnceLock::new();
    STORE.get_or_init(|| {
        Arc::new(Store {
            dir: Mutex::new(None),
            network: AtomicBool::new(false),
            entries: Mutex::new(HashMap::new()),
            inflight: AtomicUsize::new(0),
        })
    })
}

/// Cache dlaždic ve složce uživatele; bez domovské složky (a v testech) žádná.
pub fn default_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("samar").join("tiles"))
}

/// Nastaví složku cache a zda se smí stahovat z internetu.
pub fn configure(dir: Option<PathBuf>, network: bool) {
    let store = store();
    if let Ok(mut current) = store.dir.lock() {
        *current = dir;
    }
    store.network.store(network, Ordering::Relaxed);
}

/// Stahuje se právě nějaká dlaždice? Widget se pak překresluje, dokud neskončí.
pub fn busy() -> bool {
    store().inflight.load(Ordering::Relaxed) > 0
}

/// Stav dlaždice; podle potřeby ji načte z disku, nebo spustí stahování.
pub fn tile(id: TileId) -> Tile {
    let store = store();
    {
        let Ok(mut entries) = store.entries.lock() else {
            return Tile::Failed;
        };
        match entries.get(&id) {
            Some(Entry::Ready(handle)) => return Tile::Ready(handle.clone()),
            Some(Entry::Loading) => return Tile::Loading,
            Some(Entry::Failed(at)) if at.elapsed() < RETRY_AFTER => return Tile::Failed,
            _ => {}
        }
        let dir = store.dir.lock().ok().and_then(|dir| dir.clone());
        if let Some(path) = dir.as_ref().map(|d| d.join(id.cache_path()))
            && path.is_file()
        {
            entries.insert(id, Entry::Ready(Handle::from_path(path)));
            return match entries.get(&id) {
                Some(Entry::Ready(handle)) => Tile::Ready(handle.clone()),
                _ => Tile::Failed,
            };
        }
        if !store.network.load(Ordering::Relaxed) || dir.is_none() {
            return Tile::Offline;
        }
        if store.inflight.load(Ordering::Relaxed) >= PARALLEL {
            // Až se uvolní místo; widget se mezitím překresluje.
            return Tile::Loading;
        }
        entries.insert(id, Entry::Loading);
        store.inflight.fetch_add(1, Ordering::Relaxed);
    }
    let worker = Arc::clone(store);
    let spawned = std::thread::Builder::new()
        .name("samar-tile".to_owned())
        .spawn(move || {
            let dir = worker.dir.lock().ok().and_then(|dir| dir.clone());
            let result = dir.and_then(|dir| download(id, &dir));
            if let Ok(mut entries) = worker.entries.lock() {
                entries.insert(
                    id,
                    match result {
                        Some(path) => Entry::Ready(Handle::from_path(path)),
                        None => Entry::Failed(Instant::now()),
                    },
                );
            }
            worker.inflight.fetch_sub(1, Ordering::Relaxed);
        });
    if spawned.is_err() {
        if let Ok(mut entries) = store.entries.lock() {
            entries.insert(id, Entry::Failed(Instant::now()));
        }
        store.inflight.fetch_sub(1, Ordering::Relaxed);
        return Tile::Failed;
    }
    Tile::Loading
}

/// Stáhne dlaždici do cache a vrátí cestu k souboru.
fn download(id: TileId, dir: &Path) -> Option<PathBuf> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(concat!(
            "Samar/",
            env!("CARGO_PKG_VERSION"),
            " (poznamkovy nastroj; https://github.com/Luquas95/Samar)"
        ))
        .build()
        .into();
    let response = agent.get(&id.url()).call().ok()?;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_TILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_TILE_BYTES || !bytes.starts_with(PNG_SIGNATURE) {
        return None;
    }
    let path = dir.join(id.cache_path());
    std::fs::create_dir_all(path.parent()?).ok()?;
    // Zápis přes dočasný soubor, aby se do cache nedostala polovina dlaždice.
    let temp = path.with_extension("part");
    std::fs::write(&temp, &bytes).ok()?;
    std::fs::rename(&temp, &path).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_tiles_come_from_the_cache_only() {
        let dir = tempfile::tempdir().expect("složka");
        let id = TileId {
            zoom: 3,
            x: 4,
            y: 2,
        };
        configure(Some(dir.path().to_path_buf()), false);
        assert!(matches!(tile(id), Tile::Offline));
        assert!(!busy());

        let path = dir.path().join(id.cache_path());
        std::fs::create_dir_all(path.parent().expect("rodič")).expect("složka");
        ::image::RgbaImage::new(2, 2).save(&path).expect("png");
        assert!(matches!(tile(id), Tile::Ready(_)));
        // Hotová dlaždice se drží v paměti i po smazání souboru.
        std::fs::remove_file(&path).expect("smazat");
        assert!(matches!(tile(id), Tile::Ready(_)));
        configure(None, false);
    }
}
