//! Obrázky z internetu (`![](https://…)`, #216): cache na disku (`$XDG_CACHE_HOME/samar/images`)
//! a stahování na pozadí.
//!
//! Sítě se aplikace dotkne jen se zapnutou globální volbou `images.network` (stejně jako dlaždice
//! map, ADR 0035); bez ní se ukazují jen obrázky, které už leží v cache. Každá adresa se stahuje
//! jen jednou, nejvýš [`PARALLEL`] najednou, do [`MAX_BYTES`]; přijme se jen soubor, ve kterém
//! knihovna `image` pozná obrázek. Dokončené stažení zvýší [`generation`], podle které editor
//! přepočítá sazbu.
//!
//! Cizí vault nesmí přes obrázek posílat požadavky do místní sítě: stahuje se jen z adres, které
//! vedou do veřejného internetu (ne `localhost`, soukromé rozsahy, link-local, CGNAT, ULA), a
//! přesměrování se nenásledují, protože by mohla vést jinam než ověřená adresa. Adresy kontroluje
//! přímo resolver, přes který se ureq připojuje ([`PublicResolver`]): kontrola a spojení tak vidí
//! tytéž adresy a změna odpovědi DNS mezi nimi (DNS rebinding) nepomůže.

use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const PARALLEL: usize = 4;
const RETRY_AFTER: Duration = Duration::from_secs(60);
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

enum Entry {
    Ready(PathBuf),
    Loading,
    Failed(Instant),
}

struct Store {
    dir: Mutex<Option<PathBuf>>,
    network: AtomicBool,
    entries: Mutex<HashMap<String, Entry>>,
    inflight: AtomicUsize,
    generation: AtomicUsize,
}

fn store() -> &'static Arc<Store> {
    static STORE: OnceLock<Arc<Store>> = OnceLock::new();
    STORE.get_or_init(|| {
        Arc::new(Store {
            dir: Mutex::new(None),
            network: AtomicBool::new(false),
            entries: Mutex::new(HashMap::new()),
            inflight: AtomicUsize::new(0),
            generation: AtomicUsize::new(0),
        })
    })
}

/// Je cíl obrázku adresa na internetu?
pub fn is_remote(target: &str) -> bool {
    let lower = target.trim_start().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Cache obrázků ve složce uživatele; v testech žádná.
pub fn default_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    super::tiles::default_dir().and_then(|tiles| Some(tiles.parent()?.join("images")))
}

/// Nastaví složku cache a zda se smí stahovat.
pub fn configure(dir: Option<PathBuf>, network: bool) {
    let store = store();
    if let Ok(mut current) = store.dir.lock() {
        *current = dir;
    }
    store.network.store(network, Ordering::Relaxed);
}

/// Stahuje se něco? Editor se pak překresluje, dokud neskončí.
pub fn busy() -> bool {
    store().inflight.load(Ordering::Relaxed) > 0
}

/// Počet dokončených stažení; změna znamená, že se má sazba přepočítat.
pub fn generation() -> usize {
    store().generation.load(Ordering::Relaxed)
}

/// Název souboru v cache: stabilní FNV-1a hash adresy.
fn cache_name(url: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Přípony souborů v cache (podle formátu, který pozná knihovna `image`).
const EXTENSIONS: [&str; 8] = ["png", "jpg", "gif", "webp", "bmp", "avif", "tiff", "ico"];

/// Soubor adresy v cache (s příponou podle formátu), je-li.
fn cached(dir: &Path, url: &str) -> Option<PathBuf> {
    let name = cache_name(url);
    EXTENSIONS
        .iter()
        .map(|ext| dir.join(format!("{name}.{ext}")))
        .find(|path| path.is_file())
}

/// Soubor obrázku z adresy, je-li v cache; jinak (se zapnutou sítí) spustí stažení a vrátí `None`.
pub fn fetch(url: &str) -> Option<PathBuf> {
    let store = store();
    let url = url.trim().to_owned();
    {
        let mut entries = store.entries.lock().ok()?;
        match entries.get(&url) {
            Some(Entry::Ready(path)) => return Some(path.clone()),
            Some(Entry::Loading) => return None,
            Some(Entry::Failed(at)) if at.elapsed() < RETRY_AFTER => return None,
            _ => {}
        }
        let dir = store.dir.lock().ok().and_then(|dir| dir.clone())?;
        if let Some(path) = cached(&dir, &url) {
            entries.insert(url, Entry::Ready(path.clone()));
            return Some(path);
        }
        if !store.network.load(Ordering::Relaxed)
            || store.inflight.load(Ordering::Relaxed) >= PARALLEL
        {
            return None;
        }
        entries.insert(url.clone(), Entry::Loading);
        store.inflight.fetch_add(1, Ordering::Relaxed);
    }
    let worker = Arc::clone(store);
    let job = url.clone();
    let spawned = std::thread::Builder::new()
        .name("samar-image".to_owned())
        .spawn(move || {
            let dir = worker.dir.lock().ok().and_then(|dir| dir.clone());
            let result = dir.and_then(|dir| download(&job, &dir));
            if let Ok(mut entries) = worker.entries.lock() {
                let entry = match result {
                    Some(path) => Entry::Ready(path),
                    None => Entry::Failed(Instant::now()),
                };
                entries.insert(job, entry);
            }
            worker.generation.fetch_add(1, Ordering::Relaxed);
            worker.inflight.fetch_sub(1, Ordering::Relaxed);
        });
    if spawned.is_err() {
        if let Ok(mut entries) = store.entries.lock() {
            entries.insert(url, Entry::Failed(Instant::now()));
        }
        store.inflight.fetch_sub(1, Ordering::Relaxed);
    }
    None
}

/// Je adresa veřejná (internet), ne místní síť, smyčka ani vyhrazený rozsah?
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                // CGNAT 100.64.0.0/10 (i Tailscale), benchmark 198.18.0.0/15, vyhrazené 240/4.
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (18..20).contains(&b))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            // 6to4 2002::/16 nese adresu IPv4 v dalších 32 bitech: platí její kontrola.
            if s[0] == 0x2002 {
                let [a, b] = s[1].to_be_bytes();
                let [c, d] = s[2].to_be_bytes();
                return is_public(IpAddr::V4(Ipv4Addr::new(a, b, c, d)));
            }
            // Jen globální unicast 2000::/3. Mimo něj leží smyčka, ::/96, mapované IPv4 ::ffff:0:0/96,
            // NAT64 64:ff9b::/96, ULA, link-local, site-local i multicast.
            (s[0] & 0xe000) == 0x2000
                // 2001::/23 (Teredo, ORCHID, benchmark…) a dokumentace 2001:db8::/32.
                && !(s[0] == 0x2001 && (s[1] < 0x0200 || s[1] == 0x0db8))
                // dokumentace 3fff::/20.
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}

/// Vede adresa obrázku jen do veřejného internetu? Hostitel se přeloží a všechny jeho adresy
/// musí být veřejné; adresa bez hostitele nebo s nepřeložitelným hostitelem neprojde.
fn allowed(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let Some(host) = uri.host() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".localhost") {
        return false;
    }
    let port = uri.port_u16().unwrap_or(match uri.scheme_str() {
        Some("http") => 80,
        _ => 443,
    });
    if let Ok(ip) = host.parse::<IpAddr>() {
        return is_public(ip);
    }
    let Ok(addresses) = (host, port).to_socket_addrs() else {
        return false;
    };
    let addresses: Vec<_> = addresses.collect();
    !addresses.is_empty() && addresses.iter().all(|address| is_public(address.ip()))
}

/// Resolver, který vrátí adresy hostitele jen tehdy, když jsou všechny veřejné. ureq se připojí
/// právě na ně, takže mezi kontrolou a spojením nejde podvrhnout jinou odpověď DNS.
#[derive(Debug, Default)]
struct PublicResolver(ureq::unversioned::resolver::DefaultResolver);

impl ureq::unversioned::resolver::Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addresses = self.0.resolve(uri, config, timeout)?;
        if addresses.iter().all(|address| is_public(address.ip())) {
            Ok(addresses)
        } else {
            Err(ureq::Error::HostNotFound)
        }
    }
}

fn download(url: &str, dir: &Path) -> Option<PathBuf> {
    if !allowed(url) {
        return None;
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        // Přesměrování by mohlo vést mimo ověřenou adresu; proxy by resolver obešla.
        .max_redirects(0)
        .proxy(None)
        .user_agent(concat!("Samar/", env!("CARGO_PKG_VERSION")))
        .build();
    let agent = ureq::Agent::with_parts(
        config,
        ureq::unversioned::transport::DefaultConnector::new(),
        PublicResolver::default(),
    );
    let response = agent.get(url).call().ok()?;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let format = ::image::guess_format(&bytes).ok()?;
    let extension = format.extensions_str().first()?;
    let extension = EXTENSIONS
        .iter()
        .find(|known| *known == extension || (**known == "jpg" && *extension == "jpeg"))?;
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("{}.{extension}", cache_name(url)));
    let temp = path.with_extension("part");
    std::fs::write(&temp, &bytes).ok()?;
    std::fs::rename(&temp, &path).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_images_come_from_the_cache_only() {
        assert!(is_remote("https://example.com/a.png"));
        assert!(is_remote("HTTP://example.com/a.png"));
        assert!(!is_remote("Přílohy/a.png"));
        let dir = tempfile::tempdir().expect("složka");
        configure(Some(dir.path().to_path_buf()), false);
        let url = "https://example.com/samar-test.png";
        assert_eq!(fetch(url), None);
        assert!(!busy(), "bez sítě se nic nestahuje");
        let cached = dir.path().join(format!("{}.png", cache_name(url)));
        std::fs::write(&cached, b"x").expect("zápis");
        assert_eq!(fetch(url), Some(cached));
        assert_eq!(cache_name(url), cache_name(url));
        assert_ne!(cache_name(url), cache_name("https://example.com/jiny.png"));
    }

    #[test]
    fn local_network_addresses_are_never_fetched() {
        for url in [
            "http://localhost/a.png",
            "http://foo.localhost/a.png",
            "http://127.0.0.1:8080/a.png",
            "http://10.0.0.5/a.png",
            "http://192.168.1.1/a.png",
            "http://172.16.0.1/a.png",
            "http://169.254.169.254/latest/meta-data",
            "http://100.100.100.100/a.png",
            "http://0.0.0.0/a.png",
            "http://[::1]/a.png",
            "http://[fd00::1]/a.png",
            "http://[fe80::1]/a.png",
            "http://[::ffff:192.168.0.1]/a.png",
            "http://[64:ff9b::a00:1]/a.png",
            "http://[2002:c0a8:101::1]/a.png",
            "http://[::192.168.0.1]/a.png",
            "http://[fec0::1]/a.png",
            "http://[2001::1]/a.png",
            "nesmysl",
        ] {
            assert!(!allowed(url), "{url}");
        }
        for ip in ["93.184.215.14", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(allowed("https://1.1.1.1/a.png"));
    }

    #[test]
    fn the_resolver_used_for_the_connection_rejects_local_addresses() {
        use ureq::unversioned::resolver::Resolver;
        let config = ureq::Agent::config_builder().build();
        let resolve = |url: &str| {
            let uri: ureq::http::Uri = url.parse().expect("adresa");
            PublicResolver::default().resolve(
                &uri,
                &config,
                ureq::unversioned::transport::NextTimeout {
                    after: ureq::unversioned::transport::time::Duration::NotHappening,
                    reason: ureq::Timeout::Resolve,
                    per_read: None,
                    per_write: None,
                },
            )
        };
        assert!(resolve("http://127.0.0.1/a.png").is_err());
        assert!(resolve("http://[::1]/a.png").is_err());
        assert!(resolve("http://192.168.1.1:8080/a.png").is_err());
        assert!(resolve("https://1.1.1.1/a.png").is_ok());
    }
}
